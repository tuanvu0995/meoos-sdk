# MeoOS App SDK

Everything needed to write apps for [MeoOS](https://github.com/tuanvu0995/MeoOS): the `meoapp` command, the
Rust crate `meosdk`, app templates, and the C library and headers every app links against. MIT licence.

```sh
git clone https://github.com/tuanvu0995/meoos-sdk.git
cd meoos-sdk
export PATH="$PATH:$PWD"
meoapp doctor            # what is installed, and a fix for what is not
meoapp new my-app
cd my-app
meoapp build             # the program
meoapp preview           # its interface in a Mac window (Apple Silicon, prototype)
meoapp package           # a signed .c3pkg; add --arch amd64 for a PC
MEOOS_DIR=~/MeoOS meoapp run     # in MeoOS, in a virtual machine
```

| Without a MeoOS tree | With a MeoOS tree (`MEOOS_DIR`, or this repository as its `sdk/`) |
|---|---|
| `new`, `build`, `preview`, `package`, `doctor` | also `run`, `screenshot`, `click`, `key`, `type`, `log`, `shell`, `status`, `stop` |

Start with [docs/sdk.md](docs/sdk.md) and [docs/sdk-tutorial.md](docs/sdk-tutorial.md). The API reference is
[docs/sdk-api.md](docs/sdk-api.md), every command is in [docs/meoapp.md](docs/meoapp.md).

## Layout

| Path | What it is |
|---|---|
| `meoapp`, `meoapplib/`, `selftest.py` | the command and its test (Python 3, standard library only) |
| `meosdk/` | the crate apps depend on |
| `templates/` | `minimal`, `widgets`, `files`: complete small apps, also the examples |
| `preview/` | what stands in for MeoOS in `meoapp preview` |
| `rust/meokit/` | the toolkit and system bindings; MeoOS's own apps use it too |
| `rust/meovk/`, `tools/venus/meoos.h` | Vulkan for meokit apps and its C layer on glibc; `meoapp` does not build such an app yet (**Planned**) |
| `tools/libdrm/` | how the `libdrm.so.2` that a Vulkan program loads finds the device on MeoOS ([below](#libdrm-for-vulkan)) |
| `user/` | the C library for apps, start-up code, linker script `app.ld` |
| `include/`, `arch/*/abi.h`, `audio/dsp_core.h` | the interface between the system and programs ([docs/versioning.md](docs/versioning.md)) |
| `lib/`, `gui/`, `kernel/` | code built into both the MeoOS kernel and apps (strings, drawing, icons, manifests, package format) |
| `arch/*/user.mk`, `library.mk`, `Makefile` | how programs are compiled; builds `libc3.a` |
| `tools/` | package tool (`c3pkg.py`, `c3sign.py`, `c3icon.py`), interface lock, generators of icons, font, pictures and theme |
| `third_party/` | Monocypher, libdrm and licence texts |

`user/`, `lib/`, `gui/`, `kernel/`, `include/` and `rust/meokit` keep the paths they have in MeoOS, so a change
made there applies here unchanged.

## libdrm for Vulkan

Mesa's Vulkan drivers find the GPU through `libdrm.so.2`. It is libdrm itself (MIT, `third_party/libdrm`,
unmodified) with `tools/libdrm/libdrm.c` answering what the real library reads from `/sys`, which MeoOS does not
have. It is loaded into the app's own process. Build it with a Linux (glibc) compiler:

```sh
tools/libdrm/build.sh libdrm.so.2 $CC
```

## Versions

`main` is where development happens. The SDK follows MeoOS's numbers: each major version gets a branch
`release/<major>` (fixes only, a tag per release such as `v1.0.1`), and app authors use that; none exists yet. The rules and which SDK fits which MeoOS are in
[docs/versioning.md](docs/versioning.md#branches-and-releases).

## What stays in MeoOS

The kernel, drivers, display server and its other headers; the system apps (`rust/c3apps` and their crates); the
C test programs (`user/tests`); the SSH library and its program side (`lib/ssh`, `user/ssh`, `user/libssh.mk`), so an app built with the SDK cannot
use `meokit::ssh`; the Vulkan package (drivers, packaging and test programs);
the sample packages; the tools that build images and test them.

## How MeoOS uses this repository

MeoOS has it as the git submodule `sdk/`. Its build sets `SDK := sdk/`, includes `sdk/arch/<arch>/user.mk` and
`sdk/library.mk`, compiles the kernel with `-Isdk/include` and the shared sources from `sdk/`, and builds its
system apps against `sdk/rust/meokit` and `sdk/user/app.ld`.

## Licence

MIT ([LICENSE](LICENSE)). Third-party files and the MeoOS logo keep their own terms ([NOTICE.md](NOTICE.md)).
