#!/usr/bin/env python3
"""Build and sign MeoOS app packages (.c3pkg). Needs only Python 3. Format: include/pkg.h, docs/packages.md.

    c3pkg.py keygen <key file>                         create a signing key (never overwrites one)
    c3pkg.py pubkey <key file>                         print its public key (64 hex digits)
    c3pkg.py keyinc <out.inc> <label> <key>...         write the key table that is compiled into the image; a key is
                                                       vendor:<pubkey hex> (the OS vendor) or <pubkey hex> (third party)
    c3pkg.py repoinc <out.inc> <address> <pubkey hex>  write the MeoOS repository's address and key for the C library
    c3pkg.py build --key <key file> --conf <package.conf> --elf <app.elf> [--files <dir>] [--arch aarch64] -o <out>
    c3pkg.py build --key <vendor key> --conf <package.conf> --elf <app.elf> --record <app.sys> [--arch ...] -o <out>
                                                       a system app update: the two files and nothing else
    c3pkg.py build --key <vendor key> --conf <package.conf> --data <language.conf> [--arch ...] -o <out>
                                                       a language package: id "lang-<name>", that one file, no program
    c3pkg.py info <package>                            print what a package contains
    c3pkg.py icon <picture> -o <out.c3icon>            make an app icon from a PNG picture (tools/c3icon.py)
    c3pkg.py icon --glyph <png> --colours <from> <to> -o <out.c3icon>
                                                       ... from a white glyph and the two colors of its tile

package.conf holds "key = value" lines: id, name, version, and optionally icon, glyph, color (RRGGBB) and permissions.
"icon" names the app icon, relative to package.conf: a PNG picture (square, at least 96x96, or a strip of 216x96 with
one drawing for each of the sizes 16, 24, 32, 48 and 96), a binary .c3icon file (include/appicon.h), or an icon source
of the older format 2 (converted to format 3): a
text file with "accent = pink|blue|teal|green|yellow|red" and the sections [16], [32] and [64], each that many rows
of that many characters, one per pixel: "." tile, "#" dark, "o" light, and for smoothed edges "1" to "5" (tile to
dark in fifths), "6" to "9" and "a" (tile to light), "b" to "e" (dark to light). It is stored as icon.c3icon, format 3.
"permissions" belongs to the SDK build, which writes it into the program's ELF note for the sandbox; it is accepted
here and never copied into the package. Any other key is an error. Every file below --files is added under the same
relative path (read-only resources of the app).

"jit = app.elf, libexec/<name>" names the programs of the package that may run code they create while running
(docs/packages.md, "Running generated code"). It is stored in the package as the file app.jit.

Background tasks, at most 4 (docs/packages.md): "task.<name>.exec = <a program of the package>" and
"task.<name>.start = login | manual | timer:<seconds, at least 60>". "permissions" must then list "background", and
app.elf must declare that permission. They are stored in the package as the file app.tasks.

Shared libraries (docs/packages.md, "Dependencies"): "shared-library = yes" with "abi = N" makes a library, which has no
app.elf (--elf is left out) and which the device accepts only from a vendor key. An app names what it needs with
"depends = <id>:<abi>" or "depends = <id>:<abi> >= 1.2.0" (several separated by ","), and may name a library's helpers
in "jit" as <id>:libexec/<name>. Stored as the file app.deps, the first entry.

The device also refuses an id that is the name of a system app, a shell command or a word of the shell (exit, read,
while, ...). Which names those are depends on the system, so this tool does not check it.

"build" is a stable interface for other tools (docs/packages.md, "Stable CLI"): exit status 0 and one summary line
on standard output, or a non-zero status and one line "c3pkg: <reason>" on standard error.
The signature is Ed25519 over b"c3os-package\\0" + SHA-256(everything before the signature), the same scheme
as tools/c3update.py uses for system updates; a key file is 32 random bytes as hex."""
import argparse, hashlib, os, re, struct, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import c3icon  # noqa: E402  (format 3 app icons)
import c3sign  # noqa: E402  (Ed25519 in pure Python)

MAGIC, FORMAT, SIG_LEN = 0x47503343, 2, 64
ARCHS = {"aarch64": (1, 183), "x86_64": (2, 62)}        # name: (package arch, ELF e_machine)
HEADER = struct.Struct("<IHHIHHII32s32s16s16s8s")       # 128 bytes
ENTRY = struct.Struct("<I108s")                         # 112 bytes, the file's contents follow it
PURPOSE = b"c3os-package\0"
MAX_FILES, MAX_SIZE = 4096, 1024 * 1024 * 1024
NAME_MAX, DEPTH_MAX = 63, 8                             # bytes of one name in a path; directories
FULL_PATH_MAX, STAGING = 128, "/data/apps/.staging-"    # the system's limit (with the NUL); where files are unpacked
HELPER_DIR, MAX_HELPERS = "libexec/", 32
HELPER_NAME = r"[A-Za-z0-9][A-Za-z0-9_-]{0,30}"       # include/helper_name.h
DEPS_NAME, FLAG_DEPS, DEPS_MAX, ABI_MAX = "app.deps", 1, 4, 65535                  # include/pkg.h


def die(msg):
    sys.exit("c3pkg: " + msg)


def parse_version(s):
    m = re.fullmatch(r"(\d{1,4})(?:\.(\d{1,4}))?(?:\.(\d{1,4}))?", s)
    parts = [int(x or 0) for x in m.groups()] if m else [9999]
    if max(parts) > 1023 or not any(parts):
        die("version must be like 1.2.3, each part 0-1023, not all zero: %r" % s)
    return parts[0] << 20 | parts[1] << 10 | parts[2]


def path_max(app_id):
    """The longest file path of an app: STAGING + id + "/" + path + NUL fits FULL_PATH_MAX (include/pkg.h)."""
    return FULL_PATH_MAX - 1 - len(STAGING) - len(app_id) - 1


def path_ok(p):
    """Characters, names and depth. The length depends on the id: path_max."""
    parts = p.split("/")
    return (bool(p) and len(parts) <= DEPTH_MAX + 1 and
            all(len(x) <= NAME_MAX and re.fullmatch(r"[A-Za-z0-9_+-][A-Za-z0-9._+-]*", x) for x in parts))


def path_order(p):
    """The order of the files in a package: by bytes, '/' before every other character."""
    return p.replace("/", "\x01")


def check_helpers(files, arch):
    """libexec/ holds helper programs only, directly in it (docs/helpers.md)."""
    helpers = [(p, d) for p, d in files if p.startswith(HELPER_DIR)]
    if any(p == "libexec" for p, _ in files):
        die("libexec is the folder for helper programs, not a file")
    if len(helpers) > MAX_HELPERS:
        die("too many helpers in libexec (%d, the limit is %d)" % (len(helpers), MAX_HELPERS))
    seen = set()
    for p, d in helpers:
        if not re.fullmatch(HELPER_NAME, p[len(HELPER_DIR):]):
            die("a helper is libexec/<name>, 1-31 characters of A-Z, a-z, 0-9 and '-': %r" % p)
        if p.lower() in seen:
            die("two helpers differ only in case: %r" % p)
        seen.add(p.lower())
        if len(d) < 64 or d[:6] != b"\x7fELF\x02\x01" or struct.unpack_from("<HH", d, 16) not in ((2, ARCHS[arch][1]), (3, ARCHS[arch][1])):
            die("%s is not a 64-bit little-endian %s program" % (p, arch))


CONF_KEYS = ("id", "name", "version", "icon", "glyph", "color", "shared-library", "abi", "depends",
             "command-line", "accepts")
CONF_IGNORED = ("permissions", "instances")            # consumed by the SDK build (ELF note), not by the package
RESERVED_IDS = ("dev-", "file-")                        # development builds and loose programs (kernel/pkg_format.c)
TASKS_NAME, TASKS_MAX, PERIOD_MIN, PERIOD_MAX = "app.tasks", 4, 60, 31 * 86400     # include/pkg.h
CLI_NAME = "app.cli"                                                              # PKG_CLI_NAME in include/pkg.h
FLAG_DATA = 4                                                                     # PKG_HF_DATA in include/pkg.h
LANG_PREFIX, LANG_FILE, LANG_MAX = "lang-", "language.conf", 32 * 1024           # PKG_LANG_*
JIT_NAME = "app.jit"                                                              # include/sandbox.h
HANDOFF_NAME, ACCEPTS_MAX = "app.handoff", 32                                     # docs/handoff.md, proc/sys_handoff.c
ACCEPT_ENTRY = r"(open|add) ([a-z0-9.+-]+)/([a-z0-9.+-]+|\*)"


ICON_NAME, ICON_MAGIC = "icon.c3icon", b"C3IC"
ICON_VERSION, ICON_BYTES = 2, 8 + 128 + 512 + 2048           # format 2: the text source and older packages; format 3: tools/c3icon.py
ICON_ACCENTS = ("pink", "blue", "teal", "green", "yellow", "red")      # index = the accent byte (include/appicon.h)
ICON_CHARS = {".": 0, "#": 5, "o": 10}                                 # tile, dark, light
ICON_CHARS.update({c: i + 1 for i, c in enumerate("123456789abcde")})  # the 14 steps between them


def icon_ok(data):
    """The rules of appicon_check() (include/appicon.h)."""
    if data[:4] != ICON_MAGIC or data[6:8] != b"\0\0":
        return False
    if data[4:5] == bytes([ICON_VERSION]):
        return len(data) == ICON_BYTES and data[5] < len(ICON_ACCENTS)
    if data[4:6] != bytes([c3icon.VERSION, 0]) or len(data) != c3icon.ICON_BYTES or data[8:12] != bytes(4):
        return False
    tile = bytes(v for size in c3icon.SIZES for row in c3icon.tile_mask(size) for v in row)
    return all(mask or not pixel for mask, pixel in zip(tile, data[8 + 4 * 256:]))


def icon_from_text(text, where):
    """The icon source format of the module docstring -> the ICON_BYTES bytes of include/appicon.h."""
    accent, rows, size = None, {16: [], 32: [], 64: []}, None
    for n, line in enumerate(text.splitlines(), 1):
        line = line.strip()
        if not line or line.startswith(";"):
            continue
        if line.startswith("accent"):
            accent = line.partition("=")[2].strip()
        elif line in ("[16]", "[32]", "[64]"):
            size = int(line[1:-1])
        elif size and len(line) == size and set(line) <= set(ICON_CHARS):
            rows[size].append(line)
        else:
            die("%s:%d: expected 'accent = <name>', [16], [32], [64] or a row of pixel characters as wide as its section" % (where, n))
    if accent not in ICON_ACCENTS:
        die("%s: accent must be one of %s" % (where, ", ".join(ICON_ACCENTS)))
    out = bytearray(ICON_MAGIC + bytes([ICON_VERSION, ICON_ACCENTS.index(accent), 0, 0]))
    for size in (16, 32, 64):
        if len(rows[size]) != size:
            die("%s: section [%d] has %d rows, it needs %d" % (where, size, len(rows[size]), size))
        for row in rows[size]:
            for x in range(0, size, 2):                 # 2 pixels per byte, the left one in the high four bits
                out.append(ICON_CHARS[row[x]] << 4 | ICON_CHARS[row[x + 1]])
    return bytes(out)


def load_icon(path):
    data = open(path, "rb").read()
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        try:
            data = c3icon.pack(c3icon.cut_to_tile(c3icon.drawings(path)))
        except c3icon.IconError as e:
            die(str(e))
    elif data[:4] != ICON_MAGIC:
        try:
            data = icon_from_text(data.decode("utf-8"), path)
        except UnicodeDecodeError:
            die("%s is neither a PNG picture, a .c3icon file nor an icon source" % path)
    if not icon_ok(data):
        die("%s is not a valid app icon" % path)
    if data[4] == ICON_VERSION:                              # packages are written in format 3 only
        data = c3icon.pack(c3icon.from_v2(data))
    return data


def task_list(conf, paths):
    """The content of app.tasks for the task.* keys of package.conf, or b"" without any."""
    tasks = {}
    for key, value in conf.items():
        if not key.startswith("task."):
            continue
        m = re.fullmatch(r"task\.([a-z0-9-]{1,15})\.(exec|start)", key)
        if not m:
            die("%r: a task is task.<name>.exec and task.<name>.start, the name 1-15 characters of a-z, 0-9 and '-'" % key)
        tasks.setdefault(m.group(1), {})[m.group(2)] = value
    if not tasks:
        return b""
    if len(tasks) > TASKS_MAX:
        die("at most %d background tasks" % TASKS_MAX)
    if "background" not in re.split(r"[,\s]+", conf.get("permissions", "")):
        die("background tasks need 'background' in the permissions line")
    out = ""
    for name, task in tasks.items():
        exe, start = task.get("exec"), task.get("start")
        if not exe or not start:
            die("task %s needs both exec and start" % name)
        if exe.startswith("libexec/"):
            die("task %s: a helper under libexec/ cannot be a task" % name)
        if exe not in paths or len(exe) > 47:
            die("task %s: %r is no file of the package, or its path is over 47 bytes" % (name, exe))
        m = re.fullmatch(r"timer:([0-9]{1,8})", start)
        if start not in ("login", "manual") and not (m and PERIOD_MIN <= int(m.group(1)) <= PERIOD_MAX):
            die("task %s: start is login, manual or timer:<seconds> from %d to %d" % (name, PERIOD_MIN, PERIOD_MAX))
        out += "%s %s %s\n" % (name, start, exe)
    return out.encode()


def parse_abi(s, what):
    if not re.fullmatch(r"\d{1,5}", s) or not 0 < int(s) <= ABI_MAX:
        die("%s: an ABI is a number from 1 to %d: %r" % (what, ABI_MAX, s))
    return int(s)


def depends_list(conf):
    """[(id, abi, lowest version or None)] of the depends key."""
    out = []
    for item in [x.strip() for x in conf.get("depends", "").split(",") if x.strip()]:
        m = re.fullmatch(r"([a-z0-9][a-z0-9-]{0,30}):(\d+)(?:\s*>=\s*([0-9.]+))?", item)
        if not m:
            die("depends: <id>:<abi> or <id>:<abi> >= <version>: %r" % item)
        if m.group(3):
            parse_version(m.group(3))
        if any(m.group(1) == d[0] for d in out):
            die("depends: %r twice" % m.group(1))
        out.append((m.group(1), parse_abi(m.group(2), "depends"), m.group(3)))
    if len(out) > DEPS_MAX:
        die("an app depends on at most %d libraries" % DEPS_MAX)
    return out


def is_library(conf):
    if conf.get("shared-library", "no") not in ("yes", "no"):
        die("shared-library is yes or no")
    return conf.get("shared-library") == "yes"


def is_command_line(conf):
    if conf.get("command-line", "no") not in ("yes", "no"):
        die("command-line is yes or no")
    if conf.get("command-line") == "yes" and is_library(conf):
        die("a library is not a command-line program")
    return conf.get("command-line") == "yes"


def deps_file(conf):
    """The content of app.deps, or b"" for an app that is no library and needs none."""
    needs = depends_list(conf)
    if is_library(conf):
        if needs:
            die("a library depends on nothing")
        if any(conf.get(k) for k in ("icon", "permissions")) or any(k.startswith("task.") for k in conf):
            die("a library has no icon, permissions or tasks")
        return ("library %d\n" % parse_abi(conf.get("abi", ""), "abi")).encode()
    if "abi" in conf:
        die("abi belongs to a shared library")
    return "".join("depends %s %d%s\n" % (i, a, " " + v if v else "") for i, a, v in needs).encode()


def jit_list(conf, paths):
    """The content of app.jit for the jit key of package.conf, or b"" without one."""
    if "jit" not in conf:
        return b""
    programs = [p for p in re.split(r"[,\s]+", conf["jit"]) if p]
    if not programs:
        die("jit: name the programs, app.elf or libexec/<name>")
    needed = [d[0] for d in depends_list(conf)]
    for p in programs:
        lib, colon, rest = p.partition(":")
        if colon:                                       # a helper of a library this app depends on
            if lib not in needed or not re.fullmatch(HELPER_DIR + HELPER_NAME, rest):
                die("jit: %r is not <library it depends on>:libexec/<name>" % p)
        elif p != "app.elf" and not (p.startswith(HELPER_DIR) and p in paths):
            die("jit: %r is not app.elf or a helper under libexec/ of this package" % p)
        elif p == "app.elf" and p not in paths:
            die("jit: a library has no app.elf")
    return "".join(p + "\n" for p in sorted(set(programs))).encode()


def accepts_list(conf):
    """The entries of the accepts key of package.conf, "verb type" each, checked."""
    if "accepts" not in conf:
        return []
    entries = sorted({" ".join(e.split()) for e in conf["accepts"].split(",") if e.strip()})
    if not entries or len(entries) > ACCEPTS_MAX:
        die("accepts: 1 to %d entries '<open|add> <type>', separated by ','" % ACCEPTS_MAX)
    for e in entries:
        m = re.fullmatch(ACCEPT_ENTRY, e)
        if not m or len(e.split()[1]) > 63:
            die("accepts: %r is not 'open <type>' or 'add <type>' (lower case MIME type, or major/*)" % e)
    return entries


def read_conf(path):
    conf = {}
    for n, line in enumerate(open(path, encoding="utf-8"), 1):
        line = line.strip()
        if line and not line.startswith("#"):
            k, eq, v = line.partition("=")
            k = k.strip()
            task = k.startswith("task.")
            if not eq or (not task and k not in CONF_KEYS + CONF_IGNORED + ("jit",)):
                die("%s:%d: unknown key %r (known: %s)" % (path, n, k, ", ".join(CONF_KEYS + CONF_IGNORED + ("jit",))))
            if task or k in CONF_KEYS or k in ("permissions", "jit"):
                conf[k] = v.strip()
    for k in ("id", "name", "version"):
        if not conf.get(k):
            die("%s: missing '%s'" % (path, k))
    return conf


def is_language(pid):
    return pid.startswith(LANG_PREFIX) and len(pid) > len(LANG_PREFIX)


def check_meta(conf):
    if not re.fullmatch(r"[a-z0-9][a-z0-9-]{0,30}", conf["id"]):
        die("id must be 1-31 characters of a-z, 0-9 and '-': %r" % conf["id"])
    if conf["id"].startswith(RESERVED_IDS):
        die("ids starting with %s are reserved for the system: %r" % (" or ".join(RESERVED_IDS), conf["id"]))
    name = conf["name"].encode()
    if len(name) > 31 or "=" in conf["name"] or any(c < 0x20 for c in name):
        die("name must be at most 31 bytes, without '=' or control characters")
    if not re.fullmatch(r"[a-z]{0,15}", conf.get("glyph", "")):
        die("glyph must be up to 15 lower-case letters")
    if not re.fullmatch(r"[0-9a-fA-F]{6}", conf.get("color", "5a78a0")):
        die("color must be RRGGBB")


def pack(conf, files, seed, arch="aarch64", check=True):
    """files: list of (path, bytes), app.elf included. check=False skips the checks (to make bad packages for tests)."""
    files = sorted(files, key=lambda f: (f[0] != DEPS_NAME, path_order(f[0])))      # app.deps is first
    flags = FLAG_DEPS if files and files[0][0] == DEPS_NAME else 0
    library = flags and files[0][1].startswith(b"library ")
    if check:
        check_meta(conf)
        paths = [p for p, _ in files]
        if is_language(conf["id"]):
            if paths != [LANG_FILE]:
                die("a language package holds %s and nothing else" % LANG_FILE)
            if len(files[0][1]) > LANG_MAX or files[0][1][:4] == b"\x7fELF":
                die("%s is a text file of at most %d bytes" % (LANG_FILE, LANG_MAX))
            if any(conf.get(k) for k in ("glyph", "color", "icon", "depends", "shared-library", "command-line")):
                die("a language package has an id, a name and a version, nothing else")
        elif conf["id"].startswith(LANG_PREFIX):
            die("ids starting with %s are for language packages: %r" % (LANG_PREFIX, conf["id"]))
        if library and any(p in paths for p in ("app.elf", ICON_NAME, TASKS_NAME)):
            die("a library has no app.elf, icon or tasks")
        if not library and not is_language(conf["id"]) and "app.elf" not in paths:
            die("a package needs app.elf")
        check_helpers(files, arch)
        if len(files) > MAX_FILES:
            die("too many files (%d, the limit is %d)" % (len(files), MAX_FILES))
        for p in paths:
            if not path_ok(p) or p == "pkg.info":
                die("file path not allowed: %r" % p)
            if len(p) > path_max(conf["id"]):
                die("file path too long: %d bytes, an app with id %r allows %d: %r" % (len(p), conf["id"], path_max(conf["id"]), p))
        if ICON_NAME in paths and not icon_ok(dict(files)[ICON_NAME]):
            die("%s is not a valid app icon" % ICON_NAME)
        seen = set()
        for p in paths:
            parts = p.split("/")
            if p in seen or any("/".join(parts[:i]) in paths for i in range(1, len(parts))):
                die("conflicting file paths: %r" % p)
            seen.add(p)
        elf = dict(files).get("app.elf")
        if not library and not is_language(conf["id"]) and (elf[:6] != b"\x7fELF\x02\x01" or struct.unpack_from("<HH", elf, 16) != (2, ARCHS[arch][1])):
            die("app.elf is not a 64-bit little-endian %s executable (ET_EXEC)" % arch)
    vcode = conf.get("_vcode") if "_vcode" in conf else parse_version(conf["version"])
    total = conf.get("_total", HEADER.size + sum(ENTRY.size + len(d) for _, d in files) + SIG_LEN)
    if check and total > MAX_SIZE:
        die("package too large")
    language = is_language(conf["id"])
    if language:
        flags = FLAG_DATA
    head = HEADER.pack(MAGIC, conf.get("_format", FORMAT), conf.get("_arch", ARCHS[arch][0]), total, len(files), conf.get("_flags", flags), vcode,
                       int(conf.get("color", "000000" if language else "5a78a0"), 16), conf["id"].encode(), conf["name"].encode(),
                       conf["version"].encode(), conf.get("glyph", "").encode(), b"")
    out = [head]
    for p, d in files:
        out += [ENTRY.pack(len(d), p.encode()), d]
    body = b"".join(out)
    return body + c3sign.sign(seed, PURPOSE + hashlib.sha256(body).digest())


def load_seed(path):
    try:
        seed = bytes.fromhex(open(path).read().strip())
    except (OSError, ValueError):
        die("no usable signing key at %s (create one with: c3pkg.py keygen %s)" % (path, path))
    if len(seed) != 32:
        die("%s is not a signing key" % path)
    return seed


def cmd_keygen(path):
    if os.path.exists(path):
        die("%s already exists; refusing to overwrite a signing key" % path)
    os.makedirs(os.path.dirname(os.path.abspath(path)), mode=0o700, exist_ok=True)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w") as f:
        f.write(os.urandom(32).hex() + "\n")
    print(c3sign.public_key(load_seed(path)).hex())


def cmd_keyinc(out, label, pubs):
    lines = []
    for key in pubs:
        vendor, hexkey = key.startswith("vendor:"), key[7:] if key.startswith("vendor:") else key
        if not re.fullmatch(r"[0-9a-fA-F]{64}", hexkey):
            die("a public key is 64 hex digits, with vendor: in front for a key of the OS vendor")
        lines.append('    { "%s", %s, { %s } },\n' % (label.replace('"', "'"), "true" if vendor else "false", ", ".join("0x%02x" % b for b in bytes.fromhex(hexkey))))
    text = "/* generated by tools/c3pkg.py keyinc: do not edit */\n" + "".join(lines)
    if not os.path.exists(out) or open(out).read() != text:      # keep the timestamp if nothing changed
        os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
        open(out, "w").write(text)


def cmd_repoinc(out, address, hexkey):
    if not re.fullmatch(r"[0-9a-fA-F]{64}", hexkey):
        die("a public key is 64 hex digits")
    if address and not re.fullmatch(r"(https:/)?/[A-Za-z0-9._~/:-]+", address):
        die("the address is https://... or a folder")
    text = ("/* generated by tools/c3pkg.py repoinc: do not edit */\n"
            'const char driver_repo_url[] = "%s";\nconst uint8_t driver_repo_key[32] = { %s };\n'
            % (address, ", ".join("0x%02x" % b for b in bytes.fromhex(hexkey))))
    if not os.path.exists(out) or open(out).read() != text:      # keep the timestamp if nothing changed
        os.makedirs(os.path.dirname(os.path.abspath(out)), exist_ok=True)
        open(out, "w").write(text)


# ---- system app updates (docs/packages.md, "System app updates") ----
FLAG_SYSAPP, RECORD_NAME = 2, "app.sys"                                           # include/pkg.h
RECORD_HEAD = struct.Struct("<8sIIIIIIQ32s24s")       # struct sysapp_record, docs/app-kernel-split.md
RECORD_MAGIC = b"SENAPPS1"


def check_record(record, conf, elf, arch):
    """app.sys is written and signed elsewhere (tools/sysapp.py); only check that it belongs to what is packed here."""
    if len(record) < RECORD_HEAD.size + 32 + SIG_LEN:
        die("--record is not an app.sys")
    magic, fmt, header, _, version, machine, _, size, ident, _ = RECORD_HEAD.unpack_from(record)
    if magic != RECORD_MAGIC or fmt != 1 or header != RECORD_HEAD.size:
        die("--record is not an app.sys this tool knows")
    for what, record_says, package_says in (
            ("id", ident.split(b"\0")[0].decode(errors="replace"), conf["id"]),
            ("version", version, parse_version(conf["version"])),
            ("processor", machine, ARCHS[arch][0]),
            ("size of app.elf", size, len(elf))):
        if record_says != package_says:
            die("app.sys and the package disagree on the %s: %r and %r" % (what, record_says, package_says))


def system_package(conf, elf, record, seed, arch):
    """The bytes of a system app update."""
    if any(conf.get(k) for k in ("icon", "permissions", "depends", "shared-library", "abi", "jit", "accepts")) or \
       any(k.startswith("task.") for k in conf):
        die("a system app update holds app.elf and app.sys only: no icon, permissions, tasks or libraries")
    check_record(record, conf, elf, arch)
    return pack(dict(conf, _flags=FLAG_SYSAPP), [("app.elf", elf), (RECORD_NAME, record)], seed, arch)


def cmd_build(args):
    opt = {"--arch": "aarch64"}
    while args:
        k = args.pop(0)
        if k not in ("--key", "--conf", "--elf", "--data", "--files", "--record", "--arch", "-o") or not args:
            die("build: bad or incomplete argument %r (run c3pkg.py without arguments for help)" % k)
        opt[k] = args.pop(0)
    for k in ("--key", "--conf", "-o"):
        if k not in opt:
            die("build: %s is required" % k)
    if opt["--arch"] not in ARCHS:
        die("unknown architecture %r (known: %s)" % (opt["--arch"], ", ".join(ARCHS)))
    conf = read_conf(opt["--conf"])
    if "--data" in opt:
        if any(k in opt for k in ("--elf", "--files", "--record")):
            die("build: --data is the only content of a language package")
        if not is_language(conf["id"]):
            die("build: --data needs an id %s<name>" % LANG_PREFIX)
        data = pack(conf, [(LANG_FILE, open(opt["--data"], "rb").read())], load_seed(opt["--key"]), opt["--arch"])
        write_package(opt, conf, data, 1)
        return
    if "--record" in opt:
        if "--elf" not in opt or "--files" in opt:
            die("build: --record goes with --elf and without --files")
        data = system_package(conf, open(opt["--elf"], "rb").read(), open(opt["--record"], "rb").read(),
                              load_seed(opt["--key"]), opt["--arch"])
        write_package(opt, conf, data, 2)
        return
    if is_library(conf) == ("--elf" in opt):
        die("build: a library has no --elf" if "--elf" in opt else "build: --elf is required")
    files = [] if is_library(conf) else [("app.elf", open(opt["--elf"], "rb").read())]
    if conf.get("icon"):
        files.append((ICON_NAME, load_icon(os.path.join(os.path.dirname(os.path.abspath(opt["--conf"])), conf["icon"]))))
    root = opt.get("--files")
    if root and os.path.isdir(root):
        for d, dirs, names in os.walk(root):
            dirs.sort()
            for n in sorted(names):
                if n.startswith(".") or n in ("app.elf", "pkg.info") and d == root:
                    continue
                if n == DEPS_NAME and d == root:
                    die("%s is made from package.conf, it cannot be in --files" % DEPS_NAME)
                if n == TASKS_NAME and d == root:
                    die("%s is made from package.conf, it cannot be in --files" % TASKS_NAME)
                if n in (JIT_NAME, HANDOFF_NAME) and d == root:
                    die("%s is made from package.conf, it cannot be in --files" % n)
                if n == CLI_NAME and d == root:
                    die("%s is made from package.conf, it cannot be in --files" % CLI_NAME)
                if n == ICON_NAME and d == root and conf.get("icon"):
                    die("the icon is given twice: 'icon' in package.conf and %s in --files" % ICON_NAME)
                full = os.path.join(d, n)
                files.append((os.path.relpath(full, root).replace(os.sep, "/"), open(full, "rb").read()))
    tasks = task_list(conf, [p for p, _ in files])
    if tasks:
        files.append((TASKS_NAME, tasks))
    accepts = accepts_list(conf)
    if accepts:
        if is_library(conf):
            die("a library takes nothing from other apps")
        files.append((HANDOFF_NAME, "".join(e + "\n" for e in accepts).encode()))
    jit = jit_list(conf, [p for p, _ in files])
    if jit:
        files.append((JIT_NAME, jit))
    if is_command_line(conf):
        files.append((CLI_NAME, b"command-line\n"))
    deps = deps_file(conf)
    if deps:
        files.append((DEPS_NAME, deps))
    write_package(opt, conf, pack(conf, files, load_seed(opt["--key"]), opt["--arch"]), len(files))


def write_package(opt, conf, data, nfiles):
    os.makedirs(os.path.dirname(os.path.abspath(opt["-o"])), exist_ok=True)
    open(opt["-o"], "wb").write(data)
    print("%s: %s %s, %d file(s), %d bytes, signed by %s" % (opt["-o"], conf["id"], conf["version"], nfiles, len(data),
          hashlib.sha256(c3sign.public_key(load_seed(opt["--key"]))).hexdigest()[:16]))


def cmd_info(path):
    d = open(path, "rb").read()
    if len(d) < HEADER.size + SIG_LEN:
        die("not a package")
    magic, fmt, arch, total, n, _, vcode, color, pid, name, ver, glyph, _ = HEADER.unpack_from(d)
    if magic != MAGIC:
        die("not a package")
    s = lambda b: b.split(b"\0")[0].decode(errors="replace")    # noqa: E731
    print("id %s  name %s  version %s  arch %s  format %d  size %d" %
          (s(pid), s(name), s(ver), {v[0]: k for k, v in ARCHS.items()}.get(arch, arch), fmt, total))
    at = HEADER.size
    for i in range(min(n, MAX_FILES)):
        if at + ENTRY.size > len(d):
            die("cut short")
        size, p = ENTRY.unpack_from(d, at)
        print("  %8d  %s" % (size, s(p)))
        at += ENTRY.size + size


def write_icon(path, data):
    open(path, "wb").write(data)
    print("%s: app icon, format %d, %d bytes" % (path, data[4], len(data)))


def main():
    a = sys.argv[1:]
    if len(a) == 2 and a[0] == "keygen":
        cmd_keygen(a[1])
    elif len(a) == 2 and a[0] == "pubkey":
        print(c3sign.public_key(load_seed(a[1])).hex())
    elif len(a) >= 4 and a[0] == "keyinc":
        cmd_keyinc(a[1], a[2], a[3:])
    elif len(a) == 4 and a[0] == "repoinc":
        cmd_repoinc(a[1], a[2], a[3])
    elif a and a[0] == "build":
        cmd_build(a[1:])
    elif len(a) == 2 and a[0] == "info":
        cmd_info(a[1])
    elif len(a) == 4 and a[0] == "icon" and a[2] == "-o":
        write_icon(a[3], load_icon(a[1]))
    elif len(a) == 8 and a[:2] == ["icon", "--glyph"] and a[3] == "--colours" and a[6] == "-o":
        try:
            colours = c3icon.colour(a[4]), c3icon.colour(a[5])
            data = c3icon.pack(c3icon.glyph_on_tile(c3icon.drawings(a[2]), *colours))
        except (c3icon.IconError, argparse.ArgumentTypeError) as e:
            die(str(e))
        write_icon(a[7], data)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    try:
        main()
    except (OSError, UnicodeError) as e:                # a missing or unreadable input: one line, like every other error
        die(str(e))
