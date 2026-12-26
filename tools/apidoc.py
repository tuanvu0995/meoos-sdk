#!/usr/bin/env python3
"""Writes the reference tables of docs/sdk-api.md from the doc comments of the SDK (docs/docs-site.md).

    tools/apidoc.py install    install the pinned nightly toolchain (used for this only)
    tools/apidoc.py write      rewrite the generated blocks of docs/sdk-api.md
    tools/apidoc.py check      fail when the page differs from a fresh generation

Only the text between `<!-- api: NAME -->` and `<!-- /api -->` is generated; the rest of the page is written by
hand. The items and their types come from rustdoc's JSON output; signatures are copied from the source.

What is listed:
- every public item of `sensdk` itself and every item it re-exports by name;
- of the modules it re-exports whole (`ui`, `gfx`, `editor`, `fs`), the items whose doc comment has a line
  `SDK: stable`, or `SDK: stable (group)` to put it in the block `module:group`;
- nothing marked `SDK: hidden`.

Standard library only.
"""
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
PAGE = os.path.join(ROOT, "docs", "sdk-api.md")
MANIFEST = os.path.join(ROOT, "sensdk", "Cargo.toml")
BUILD = os.path.join(ROOT, "build-docs", "rustdoc")

# The nightly that writes rustdoc's JSON, which stable Rust cannot yet. Nothing else is built with it. Change
# the date together with FORMAT and docs/third-party-notes.md.
NIGHTLY = "nightly-2026-12-20"
FORMAT = 61
TARGET = "aarch64-unknown-none-softfloat"

# Modules of the SDK that are a whole module of senkit: only tagged items are part of the promise.
TAGGED = ("ui", "gfx", "editor", "fs")
TAG_RE = re.compile(r"^SDK: (stable|hidden)(?: \(([a-z]+)\))?\s*$", re.M)
BLOCK_RE = re.compile(r"(<!-- api: (\S+) -->\n).*?(<!-- /api -->)", re.S)
# How a method call is written in the tables, where the lower-cased type name is not the usual variable.
RECEIVERS = {"TcpStream": "stream", "UdpSocket": "socket"}


class ApiError(Exception):
    pass


def rustup(*args):
    return subprocess.check_output(["rustup"] + list(args), universal_newlines=True).strip()


def install():
    subprocess.check_call(["rustup", "toolchain", "install", NIGHTLY, "--profile", "minimal", "--target", TARGET])


def rustdoc_json():
    """Runs rustdoc for sensdk and senkit; returns their JSON."""
    try:
        cargo, rustc, rustdoc = (rustup("which", "--toolchain", NIGHTLY, tool)
                                 for tool in ("cargo", "rustc", "rustdoc"))
    except (OSError, subprocess.CalledProcessError):
        raise ApiError("the toolchain %s is not installed: run `make docs-tools`" % NIGHTLY)
    # RUSTC and RUSTDOC: another Rust on PATH (a package manager's) must not take over
    env = dict(os.environ, RUSTC=rustc, RUSTDOC=rustdoc, CARGO_TARGET_DIR=BUILD)
    env.pop("RUSTFLAGS", None)
    lock = os.path.join(os.path.dirname(MANIFEST), "Cargo.lock")
    had_lock = os.path.exists(lock)
    out = {}
    try:
        for crate in ("sensdk", "senkit"):
            run = subprocess.run(
                [cargo, "rustdoc", "--manifest-path", MANIFEST, "-p", crate, "--lib", "--target", TARGET,
                 "--", "-Z", "unstable-options", "--output-format", "json"],
                env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, universal_newlines=True)
            if run.returncode:
                raise ApiError("rustdoc failed for %s:\n%s" % (crate, run.stdout))
            with open(os.path.join(BUILD, TARGET, "doc", crate + ".json"), encoding="utf-8") as f:
                out[crate] = json.load(f)
            if out[crate]["format_version"] != FORMAT:
                raise ApiError("rustdoc JSON format %d, this script reads %d"
                               % (out[crate]["format_version"], FORMAT))
    finally:
        if not had_lock and os.path.exists(lock):
            os.remove(lock)
    return out


# --- Source text ---------------------------------------------------------------------------------------------

_sources = {}


def source(item):
    """The text of an item as written, without comments and attributes."""
    span = item["span"]
    path = os.path.normpath(os.path.join(os.path.dirname(MANIFEST), span["filename"]))
    if path not in _sources:
        with open(path, encoding="utf-8") as f:
            _sources[path] = f.read().split("\n")
    (first, start), (last, end) = span["begin"], span["end"]
    lines = _sources[path][first - 1:last]
    lines[-1] = lines[-1][:end - 1]
    lines[0] = lines[0][start - 1:]
    text = "\n".join(re.sub(r"//.*$", "", line) for line in lines)
    return re.sub(r"#\[[^\]]*\]", "", text).strip()


def squeeze(text):
    text = re.sub(r"\s+", " ", text)
    return re.sub(r"([(<\[]) | ([)>\]])", lambda m: m.group(1) or m.group(2), text).replace(",)", ")").strip()


def without_lifetimes(text):
    """A signature as a caller needs it: no lifetimes, no `where` clause about them, no `mut` on arguments."""
    text = re.sub(r" where '.*$", "", text)
    text = re.sub(r"<'\w+(?:, '\w+)*>| \+ '\w+|'\w+,? ", "", text)
    return re.sub(r"([(,] ?)mut (\w+:)", r"\1\2", text)


def declaration(text):
    """A function without its body: up to the first `{` or `;` outside brackets."""
    depth = 0
    for i, char in enumerate(text):
        if char in "([<":
            depth += 1
        elif char in ")]":
            depth -= 1
        elif char == ">" and text[i - 1] != "-":
            depth -= 1
        elif char in "{;" and depth <= 0:
            return text[:i]
    return text


# --- Rows ----------------------------------------------------------------------------------------------------

def tag_of(item):
    match = TAG_RE.search(item.get("docs") or "")
    return (match.group(1), match.group(2)) if match else (None, None)


def prose(docs):
    """A doc comment as the text of one table cell, and its code examples."""
    text = TAG_RE.sub("", docs or "")
    examples = ["```rust\n%s```" % code for code in re.findall(r"```[\w,]*\n(.*?)```", text, re.S)]
    text = re.sub(r"```[\w,]*\n.*?```", "", text, flags=re.S)
    # intra-doc links: [`x`], [`x`](path::x)
    text = re.sub(r"\[(`[^`]*`)\](?:\([^)\s]*\))?", r"\1", text)
    text = re.sub(r"(?<![\w/\[])(?<!\]\()docs/([\w-]+\.md)", r"[\1](\1)", text)
    paragraphs = [squeeze_prose(p) for p in re.split(r"\n\s*\n", text)]
    return "<br>".join(p for p in paragraphs if p), examples


def squeeze_prose(text):
    return re.sub(r"\s+", " ", text).strip()


class Crates:
    def __init__(self, data):
        self.data = data

    def get(self, crate, ident):
        return self.data[crate]["index"].get(str(ident))

    def find(self, crate, path):
        """The item at `a::b::c` from the root of a crate."""
        item = self.get(crate, self.data[crate]["root"])
        for name in path.split("::"):
            for child in self.children(crate, item):
                if child[0] == name:
                    item = child[1]
                    break
            else:
                raise ApiError("%s::%s not found in rustdoc's output" % (crate, path))
        return item

    def children(self, crate, module):
        """(name, item) of the public items of a module; a `use` is followed to what it names."""
        for ident in module["inner"]["module"]["items"]:
            item = self.get(crate, ident)
            if not item or item["visibility"] != "public":
                continue
            if "use" in item["inner"]:
                use = item["inner"]["use"]
                target = self.get(crate, use["id"]) if use.get("id") is not None else None
                if target is not None and not use["is_glob"]:
                    yield use["name"], target
            else:
                yield item["name"], item

    def methods(self, crate, item):
        kind = next(iter(item["inner"]))
        for ident in item["inner"][kind].get("impls", []):
            impl = self.get(crate, ident)
            if impl and impl["inner"]["impl"]["trait"] is None:
                for method in impl["inner"]["impl"]["items"]:
                    found = self.get(crate, method)
                    if found and found["visibility"] == "public":
                        yield found


class Reference:
    def __init__(self, crates):
        self.crates = crates
        self.blocks = {}            # block name -> [(order, signature, docs)]

    def add(self, block, item, signature, docs=None):
        span = item["span"]
        order = (span["filename"], span["begin"])
        self.blocks.setdefault(block, []).append((order, signature, item["docs"] if docs is None else docs))

    def item(self, module, crate, name, item, tagged):
        """One item of the SDK module `module` (`entry` for the crate root), and its methods."""
        kind = next(iter(item["inner"]))
        state, group = tag_of(item)
        prefix = "" if module == "entry" else module + "::"
        listed = state == "stable" if tagged else state != "hidden"
        if kind == "module" and state == "stable":
            # a module of constants tagged as a whole is one row
            names = [child_name for child_name, _ in self.crates.children(crate, item)]
            self.add("%s:%s" % (module, group) if group else module, item, "%s%s::{%s}" % (prefix, name, ", ".join(names)))
            return
        if kind == "module":
            for child_name, child in self.crates.children(crate, item):
                self.item(module, crate, child_name, child, tagged)
            return
        block = "%s:%s" % (module, group) if group else module
        if listed:
            if kind == "function":
                self.add(block, item, prefix + self.signature(name, item))
            elif kind == "macro":
                self.add(block, item, "%s!(...)" % ("sensdk::app" if name == "app" else name))
            elif kind in ("struct", "enum"):
                self.type(block, crate, prefix + name, item, kind)
            elif kind in ("constant", "type_alias"):
                text = re.sub(r"^pub (const |type )?", "", squeeze(source(item))).rstrip(";")
                self.add(block, item, prefix + text)
        if kind in ("struct", "enum"):
            for method in self.crates.methods(crate, item):
                m_state, m_group = tag_of(method)
                if "function" not in method["inner"] or m_state == "hidden" or (tagged and m_state != "stable"):
                    continue
                m_block = "%s:%s" % (module, m_group) if m_group else module
                text = declaration(source(method))
                if re.search(r"\(\s*(&\s*('\w+\s+)?)?(mut\s+)?self\b", text):
                    call = RECEIVERS.get(name, name.lower()) + "."
                else:
                    call = "%s%s::" % (prefix, name)
                self.add(m_block, method, call + self.signature(method["name"], method))

    def signature(self, name, item):
        text = squeeze(declaration(source(item)))
        text = without_lifetimes(re.sub(r"^.*?\bfn \w+", name, text))
        return re.sub(r"\((?:&\s*(?:'\w+ )?)?(?:mut )?self(?:, |(?=\)))", "(", text)

    def type(self, block, crate, path, item, kind):
        """A struct with its public fields or an enum with its variants."""
        body = item["inner"][kind]
        parts, notes = [], []
        if kind == "struct":
            shape = body["kind"]          # "unit", {"tuple": [...]} or {"plain": {...}}
            idents = shape["plain"]["fields"] if "plain" in shape else []
        else:
            idents = body["variants"]
        for ident in idents:
            member = self.crates.get(crate, ident)
            if member is None or (kind == "struct" and member["visibility"] != "public") or tag_of(member)[0] == "hidden":
                continue
            text = squeeze(source(member)).rstrip(",")
            text = re.sub(r"^pub ", "", text)
            parts.append(re.sub(r" = -?\d+$", "", text))
            if member["docs"]:
                notes.append("`%s`: %s" % (member["name"], prose(member["docs"])[0]))
        if not parts:
            signature = path
        elif kind == "struct":
            signature = "%s { %s }" % (path, ", ".join(parts))
        else:
            signature = "%s::{%s}" % (path, ", ".join(parts))
        self.add(block, item, without_lifetimes(signature), "\n\n".join([item["docs"] or ""] + notes))

    def collect(self):
        sdk = self.crates.data["sensdk"]
        root = self.crates.get("sensdk", sdk["root"])
        for ident in root["inner"]["module"]["items"]:
            item = self.crates.get("sensdk", ident)
            if not item or item["visibility"] != "public" or "doc(hidden)" in json.dumps(item["attrs"]):
                continue
            kind = next(iter(item["inner"]))
            if kind == "macro":
                self.item("entry", "sensdk", item["name"], item, False)
            elif kind == "use":
                self.reexport(item["inner"]["use"]["name"], item["inner"]["use"]["source"])
            elif kind == "module" and item["name"] != "prelude":
                self.sdk_module(item)

    def sdk_module(self, module):
        name = module["name"]
        for ident in module["inner"]["module"]["items"]:
            item = self.crates.get("sensdk", ident)
            if not item or item["visibility"] != "public":
                continue
            if "use" in item["inner"]:
                use = item["inner"]["use"]
                if use["is_glob"]:
                    self.reexport(name, use["source"])
                else:
                    crate, path = use["source"].split("::", 1)
                    self.item(name, crate, use["name"], self.crates.find(crate, path), False)
            else:
                self.item(name, "sensdk", item["name"], item, False)

    def reexport(self, name, path):
        crate, path = path.split("::", 1)
        if name in TAGGED:
            self.item(name, crate, name, self.crates.find(crate, path), True)


def table(rows):
    lines = ["| Item | Meaning |", "|---|---|"]
    examples = []
    for _, signature, docs in sorted(rows, key=lambda row: row[0]):
        text, code = prose(docs)
        examples += ["For `%s`:\n\n%s" % (signature.split("(")[0], c) for c in code]
        lines.append("| `%s` | %s |" % (signature.replace("|", "\\|"), text.replace("|", "\\|")))
    return "\n".join(lines) + "\n" + "".join("\n%s\n" % e for e in examples)


def generate(page):
    reference = Reference(Crates(rustdoc_json()))
    reference.collect()
    used, empty = set(), []

    def fill(match):
        name = match.group(2)
        used.add(name)
        if name not in reference.blocks:
            empty.append(name)
            return match.group(0)
        return match.group(1) + table(reference.blocks[name]) + match.group(3)

    page = BLOCK_RE.sub(fill, page)
    problems = ["block `%s` has no items" % name for name in empty]
    problems += ["no `<!-- api: %s -->` block for %s" % (name, reference.blocks[name][0][1])
                 for name in sorted(set(reference.blocks) - used)]
    if problems:
        raise ApiError("docs/sdk-api.md: " + "; ".join(problems))
    return page


def main():
    command = sys.argv[1] if len(sys.argv) == 2 else ""
    if command not in ("install", "write", "check"):
        sys.exit(__doc__)
    try:
        if command == "install":
            install()
            return
        with open(PAGE, encoding="utf-8") as f:
            old = f.read()
        new = generate(old)
        if command == "check" and new != old:
            raise ApiError("docs/sdk-api.md is out of date: run `make docs-api`")
        if command == "write" and new != old:
            with open(PAGE, "w", encoding="utf-8") as f:
                f.write(new)
        print("sdk-api.md: %s" % ("up to date" if new == old else "rewritten"))
    except (ApiError, subprocess.CalledProcessError) as error:
        sys.exit("apidoc: %s" % error)


if __name__ == "__main__":
    main()
