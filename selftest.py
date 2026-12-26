#!/usr/bin/env python3
"""Test of the SDK itself: every template is created, built, run in QEMU and driven through `senapp --json`.

usage: ./selftest.py [work directory]      (default: a temporary directory; it is removed on success)

Needs what `senapp doctor` checks. Starts one QEMU at a time and stops each one it started."""
import json
import os
import shutil
import subprocess
import sys
import tempfile

SENAPP = os.path.join(os.path.dirname(os.path.realpath(__file__)), "senapp")
failed = 0


def senapp(*args, cwd=None):
    """Run a command with --json. Returns (exit code, answer)."""
    r = subprocess.run([SENAPP, *args, "--json"], cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    try:
        return r.returncode, json.loads(r.stdout.decode())
    except ValueError:
        return r.returncode, {"ok": False, "error": {"message": "not JSON: %r" % r.stdout[:200]}}


def check(name, ok, detail=""):
    global failed
    print(("ok   " if ok else "FAIL ") + name + ("" if ok or not detail else "\n     " + str(detail)[:600]))
    failed += 0 if ok else 1


def drive(template, app, steps):
    """Run the app, do `steps` (each a tuple of senapp arguments), then wait for `expect` on the console."""
    code, r = senapp("run", cwd=app)
    check("%s: run" % template, code == 0 and r.get("app_pid", 0) > 0, r)
    if code != 0:
        return
    try:
        code, shot = senapp("screenshot", "-o", os.path.join(app, "shot.png"), cwd=app)
        with open(os.path.join(app, "shot.png"), "rb") as f:
            png = f.read(8) == b"\x89PNG\r\n\x1a\n"
        check("%s: screenshot is an 800x600 PNG" % template, code == 0 and png and (shot["width"], shot["height"]) == (800, 600), shot)
        for step, expect in steps:
            code, r = senapp(*step, cwd=app)
            check("%s: %s" % (template, " ".join(step)), code == 0 and r["ok"], r)
            if expect:
                code, r = senapp("log", "--wait-for", expect, "--timeout", "20", cwd=app)
                check("%s: console shows %r" % (template, expect), code == 0, r.get("error", {}).get("text", r))
        code, r = senapp("status", cwd=app)
        check("%s: status reports the app running" % template, code == 0 and r.get("app_running"), r)
    finally:
        code, r = senapp("stop", cwd=app)
        check("%s: stop" % template, code == 0 and r.get("stopped"), r)


TZ_APP = """#![no_std]
#![no_main]
use sensdk::prelude::*;

fn main(_args: Vec<String>) {
    let bytes = tz::system_table().unwrap_or_default();
    let offset = tz::Table::new(&bytes)
        .and_then(|t| t.find_zone("Asia/Tokyo").and_then(|z| t.utc_to_local(z, 0x6000_0000)).map(|l| l.utoff));
    println!("tz: table bytes {} tokyo {:?}", bytes.len() > 1000, offset);
    ui::run("Zones", 240, 120, |ui| ui.label("time zones"));
}

sensdk::app!(main);
"""


def time_zones(app):
    """An app made with the SDK is sandboxed and third party: it may read the system's time zone table."""
    shutil.rmtree(app, ignore_errors=True)
    senapp("new", app)
    with open(os.path.join(app, "src", "main.rs"), "w") as f:
        f.write(TZ_APP)
    try:
        code, r = senapp("run", cwd=app)
        check("time zones: run", code == 0, r)
        code, r = senapp("log", "--wait-for", "tz: table bytes true tokyo Some(32400)", "--timeout", "20", cwd=app)
        check("time zones: a sandboxed third-party app reads the system table", code == 0, r.get("error", {}).get("text", r))
    finally:
        senapp("stop", cwd=app)


def keep_disk(app):
    """--keep-disk: the app's data survives, a resource removed from files/ does not."""
    res = os.path.join(app, "files", "res")
    os.makedirs(res, exist_ok=True)
    for name in ("kept.txt", "removed.txt"):
        with open(os.path.join(res, name), "w") as f:
            f.write(name + "\n")
    try:
        code, r = senapp("run", cwd=app)
        check("keep-disk: first run installs two resources", code == 0 and len(r.get("installed", [])) == 3, r)
        senapp("type", "remember me", cwd=app)
        senapp("key", "enter", cwd=app)
        code, r = senapp("log", "--wait-for", "Saved 1 lines", "--timeout", "20", cwd=app)
        check("keep-disk: the app saved a line", code == 0, r)
        os.remove(os.path.join(res, "removed.txt"))
        code, r = senapp("run", "--keep-disk", cwd=app)         # ends the first machine at once, like a power cut
        check("keep-disk: second run", code == 0 and len(r.get("installed", [])) == 2, r)
        code, r = senapp("log", "--wait-for", "1 lines in", "--timeout", "20", cwd=app)
        check("keep-disk: the saved line is still there", code == 0, r.get("error", {}).get("text", r))
        code, r = senapp("shell", "ls /data/apps/t-files/res", cwd=app)
        check("keep-disk: the removed resource is gone", code == 0 and "kept.txt" in r["output"] and "removed.txt" not in r["output"], r)
    finally:
        senapp("stop", cwd=app)
        shutil.rmtree(os.path.join(app, "files"), ignore_errors=True)


def main():
    work = sys.argv[1] if len(sys.argv) > 1 else tempfile.mkdtemp(prefix="senapp-selftest-")
    os.makedirs(work, exist_ok=True)
    code, r = senapp("doctor")
    check("doctor: ready", code == 0 and r.get("ready"), [c for c in r.get("checks", []) if not c["ok"]])
    if failed:
        return 1

    plans = {
        "minimal": [(("click", "232", "245"), "clicked 1 times")],
        "widgets": [(("type", "Buy milk"), None), (("key", "enter"), "added: Buy milk")],
        "files": [(("status",), "home folder: /home/dev"), (("type", "Hello, file!"), None), (("key", "enter"), "Saved 1 lines"),
                  (("shell", "ls /home/dev/.appdata/t-files"), None),
                  (("shell", "cat /home/dev/.appdata/t-files/journal.txt"), None)],
    }
    for template, steps in plans.items():
        app = os.path.join(work, "t-" + template)
        shutil.rmtree(app, ignore_errors=True)
        code, r = senapp("new", app, "--template", template)
        check("%s: new" % template, code == 0 and {"AGENTS.md", "README.md", ".gitignore", "icon.txt"} <= set(r.get("files", [])), r)
        drive(template, app, steps)

    keep_disk(os.path.join(work, "t-files"))
    time_zones(os.path.join(work, "t-tz"))

    # failures must be reported with a code and a fix, and leave nothing running
    code, r = senapp("new", os.path.join(work, "Bad_Id"), "--id", "Bad.Id")
    check("new refuses a bad id (exit 2, with a fix)", code == 2 and r["error"]["code"] == "bad-id" and r["error"]["fix"], r)
    app = os.path.join(work, "t-minimal")
    with open(os.path.join(app, "src", "main.rs"), "a") as f:
        f.write("\nfn broken() { let x: u32 = \"text\"; }\n")
    code, r = senapp("build", cwd=app)
    check("build reports a compile error (exit 1)", code == 1 and r["error"]["code"] == "build-failed", r)
    code, r = senapp("run", cwd=app)
    check("run fails on a compile error", code == 1, r)
    code, r = senapp("status", cwd=app)
    check("no session is left (exit 4)", code == 4 and r["error"]["code"] == "no-session", r)
    code, r = senapp("package", cwd=os.path.join(work, "t-files"))
    check("package: signed .c3pkg written", code == 0 and os.path.getsize(r.get("file", "")) > 1000 and r["test_key"], r)
    code, r = senapp("package", "--pkg-tool", os.path.join(work, "no-such-tool.py"), cwd=os.path.join(work, "t-files"))
    check("package without the package tool: not-available (exit 3)", code == 3 and r["error"]["code"] == "not-available", r)
    code, r = senapp("sessions")
    check("sessions: none running", code == 0 and not any(s["running"] for s in r["sessions"]), r)

    if not failed and len(sys.argv) <= 1:
        shutil.rmtree(work, ignore_errors=True)
    print("FAILED: %d" % failed if failed else "all SDK tests passed")
    return 1 if failed else 0


sys.exit(main())
