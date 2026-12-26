# Versions and the interface between SenOS and apps

This repository is the one home of that interface: the headers in `include/` and `arch/*/abi.h` that both the
SenOS kernel and programs compile against. SenOS has no copy; it compiles with the headers of its `sdk/`
submodule.

## Two numbers

| Number | Where | Raised when |
|---|---|---|
| interface version, `C3_ABI_VERSION` | `include/c3os_abi.h` | a program can depend on a change of an interface header |
| SDK version | `sensdk/Cargo.toml` | with each release; the major number is SenOS's ([below](#branches-and-releases)) |

`tools/abi.lock` holds the interface version and a hash of every interface header, comments and spacing left out.
`tools/abi-check.py` fails when a header changed and the lock was not renewed. It runs with `make check` here and
in every SenOS build.

## Branches and releases

**The SDK follows SenOS's numbers.** SenOS names a major release with a whole number (SenOS 1, 2, 3, ...) and a
small update with a patch number (4.0.1, 4.0.2). SDK 1 is the SDK for SenOS 1.

| Ref | What it holds |
|---|---|
| `main` | development of the next version; changes often and may break `sensdk` |
| `release/<major>`, such as `release/1` | cut from `main` when a major version is finished; fixes only |
| a tag, `v<major>.<minor>.<patch>`, such as `v1.0.0`, `v1.0.1` | the release and each update of it, on its release branch |

No release branch exists yet: `release/1` is cut together with SenOS 1. Until then use `main`; the crate says
0.1.0 and becomes 1.0.0 on that branch. Once a release branch exists, **app authors use a release branch**, not
`main`.

SenOS's `sdk/` submodule always pins one commit: a commit of `main` while SenOS is in development, a commit of the
release branch in a SenOS release.

### Which SDK fits which SenOS

An app runs on a SenOS with the same interface version as the SDK that built it.

| SDK | interface version | SenOS |
|---|---|---|
| `main` (0.1.0, in development) | 1 | the development tree of SenOS 1; no release yet |

A new row is added when a release branch is cut.

A new app notes the SDK it was created with in a comment at the top of its `Cargo.toml`. Nothing reads it yet.
**Planned:** `senapp build` warns when an app was created with another SDK version.

## Changing the interface

1. Edit the header here. Decide whether `C3_ABI_VERSION` goes up.
2. `python3 tools/abi-check.py --update`, then `make check`.
3. Commit here and push.
4. In SenOS, move the `sdk` submodule to that commit **in the same commit** as the kernel change that needs it.

`senapp run` refuses a SenOS tree whose interface version differs from the SDK's (`abi-mismatch`).

## Not covered by the lock

Some declarations in `rust/senkit` mirror headers that stay in SenOS (`vfs.h`, `kernel.h`, `clock.h`,
`users.h`, `c3os.h`). The lock does not see a change of those; whoever changes one of these headers in SenOS
changes the mirror here.
