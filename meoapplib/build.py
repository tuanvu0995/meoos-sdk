"""Building: the C library for apps, an app's program, and, to run it, the OS image and the host tool senfs."""
import glob
import os
import subprocess
import sys

from . import CRATE, PRODUCT, TOOL
from . import env
from .errors import EXIT_ENVIRONMENT, MeoError
from .project import read_manifest

SDK_LINK = ".sdk"       # in an app directory: a link to the SDK root, so Cargo.toml holds no machine path


def _run(args, cwd, environment, what, fix):
    """Run a build tool with its output on stderr (stdout is kept for the command's own answer)."""
    try:
        r = subprocess.run(args, cwd=cwd, env=environment, stdout=sys.stderr, stderr=sys.stderr)
    except OSError as e:
        raise MeoError("missing-tool", "cannot run %s: %s" % (args[0], e), "%s doctor" % TOOL, EXIT_ENVIRONMENT)
    if r.returncode != 0:
        raise MeoError("build-failed", "%s failed (exit code %d); the compiler output is above" % (what, r.returncode), fix)


def _jobs():
    return "-j%d" % max(1, (os.cpu_count() or 2) * 7 // 10)


def ensure_os(force=False):
    """Build the MeoOS image and the system apps if they are missing. Returns the build dir."""
    meoos = env.need_meoos()
    b = env.build_dir()
    if force or not os.path.isfile(os.path.join(b, env.IMAGE)):
        env.need(env.CROSS_GCC, "brew install " + env.CROSS_GCC)
        env.need("make", "xcode-select --install")
        print("%s: building %s into %s (once; a few minutes)" % (TOOL, PRODUCT, b), file=sys.stderr)
        _run(["make", "SOC=" + env.SOC, "BUILD=" + b, _jobs()], meoos, env.tool_env(),
             "building " + PRODUCT, "%s doctor   (then read the first error above)" % TOOL)
    return b


def ensure_library():
    """The C library for apps, libc3.a. A build directory that holds an OS image has the library of that image, so
    that apps match the system they run in; otherwise the SDK builds its own (make does nothing if it is current).
    Returns the build dir."""
    b = env.build_dir()
    if os.path.isfile(os.path.join(b, env.IMAGE)) and os.path.isfile(os.path.join(b, "user", "libc3.a")):
        env.need_meoos()
        return b
    env.need(env.CROSS_GCC, "brew install " + env.CROSS_GCC)
    env.need("make", "xcode-select --install")
    _run(["make", "BUILD=" + b, "ARCH=" + env.SDK_ARCH, "CROSS=" + env.CROSS, _jobs(), "lib"], env.SDK_DIR, env.tool_env(),
         "building the C library for apps", "%s doctor   (then read the first error above)" % TOOL)
    return b


def ensure_senfs():
    """The host tool that works on disk images of the OS's file system (senfs/, docs in senfs/docs/senfs-tool.md),
    compiled into the build directory. Returns its path."""
    out = os.path.join(env.build_dir(), "host", "senfs")
    lib = os.path.join(env.need_meoos(), "senfs")
    sources = sorted(glob.glob(os.path.join(lib, "src", "*.c")) + glob.glob(os.path.join(lib, "tool", "*.c")))
    if not sources:
        raise MeoError("missing-tool", "the file system tool's sources are not in this tree (%s)" % lib,
                       "run \"git submodule update --init\" in the %s source tree" % PRODUCT, EXIT_ENVIRONMENT)
    inputs = sources + glob.glob(os.path.join(lib, "*", "*.h"))
    if os.path.isfile(out) and os.path.getmtime(out) >= max(os.path.getmtime(f) for f in inputs):
        return out
    env.need("cc", "xcode-select --install")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    args = ["cc", "-std=c11", "-O2", "-I" + os.path.join(lib, "include"), "-I" + os.path.join(lib, "src"), *sources, "-o", out]
    last = b""
    for environment in env.host_cc_envs():
        r = subprocess.run(args, env=environment, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        if r.returncode == 0:
            return out
        last = r.stdout
    sys.stderr.write(last.decode(errors="replace"))
    raise MeoError("host-compiler", "the host C compiler could not build the senfs tool; its output is above",
                   "xcode-select --install   (or set SDKROOT to a working macOS SDK)", EXIT_ENVIRONMENT)


def link_sdk(app_dir):
    link = os.path.join(app_dir, SDK_LINK)
    if os.path.islink(link) and os.path.realpath(link) == os.path.realpath(env.SDK_DIR):
        return
    if os.path.lexists(link):
        if not os.path.islink(link):
            raise MeoError("sdk-link", "%s exists and is not a link" % link, "remove or rename %s" % link)
        os.unlink(link)
    os.symlink(env.SDK_DIR, link)


def rust_flags(build):
    """How a program is linked: as the OS's own Rust apps (RUST_LINK in user/user.mk, with the architecture's
    USER_RUSTFLAGS from arch.mk), symbols stripped."""
    link_args = ["-T" + os.path.join(env.SDK_DIR, "user", "app.ld"), "-L" + os.path.join(build, "user"), "-lc3", "-u_start",
                 "--gc-sections"]
    return " ".join(["-C link-arg=" + a for a in link_args] + [env.USER_RUSTFLAGS, "-C strip=symbols"])


def build_app(app_dir, rebuild_os=False):
    """Build the app in `app_dir`. Returns its manifest facts and the path of the program."""
    conf = read_manifest(app_dir)
    cargo = env.cargo()
    if not cargo:
        raise MeoError("missing-tool", "cargo is not installed", "install rustup from https://rustup.rs, then: rustup target add " + env.RUST_TARGET,
                       EXIT_ENVIRONMENT)
    build = ensure_os(True) if rebuild_os else ensure_library()
    link_sdk(conf["dir"])
    environment = env.tool_env()
    environment["RUSTFLAGS"] = rust_flags(build)
    environment["MEOSDK_PERMISSIONS"] = str(conf["permission_mask"])
    environment["MEOSDK_FLAGS"] = str(conf["flags"])
    _run([cargo, "build", "--release", "--target", env.RUST_TARGET], conf["dir"], environment, "building the app",
         "fix the first error above; if the target is missing: rustup target add %s; the API is in docs/sdk-api.md" % env.RUST_TARGET)
    out_dir = os.path.join(conf["dir"], "target", env.RUST_TARGET, "release")
    elf = os.path.join(out_dir, conf["id"])
    if not os.path.isfile(elf):
        raise MeoError("build-failed", "the build produced no program named %s in %s" % (conf["id"], out_dir),
                       "the package name in Cargo.toml must be the id in package.conf (%s), and the app must use %s::app!" % (conf["id"], CRATE))
    return {"id": conf["id"], "name": conf["name"], "version": conf["version"], "dir": conf["dir"], "elf": elf,
            "arch": env.ARCH,
            "size": os.path.getsize(elf), "permissions": [w.strip() for w in conf.get("permissions", "").split(",") if w.strip()]}
