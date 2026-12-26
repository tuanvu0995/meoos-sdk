"""The running system, as the tool sees it: one interface, one class per way of reaching it.

Today there is one transport, QemuTarget: a QEMU started by session.py, reached through its control socket
(screen, pointer, keyboard) and its serial console (shell, log). A second transport (the on-device agent over
SSH, docs/sdk-design.md section 5) implements the same methods; nothing above this file changes."""
import os
import re
import socket
import subprocess
import threading
import time

from . import PRODUCT, TOOL
from . import env, session as sessions
from .build import ensure_senfs
from .errors import EXIT_TIMEOUT, EXIT_USAGE, MeoError
from .png import ppm_to_png
from .session import DISK_MB
from .qmp import Qmp, char_keys, parse_key

PROMPT = re.compile(r"\S+@meoos:\S*[#$] ")       # anywhere: system services print after it at any time
ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")
SHELL_LINE_MAX = 127        # the shell's input line; longer input is cut silently
APP_USER = "dev"            # the ordinary account apps run as in a session; it has no password
DONE = "MEO-DONE-%d"        # typed as `echo MEO-DONE-<n>` after a command: its output line marks the end


def clean(data):
    """Console bytes as text: no escape sequences, Unix line ends."""
    return ANSI.sub("", data.decode(errors="replace")).replace("\r\n", "\n").replace("\r", "")


class Console:
    """A connection to the console socket, to type on it.

    QEMU sends what the guest prints to this connection too, not only to the log file. That copy is read and
    thrown away for as long as the connection is open: once the socket's buffer is full (a few hundred bytes on
    Linux) QEMU blocks, and the whole guest stands still until the connection is closed."""

    def __init__(self, path):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            self.sock.connect(path)
        except OSError:
            self.sock.close()
            raise
        self.reader = threading.Thread(target=self._drain, daemon=True)
        self.reader.start()

    def _drain(self):
        try:
            while self.sock.recv(65536):
                pass
        except OSError:
            pass                                    # the machine is gone: the caller finds out from the log

    def send(self, text):
        self.sock.sendall(text.encode())

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        try:
            self.sock.shutdown(socket.SHUT_RDWR)    # wakes the reader
        except OSError:
            pass
        self.reader.join()
        self.sock.close()


class QemuTarget:
    def __init__(self, session):
        self.s = session

    # ---- console: output is read from the log file QEMU writes, input goes to the console socket ----
    def log_size(self):
        try:
            return os.path.getsize(self.s["log"])
        except OSError:
            return 0

    def log(self, since=0):
        """(text, next offset): what the console printed from byte offset `since` on."""
        try:
            with open(self.s["log"], "rb") as f:
                f.seek(max(0, since))
                data = f.read()
        except OSError:
            data = b""
        return clean(data), max(0, since) + len(data)

    def wait_for(self, text, timeout, since=0):
        """Wait until `text` appears on the console at or after `since`. Returns (found, text so far, next offset)."""
        end = time.time() + timeout
        while True:
            out, nxt = self.log(since)
            if text in out:
                return True, out, nxt
            if time.time() >= end or not sessions.alive(self.s):
                return False, out, nxt
            time.sleep(0.05)

    def typing(self, text):
        """Type on the console. Returns the open Console: the caller closes it only when the system has
        answered, because QEMU drops the bytes the guest has not read yet when the connection closes."""
        c = Console(self.s["console"])
        try:
            c.send(text)
        except OSError:
            c.__exit__()
            raise
        return c

    def boot(self, timeout=60):
        """Wait for the login prompt, log in as root (no password on a fresh disk) and sign in an ordinary user."""
        found, out, _ = self.wait_for("login:", timeout)
        if not found:
            raise MeoError("boot-timeout", "%s did not reach its login prompt in %d s; console so far:\n%s" % (PRODUCT, timeout, out[-600:]),
                           "%s log --session %s   (to read the whole console)" % (TOOL, self.s["name"]), EXIT_TIMEOUT)
        self.wait_for("[gui]", 10)              # the display server is up; the app needs it
        start = self.log_size()
        with self.typing("root\r"):
            end = time.time() + 15
            while time.time() < end:
                if PROMPT.search(self.log(start)[0]):
                    break
                time.sleep(0.05)
            else:
                raise MeoError("login-failed", "could not log in on the console", "%s log --session %s" % (TOOL, self.s["name"]), EXIT_TIMEOUT)
        self.sign_in()

    def sign_in(self):
        """Make an ordinary account, bring up its empty desktop and become that user on the console, as the OS's own
        tests do (docs/login-lock.md). root has no desktop, and an app must run as the user who is signed in.
        On a kept disk the account exists already; `useradd` then only says so."""
        self.shell("useradd %s" % APP_USER)
        out = self.shell("session login %s -n" % APP_USER)
        if "not possible" in out or "session:" in out:
            raise MeoError("login-failed", "could not sign in on the screen: " + out.strip(),
                           "%s log --session %s" % (TOOL, self.s["name"]), EXIT_TIMEOUT)
        out = self.shell("su %s" % APP_USER)
        if "su:" in out:
            raise MeoError("login-failed", "could not become the user %s: %s" % (APP_USER, out.strip()),
                           "%s log --session %s" % (TOOL, self.s["name"]), EXIT_TIMEOUT)

    def shell(self, command, timeout=20):
        """Type one shell command on the console and return what it printed, up to the next prompt."""
        if len(command) > SHELL_LINE_MAX or "\n" in command or "\r" in command:
            raise MeoError("bad-command", "a shell command is one line of at most %d characters" % SHELL_LINE_MAX,
                           "split the command, or put the text into a file of the app", EXIT_USAGE)
        start = self.log_size()
        mark = DONE % start
        # A command's end cannot be read off the prompt alone: services write to the console at any time, and
        # text typed while a program runs may be dropped. So: wait for a prompt after the command line, then
        # type a second command whose output is the end mark, and type it again if it was lost.
        end = time.time() + timeout
        typed = None
        with self.typing(command + "\r") as console:
            while True:
                out = self.log(start)[0]
                done = re.search(r"^%s$" % mark, out, re.M)
                if done:
                    body = out[:done.start()]
                    cut = body.find("echo " + mark)                 # the first typed line that asks for the mark
                    body = body[:body.rfind("\n", 0, cut) + 1] if cut >= 0 else body
                    return body.split("\n", 1)[1] if "\n" in body else ""     # without the echo of the command
                now = time.time()
                if now >= end:
                    raise MeoError("timeout", "the command did not finish in %d s: %s" % (timeout, command),
                                   "pass a longer --timeout, or start long-running programs with '&'", EXIT_TIMEOUT, output=out)
                if "\n" in out and PROMPT.search(out.split("\n", 1)[1]) and (typed is None or now - typed > 3):
                    console.send("echo %s\r" % mark)
                    typed = now
                time.sleep(0.05)

    # ---- apps ----
    def install(self, app, files_dir=None):
        """Put the program (and the app's resource files) where an installed app lives: /data/apps/<id>/.
        This transport writes into the disk image with the senfs tool, so it must be called before the machine
        starts. A missing image is made and formatted; on a kept one the app's folder is emptied first, so that a
        resource removed from files/ does not stay behind."""
        tool = ensure_senfs()
        disk, folder = self.s["disk"], "/data/apps/%s" % app["id"]

        def senfs(*args, ok=(0,)):
            r = subprocess.run([tool, *args], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
            if r.returncode not in ok:
                raise MeoError("install-failed", "senfs %s failed (exit %d): %s" % (args[0], r.returncode, r.stdout.decode(errors="replace").strip()),
                               "%s stop, then %s run again (without --keep-disk for a new disk)" % (TOOL, TOOL))

        if os.path.isfile(disk):
            senfs("rm", disk, folder, "-r", ok=(0, 2))              # 2: the app was not on it
        else:
            senfs("mkfs", disk, "--create", "%dM" % DISK_MB)
        items = [(app["elf"], "app.elf")]
        if files_dir and os.path.isdir(files_dir):
            for base, _, names in os.walk(files_dir):
                for n in sorted(names):
                    full = os.path.join(base, n)
                    items.append((full, os.path.relpath(full, files_dir).replace(os.sep, "/")))
        for host, rel in items:
            senfs("put", disk, host, "%s/%s" % (folder, rel), "--parents")
        return [rel for _, rel in items]

    def processes(self):
        """The rows of /proc/procs as dicts, read by the column names of its header line (docs/syscall-design.md)."""
        names, rows = None, []
        for line in self.shell("cat /proc/procs").splitlines():
            if line.startswith("PID "):
                names = line.split()
            elif names:
                f = line.split(" ", len(names) - 1)         # the last column (EXE) may contain spaces
                if len(f) == len(names) and f[0].isdigit():
                    r = dict(zip(names, f))
                    rows.append({"pid": int(r["PID"]), "rss_kb": int(r["RSS_KB"]), "system": r["SYSTEM"] == "1",
                                 "app_id": r["APP_ID"], "exe": r["EXE"].strip()})
        return rows

    def app_pids(self, app_id):
        exe = "/data/apps/%s/app.elf" % app_id
        return [p["pid"] for p in self.processes() if p["exe"] == exe]

    def start_app(self, app_id, args=""):
        """Start the installed app in the background and return its process id."""
        self.shell(("%s %s" % (app_id, args)).strip() + " &")
        end = time.time() + 10
        while time.time() < end:
            pids = self.app_pids(app_id)
            if pids:
                return pids[-1]
            time.sleep(0.3)
        raise MeoError("app-not-running", "the app started and ended at once, or did not start; the console shows why",
                       "%s log --session %s" % (TOOL, self.s["name"]))

    # ---- screen and input ----
    def screenshot(self, png_path):
        ppm = os.path.join(self.s["dir"], "screen.ppm")
        with Qmp(self.s["qmp"]) as q:
            q.command("screendump", filename=ppm)
        end = time.time() + 5
        while time.time() < end:                        # QEMU answers before the file is complete
            try:
                size = ppm_to_png(ppm, png_path)
                os.unlink(ppm)
                return size
            except (OSError, ValueError, IndexError):
                time.sleep(0.05)
        raise MeoError("screenshot-failed", "QEMU wrote no usable screen dump", "%s status" % TOOL)

    def click(self, x, y, button="left", double=False):
        if not (0 <= x < env.SCREEN_W and 0 <= y < env.SCREEN_H):
            raise MeoError("bad-position", "(%d, %d) is outside the %dx%d screen" % (x, y, env.SCREEN_W, env.SCREEN_H),
                           "take a screenshot and read the position from it", EXIT_USAGE)
        with Qmp(self.s["qmp"]) as q:
            q.move(x, y, env.SCREEN_W, env.SCREEN_H)
            for _ in range(2 if double else 1):
                q.button(button, True)
                q.button(button, False)

    def keys(self, specs):
        combos = [parse_key(s) for s in specs]
        with Qmp(self.s["qmp"]) as q:
            for combo in combos:
                q.press(combo)

    def type_text(self, text):
        combos = [char_keys(ch) for ch in text]
        if None in combos:
            bad = text[combos.index(None)]
            raise MeoError("bad-text", "the character %r cannot be typed (US keyboard characters only)" % bad,
                           "type ASCII text; put other text into a file of the app", EXIT_USAGE)
        with Qmp(self.s["qmp"]) as q:
            for combo in combos:
                q.press(combo)


def open_target(session):
    """The transport for a session. One kind today."""
    return QemuTarget(session)
