# SenOS App SDK

Make an app for SenOS without touching the OS source: create it from a template, build it, run it in a virtual
machine, look at it, click and type into it, read what it prints. One command does all of it: `senapp`.

The SDK is made for people **and for AI agents**: `senapp` never asks a question, every command can answer in
JSON, every error says how to fix it, and an agent can see and operate its own app without a human.

| Page | Content |
|---|---|
| this page | setup, quick start, the files of an app, limits |
| [senapp.md](senapp.md) | every command, working with a running app, JSON answers, exit codes |
| [package-conf.md](package-conf.md) | the app manifest: every key and its rule |
| [permissions.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/permissions.md) | what an app may ask for, and how it is enforced |
| [sdk-tutorial.md](sdk-tutorial.md) | your first app, step by step |
| [sdk-api.md](sdk-api.md) | the `sensdk` crate: everything an app can call |
| [sdk-design.md](sdk-design.md) | why it is built this way, what is planned |
| [apps.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/apps.md), [syscall-design.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/syscall-design.md), [sandbox-design.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/sandbox-design.md) | the system underneath: the app model, programs and system calls, permissions |

Names: the operating system is SenOS. Identifiers that already exist in the code keep the older name `c3os`
(`C3_APPDATA`, the `c3os` ELF note, the `c3os@` shell prompt, `rust/senkit`).

## What is in the SDK

The layout of this repository is in the [README](../README.md#layout). An app author works with the command
`senapp`, the crate `sensdk` and the templates (complete small apps, also the examples to read).

**Licence.** MIT ([LICENSE](../LICENSE)); third-party files and the SenOS logo are listed in
[NOTICE.md](../NOTICE.md). The project `senapp new` creates is yours, under the licence you choose.

## Setup (macOS, Homebrew)

```sh
brew install qemu aarch64-elf-gcc
rustup target add aarch64-unknown-none-softfloat      # rustup from https://rustup.rs
export PATH="$PATH:<this repository>"                  # so that `senapp` is found
senapp doctor                                          # checks all of the above and prints a fix per problem
```

`build`, `preview` and `package` need this repository only. `run`, and the commands that act on a running app,
need the SenOS source tree too: set `SENOS_DIR` to a checkout of it (not needed when this repository is its
`sdk/` submodule). The first `senapp run` builds SenOS once (a few minutes) into `build-sdk/` of that tree
(set `SENAPP_BUILD` to use another directory); after that a build takes seconds.

## Quick start

```sh
senapp new my-app            # creates ./my-app from the template "minimal"
cd my-app
senapp run                   # builds, starts SenOS in QEMU without a window, installs and starts the app
senapp screenshot -o shot.png
senapp click 232 245         # the "Click me" button
senapp log                   # what the app printed: "clicked 1 times"
senapp stop                  # always stop the virtual machine when you are done
```

Edit `src/main.rs`, then `senapp run` again: it replaces the running session. Every command is described in
[senapp.md](senapp.md).

## An app's files

```
my-app/
  package.conf          the manifest: id, name, version, permissions
  Cargo.toml            the package name must be the id; depends on sensdk through .sdk/sensdk
  rust-toolchain.toml
  src/main.rs           the app
  icon.txt              the icon, drawn as text
  README.md             how to run the app; the project is yours, with no licence file
  files/                optional: read-only resources, installed next to the program
  AGENTS.md             instructions for an AI working on this app
  .sdk                  a link to the SDK, created by senapp on every build (not committed)
```

The keys of the manifest are in [package-conf.md](package-conf.md), the permissions it can declare in
[permissions.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/permissions.md).

## Following the system's theme

The user switches between dark and light, and picks an accent color, while apps run. Every window is woken at
once (the event `WIN_EV_THEME`, [gui.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/gui.md)) and widgets follow by themselves. An app that draws with `gfx` takes its colors from `ui::theme` in every frame and keeps none from an
earlier one; `theme::is_dark()` and `theme::accent()` answer where the tokens do not cover a case
([sdk-api.md](sdk-api.md), "theme").

## Limits today

- Target: ARM64 in QEMU only. One screen size, 800x600. The virtual machine has a network card with QEMU's
  user-mode network (outgoing connections work; no port of the guest is reachable from the host).
- Every `run` is a cold boot (about 3 to 5 seconds); installing into a running system is planned with the
  on-device agent ([sdk-design.md](sdk-design.md) section 5).
- `senapp run` installs the program directly, unsigned. `senapp package` makes a signed package, which the
  system installs with `pkg install <file>` ([packages.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/packages.md)); a system installs only packages signed
  with a key it was built with. There is no `senapp` command for installing a package into a session.
- No threads, timers or sound in the API yet, and file modification times are not stable yet ([sdk-api.md](sdk-api.md), "Planned").
- A permission prompt is a window of the system ("Permission", with Allow and Don't Allow): take a screenshot
  to find it; `senapp click` can answer it today. On a system with the
  on-device agent, injected input will not reach such prompts.
- `senapp shell` runs as the user `dev`, not as root; there is no per-app log.

## Testing the SDK itself

```sh
SENOS_DIR=<SenOS> ./selftest.py    # creates, builds and runs every template in QEMU, then checks the failure paths
```
