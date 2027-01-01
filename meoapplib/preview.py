"""`preview`: the app's interface in a Mac window, without the OS or QEMU (docs/sdk-design.md, "Preview on the Mac").

The app is built for the Mac and linked with libpreview.a: the OS's own drawing sources, and preview/ in place
of the rest of the system."""
import glob
import hashlib
import os
import platform
import subprocess
import sys
import tempfile

from . import TOOL, build, env
from .errors import EXIT_ENVIRONMENT, EXIT_USAGE, MeoError
from .project import read_manifest

MAC_TARGET = "aarch64-apple-darwin"
OS_SOURCES = ["gui/gfx.c", "gui/gfx_fontdata.c", "gui/icons12.c",       # the real drawing: same pixels
              "lib/appicon.c"]
INCLUDES = ["user/include", "include", "preview"]


def _tool(args, environment, what, fix):
    r = subprocess.run(args, env=environment, stdout=sys.stderr, stderr=sys.stderr)
    if r.returncode != 0:
        raise MeoError("build-failed", "%s failed (exit code %d); the compiler output is above" % (what, r.returncode), fix)


def _mac_environment():
    """The environment for the Mac's compiler and linker: the SDK of the installed developer tools."""
    if sys.platform != "darwin" or platform.machine() != "arm64":
        raise MeoError("unsupported-host", "preview runs on Macs with Apple Silicon only", "%s run" % TOOL, EXIT_ENVIRONMENT)
    environment = env.tool_env()
    environment["SDKROOT"] = _mac_sdk(environment)
    return environment


def _mac_sdk(environment):
    """An installed macOS SDK that has AppKit. Apple's python3 sets SDKROOT for its children to one that may
    not, so it is kept only if it does."""
    def has_appkit(path):
        return os.path.isfile(os.path.join(path, "System/Library/Frameworks/AppKit.framework/Headers/AppKit.h"))

    if has_appkit(environment.get("SDKROOT", "")):
        return environment["SDKROOT"]
    clean = {k: v for k, v in environment.items() if k not in ("SDKROOT", "DEVELOPER_DIR")}
    r = subprocess.run(["/usr/bin/xcrun", "--sdk", "macosx", "--show-sdk-path"], env=clean, stdout=subprocess.PIPE, stderr=sys.stderr)
    path = r.stdout.decode().strip()
    if r.returncode != 0 or not has_appkit(path):
        raise MeoError("missing-tool", "no macOS SDK with AppKit was found", "xcode-select --install", EXIT_ENVIRONMENT)
    return path


def _library(out, environment):
    """Build the preview library in `out` and return its name. The name carries a hash of the sources: cargo does
    not see that a library changed, but it does see another name among the linker's arguments."""
    sources = [os.path.join(env.SDK_DIR, s) for s in OS_SOURCES] + sorted(
        glob.glob(os.path.join(env.SDK_DIR, "preview", "*.[cm]")))
    inputs = sources + [f for d in INCLUDES for f in glob.glob(os.path.join(env.SDK_DIR, d, "*.h"))]
    digest = hashlib.sha256()
    for name in sorted(inputs):
        with open(name, "rb") as f:
            digest.update(f.read())
    name = "preview-" + digest.hexdigest()[:12]
    lib = os.path.join(out, "lib%s.a" % name)
    if os.path.isfile(lib):
        return name
    os.makedirs(out, exist_ok=True)
    objects = []
    for source in sources:
        obj = os.path.join(out, os.path.basename(source) + ".o")
        arc = ["-fobjc-arc"] if source.endswith(".m") else []
        _tool(["cc", "-c", "-O2", *arc, *["-I" + os.path.join(env.SDK_DIR, d) for d in INCLUDES], source, "-o", obj],
              environment, "building the preview library", "xcode-select --install")
        objects.append(obj)
    for old in glob.glob(os.path.join(out, "libpreview*.a")):
        os.unlink(old)
    _tool(["ar", "rcs", lib, *objects], environment, "building the preview library", "xcode-select --install")
    return name


def preview(app_dir, dark=False, accent=None, shot=None, data=None, input_steps=None):
    """Build the app in `app_dir` for the Mac and run it. Returns when its window is closed or the picture written."""
    conf = read_manifest(app_dir)
    cargo = env.cargo()
    if not cargo:
        raise MeoError("missing-tool", "cargo is not installed", "install rustup from https://rustup.rs", EXIT_ENVIRONMENT)
    environment = _mac_environment()
    build.link_sdk(conf["dir"])
    target = os.path.join(conf["dir"], "target", "preview")
    lib = _library(target, environment)
    link_args = ["-L" + target, "-l" + lib, "-lSystem", "-framework", "AppKit", "-framework", "ImageIO",
                 "-framework", "QuartzCore", "-isysroot", environment["SDKROOT"]]
    environment["RUSTFLAGS"] = " ".join("-C link-arg=" + a for a in link_args)
    environment["MEOSDK_PERMISSIONS"] = str(conf["permission_mask"])
    environment["MEOSDK_FLAGS"] = str(conf["flags"])
    program = os.path.join(target, MAC_TARGET, "release", conf["id"])
    _tool([cargo, "build", "--release", "--manifest-path", os.path.join(conf["dir"], "Cargo.toml"),
           "--target", MAC_TARGET, "--target-dir", target], environment, "building the app for the Mac",
          "a system call the preview does not stand in for yet shows as an undefined symbol; try: %s run" % TOOL)
    # the folder that stands in for "/": the app's data folder and a home folder are made in it
    with tempfile.TemporaryDirectory(prefix="meoapp-preview-") as temporary:
        root = os.path.abspath(data) if data else temporary
        home, own = "/home/preview", "/data/apps/" + conf["id"]
        for folder in (home, own):
            os.makedirs(root + folder, exist_ok=True)
        environment.update(MEOAPP_PREVIEW_ROOT=root, HOME=home, C3_APPDATA=own)
        if input_steps:
            if not shot:
                raise MeoError("usage", "--input needs --shot", "%s preview --input \"click 10 10\" --shot after.png" % TOOL, EXIT_USAGE)
            environment["MEOAPP_PREVIEW_INPUT"] = input_steps
        return _run(program, environment, conf["id"], dark, accent, shot)


def _run(program, environment, app_id, dark, accent, shot):
    if dark:
        environment["MEOAPP_PREVIEW_DARK"] = "1"
    if accent is not None:
        environment["MEOAPP_PREVIEW_ACCENT"] = str(accent)
    if shot:
        shot = os.path.abspath(shot)
        environment["MEOAPP_PREVIEW_SHOT"] = shot
        if os.path.exists(shot):
            os.unlink(shot)
    r = subprocess.run([program], env=environment, stdout=sys.stderr, stderr=sys.stderr, timeout=30 if shot else None)
    if r.returncode != 0 or (shot and not os.path.isfile(shot)):
        raise MeoError("preview-failed", "the app ended with exit code %d%s" % (r.returncode, "" if not shot else " without a picture"),
                       "read the output above")
    return {"id": app_id, "shot": shot}
