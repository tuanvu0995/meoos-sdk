"""Where things are (the SDK, the OS build, the host tools) and `doctor`, the check of all of them."""
import glob
import os
import re
import shutil
import subprocess
import sys

from . import CRATE, PRODUCT, TOOL
from .errors import EXIT_ENVIRONMENT, MeoError

SDK_DIR = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))     # this repository
# The processors an app can be built for. `sdk` names the folder in arch/, `soc` the OS build that runs it.
TARGETS = {
    "arm64": {"sdk": "arm64", "soc": "qemu-virt", "qemu": "qemu-system-aarch64", "image": "c3os.elf",
              "cross": "aarch64-elf-"},
    "amd64": {"sdk": "x86_64", "soc": "qemu-pc", "qemu": "qemu-system-x86_64", "image": "c3os.bin",
              "cross": "x86_64-elf-"},
}
DEFAULT_ARCH = "arm64"


def _find_meoos():
    """The MeoOS source tree, needed only to run an app: $MEOOS_DIR, else the tree that has this repository as
    its sdk/ submodule. None when there is neither."""
    for d in (os.environ.get("MEOOS_DIR"), os.path.dirname(SDK_DIR)):
        if d and os.path.isfile(os.path.join(d, "soc", TARGETS[DEFAULT_ARCH]["soc"], "soc.mk")):
            return os.path.abspath(d)
    return None


MEOOS_DIR = _find_meoos()


def _make_var(path, name, default=""):
    """The value of a simple `NAME := value` or `NAME ?= value` line of a make fragment (no make expansion).
    A value may go on over several lines that end in a backslash."""
    try:
        with open(path, encoding="utf-8") as f:
            for line in f.read().replace("\\\n", " ").splitlines():
                m = re.match(r"%s\s*[:?]?=\s*(.*)$" % re.escape(name), line)
                if m:
                    return m.group(1).split("#")[0].strip()
    except OSError:
        pass
    return default



def select_arch(name):
    """Set what depends on the processor. How a program is compiled and linked is never repeated here: it is read
    from the SDK's make fragment."""
    global ARCH, SDK_ARCH, SOC, QEMU, IMAGE, RUST_TARGET, USER_RUSTFLAGS, CROSS, CROSS_GCC, PKG_ARCH
    target = TARGETS[name]
    ARCH, SDK_ARCH, SOC, QEMU, IMAGE = name, target["sdk"], target["soc"], target["qemu"], target["image"]
    user_mk = os.path.join(SDK_DIR, "arch", SDK_ARCH, "user.mk")
    RUST_TARGET = _make_var(user_mk, "RUST_TARGET")
    USER_RUSTFLAGS = " ".join(_make_var(user_mk, "USER_RUSTFLAGS").split())
    CROSS = os.environ.get("CROSS") or target["cross"]
    CROSS_GCC = CROSS + "gcc"
    PKG_ARCH = RUST_TARGET.split("-")[0]            # the --arch of the package tool


select_arch(DEFAULT_ARCH)
SCREEN_W, SCREEN_H = 800, 600                       # GUI_W, GUI_H in MeoOS's gui/compositor.c


def build_dir():
    """The build directory: $MEOAPP_BUILD, or build-sdk in the MeoOS tree if there is one, else in the SDK. The
    objects of two processors must not mix, so any but the default one adds its name."""
    base = os.environ.get("MEOAPP_BUILD") or os.path.join(MEOOS_DIR or SDK_DIR, "build-sdk")
    return os.path.abspath(base if ARCH == DEFAULT_ARCH else "%s-%s" % (base.rstrip("/"), ARCH))


def abi_version(tree):
    """C3_ABI_VERSION of an SDK or MeoOS tree, or None. MeoOS has the header in sdk/include."""
    for header in (os.path.join(tree, "sdk", "include", "c3os_abi.h"), os.path.join(tree, "include", "c3os_abi.h")):
        try:
            with open(header, encoding="utf-8") as f:
                return int(re.search(r"#define C3_ABI_VERSION (\d+)u", f.read()).group(1))
        except (OSError, AttributeError):
            pass
    return None


def need_meoos():
    """The MeoOS source tree, or an error that says how to give one. Its interface version must be the SDK's."""
    if not MEOOS_DIR:
        raise MeoError("no-meoos", "this command needs the %s source tree, to run the app in a virtual machine" % PRODUCT,
                       "set MEOOS_DIR to a %s checkout; build, preview and package work without one" % PRODUCT, EXIT_ENVIRONMENT)
    theirs, ours = abi_version(MEOOS_DIR), abi_version(SDK_DIR)
    if theirs != ours:
        raise MeoError("abi-mismatch", "%s has interface version %s, this SDK has %s" % (MEOOS_DIR, theirs, ours),
                       "use the SDK version that %s names as its sdk/ submodule" % PRODUCT, EXIT_ENVIRONMENT)
    return MEOOS_DIR


def cargo():
    """rustup's cargo if there is one: it honours rust-toolchain.toml and has the bare-metal target."""
    own = os.path.expanduser("~/.cargo/bin/cargo")
    return own if os.path.exists(own) else shutil.which("cargo")


def tool_env():
    """The environment for cargo and make: rustup's tools first on PATH, as the OS's Makefile does."""
    env = dict(os.environ)
    env["PATH"] = os.path.expanduser("~/.cargo/bin") + os.pathsep + env.get("PATH", "")
    return env


def need(program, fix):
    path = shutil.which(program)
    if not path:
        raise MeoError("missing-tool", "%s is not installed (not found on PATH)" % program, fix, EXIT_ENVIRONMENT)
    return path


def host_cc_envs():
    """Environments to try for the host C compiler, the current one first. On macOS the SDK that SDKROOT names
    is sometimes unusable (the linker reports "library 'System' not found"), and Apple's python3 sets SDKROOT
    for its children, so every other installed SDK is tried after it."""
    envs = [dict(os.environ)]
    if sys.platform == "darwin":
        current = os.path.realpath(os.environ.get("SDKROOT", "")) if os.environ.get("SDKROOT") else ""
        for sdk in sorted(glob.glob("/Library/Developer/CommandLineTools/SDKs/MacOSX*.sdk"), reverse=True):
            if os.path.realpath(sdk) != current and not os.path.islink(sdk):
                envs.append(dict(os.environ, SDKROOT=sdk))
    return envs


def _run_ok(args):
    try:
        return subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30, env=tool_env())
    except (OSError, subprocess.TimeoutExpired):
        return None


def doctor():
    """Check everything `build` and `run` need. Never raises: each check carries its own fix."""
    checks = []

    def add(name, ok, detail, fix=""):
        checks.append({"name": name, "ok": bool(ok), "detail": detail, "fix": "" if ok else fix})

    add("python", sys.version_info >= (3, 9), "Python %d.%d" % sys.version_info[:2], "install Python 3.9 or newer")
    add("sdk", os.path.isfile(os.path.join(SDK_DIR, CRATE, "Cargo.toml")) and os.path.isfile(os.path.join(SDK_DIR, "user", "app.ld")),
        SDK_DIR, "use the %s command from a complete copy of the SDK" % TOOL)
    gcc = shutil.which(CROSS_GCC)
    add("cross-compiler", gcc, gcc or CROSS_GCC + " not found", "brew install " + CROSS_GCC)
    make = shutil.which("make")
    add("make", make, make or "make not found", "xcode-select --install")
    c = cargo()
    add("cargo", c, c or "cargo not found", "install rustup from https://rustup.rs, then: rustup target add " + RUST_TARGET)
    if c:
        r = _run_ok(["rustc", "--print", "target-libdir", "--target", RUST_TARGET])
        libdir = r.stdout.decode().strip() if r and r.returncode == 0 else ""
        add("rust-target", libdir and os.path.isdir(libdir), RUST_TARGET, "rustup target add " + RUST_TARGET)
    qemu = shutil.which(QEMU)
    add("qemu", qemu, qemu or QEMU + " not found", "brew install qemu")
    cc = shutil.which("cc")
    add("host-compiler", cc, cc or "cc not found", "xcode-select --install")
    add("meoos-source", MEOOS_DIR, MEOOS_DIR or "none: only `%s run` needs it" % TOOL, "set MEOOS_DIR to a %s checkout" % PRODUCT)
    b = build_dir()
    built = os.path.isfile(os.path.join(b, IMAGE))
    add("os-build", built, b, "%s build --os   (builds %s once, a few minutes)" % (TOOL, PRODUCT))
    ok = all(ch["ok"] for ch in checks if ch["name"] not in ("os-build", "meoos-source"))
    return {"ready": ok, "checks": checks, "sdk_root": SDK_DIR, "meoos_dir": MEOOS_DIR, "build_dir": b}
