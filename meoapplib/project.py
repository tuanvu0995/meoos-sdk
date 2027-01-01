"""An app's directory: the manifest (package.conf), the permission names, and `new` from a template."""
import os
import re

from . import PRODUCT, TOOL
from .env import CRATE, SDK_DIR, abi_version, build_dir
from .errors import EXIT_USAGE, MeoError

MANIFEST = "package.conf"
ID_RE = r"[a-z0-9][a-z0-9-]{0,30}"          # valid_id() in proc/exec.c; the installer's rule too (docs/packages.md)
RESERVED_PREFIXES = ("dev-", "file-", "meo-", "sen-")       # development builds, loose programs, packages of the OS vendor
# Permission keys in the order of their bit numbers in the manifest note: enum sbx_perm in include/sandbox.h
# (keys: kernel/sandbox_core.c). Append only, and keep in step with the sandbox.
PERMISSIONS = ["documents", "disk", "network", "clipboard", "launch", "settings", "screen", "input",
               "notifications", "camera", "microphone", "keychain-others", "downloads", "desktop", "background",
               "net-listen", "dev-install",
               "",     # bit 17, "jit": not a word of this line, package.conf has the jit key for it
               "windows", "window-thumbnails", "gpu", "contacts"]
# Only first-party apps (signed by the OS vendor) may hold these; an app made with the SDK is third-party.
FIRST_PARTY_PERMISSIONS = ("screen", "input", "dev-install")
# The keys of package.conf: a closed list, the package tool's (docs/packages.md) plus what the SDK build reads.
MANIFEST_KEYS = ("id", "name", "version", "icon", "glyph", "color", "permissions", "instances", "accepts")
TEMPLATES_DIR = os.path.join(SDK_DIR, "templates")


def check_id(app_id):
    if not re.fullmatch(ID_RE, app_id or ""):
        raise MeoError("bad-id", "app id %r is not allowed: 1 to 31 characters of a-z, 0-9 and '-', not starting with '-'" % app_id,
                       "choose an id such as 'my-app' (lower case, no spaces, dots or underscores)", EXIT_USAGE)
    for prefix in RESERVED_PREFIXES:
        if app_id.startswith(prefix):
            raise MeoError("bad-id", "app id %r starts with %r, which is reserved for the system" % (app_id, prefix),
                           "choose an id without that prefix, for example %r" % app_id[len(prefix):], EXIT_USAGE)
    taken = os.path.join(build_dir(), "sysimg", app_id + ".elf")
    if os.path.exists(taken):
        raise MeoError("bad-id", "app id %r is the name of a system app" % app_id, "choose another id, for example 'my-%s'" % app_id, EXIT_USAGE)


def read_manifest(app_dir):
    """package.conf as a dict, checked. Adds 'dir' and 'permission_mask'."""
    path = os.path.join(app_dir, MANIFEST)
    if not os.path.isfile(path):
        raise MeoError("no-app", "%s is not an app directory (no %s)" % (os.path.abspath(app_dir), MANIFEST),
                       "run the command inside an app directory, pass --app DIR, or create one: %s new my-app" % TOOL, EXIT_USAGE)
    conf = {}
    with open(path, encoding="utf-8") as f:
        for n, line in enumerate(f, 1):             # read exactly as the package tool does: no comment after a value
            line = line.strip()
            if line and not line.startswith("#"):
                key, eq, value = line.partition("=")
                key = key.strip()
                if not eq or key not in MANIFEST_KEYS:
                    raise MeoError("bad-manifest", "%s:%d: unknown key %r" % (path, n, key),
                                   "known keys: %s; a comment is a line of its own that starts with #" % ", ".join(MANIFEST_KEYS), EXIT_USAGE)
                conf[key] = value.strip()
    for key in ("id", "name", "version"):
        if not conf.get(key):
            raise MeoError("bad-manifest", "%s: '%s' is missing" % (path, key), "add a line '%s = ...' to %s" % (key, MANIFEST), EXIT_USAGE)
    check_id(conf["id"])
    if len(conf["name"].encode()) > 31 or "=" in conf["name"]:
        raise MeoError("bad-manifest", "%s: name must be at most 31 bytes, without '='" % path, "shorten 'name'", EXIT_USAGE)
    parts = [int(x) for x in conf["version"].split(".")] if re.fullmatch(r"\d{1,4}(\.\d{1,4}){0,2}", conf["version"]) else [0]
    if max(parts) > 1023 or not any(parts):
        raise MeoError("bad-manifest", "%s: version must look like 1.2.3, each part 0-1023, not all zero" % path, "set 'version = 0.1.0'", EXIT_USAGE)
    if not re.fullmatch(r"[a-z]{0,15}", conf.get("glyph", "")) or not re.fullmatch(r"[0-9a-fA-F]{6}", conf.get("color", "000000")):
        raise MeoError("bad-manifest", "%s: glyph is up to 15 lower-case letters, color is RRGGBB" % path, "correct or remove 'glyph' and 'color'", EXIT_USAGE)
    if "icon" in conf and not os.path.isfile(os.path.join(app_dir, conf["icon"])):
        raise MeoError("bad-manifest", "%s: the icon file %r does not exist" % (path, conf["icon"]),
                       "'icon' is a path relative to %s; correct it or remove the line" % MANIFEST, EXIT_USAGE)
    mask = 0
    for word in filter(None, (w.strip() for w in conf.get("permissions", "").split(","))):
        if word not in PERMISSIONS:
            raise MeoError("bad-manifest", "%s: unknown permission %r" % (path, word),
                           "use only: " + ", ".join(p for p in PERMISSIONS if p and p not in FIRST_PARTY_PERMISSIONS), EXIT_USAGE)
        if word in FIRST_PARTY_PERMISSIONS:
            raise MeoError("bad-manifest", "%s: the permission %r is reserved for apps signed by %s" % (path, word, PRODUCT),
                           "remove %r from 'permissions': an app made with the SDK can never hold it" % word, EXIT_USAGE)
        mask |= 1 << PERMISSIONS.index(word)
    instances = conf.get("instances") or "single"
    if instances not in ("single", "multiple"):
        raise MeoError("bad-manifest", "%s: instances is 'single' or 'multiple'" % path, "correct or remove 'instances'", EXIT_USAGE)
    conf["flags"] = 1 if instances == "multiple" else 0     # SBX_FLAG_MULTI_INSTANCE (include/sandbox.h)
    conf["permission_mask"] = mask
    conf["dir"] = os.path.abspath(app_dir)
    return conf


def templates():
    return sorted(d for d in os.listdir(TEMPLATES_DIR) if os.path.isdir(os.path.join(TEMPLATES_DIR, d)))


def sdk_version():
    """The version of this SDK: that of the crate apps depend on."""
    with open(os.path.join(SDK_DIR, CRATE, "Cargo.toml"), encoding="utf-8") as f:
        return re.search(r'^version = "([^"]+)"', f.read(), re.M).group(1)


def new(directory, app_id=None, name=None, template="minimal"):
    """Create an app directory from a template. Placeholders {{id}} and {{name}} are filled in."""
    directory = os.path.abspath(directory)
    app_id = app_id or os.path.basename(directory).lower().replace("_", "-").replace(" ", "-")
    check_id(app_id)
    name = name or " ".join(w.capitalize() for w in app_id.split("-"))
    if len(name.encode()) > 31 or "=" in name or "#" in name or '"' in name or "\\" in name:
        raise MeoError("bad-name", "app name %r is not allowed: at most 31 bytes, without = # \" or \\" % name, "pass a shorter --name", EXIT_USAGE)
    source = os.path.join(TEMPLATES_DIR, template)
    if not os.path.isdir(source):
        raise MeoError("bad-template", "there is no template %r" % template, "use one of: " + ", ".join(templates()), EXIT_USAGE)
    if os.path.exists(directory) and os.listdir(directory):
        raise MeoError("exists", "%s exists and is not empty" % directory, "choose a directory that does not exist yet", EXIT_USAGE)
    created = []
    values = {"{{id}}": app_id, "{{name}}": name, "{{sdk_version}}": sdk_version(), "{{abi_version}}": str(abi_version(SDK_DIR))}
    for folder, _, files in os.walk(source):
        rel = os.path.relpath(folder, source)
        os.makedirs(os.path.join(directory, rel), exist_ok=True)
        for file in files:
            with open(os.path.join(folder, file), "rb") as f:
                data = f.read()
            if not file.endswith(".png"):                   # the icon is copied as it is
                text = data.decode("utf-8")
                for placeholder, value in values.items():
                    text = text.replace(placeholder, value)
                data = text.encode("utf-8")
            # a template cannot contain a file named .gitignore that git itself would obey
            out = os.path.normpath(os.path.join(directory, rel, ".gitignore" if file == "gitignore" else file))
            with open(out, "wb") as f:
                f.write(data)
            created.append(os.path.relpath(out, directory))
    return {"dir": directory, "id": app_id, "name": name, "template": template, "files": sorted(created),
            "next": "cd %s && %s run" % (directory, TOOL)}
