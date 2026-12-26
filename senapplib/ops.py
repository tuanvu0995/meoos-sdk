"""What the commands do. Each function returns the dict that becomes the command's JSON answer."""
import os
import subprocess
import sys
import time

from . import PRODUCT, TOOL
from . import build, env, project, session as sessions
from .errors import EXIT_TIMEOUT, EXIT_ENVIRONMENT, SenError
from .target import open_target


def _app_id(app_dir):
    """The id of the app in `app_dir`, or None if that is not an app directory (commands then use the only session)."""
    try:
        return project.read_manifest(app_dir)["id"]
    except SenError:
        return None


def _target(session_name, app_dir):
    s = sessions.find(session_name, _app_id(app_dir))
    return s, open_target(s)


def run(app_dir, session_name=None, args="", keep_disk=False, boot_timeout=60):
    build.ensure_os()                   # the image the app runs in; the app links against its library
    app = build.build_app(app_dir)
    s = sessions.create(session_name or app["id"], keep_disk)
    try:
        t = open_target(s)
        installed = t.install(app, os.path.join(app["dir"], "files"))
        t0 = time.time()
        sessions.start(s)
        t.boot(boot_timeout)
        pid = t.start_app(app["id"], args)
    except BaseException:
        sessions.stop(s)                    # never leave a QEMU behind, whatever went wrong
        raise
    s.update(app_id=app["id"], app_dir=app["dir"], booted=True)
    sessions.save(s)
    return {"session": s["name"], "app_id": app["id"], "app_pid": pid, "qemu_pid": s["pid"], "installed": installed,
            "boot_seconds": round(time.time() - t0, 1), "screen": [env.SCREEN_W, env.SCREEN_H], "log": s["log"],
            "next": "%s screenshot -o shot.png   (then click, type, key, log; %s stop when done)" % (TOOL, TOOL)}


def screenshot(session_name, app_dir, out=None):
    s, t = _target(session_name, app_dir)
    out = os.path.abspath(out or os.path.join(s["dir"], "screenshot.png"))
    if os.path.dirname(out) and not os.path.isdir(os.path.dirname(out)):
        raise SenError("bad-path", "the directory of %s does not exist" % out, "create it, or pass another -o path", 2)
    w, h = t.screenshot(out)
    return {"session": s["name"], "file": out, "width": w, "height": h}


def click(session_name, app_dir, x, y, button="left", double=False):
    s, t = _target(session_name, app_dir)
    t.click(x, y, button, double)
    return {"session": s["name"], "x": x, "y": y, "button": button, "double": double}


def key(session_name, app_dir, specs):
    s, t = _target(session_name, app_dir)
    t.keys(specs)
    return {"session": s["name"], "keys": specs}


def type_text(session_name, app_dir, text):
    s, t = _target(session_name, app_dir)
    t.type_text(text)
    return {"session": s["name"], "typed": len(text)}


def log(session_name, app_dir, since=0, wait_for=None, timeout=10):
    """The console from byte offset `since`. Works for a stopped session too (its last console is kept)."""
    name = session_name or _app_id(app_dir)
    s = (sessions.load(name) if name else None) or sessions.find(session_name, None)
    t = open_target(s)
    if wait_for is None:
        text, nxt = t.log(since)
        return {"session": s["name"], "text": text, "next": nxt, "running": sessions.alive(s)}
    found, text, nxt = t.wait_for(wait_for, timeout, since)
    if not found:
        raise SenError("timeout", "%r did not appear on the console within %d s" % (wait_for, timeout),
                       "read the text field: the app may have printed something else, or ended", EXIT_TIMEOUT, text=text, next=nxt)
    return {"session": s["name"], "text": text, "next": nxt, "running": True, "found": wait_for}


def shell(session_name, app_dir, command, timeout=20):
    s, t = _target(session_name, app_dir)
    return {"session": s["name"], "command_line": command, "output": t.shell(command, timeout)}


def status(session_name, app_dir):
    s, t = _target(session_name, app_dir)
    procs = t.processes()
    app_id = s.get("app_id")
    mine = [p for p in procs if p["exe"] == "/data/apps/%s/app.elf" % app_id]
    return {"session": s["name"], "running": True, "qemu_pid": s["pid"], "app_id": app_id, "app_running": bool(mine),
            "app_pids": [p["pid"] for p in mine], "app_rss_kb": sum(p["rss_kb"] for p in mine), "processes": procs,
            "uptime_seconds": int(time.time()) - s["started"]}


def list_sessions():
    return {"sessions": [{"name": s["name"], "running": s["running"], "app_id": s.get("app_id"), "qemu_pid": s.get("pid") if s["running"] else None,
                          "started": s["started"], "log": s["log"]} for s in sessions.all_sessions()]}


def stop(session_name, app_dir, everything=False):
    if everything:
        return {"stopped": [sessions.stop(s) for s in sessions.all_sessions() if s["running"]]}
    s = sessions.find(session_name, _app_id(app_dir))
    return sessions.stop(s)


def package(app_dir, out=None, key=None, pkg_tool=None):
    """Build the app and make a signed .c3pkg with the OS's package tool (its stable command line is in
    docs/packages.md). Without --key a TEST key of the build directory is used, and made if missing."""
    project.read_manifest(app_dir)              # a wrong manifest is reported before a missing tool
    tool = pkg_tool or os.environ.get("SENAPP_PKG_TOOL") or os.path.join(env.SDK_DIR, "tools", "c3pkg.py")
    if not os.path.isfile(tool):
        raise SenError("not-available", "the package tool is not in this SDK (%s does not exist)" % tool,
                       "pass --pkg-tool PATH/tools/c3pkg.py (or set SENAPP_PKG_TOOL) to a %s tree that has the package system; "
                       "`%s run` tests the app without a package" % (PRODUCT, TOOL), EXIT_ENVIRONMENT)
    app = build.build_app(app_dir)
    test_key = key is None
    if test_key:
        key = os.path.join(env.build_dir(), "keys", "pkg-test.key")
        if not os.path.isfile(key):
            os.makedirs(os.path.dirname(key), exist_ok=True)
            _pkg_tool(tool, ["keygen", key])
    elif not os.path.isfile(key):
        raise SenError("bad-path", "the key file %s does not exist" % key, "create one: python3 %s keygen %s" % (tool, key), 2)
    out = os.path.abspath(out or os.path.join(app["dir"], "target", app["id"] + ".c3pkg"))
    args = ["build", "--key", key, "--conf", os.path.join(app["dir"], project.MANIFEST), "--elf", app["elf"], "--arch", env.PKG_ARCH, "-o", out]
    files = os.path.join(app["dir"], "files")
    summary = _pkg_tool(tool, args + (["--files", files] if os.path.isdir(files) else []))
    return {"id": app["id"], "version": app["version"], "file": out, "size": os.path.getsize(out), "arch": env.PKG_ARCH,
            "key": key, "test_key": test_key, "public_key": _pkg_tool(tool, ["pubkey", key]), "summary": summary,
            "note": "signed with a TEST key: only a system built with this key installs it" if test_key else ""}


def _pkg_tool(tool, args):
    """Run the package tool (never writing into its tree). Returns its one line of output."""
    r = subprocess.run([sys.executable, "-B", tool, *args], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if r.returncode != 0:
        raise SenError("package-failed", r.stderr.decode(errors="replace").strip() or "the package tool failed",
                       "correct package.conf or the files it names; the rules are in docs/package-conf.md")
    return r.stdout.decode(errors="replace").strip()
