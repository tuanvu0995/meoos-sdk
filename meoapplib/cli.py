"""The command line: arguments in, text or JSON out, exit code. All the work is in ops.py and the modules below it."""
import argparse
import json
import os
import sys

from . import CRATE, PRODUCT, TOOL, VERSION
from . import build, env, ops, preview, project
from .errors import EXIT_FAILED, EXIT_OK, EXIT_USAGE, MeoError

EPILOG = """exit codes: 0 ok, 1 the operation failed, 2 wrong usage, 3 the environment is not ready,
4 no such session, 5 timeout. With --json every command prints one JSON object with "ok" and "command";
a failure has "error": {"code", "message", "fix"}. Nothing ever asks a question. Guide: docs/meoapp.md"""


class Parser(argparse.ArgumentParser):
    """argparse that reports wrong usage through the same error path as everything else."""

    def error(self, message):
        raise MeoError("usage", message, "%s --help" % self.prog, EXIT_USAGE)


def _parser():
    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--json", action="store_true", help="print one JSON object instead of text")
    app = argparse.ArgumentParser(add_help=False)
    app.add_argument("--app", metavar="DIR", default=".", help="the app directory (default: the current directory)")
    arch = argparse.ArgumentParser(add_help=False)
    arch.add_argument("--arch", choices=sorted(env.TARGETS), default=os.environ.get("MEOAPP_ARCH") or env.DEFAULT_ARCH,
                      help="the processor: amd64 is a PC (default: $MEOAPP_ARCH, else %s)" % env.DEFAULT_ARCH)
    live = argparse.ArgumentParser(add_help=False, parents=[arch])
    live.add_argument("--session", metavar="NAME", help="the session (default: this app's, or the only one running)")

    p = Parser(prog=TOOL, description="Create, build, run and test %s apps." % PRODUCT, epilog=EPILOG,
               formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--version", action="version", version="%s %s" % (TOOL, VERSION))
    sub = p.add_subparsers(dest="command", metavar="COMMAND", parser_class=Parser)

    def cmd(name, text, example, parents=()):
        return sub.add_parser(name, help=text, description=text, epilog="example: " + example, parents=[common, *parents],
                              formatter_class=argparse.RawDescriptionHelpFormatter)

    cmd("doctor", "Check the tools, the MeoOS tree and its build; print a fix for each problem.", "%s doctor" % TOOL, [arch])
    c = cmd("new", "Create an app from a template.", "%s new my-app --name \"My App\"" % TOOL)
    c.add_argument("dir", help="the directory to create")
    c.add_argument("--id", help="app id: a-z, 0-9 and '-', at most 31 characters (default: from the directory name)")
    c.add_argument("--name", help="the name shown to users (default: from the id)")
    c.add_argument("--template", default="minimal", help="one of: %s (default: minimal)" % ", ".join(project.templates()))
    c = cmd("build", "Build the app's program. Needs no MeoOS tree.", "%s build --arch amd64" % TOOL, [app, arch])
    c.add_argument("--os", action="store_true", help="build MeoOS and its libraries first (needs the MeoOS tree; after its source changed)")
    c = cmd("preview", "Show the app's interface in a Mac window, without the OS or QEMU. Command+D switches dark and light.",
            "%s preview --dark --shot shot.png" % TOOL, [app])
    c.add_argument("--dark", action="store_true", help="start in dark mode (default: light)")
    c.add_argument("--accent", type=int, choices=range(7), metavar="N", help="accent color 0-6")
    c.add_argument("--data", metavar="DIR", help="the folder that stands in for / (default: a temporary one, removed at the end)")
    c.add_argument("--input", metavar="STEPS", help="with --shot: steps done before the picture, separated by ';': click X Y, type TEXT, key NAME")
    c.add_argument("--shot", metavar="FILE", help="write the first settled picture to a PNG file and exit; no window opens")
    c = cmd("run", "Build the app, start %s in QEMU without a window, install and start the app." % PRODUCT,
            "%s run && %s screenshot -o shot.png" % (TOOL, TOOL), [app, arch])
    c.add_argument("--session", metavar="NAME", help="session name (default: the app id); a running one of that name is replaced")
    c.add_argument("--args", default="", help="arguments for the app, as one string")
    c.add_argument("--keep-disk", action="store_true", help="reuse the session's disk image (keeps the app's data) instead of a fresh one")
    c.add_argument("--boot-timeout", type=int, default=60, metavar="S", help="seconds to wait for the login prompt (default 60)")
    c = cmd("screenshot", "Save the screen (%dx%d) as a PNG file." % (env.SCREEN_W, env.SCREEN_H), "%s screenshot -o shot.png" % TOOL, [app, live])
    c.add_argument("-o", "--output", metavar="FILE", help="PNG file to write (default: screenshot.png in the session directory)")
    c = cmd("click", "Click at a screen position, in pixels from the top left corner.", "%s click 400 300" % TOOL, [app, live])
    c.add_argument("x", type=int)
    c.add_argument("y", type=int)
    c.add_argument("--button", choices=["left", "right", "middle"], default="left")
    c.add_argument("--double", action="store_true", help="double click")
    c = cmd("key", "Press keys, one after another: a character, enter, tab, esc, backspace, delete, left, right, up, down, home, "
            "end, pageup, pagedown, space, f1-f12; with ctrl+ shift+ alt+.", "%s key ctrl+a backspace enter" % TOOL, [app, live])
    c.add_argument("keys", nargs="+", metavar="KEY")
    c = cmd("type", "Type text into the focused window (US keyboard characters).", "%s type \"hello world\"" % TOOL, [app, live])
    c.add_argument("text")
    c = cmd("log", "Print the console of the session: what apps print, panics, system messages.",
            "%s log --wait-for \"clicked 1 times\" --timeout 5" % TOOL, [app, live])
    c.add_argument("--since", type=int, default=0, metavar="N", help="start at byte offset N (the 'next' of an earlier call)")
    c.add_argument("--wait-for", metavar="TEXT", help="wait until TEXT appears at or after --since (exit code 5 if it does not)")
    c.add_argument("--timeout", type=int, default=10, metavar="S", help="seconds for --wait-for (default 10)")
    c = cmd("shell", "Run one %s shell command as the signed-in user and print its output." % PRODUCT, "%s shell \"cat /proc/procs\"" % TOOL, [app, live])
    c.add_argument("command_line", metavar="COMMAND")
    c.add_argument("--timeout", type=int, default=20, metavar="S")
    cmd("status", "Show whether the session and the app are running, and the list of processes.", "%s status" % TOOL, [app, live])
    cmd("sessions", "List the sessions, running or stopped.", "%s sessions" % TOOL, [arch])
    c = cmd("stop", "Stop the session's QEMU. The console log is kept.", "%s stop" % TOOL, [app, live])
    c.add_argument("--all", action="store_true", help="stop every running session")
    c = cmd("package", "Build the app and make a signed package (.c3pkg). Needs no MeoOS tree.", "%s package --arch amd64" % TOOL, [app, arch])
    c.add_argument("-o", "--output", metavar="FILE", help="the package to write (default: target/<id>.c3pkg in the app)")
    c.add_argument("--key", metavar="FILE", help="signing key file (default: a TEST key in the build directory, made if missing)")
    c.add_argument("--pkg-tool", metavar="PATH", help="the package tool c3pkg.py (default: $MEOAPP_PKG_TOOL, or tools/c3pkg.py of the SDK)")
    return p


def _call(a):
    """Run the command in `a`. Returns (result dict, text for people)."""
    c = a.command
    env.select_arch(getattr(a, "arch", env.DEFAULT_ARCH))
    if c == "doctor":
        r = env.doctor()
        lines = ["%-4s %-15s %s%s" % ("ok" if ch["ok"] else "FAIL", ch["name"], ch["detail"], "" if ch["ok"] else "\n     fix: " + ch["fix"])
                 for ch in r["checks"]]
        return r, "\n".join(lines + ["ready" if r["ready"] else "not ready: apply the fixes above"])
    if c == "new":
        r = project.new(a.dir, a.id, a.name, a.template)
        return r, "created %s (%s) in %s\nnext: %s" % (r["id"], r["name"], r["dir"], r["next"])
    if c == "build":
        r = build.build_app(a.app, a.os)
        return r, "built %s %s: %s (%d bytes)" % (r["id"], r["version"], r["elf"], r["size"])
    if c == "run":
        r = ops.run(a.app, a.session, a.args, a.keep_disk, a.boot_timeout)
        return r, "%s is running (process %d) in session %s\nnext: %s" % (r["app_id"], r["app_pid"], r["session"], r["next"])
    if c == "screenshot":
        r = ops.screenshot(a.session, a.app, a.output)
        return r, "%s (%dx%d)" % (r["file"], r["width"], r["height"])
    if c == "click":
        r = ops.click(a.session, a.app, a.x, a.y, a.button, a.double)
        return r, "clicked %s at %d, %d" % (r["button"], r["x"], r["y"])
    if c == "key":
        r = ops.key(a.session, a.app, a.keys)
        return r, "pressed " + " ".join(r["keys"])
    if c == "type":
        r = ops.type_text(a.session, a.app, a.text)
        return r, "typed %d characters" % r["typed"]
    if c == "log":
        r = ops.log(a.session, a.app, a.since, a.wait_for, a.timeout)
        return r, r["text"].rstrip("\n")
    if c == "shell":
        r = ops.shell(a.session, a.app, a.command_line, a.timeout)
        return r, r["output"].rstrip("\n")
    if c == "status":
        r = ops.status(a.session, a.app)
        return r, "session %s: running; app %s: %s" % (r["session"], r["app_id"],
                                                       "running, %d kB" % r["app_rss_kb"] if r["app_running"] else "NOT running")
    if c == "preview":
        r = preview.preview(a.app, a.dark, a.accent, a.shot, a.data, a.input)
        return r, "wrote %s" % r["shot"] if r["shot"] else ""
    if c == "sessions":
        r = ops.list_sessions()
        return r, "\n".join("%-20s %-8s %s" % (s["name"], "running" if s["running"] else "stopped", s["app_id"] or "") for s in r["sessions"]) or "no sessions"
    if c == "stop":
        r = ops.stop(a.session, a.app, a.all)
        return r, ("stopped %d sessions" % len(r["stopped"])) if a.all else "stopped session %s" % r["session"]
    if c == "package":
        r = ops.package(a.app, a.output, a.key, a.pkg_tool)
        return r, r["summary"] + ("\nnote: " + r["note"] if r["note"] else "")
    raise MeoError("usage", "no command given", "%s --help" % TOOL, EXIT_USAGE)


def main(argv=None):
    argv = sys.argv[1:] if argv is None else argv
    as_json = "--json" in argv
    command = next((w for w in argv if not w.startswith("-")), None)
    try:
        args = _parser().parse_args(argv)
        command = args.command
        result, text = _call(args)
        if as_json:
            print(json.dumps(dict({"ok": True, "command": command}, **result)))
        elif text:
            print(text)
        return EXIT_OK
    except MeoError as e:
        if as_json:
            print(json.dumps({"ok": False, "command": command, "error": e.as_dict()}))
        else:
            print("%s: %s%s" % (TOOL, e.message, ("\n  fix: " + e.fix) if e.fix else ""), file=sys.stderr)
        return e.exit_code
    except KeyboardInterrupt:
        return EXIT_FAILED
    except OSError as e:                                # a socket or file failed under us: report it, do not trace
        err = MeoError("io", str(e), "%s status   (the session may have ended); %s doctor" % (TOOL, TOOL))
        if as_json:
            print(json.dumps({"ok": False, "command": command, "error": err.as_dict()}))
        else:
            print("%s: %s\n  fix: %s" % (TOOL, err.message, err.fix), file=sys.stderr)
        return EXIT_FAILED
