# SenOS App SDK

Everything needed to write apps for [SenOS](https://github.com/tuanvu0995/SenOS): the `senapp` command, the
Rust crate `sensdk`, app templates, and the C library and headers every app links against. MIT licence.

```sh
git clone git@github.com:tuanvu0995/senos-sdk.git
cd senos-sdk
export PATH="$PATH:$PWD"
senapp doctor            # what is installed, and a fix for what is not
senapp new my-app
cd my-app
senapp build             # the program
senapp preview           # its interface in a Mac window (Apple Silicon, prototype)
senapp package           # a signed .c3pkg
SENOS_DIR=~/SenOS senapp run     # in SenOS, in a virtual machine
```

| Without a SenOS tree | With a SenOS tree (`SENOS_DIR`, or this repository as its `sdk/`) |
|---|---|
| `new`, `build`, `preview`, `package`, `doctor` | also `run`, `screenshot`, `click`, `key`, `type`, `log`, `shell`, `status`, `stop` |

Start with [docs/sdk.md](docs/sdk.md) and [docs/sdk-tutorial.md](docs/sdk-tutorial.md). The API reference is
[docs/sdk-api.md](docs/sdk-api.md), every command is in [docs/senapp.md](docs/senapp.md).

## Layout

| Path | What it is |
|---|---|
| `senapp`, `senapplib/`, `selftest.py` | the command and its test (Python 3, standard library only) |
| `sensdk/` | the crate apps depend on |
| `templates/` | `minimal`, `widgets`, `files`: complete small apps, also the examples |
| `preview/` | what stands in for SenOS in `senapp preview` |
| `rust/senkit/` | the toolkit and system bindings; SenOS's own apps use it too |
| `rust/senvk/`, `tools/venus/senos.h` | Vulkan for senkit apps and its C layer on glibc; `senapp` does not build such an app yet (**Planned**) |
| `tools/venus/libdrm.c`, `tools/anv/libdrm.c` | the `libdrm.so.2` that a Vulkan program loads on SenOS, one for each driver ([below](#libdrm-for-vulkan)) |
| `user/` | the C library for apps, start-up code, linker script `app.ld` |
| `include/`, `arch/*/abi.h`, `audio/dsp_core.h` | the interface between the system and programs ([docs/versioning.md](docs/versioning.md)) |
| `lib/`, `gui/`, `kernel/` | code built into both the SenOS kernel and apps (strings, drawing, icons, manifests, package format) |
| `arch/*/user.mk`, `library.mk`, `Makefile` | how programs are compiled; builds `libc3.a` |
| `tools/` | package tool (`c3pkg.py`, `c3sign.py`), interface lock, generators of icons, font, pictures and theme |
| `third_party/` | Monocypher and licence texts |

`user/`, `lib/`, `gui/`, `kernel/`, `include/` and `rust/senkit` keep the paths they have in SenOS, so a change
made there applies here unchanged.

## libdrm for Vulkan

Mesa's Vulkan drivers find the GPU through `libdrm.so.2`. The real library reads `/sys`, which SenOS does not
have, so SenOS ships a small replacement: `tools/venus/libdrm.c` for the Venus driver (virtio GPU) and
`tools/anv/libdrm.c` for the Intel driver (ANV, not yet run on a real GPU). It is loaded into the app's own
process and is under the MIT licence like the rest of the SDK.

Each file is built on its own, with a Linux (glibc) compiler and the headers of libdrm (MIT, Debian package
`libdrm-dev`), which are not in this repository:

```sh
$CC -O2 -shared -fPIC -I/usr/include/libdrm -Wl,-soname,libdrm.so.2 -o libdrm.so.2 tools/venus/libdrm.c
```

For a cross compiler add `--sysroot=$SYSROOT` and take the headers from `$SYSROOT/usr/include/libdrm`.

## Versions

`main` is where development happens. The SDK follows SenOS's numbers: each major version gets a branch
`release/<major>` (fixes only, a tag per release such as `v1.0.1`), and app authors use that; none exists yet. The rules and which SDK fits which SenOS are in
[docs/versioning.md](docs/versioning.md#branches-and-releases).

## What stays in SenOS

The kernel, drivers, display server and its other headers; the system apps (`rust/c3apps` and their crates); the
C test programs (`user/tests`); the SSH library and its program side (`lib/ssh`, `user/ssh`, `user/libssh.mk`), so an app built with the SDK cannot
use `senkit::ssh`; the Vulkan package (drivers, packaging and test programs);
the sample packages; the tools that build images and test them.

## How SenOS uses this repository

SenOS has it as the git submodule `sdk/`. Its build sets `SDK := sdk/`, includes `sdk/arch/<arch>/user.mk` and
`sdk/library.mk`, compiles the kernel with `-Isdk/include` and the shared sources from `sdk/`, and builds its
system apps against `sdk/rust/senkit` and `sdk/user/app.ld`.

## Licence

MIT ([LICENSE](LICENSE)). Third-party files and the SenOS logo keep their own terms ([NOTICE.md](NOTICE.md)).
