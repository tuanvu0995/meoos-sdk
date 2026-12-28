# Versions and the interface between MeoOS and apps

This repository is the one home of that interface: the headers in `include/` and `arch/*/abi.h` that both the
MeoOS kernel and programs compile against. MeoOS has no copy; it compiles with the headers of its `sdk/`
submodule.

## Two numbers

| Number | Where | Raised when |
|---|---|---|
| interface version, `C3_ABI_VERSION` | `include/c3os_abi.h` | a program can depend on a change of an interface header |
| SDK version | `meosdk/Cargo.toml` | with each release; the major number is MeoOS's ([below](#branches-and-releases)) |

`tools/abi.lock` holds the interface version and a hash of every interface header, comments and spacing left out.
`tools/abi-check.py` fails when a header changed and the lock was not renewed. It runs with `make check` here and
in every MeoOS build.

## Branches and releases

**The SDK follows MeoOS's numbers.** MeoOS names a major release with a whole number (MeoOS 1, 2, 3, ...) and a
small update with a patch number (4.0.1, 4.0.2). SDK 1 is the SDK for MeoOS 1.

| Ref | What it holds |
|---|---|
| `main` | development of the next version; changes often and may break `meosdk` |
| `release/<major>`, such as `release/1` | cut from `main` when a major version is finished; fixes only |
| a tag, `v<major>.<minor>.<patch>`, such as `v1.0.0`, `v1.0.1` | the release and each update of it, on its release branch |

No release branch exists yet: `release/1` is cut together with MeoOS 1. Until then use `main`; the crate says
0.1.0 and becomes 1.0.0 on that branch. Once a release branch exists, **app authors use a release branch**, not
`main`.

MeoOS's `sdk/` submodule always pins one commit: a commit of `main` while MeoOS is in development, a commit of the
release branch in a MeoOS release.

### Which SDK fits which MeoOS

An app runs on a MeoOS with the same interface version as the SDK that built it.

| SDK | interface version | MeoOS |
|---|---|---|
| `main` (0.1.0, in development) | 5 | the development tree of MeoOS 1; no release yet |

A new row is added when a release branch is cut.

A new app notes the SDK it was created with in a comment at the top of its `Cargo.toml`. Nothing reads it yet.
**Planned:** `meoapp build` warns when an app was created with another SDK version.

## Changing the interface

1. Edit the header here. Decide whether `C3_ABI_VERSION` goes up.
2. `python3 tools/abi-check.py --update`, then `make check`.
3. Commit here and push.
4. In MeoOS, move the `sdk` submodule to that commit **in the same commit** as the kernel change that needs it.

`meoapp run` refuses a MeoOS tree whose interface version differs from the SDK's (`abi-mismatch`).

**One addition is ahead of the number.** Hand-off and the `contacts` permission ([handoff.md](handoff.md)) were
taken over from MeoOS without the changes between interface 5 and theirs, so `C3_ABI_VERSION` stays 5. They need
MeoOS 0.1.3 (interface 13). The next full sync of the headers sets the number to MeoOS's.

## Not covered by the lock

Some declarations in `rust/meokit` mirror headers that stay in MeoOS (`vfs.h`, `kernel.h`, `clock.h`,
`users.h`, `c3os.h`). The lock does not see a change of those; whoever changes one of these headers in MeoOS
changes the mirror here.
