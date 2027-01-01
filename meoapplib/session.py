"""Sessions: one QEMU started by the tool, with its disk image, console log and control sockets.

A session lives in <build>/sessions/<name>/ (session.json, disk.img, console.log, qemu.err). The sockets are in
a short temporary directory, because a Unix socket path is limited to about 100 bytes. A session knows the
process id of the QEMU it started and never touches another process."""
import json
import os
import re
import shutil
import signal
import subprocess
import tempfile
import time

from . import TOOL
from . import env
from .errors import EXIT_ENVIRONMENT, EXIT_NO_SESSION, EXIT_USAGE, MeoError

DISK_MB = 64            # as DISK_MB in soc/qemu-virt/soc.mk
NAME_RE = r"[A-Za-z0-9][A-Za-z0-9._-]{0,40}"


def root():
    return os.path.join(env.build_dir(), "sessions")


def path(name):
    if not re.fullmatch(NAME_RE, name or ""):
        raise MeoError("bad-session", "session name %r is not allowed" % name, "use letters, digits, '.', '_' and '-'", EXIT_USAGE)
    return os.path.join(root(), name)


def load(name):
    try:
        with open(os.path.join(path(name), "session.json"), encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError):
        return None


def save(session):
    with open(os.path.join(session["dir"], "session.json"), "w", encoding="utf-8") as f:
        json.dump(session, f, indent=1)


def alive(session):
    """True if the QEMU this session started is still running (the process id alone could have been reused)."""
    pid = session.get("pid")
    if not pid or session.get("state") != "running":
        return False
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    r = subprocess.run(["ps", "-p", str(pid), "-o", "command="], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    return session["qmp"] in r.stdout.decode(errors="replace")


def all_sessions():
    out = []
    if os.path.isdir(root()):
        for name in sorted(os.listdir(root())):
            s = load(name)
            if s:
                s["running"] = alive(s)
                out.append(s)
    return out


def find(name=None, app_id=None):
    """The running session to act on: by name, else the one of this app, else the only one."""
    if name:
        s = load(name)
        if not s or not alive(s):
            raise MeoError("no-session", "there is no running session named %r" % name, "%s sessions   (to list them), %s run   (to start one)" % (TOOL, TOOL),
                           EXIT_NO_SESSION)
        return s
    running = [s for s in all_sessions() if s["running"]]
    mine = [s for s in running if app_id and s["name"] == app_id]
    if len(mine) == 1 or len(running) == 1:
        return (mine or running)[0]
    if not running:
        raise MeoError("no-session", "no session is running", "%s run" % TOOL, EXIT_NO_SESSION)
    raise MeoError("no-session", "several sessions are running: " + ", ".join(s["name"] for s in running), "pass --session NAME", EXIT_NO_SESSION)


def qemu_args(session):
    """The machine of `make qemu-nographic` (QEMU_ARGS in the soc.mk of the processor), with the console and the
    control protocol on Unix sockets instead of stdio. Keep the device lists in step with soc.mk."""
    if env.ARCH == "amd64":
        machine, bus = ["-M", "q35", "-cpu", "max", "-m", "512M", "-vga", "none"], "pci"
    else:
        machine, bus = ["-M", "virt,gic-version=2", "-cpu", "cortex-a57", "-m", "128M",
                        "-global", "virtio-mmio.force-legacy=false"], "device"
    return [env.QEMU, *machine, "-accel", "tcg", "-kernel", os.path.join(env.build_dir(), env.IMAGE),
            "-device", "ramfb", "-device", "virtio-keyboard-" + bus, "-device", "virtio-tablet-" + bus,
            "-drive", "file=%s,if=none,format=raw,id=hd0" % session["disk"], "-device", "virtio-blk-%s,drive=hd0" % bus,
            # user-mode network for the app's outgoing connections; no port of the guest is forwarded to the host
            "-netdev", "user,id=n0", "-device", "virtio-net-%s,netdev=n0" % bus, "-device", "virtio-rng-" + bus,
            "-display", "none", "-monitor", "none",
            "-chardev", "socket,id=con,path=%s,server=on,wait=off,logfile=%s,logappend=off" % (session["console"], session["log"]),
            "-serial", "chardev:con", "-qmp", "unix:%s,server=on,wait=off" % session["qmp"]]


def create(name, keep_disk=False):
    """Prepare the directory and the disk image of a session; stops a running session of the same name first."""
    old = load(name)
    if old:
        stop(old)
    d = path(name)
    os.makedirs(d, exist_ok=True)
    socks = tempfile.mkdtemp(prefix="meoapp-")
    session = {"name": name, "dir": d, "state": "new", "pid": None, "disk": os.path.join(d, "disk.img"),
               "log": os.path.join(d, "console.log"), "sockets": socks, "console": os.path.join(socks, "console.sock"),
               "qmp": os.path.join(socks, "qmp.sock"), "started": int(time.time())}
    if len(session["console"]) > 100:
        shutil.rmtree(socks, ignore_errors=True)
        raise MeoError("socket-path", "the temporary directory path is too long for a Unix socket: %s" % socks,
                       "set TMPDIR to a short path, for example: TMPDIR=/tmp %s run" % TOOL, EXIT_ENVIRONMENT)
    if not keep_disk and os.path.isfile(session["disk"]):
        os.unlink(session["disk"])                          # install() makes a new one (sparse) and formats it
    save(session)
    return session


def start(session):
    """Start QEMU detached from this command. The session is saved with the process id before anything else."""
    env.need(env.QEMU, "brew install qemu")
    with open(os.path.join(session["dir"], "qemu.err"), "wb") as err:
        proc = subprocess.Popen(qemu_args(session), stdin=subprocess.DEVNULL, stdout=err, stderr=err, start_new_session=True)
    session.update(pid=proc.pid, state="running")
    save(session)
    end = time.time() + 10
    while time.time() < end and not (os.path.exists(session["qmp"]) and os.path.exists(session["console"])):
        if proc.poll() is not None:
            break
        time.sleep(0.05)
    if proc.poll() is not None or not os.path.exists(session["qmp"]):
        with open(os.path.join(session["dir"], "qemu.err"), "rb") as f:
            detail = f.read().decode(errors="replace").strip()[-400:]
        stop(session)
        raise MeoError("qemu-failed", "QEMU did not start: " + (detail or "no message"), "%s doctor" % TOOL, EXIT_ENVIRONMENT)
    return session


def stop(session):
    """End the session's QEMU: ask it to quit, then kill that process. Always leaves no process behind."""
    from .qmp import Qmp
    was_running = alive(session)
    if was_running and session.get("booted"):
        # Quitting the machine is a power cut, and the system writes a closed file to the disk only a few seconds
        # later (docs/filesystem.md, "Durability"). So ask it to write everything first.
        from .target import open_target
        try:
            open_target(session).shell("sync", timeout=10)
        except (MeoError, OSError):
            pass                                                # a machine that no longer answers is stopped anyway
    if was_running:
        try:
            with Qmp(session["qmp"], timeout=3) as q:
                q.command("quit")
        except OSError:
            pass
        end = time.time() + 3
        while time.time() < end and alive(session):
            time.sleep(0.05)
        if alive(session):
            try:
                os.kill(session["pid"], signal.SIGKILL)
            except OSError:
                pass
            time.sleep(0.2)
    still = alive(session)
    shutil.rmtree(session.get("sockets", ""), ignore_errors=True)
    session["state"] = "running" if still else "stopped"
    if os.path.isdir(session["dir"]):
        save(session)
    return {"session": session["name"], "was_running": was_running, "stopped": not still, "log": session["log"]}
