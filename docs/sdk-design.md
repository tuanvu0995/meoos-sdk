# App SDK: design

Status: the command, the crate, three templates and the docs are **built and tested in QEMU** (sections 2-4).
Packaging and the on-device agent are **Planned**. This page is the plan and the record of decisions; the
user-facing pages are [sdk.md](sdk.md), [senapp.md](senapp.md), [package-conf.md](package-conf.md),
[permissions.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/permissions.md), [sdk-api.md](sdk-api.md) and [sdk-tutorial.md](sdk-tutorial.md).

**Names.** The operating system's name is SenOS. What this branch introduces uses that name: the command
`senapp`, its library `senapplib`, the crate `sensdk`. Each name is defined once (`PRODUCT`, `TOOL`, `CRATE` in
`sdk/senapplib/__init__.py`; the crate name in `sdk/sensdk/Cargo.toml`; templates use the placeholders
`{{id}}` and `{{name}}` only). Identifiers that exist in the OS keep `c3os` until the repository is renamed
as a whole: `C3_APPDATA`, the note `c3os`, `.c3pkg`, `rust/senkit`, `c3os.elf`.

Goal: a person or an AI makes a c3os app **without touching the OS source**: create it from a template, build
it, run it in QEMU, look at it, click and type into it, read its output, package it. Everything is driven by
one command-line tool, `senapp`, that never asks a question and can answer in JSON.

SDK apps are separate ELF programs that use system calls ([syscall-design.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/syscall-design.md)). Nothing here works on a tree where apps are linked into
the kernel.

## 1. Layout

The SDK is a repository of its own, which SenOS uses as its `sdk/` git submodule; the layout and what stays in
SenOS are in the [README](../README.md). Where this page says `sdk/senapp...`, `user/` or `rust/senkit`, it
means the same path in this repository without `sdk/`; other paths (`kernel/`, `gui/compositor.c`, `tools/`
scripts not listed in the README) are in SenOS.

## 2. The `senapp` command

Python 3, standard library only, as every host tool in this repository (`coding-style.md` section 6). Reasons:
no build step, nothing to install, present on every development machine, and the same language as
`tools/c3pkg.py`, which `senapp package` calls. It must run on Python 3.9.

### 2.1 Rules that make it usable by an AI

1. **Never interactive.** No prompt, no pager, no editor. Every input is a flag or an argument with a default.
2. **`--json` on every command.** One JSON object on stdout, nothing else on stdout. Without `--json` the same
   facts are printed as short text. Progress and tool output (cargo, make) go to stderr.
3. **Stable output shape.** Every JSON answer has `"ok"` and `"command"`; a failure has `"error"`:
   `{"ok": false, "command": "build", "error": {"code": "toolchain", "message": "...", "fix": "..."}}`.
   Fields are only ever added. The shape of each command is listed in `senapp.md`.
4. **Errors say how to fix them.** `fix` is a command to run or one sentence, for example
   `rustup target add aarch64-unknown-none-softfloat`.
5. **Documented exit codes**: `0` ok, `1` the operation failed (build error, app not running), `2` wrong usage,
   `3` the environment is not ready (missing tool, OS image not built), `4` no such session, `5` timeout.
6. **No QEMU is left behind.** A failed `run` stops the QEMU it started. `stop` always ends with the process
   gone (asks QEMU to quit, then kills that process id). A session knows only the process it started.
7. **`--help` on the tool and on every command**, with an example.

### 2.2 Commands

| Command | Does | State |
|---|---|---|
| `senapp doctor` | checks cross compiler, cargo and Rust target, QEMU, Python, the OS build; prints a fix per problem | built |
| `senapp new <dir> [--id ID] [--name NAME] [--template minimal\|widgets\|files]` | creates an app from a template | built |
| `senapp build [--app DIR]` | builds the app's ELF for the c3os target; builds the OS libraries first if they are missing | built |
| `senapp run [--app DIR] [--session NAME] [--args "..."]` | builds, starts QEMU without a window, logs in, installs and starts the app; returns the session | built |
| `senapp screenshot [-o FILE.png]` | saves the screen as PNG | built |
| `senapp click X Y [--button left\|right] [--double]` | pointer click in screen pixels (800x600) | built |
| `senapp key NAME...` | key presses: `enter`, `tab`, `esc`, `ctrl+s`, `a` ... | built |
| `senapp type "text"` | types text | built |
| `senapp log [--since N] [--wait-for TEXT] [--timeout S]` | the console output of the session (the app's `println!`, panics, kernel messages) | built |
| `senapp shell "command"` | runs one c3os shell command and returns what it printed (`cat /proc/procs`) | built |
| `senapp status` / `senapp sessions` | is the session and the app alive; list sessions | built |
| `senapp stop [--session NAME\|--all]` | stops the QEMU of the session | built |
| `senapp package [--app DIR] [-o FILE] [--key FILE] [--pkg-tool PATH]` | signed `.c3pkg` through the stable command line of `tools/c3pkg.py` (docs/packages.md, "Stable CLI") | built |
| `senapp install` (into a running system, no restart) | | **Planned**: needs the agent (section 5) |

Commands that act on a running system take `--session NAME` (default: the app id, or the only session).

### 2.3 How `run` works today

1. `build`.
2. A session directory `<build>/sessions/<name>/` gets a fresh, sparse disk image, formatted with the OS's
   file system by the host tool `senfs` (`mkfs --create`, compiled from `senfs/` on first use). The program is
   copied to `/data/apps/<id>/app.elf` on it (`put --parents`), so the app is an *installed* app with its real
   identity, not a system app. On a kept disk the app's folder is emptied first.
   Before a session's machine is ended, `sync` is typed on its console: ending it is a power cut, and a closed
   file reaches the disk only a few seconds later.
3. QEMU starts detached with `-display none`, its console on a Unix socket with a log file, and QMP on a
   second Unix socket. **No TCP port is opened.** The process id is recorded in the session.
4. The tool waits for `login:`, logs in as root, makes an ordinary account `dev`, signs it in on the screen
   and becomes it (root has no desktop), starts the app by its id, and waits until it appears in `/proc/procs`.

`screenshot` is QMP `screendump` (PPM) converted to PNG by 30 lines of Python; `click`, `key` and `type` are
QMP `input-send-event`; `log` reads the console log file; `shell` types on the console socket.

QEMU also sends everything the guest prints to the client of the console socket. The tool reads and discards
that copy for as long as it is connected (`Console` in `sdk/senapplib/target.py`). A client that does not read
fills the socket's buffer, a few hundred bytes of single-byte writes on Linux, and QEMU then blocks with the
whole guest: the shell seems to hang and, once the client goes away, the kernel reports that a task has kept
a core for 3 s. Any new tool that connects to a guest console has to read it. Test: `tools/senapp-console-test.py`.

Every start of `run` is a cold boot (3 to 5 seconds measured on a busy machine). Installing into a running
system waits for the agent.

**Logs.** A process's descriptors 0, 1 and 2 are always the terminal of the task that started it, and a
starter cannot pass others yet, so `senapp log` returns the whole console: the app's output, panics, kernel
messages and the commands the tool typed. The process layer plans a start structure with inherited
descriptors; `QemuTarget.start_app` and `QemuTarget.log` are the two functions that change then.

### 2.4 App manifest: `package.conf`

One file describes the app, the same file and format `tools/c3pkg.py` already reads on branch `packages`
(`key = value` lines), with one more key:

```
id = my-app                 # [a-z0-9-]{1,31}; the command name and the folder under /data/apps
name = My App
version = 1.0.0
permissions = documents, clipboard      # keys from the sandbox design; empty or absent = none
glyph = counter             # optional Start menu glyph
color = 2e9e6b              # optional tile color
```

`senapp build` turns `permissions` into the request mask (environment variable `SENSDK_PERMISSIONS`) and the
crate's `app!` macro puts it into the ELF note that the loader reads: `PT_NOTE`, name `c3os`, type 1, in the
input section `.note.c3os` that `user/app.ld` keeps (the loader looks only at program headers, and only at
the first 1056 bytes of the segment; [syscall-design.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/syscall-design.md), "Programs"). The payload is the
16-byte `struct sbx_manifest`; the crate does not repeat its layout but uses `senkit::sandbox::Note`. The package tool ignores the `permissions` key: the note in the signed program is the
only source of permissions. The app author writes them once, in the manifest. The sandbox on this base enforces
them ([sandbox-design.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/sandbox-design.md)).

The id rule is one function, `project.check_id`: `[a-z0-9][a-z0-9-]{0,30}`, not the name of a system app
(checked against the built system image), not starting with `dev-`, `file-` or `sen-` (reserved for
development builds, loose programs and packages of the OS vendor). Dots are not allowed. This is final for processes, sandbox and packages.

### 2.5 An app's files

```
my-app/
  package.conf      manifest
  Cargo.toml        depends on sensdk through the path `.sdk/sdk/sensdk`
  rust-toolchain.toml
  src/main.rs
  files/            optional read-only resources, packaged with the app
  AGENTS.md         how to build, run and test this app with senapp; where the API reference is
  .gitignore        target/, .sdk
```

`.sdk` is a link to the SDK root (the OS source tree today) that `senapp` creates and refreshes on every build,
so an app's sources contain no path of the machine they were created on and editors resolve the crate. It
points at the root, not at `sdk/`, because cargo resolves `..` in paths without following links. Templates carry no licence
file: the author chooses.

### 2.6 Structure of the tool, and the seam for an MCP server

`senapplib/` separates *what is done* from *how it is asked for*:

| Module | Content |
|---|---|
| `errors.py` | `C3Error(code, message, fix, exit_code)` |
| `env.py` | finding the SDK, the build directory, tools; `doctor` |
| `project.py` | `package.conf`, templates, `new` |
| `build.py` | OS libraries, cargo, the manifest mask |
| `session.py` | session directory, QEMU start and stop |
| `target.py` | **the transport interface**: `install`, `boot`, `start_app`, `shell`, `log`, `screenshot`, `click`, `keys`, `type_text` |
| `qmp.py`, `png.py` | the QEMU transport's helpers |
| `ops.py` | one function per command, returning the command's answer as a dict |
| `cli.py` | argparse, text and JSON output, exit codes; calls `ops.py` and nothing else |

Every operation is a function that takes plain values and returns a dict (the JSON answer) or raises
`C3Error`. A later MCP server is a second front end beside `cli.py` that exposes the same functions as tools.
**Not built**: a CLI serves every agent that can run a command; MCP is added when one that cannot needs it.

`target.py` hides how the running system is reached. Today there is one transport (QEMU: QMP plus console).
The agent of section 5 becomes the second, chosen with `--target`; commands and JSON stay the same.

## 3. The crate: `sensdk`

`sdk/sensdk` is a small `no_std` crate with one dependency, `rust/senkit` (by path; the system apps in `rust/c3apps` use it the same way). It **re-exports** the
toolkit and bindings under stable names and adds only what an app outside the OS tree needs. The toolkit is
not copied: `ui.rs` stays owned by the toolkit and apps work.

| `sensdk::` | Comes from | Content |
|---|---|---|
| `app!`, `println!`, `prelude` | new, thin | entry point with the manifest note; printing; the usual imports |
| `ui` | `senkit::ui` | `run`, `Ui`, widgets, `Menu`, `theme` (colors and metrics of the design system) |
| `gfx` | `senkit::gfx` | `Surface`, colors, fonts: custom drawing |
| `fs` | `senkit::fs` | files and folders, path helpers |
| `app` | new | `data_dir()` (`C3_APPDATA`), `home_dir()` (`HOME`), `exit` |
| `settings` | `senkit::settings` (reading and the documented setters only) | system settings |
| `clipboard` | `senkit::sys` | `get`, `set` |
| `time` | `senkit::sys` + libc3 | `now_ms`, `sleep_ms`, wall-clock time |
| `process` | `senkit::sys` | `launch` |

Also re-exported since the base has them: `net` (`TcpStream`, `UdpSocket`, `resolve`), `notify`, `random`,
`permission` (`status`, `request` from `senkit::sandbox`), `alarm` and `tz`. Only what the kernel provides is
exposed.
**Planned**, documented as such and not stubbed: file times, HTTPS, threads, IPC.

**Stability.** The version of `sensdk` follows SenOS's numbers ([versioning.md](versioning.md)). What `sensdk` re-exports is the public API;
`senkit` items it does not re-export are internal and may change. Before SDK 1 a change
may break source compatibility, and the change is listed in `sdk-api.md`. The binary contract under the crate
is the system-call interface, which is the kernel's to keep stable.

Because system apps and SDK apps share `senkit`, an SDK app looks like a system app by default (theme tokens,
metrics, dark mode, accent). `docs/design-system.md` does not exist on any branch yet; when it does, `sdk.md`
links to it.

## 4. Templates, examples, documentation

| Item | Content | State |
|---|---|---|
| template `minimal` | a window, a label, a button | built |
| template `widgets` | inputs, list, tabs, dialog, menu bar | built |
| template `files` | reads and writes a file in its data folder | built |
| `sdk/selftest.py` | every template created, built, run, driven and stopped through `senapp --json`; failure paths | built |
| `docs/sdk.md` | overview, setup, quick start, limits | built |
| `docs/senapp.md` | every command with its JSON shape and exit codes | built |
| `docs/package-conf.md`, `docs/permissions.md` | the app manifest and the permissions | built |
| `docs/sdk-api.md` + rustdoc on every public item | API reference | built |
| `docs/sdk-tutorial.md` | "your first app" | built |

Acceptance test: a fresh AI session that is given only `sdk/` and the three docs builds a working app and
proves it with a screenshot.

## 5. On-device agent (**Planned**, design for review)

Requirement: something runs inside the system from boot so that a development tool (Claude Code through
`senapp`) can connect and work: install, start and stop an app, read its log, take a screenshot, send input,
copy files, run a command.

**Decision (2026-12-24): in release builds the agent is an optional, installable package**, separate from
the SSH server package. A machine without it runs no agent code and has no agent port. The virtual machines
`senapp` makes for development include it, started at boot and already paired with the tool's key, so there
one can connect right after boot. The agent does not ride on SSH: it works whether or not the SSH server
package is installed. (An SSH client is separate work, outside the SDK.)

History of the decision, same day, UTC: 06:42 on by default for users; 07:45 the SSH server becomes optional
and installable; 07:46 the agent and the SSH server are separate; 07:59 the agent is an optional package
(the owner's "ok" to that recommendation, as read by the project's coordination; to be corrected here if
that reading is wrong).

### The agent: `devd`

An ordinary program (a process, Rust, built on the OS's app library), not kernel code, run as a service for
the signed-in user by the service manager (branch `services`, `docs/services-design.md`). Working name `devd`.

Options for its channel. All crypto primitives named here exist in the tree already (Monocypher in
`third_party/monocypher`: X25519, Ed25519, ChaCha20-Poly1305, BLAKE2b; SHA-256 in `lib/`); none is invented.

| Option | For | Against, and the review it needs |
|---|---|---|
| **A. The SSH wire protocol on the agent's own port, through the shared SSH library** that the network maintainers are extracting from the server (crypto, key exchange, encrypted packet transport with strict KEX and size limits, host and user keys, authentication helpers; no session, shell or pty code) | no new protocol; the code already went through the SSH review and is shared with the SSH client and the SSH server package, so one review serves three users; **the host side is the stock `ssh` program, so `senapp` stays standard-library Python with no crypto of its own**; channels give a log stream beside commands | larger than a purpose-built handshake; depends on that library being finished; the library and the agent's request handling still need the independent review and fuzzing named in the SSH review |
| B. A purpose-built handshake (Noise `IK` over X25519, ChaCha20-Poly1305, BLAKE2b) and our own frames | about 200 lines on the device | a second secure transport to review and maintain; the host needs X25519 and an AEAD, which Python's standard library lacks |
| C. TLS | standard | no TLS server in the tree (branch `https` has a client only); client certificates to manage |
| D. A QEMU-only channel | no network | useless on a real machine |

**Chosen: A** (proposed; open to the network maintainers' security review). The agent links the library; it
does **not** need the SSH server package, and a machine can have either, both or neither. The agent is not
an SSH server in the usual sense: it offers **no shell, no pseudo-terminal, no password login, no
forwarding, no scp**, only its fixed set of commands, reached through **one subsystem, `sen-dev`**, which is
the single entry point where the `session_uid`, `session_state` and `sbx_remote_allowed` checks sit. It has
its own listener, its own port and its **own list of paired keys**, separate from the SSH server's
`authorized_keys`: removing a paired computer never touches SSH logins, and the reverse.

**The library, as drafted** (design in `docs/ssh-client-design.md` on `arm64-network`; not built, may change;
its final header is the authority). `lib/ssh/` in C with one public header `include/ssh.h`: no allocation, no
shell, pty, password or file access; everything through callbacks; it takes a connected socket descriptor.
A program links `lib/ssh/*.c`, Monocypher and `lib/sha256.c` and supplies `ssh_port_send`, `ssh_port_recv`,
`ssh_port_ms`, `ssh_port_sleep`, `ssh_port_random`. Nothing from `net/sshd*` is needed.

The agent's flow with it:

1. accept a connection (accepting, the peer's address and the cap on unauthenticated connections stay in
   the agent's own listener);
2. fill `struct ssh_transport` (descriptor, role `SSH_SERVER`, host key) and `ssh_handshake(t)`;
3. `ssh_auth_serve(t, ops, ctx, cfg, user)` with `ops->password = NULL` and `ops->pubkey(ctx, user, key[32])`
   looking the key up in the pairing list;
4. `ssh_conn_init(c, t, conn_ops, ctx, window)`, then loop on `ssh_conn_poll(c, wait)`;
5. `struct ssh_conn_ops`: `open`, `request(c, ch, type, args)` (accept only the `sen-dev` subsystem, refuse
   everything else), `data`, `eof`, `closed`; output with `ssh_chan_write`, `ssh_chan_consumed` (flow
   control), `ssh_chan_eof`, `ssh_chan_exit_status`, `ssh_chan_close`. Four channels per connection.

Pairing uses `ssh_key_fingerprint(pk, out)` (`SHA256:...`), `ssh_key_parse_line`, `ssh_key_in_text`; lockout
uses `ssh_lockout_remaining`, `ssh_lockout_fail`, `ssh_lockout_clear`.

Algorithms: `curve25519-sha256` with strict key exchange **required**; `ssh-ed25519` only, for host and user
keys; `chacha20-poly1305@openssh.com`; no compression; no RSA, ECDSA or AES. The multi-channel layer with flow
control is new and the least proven part of the library.

Consequences:

- **`devd` is Rust that links a C library.** The rules allow that with a reason, a pinned version, a size
  figure and a third-party note. Reason: the transport is security code that must exist once, reviewed once,
  for the SSH client, the SSH server package and the agent; a second implementation in Rust would double the
  review. It is the project's own code in the same repository, so "pinned" means the same commit, and the
  third-party part is Monocypher, already noted. Size: to be measured when it builds; expected in the order
  of the in-kernel server's transport and crypto today (a few tens of KB with Monocypher).
- **Host side.** `senapp` makes an Ed25519 key without a passphrase for pairing (`ssh-keygen -t ed25519 -N ""`,
  kept in the build directory). `senapp doctor` must check that the installed OpenSSH client offers strict
  key exchange and `chacha20-poly1305@openssh.com`, with a fix: strict key exchange arrived in **OpenSSH 9.6**
  (released 2023-12-18; its release notes introduce the "strict KEX" extension against the Terrapin attack,
  enabled when both sides support it), so older clients cannot connect.

On a real device `senapp shell` (a root shell today, through QEMU's console) then needs the SSH server
package; without it the command fails and says so.

| Question | Answer |
|---|---|
| Where it ships | an optional package in release builds; part of the development images `senapp` makes. Installed, it listens only once the machine has a signed-in account with a password, on the local network only, and acts on nothing from a computer that has not been paired on the device |
| What listens | one TCP port, local network only by default (connections from other networks are refused) |
| Authentication and encryption | SSH transport from the shared library. Public key only: the paired Ed25519 keys of computers, and a host key of the device that `senapp` pins at pairing and checks on every connection |
| Listening | no socket until a computer is paired or a pairing request is being answered; `devd` takes the listening socket as a descriptor |
| Pairing | key only, never a password. `senapp connect <host>` presents the computer's public key; the device shows a one-time prompt with the key's fingerprint (`senapp` prints the same one to compare) and Allow / Don't Allow; Allow stores the key for **the signed-in user who answered**. The prompt is a trusted window: injected input cannot answer it. Unanswered prompts expire, and repeated requests from one address are limited |
| Whose rights | the paired user's, never more. Files with that user's rights; apps started run under their own identity and sandbox |
| Development images | `senapp` writes its public key into the disk image it creates before the first boot, so there the port is open from boot and "boot and connect at once" needs no step. QEMU forwards the port to `127.0.0.1` only (53900-53999) |
| User control | System Settings > "Remote development": the paired computers with a remove button and an off switch (setting `privacy.remote_dev`, which the sandbox also checks) |
| Idle cost | one process asleep in `accept` (or with no socket at all while no account has a password); no polling. Estimated under 100 KB of memory while idle (its stack, a small heap, page tables) |
| Protocol | `exec`-style requests with an exit status and binary-safe, unbounded stdin and stdout; at least two channels at once on one connection (the log stream beside commands). Fixed commands: `hello`, `put` (file from stdin), `get`, `install`, `start`, `stop`, `ps`, `log` (stream), `run` (a program, with the user's rights), `screenshot` (PNG or PPM on stdout), `input`. `senapp` keeps one `ssh` connection per session open (control socket) and sends every command over it |

The agent is new attack surface on every machine that has it, so it carries the gate the SSH review set:
**an independent review and fuzzing of the packet parser and of the agent's request handling before any
package of `devd` is offered to users**; until then it exists in development images only.

### Rules

1. Nothing is acted on before authentication: until a paired key has authenticated, only the library's
   transport and the pairing request are handled.
2. No key and no code ships in any image. Only the disk images `senapp` creates get the developer's key.
3. The agent acts as the paired user, with that user's rights. No root exception.
4. **The graphical session is touched only by its owner, and only while it is unlocked.** `screenshot` and
   `input` work only when the paired user's uid equals `session_uid()` and `session_state() ==
   SESSION_ACTIVE`; they are refused at the lock and login screens. Nothing the agent offers can unlock, log
   in, or start a graphical app without the password. Files, logs and a development install work while locked.
5. Each of the two calls asks the sandbox first: `sbx_remote_allowed(uid, SBX_SCREEN or SBX_INPUT)`.
6. A development build is never a system app: it is installed into the user's home (`~/.apps/<id>/app.elf`),
   gets the identity `dev-<id>` and runs sandboxed like any installed app, default deny, first-use prompts,
   no grants from the agent. Signed packages go through `pkg install` and its rules, unchanged.
7. Pairing requests and failed handshakes are rate limited per address.

Security requirements (from the reviewer of the SSH code); each is a **must**:

- The host key is made only from the seeded random generator; `devd` refuses to start while it is not seeded.
- The pairing list and the host key are readable by their owner only; owner and mode are checked at start.
- A pairing window has a short timeout and accepts exactly one key.
- Unauthenticated connections are capped and addresses that fail are locked out (the library's mechanisms).
- Commands are matched as exact strings or by a strict parser, never passed through a shell.
- The listener is bound to the local network at the socket level, not only refused by policy afterwards.

Stated limit, carried over from `docs/ssh-security.md`: this is a home-grown SSH implementation read by one
reviewer, and the agent is a second network-facing endpoint on it.

Input injection and remote screenshots have **one entry point each in the display server**, owned by its
maintainers (planned branch `input-injected-flag`; system-call wrappers follow after `processes` merges).
`devd` calls these and nothing else:

- `int win_inject(const struct win_inject *ev)`: types POINTER (absolute screen pixels), BUTTON, KEY (evdev
  codes), SCROLL. Errors: NODISPLAY -1, DENIED -2, FULL -3, BAD -4. An event dropped by policy (a trusted
  window such as a permission prompt or password field, a session that is not active, a system action)
  returns success and is counted in the monotonic `win_inject_dropped()`. `senapp` reads the counter before
  and after a command and reports "N injected events were dropped by policy". Delivered events carry
  `WIN_EV_INJECTED` (0x80) in `win_event.mods`; the sender cannot clear it. **Input injection must not exist
  on the device before permission prompts drop injected events.**
- `win_screenshot(dst, dst_pitch, dst_w, dst_h, flags)` with `WIN_SHOT_REMOTE`: the composed frame with trusted windows blanked;
  while the session is locked, the lock shield only.

Session facts come from `include/session.h` (branch `login`): `session_state()` = `SESSION_NONE` 0 / `ACTIVE` 1
/ `LOCKED` 2, `session_uid()`, `session_user(struct user *out)`, `session_subscribe(fn, arg)` (listeners run
under the display server's lock and must not block).

For reference, the path of a real event on `processes` today: `drivers/vinput.c` `vinput_poll()` (virtio
keyboard and tablet, Linux evdev codes) -> the display server task in `gui/compositor.c`: `handle()` ->
`pointer_move()` / `pointer_button()` / `key_event()` -> `push_event(win, struct win_event)` into the focused
or hit window's queue -> the app's `C3_win_wait` system call (`sys_win_wait` in `proc/sys_c3.c`, up to 32
events per call) -> `win_wait()` in `user/lib/win.c` -> the frame loop of `ui::run` in `rust/senkit/src/ui.rs`,
which turns each event into one call of the app's closure.

### What it needs from each owner

| Owner | Needs |
|---|---|
| network | the shared SSH library, linkable into a process, with server-side transport, public-key authentication, several channels and `exec` requests; socket system calls for processes (`socket`, `bind`, `listen`, `accept`, `recv`, `send`) and the peer's address (for "local network only"); a seeded random generator before the host key is made |
| services | running `devd` as a per-user service: start at sign-in, restart on failure, stop at sign-out and when `privacy.remote_dev` is off |
| processes | starting a program as a given user with given descriptors 0/1/2 (per-app log); running an ELF from `~/.apps/<id>/` with the identity `dev-<id>`; a way for a system program to act with a user's rights |
| display server | `win_inject()`, `win_inject_dropped()`, `win_screenshot(dst, dst_pitch, dst_w, dst_h, WIN_SHOT_REMOTE)` and their system calls |
| login | `session_uid()`, `session_state()`, `session_user()`, `session_subscribe()` |
| sandbox | `bool sbx_remote_allowed(int uid, int what)`, setting `privacy.remote_dev`; rules for `dev-<id>` |
| packages, sandbox | vendor-signed packages and restricted permissions, see "How the package gets its abilities" below; `pkg` calls for signed installs |
| settings | the "Remote development" pane: paired computers with their fingerprints, remove, off switch |

Size estimate: `devd` itself about 500 lines of Rust over the shared library (commands 300, pairing and key
store 150, start-up 50); the library is shared with the SSH client and server package, so its size is paid
once by whichever of the three is present. The Settings pane about 100 lines. On the host about 200 lines of
Python in `target.py`, no crypto and no dependency: it runs `ssh`.

### How the package gets its abilities (decided 2026-12-24; design only, nothing built)

**First-party** apps are signed by SenOS; **third-party** apps are everything made by others, which includes
every app made with this SDK. The system tells the two apart by the package origin (system, first party,
third party), set from the verified signature. Only first-party packages may ask for
the restricted permissions, and they still run in the sandbox; a third-party app can never get them.

- **Signer classes.** Each trusted public key in the image has a class: *system* (the OS vendor) or
  *third-party*. The installer records the signer in `/data/apps/<id>/pkg.info` (root only) and offers
  `pkg_signer_is_system(id)`. A vendor-signed package still installs under `/data/apps/<id>`; nothing is
  written to the read-only system. Only vendor-signed packages may carry `service.*` entries and ids with the
  reserved prefix `sen-`; the agent's id would be `sen-devd`. An upgrade may not change the signer class.
- **Keys.** Development images trust test keys of both classes. A release image trusts only the vendor's
  system key, whose private half never enters the repository; a test key must never count as the vendor key
  in a release build. Who holds the release key is the owner's decision and is not settled.
- **Vendor-signed is not "system app".** There is a small set of *restricted permissions* that no prompt and
  no Settings switch can give an ordinary app: `input` (`SBX_INPUT`, 7), `screen` (`SBX_SCREEN`, 6) and `dev-install` (`SBX_DEV_INSTALL`, 16; added by the sandbox maintainers, the owner
  was not asked about this one specifically). A first-party package holds one only if the installer verified
  the vendor signature **and** the user allows it. Names from `include/sandbox.h`; the origin of a process is
  `app_origin_of(p)` (`include/app_origin.h`). Today the loader gives a program run by its path the identity
  `file-<hash>`; `dev-<id>` for development installs arrives with the agent. A process has one only if its manifest declares it **and** the
  installer verified the vendor key **and** the loader copied that fact into `struct proc` (a flag such as
  `is_vendor`), never from anything the app supplies. `win_inject_allowed()` checks the restricted
  permission, not `is_system`.
- **For the agent** `privacy.remote_dev` and pairing still apply on top. In everything else it is an ordinary
  sandboxed app: files denied by default, its own data folder, no trusted windows.
- **Development installs** go through the packages install call behind the restricted install permission, with
  the `dev-` id prefix.

### Phases

1. (now) `senapp` over QMP and the console; no agent.
2. `devd` with `hello`, `put`, `install`, `start`, `stop`, `ps`, `log`, `exec` in development images, once
   network and processes are in one tree; `senapp --target dev://host:port`; QMP stays for screen and input.
3. `screenshot` and `input` through the display server's entry points; pairing and the Settings pane.
4. Review and fuzzing; then the package for users; real machines.

### In `senapp`

`senapp build`, `run` and `package` refuse a `package.conf` whose `permissions` names a first-party-only
permission: error code `bad-manifest`, exit code 2, with the fix "remove it". The names are one tuple,
`FIRST_PARTY_PERMISSIONS`, beside `PERMISSIONS` and `MANIFEST_KEYS` in `sdk/senapplib/project.py`.

### A standalone bundle (**proposal**, nothing built)

Today an app author needs the whole OS source tree, a cross compiler and a few minutes to build the OS. A
bundle would let them build and run apps with rustup and QEMU alone.

| In the bundle | Size today | For |
|---|---|---|
| `senapp`, `senapplib/`, templates, `docs/sdk*.md` and the pages they link to | about 0.3 MB | the tool |
| `rust/senkit/` and `sdk/sensdk/` as source | 504 kB + 40 kB | cargo compiles them into each app |
| `user/libc3.a` and `user/app.ld` | 351 kB + 1 kB | linking |
| `target.json` (new): Rust target, link flags, screen size, QEMU machine | under 1 kB | replaces reading `arch.mk`, `soc.mk` and the values copied from them |
| OS image `c3os.elf`, stripped | 2.5 MB (1.3 MB compressed); 6.4 MB unstripped | `senapp run` |
| `senfs`, one per host platform (today compiled on first use from `senfs/`, LGPL-2.1-or-later) | about 150 kB each | formatting the disk image and putting the app on it |
| `c3pkg.py` and `c3sign.py` | small | `senapp package` |

About 4 MB unpacked for one host platform, under 2 MB compressed (estimate from the figures above). Not in it:
the C cross compiler and `make` (no longer needed), rustup with the target, and QEMU, which the user installs
and `senapp doctor` checks.

- **How `run` gets an OS image:** the bundle carries the image that matches its `libc3.a` and `senkit`, so the
  three cannot drift apart. A bundle has one version; `senapp --version` names the OS commit it was made from.
  A later option is a download by version with a pinned hash; it saves nothing while the image is 1.3 MB.
- **How it is made:** one script, `make sdk-bundle`, run on the OS tree after a clean build; its test is
  `selftest.py` run from the unpacked bundle with the OS tree out of reach.
- **In the tool:** `env.py` looks for `target.json` beside itself; with it, nothing is built from source and a
  missing file is an error, not a build. The app's `.sdk` link points at the bundle, which therefore keeps the
  `sdk/` and `rust/` layout.
- **Not tested:** booting the stripped image.

Open before it can be published:

1. The image contains third-party code whose notices must travel with it (the licence of SenOS itself is
   settled: [licensing.md](https://github.com/tuanvu0995/SenOS/blob/main/docs/licensing.md)).
2. `pkg install` in the bundle's virtual machine: an image trusts only the keys compiled into it, so it would
   have to trust a published test key. That is acceptable only for a development image that says so, or
   packages are tested by building the OS from source.
3. Which host platforms: macOS on Apple Silicon is the only one tried.

## Preview on the Mac: `senapp preview` (**prototype**)

Built: `--dark`, `--accent`, `--shot`, `--data` and file calls, windows, mouse, keyboard, resize, clipboard: the
`minimal`, `widgets` and `files` templates run. `--input` steps (`click`, `type`, `key`) go through the same view
methods as a Mac's events; a person's mouse and keyboard in an open window have not been tried. Not built:
`--system`, `--light` (light is the default), `--size`, the "not available" stubs, the check of the two function
lists. Compared with a
screenshot from the system (the `minimal` template, light): every pixel inside the window is the same; the
system draws its window border and rounded corners over the outermost pixels of the content. Use: [senapp.md](senapp.md), "Preview".

**Open idea, later: system apps** (`--system`). The toolkit and the system apps declare 225 system calls; the
preview stands in for 63. It would take "not available" stubs for the other 162, building the system apps' crate
and its local crates (some with C code) for macOS, which is untried, and stand-in data for each app. Try one app
first.

Goal: look at an app's interface in an ordinary Mac window, with the same pixels, without building the OS or
starting QEMU. For looking only: merge tests keep running in the system.

```
senapp preview [--app DIR | --system NAME] [--dark | --light] [--accent N] [--size WxH]
               [--data DIR] [--shot FILE]
```

`--shot` renders the first settled frame into a PNG and exits, without a click. In the window: mouse, keyboard,
resize; a key switches dark and light.

### Where the seam is

`senkit` reaches the system only through the C interface of the app library (`user/lib`, about 200 functions;
no assembly, no fixed address). The preview provides those functions for the Mac. **The seam is that C
interface: nothing inside `senkit` changes, and apps do not change.** Checked on the Mac with `cargo check`:
`senkit` and `sensdk` compile for `aarch64-apple-darwin` as they are, and `gui/gfx.c`, the font data and the
icons compile with the flags of user programs.

| Part | In the preview |
|---|---|
| drawing, fonts, icons, app icons | the real sources (`gui/gfx.c`, `gui/gfx_fontdata.c`, `gui/icons12.c`, `gui/appicons.c`, `lib/appicon.c`): same pixels |
| windows and events (`win_*`) | an AppKit window (Objective-C, part of macOS; no third-party dependency) that shows the app's buffer, one app pixel per point, and turns mouse, keys, resize and close into `struct win_event` |
| settings (`setting_*`, dark, accent) | a text file in the stand-in folder, set by the flags |
| files (`vfs_*`) | the stand-in folder (`--data`, a temporary one by default); paths cannot leave it |
| time, random, time zone table | the Mac's clock and generator; the table the OS build makes |
| clipboard, notifications | kept in the process; a notification is printed in the terminal |
| network, processes, permissions, alarms, accounts, power, SSH, sessions | **"not available"**: the call fails as it can fail on the system. Nothing is imitated |

One program is one app and one window. Not there: the window frame and title bar of the system (the Mac draws
its own), the top bar and the app's menus, other apps, the sandbox, speed.

The app is built for the Mac with rustup's own toolchain as the same `no_std` program (`aarch64-apple-darwin`,
installed already) and linked with `libpreview.a`. Every function `senkit` declares must be there; a check
compares the two lists and names a missing one, so that a new system call shows up as a clear error.

### Files and owners

| File | Owner | Change |
|---|---|---|
| `sdk/preview/` (new): window, stand-in services, "not available" | SDK | about 250 lines of Objective-C, 500 of C |
| `sdk/senapplib/preview.py`, `cli.py` | SDK | the command, about 100 lines |
| `sdk/sensdk/src/lib.rs` | SDK | the manifest's `link_section` only when building for the system (Mach-O refuses the name) |
| `rust/senkit/src/sandbox.rs` | **toolkit** | the same one line in `app_manifest!`. Needed only to preview system apps that declare a manifest; not for the first prototype |
| `Makefile` | build | none; `senapp` sets what the launcher's build needs (`C3_APPS_RS`) |

### Steps

1. `hellogui`, and its picture compared pixel by pixel (inside the window) with a screenshot from the system.
2. Settings (`prefs`), which shows where "not available" looks wrong.
3. SDK apps and their data folder.

Limits: Apple Silicon Macs only; a picture that looks right here has not been tested.

## 6. What depends on what is not in this tree yet

| Need | Where | Until then |
|---|---|---|
| per-app log | a start structure with descriptors 0/1/2 (process maintainers) | `senapp log` is the whole console |
| file times | the file system module gives no dates | listed as Planned in `sdk-api.md` |
| newer toolkit declared stable | toolkit maintainers | `sdk-api.md` marks what is stable |
| the agent (`devd`) | the shared SSH library (`user/libssh.mk` builds `$(BUILD)/user/libssh.a` on `arm64-network`, not built yet; the agent links that archive before `libc3.a`, with `include/ssh.h`, no second copy; its lockout functions take `now`), and the pieces of section 5 | QMP transport |

Processes, the sandbox with app origins and restricted permissions, the network card, socket calls,
notifications and `HOME` are in the base now. `PERMISSIONS` and `FIRST_PARTY_PERMISSIONS` in
`sdk/senapplib/project.py` were checked against `enum sbx_perm` in `include/sandbox.h` and the key table in
`kernel/sandbox_core.c` (17 keys, bits 0-16; restricted: `screen`, `input`, `dev-install`).

## 7. Out of scope

- Apps in C or other languages (the C library for apps exists; the SDK documents Rust only).
- An IDE, a debugger, hot reload, a GUI designer.
- An app store, downloads, a repository.
- A prebuilt SDK bundle that works without the OS source tree (the layout allows it; **Planned**).
- amd64 (the tool takes the target from the OS build; nothing is tested there).
- An MCP server (section 2.6).

## 8. Answers of the owners, and what is still open

| Question | Answer |
|---|---|
| Section name of the manifest note | `.note.c3os`; the loader reads `PT_NOTE` name `c3os` type 1 (processes, sandbox) |
| Dots in app ids | no: `[a-z0-9-]{1,31}` (processes, sandbox, packages) |
| `permissions` in `package.conf` | accepted; the package tool ignores it (packages) |
| Stable parts of the toolkit | section 3 (toolkit) |
| Per-app log | not possible today; a start structure with inherited descriptors is planned (processes) |
| Session and lock rules for the agent | section 5, rules 4-6 (login, sandbox) |

Open:

1. Who holds the key that signs first-party packages for a release.
2. The security review of the shared SSH library as the agent uses it.
3. The final layout of the manifest note once the sandbox adds folder classes.
4. A `senapp` command that installs a package into a session (today: a disk image and `pkg install`).
5. This branch rebases whenever `processes` does; its files are only under `sdk/` and `docs/sdk*.md`, one
   block of lines in `docs/README.md`.
