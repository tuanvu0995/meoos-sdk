# The `meoapp` command

Every command of the [SDK](sdk.md)'s tool, how to work with a running app, the JSON answers and the exit codes.
`meoapp` never asks a question, and every error says how to fix it. Setup and a first app: [sdk.md](sdk.md).

## Commands

Every command accepts `--json` and `--help`. Commands that work on an app take `--app DIR` (default: the
current directory). Commands that work on a running system take `--session NAME` (default: the session of the
app in the current directory, or the only one running). Every command but `new` accepts `--arch arm64|amd64` (default:
`$MEOAPP_ARCH`, else `arm64`); a session belongs to the processor it was started for ([sdk.md](sdk.md#for-a-pc-amd64)).

| Command | Does |
|---|---|
| `meoapp doctor` | checks Python, the SDK, the cross compiler, make, cargo, the Rust target, QEMU, the host compiler, the MeoOS tree and its build |
| `meoapp new DIR [--id ID] [--name NAME] [--template T]` | creates an app; the id defaults to the directory name, the name to the id; templates: `minimal`, `widgets`, `files` |
| `meoapp preview [--dark] [--accent N] [--data DIR] [--shot FILE [--input STEPS]]` | builds the app for the Mac and shows its interface in a Mac window, without MeoOS or QEMU; Command+D switches dark and light; `--shot` writes the first settled picture to a PNG and opens no window. Apple Silicon Macs only; a prototype, see below |
| `meoapp build [--os]` | builds the program (no MeoOS tree needed); `--os` rebuilds MeoOS and its libraries first |
| `meoapp run [--session NAME] [--args "..."] [--keep-disk] [--boot-timeout S]` | builds, starts a virtual machine without a window, logs in, installs the app (and `files/`) into `/data/apps/<id>/`, starts it, waits until it runs |
| `meoapp screenshot [-o FILE.png]` | saves the 800x600 screen as PNG |
| `meoapp click X Y [--button left\|right\|middle] [--double]` | clicks at a screen pixel, counted from the top left corner |
| `meoapp key KEY...` | presses keys one after another: a character, `enter`, `tab`, `esc`, `space`, `backspace`, `delete`, `left`, `right`, `up`, `down`, `home`, `end`, `pageup`, `pagedown`, `f1`-`f12`; with `ctrl+`, `shift+`, `alt+` (`ctrl+s`) |
| `meoapp type "TEXT"` | types text into the focused window (characters of a US keyboard) |
| `meoapp log [--since N] [--wait-for TEXT] [--timeout S]` | the console of the session; with `--wait-for`, waits until TEXT appears |
| `meoapp shell "COMMAND"` | runs one MeoOS shell command as the signed-in user `dev` and returns its output (one line, at most 127 characters) |
| `meoapp status` | is the app running, its memory, the list of processes |
| `meoapp sessions` | all sessions, running or stopped |
| `meoapp stop [--all]` | stops the virtual machine of the session; the console log is kept |
| `meoapp package [-o FILE] [--key FILE] [--pkg-tool PATH]` | builds the app and makes a signed package `target/<id>.c3pkg` (program plus `files/`) with `tools/c3pkg.py`. Without `--key` it signs with a TEST key kept in the build directory, which only a system built with that key accepts. `--pkg-tool` or `MEOAPP_PKG_TOOL` names another package tool |

### Preview

With `--shot`, `--input "click 200 41; type hello; key enter"` gives the app those events first, one step each
time it has settled: the picture shows the result.

`preview` is for looking at the interface only; tests run in MeoOS. The preview stands in for windows, the
mouse and keyboard, light or dark, the accent color, a clipboard of its own and files. `--data DIR` is the folder
that stands in for `/`: the app's data folder is `DIR/data/apps/<id>`, the home folder `DIR/home/preview`; no
permissions are checked. It has no network,
processes, permissions or title bar of MeoOS: an app that calls one of these does not link yet, and
the linker names the missing function. App menus are accepted but not drawn; their shortcuts still work. A window with tabs in its title bar
([ui-guide.md](ui-guide.md#tabs-in-the-title-bar)) draws its tabs below the Mac's title bar: the system's bar is not drawn. Design: [sdk-design.md](sdk-design.md), "Preview on the Mac".

## How to work with a running app

- **A session** is one virtual machine. It is named after the app id. `meoapp run` in the same app replaces
  it; different apps can run side by side in sessions of their own. A fresh disk is used on every run, so the
  app's data folder starts empty; `--keep-disk` keeps the disk of the previous run. Replacing or stopping a
  session first tells the system to write everything to the disk (`sync`) and then ends the virtual machine:
  wait until the app has reported its last save before you do it. In a session the app runs as the ordinary user `dev`, so its data folder is
  `/home/dev/.appdata/<id>`.
- **The console log** (`meoapp log`) holds everything printed on the system console since boot: what the app
  prints with `println!`, a panic message (`[rust] app panicked: ...`), messages of the system and its
  services (`[sandbox] my-app: documents denied`), and the commands `meoapp` itself typed, each followed by a
  line `MEO-DONE-<number>` that it uses to find the end of a command's output. There is no per-app log yet. Use `--since` with the `next` value of the previous
  answer to read only what is new. An offset is valid within one run only: every `run` starts a new log.
  Start the lines your app prints with a word of its own (`my-app: saved`), so that `--wait-for` cannot
  match a command that `meoapp` typed.
- **Do not guess when something has happened: wait for it.** Input is delivered asynchronously and the virtual
  machine can be slow. Let the app print a line when something important happens and use
  `meoapp log --wait-for "that line" --timeout 10` before the next step or screenshot. `click`, `key` and
  `type` return when the events have been sent, not when the app has handled them; where the app prints
  nothing (plain typing), wait a second or two before a screenshot and check the screenshot.
- **`run` returns when the app's process exists**, which is usually a moment before its window is drawn and
  its first lines are printed. Wait for a line the app prints at start if the first screenshot matters.
- **A user is signed in for you.** root has no desktop, so `run` makes an ordinary account `dev` (without a
  password, in the session's own disk only), signs it in on the screen (`session login dev -n`) and becomes it on
  the console (`su dev`), as the OS's own tests do. The app therefore runs with an ordinary user's rights.
- **Finding where to click:** take a screenshot and read the position from it. The screen is 800x600. A new
  window is placed by the system; a 320x200 window of the `minimal` template has its button near (232, 225).
  Take the screenshot in the state you will click in: widgets move when the text above them changes.
- **Keyboard focus:** typing goes to the focused widget. Click a text input first, or let the app call
  `ui.autofocus()` on its first frame (the `widgets` and `files` templates do).
- **If the app ends at once**, `meoapp run` fails with the code `app-not-running`; `meoapp log` shows the reason.
- **Always `meoapp stop`** (or `meoapp stop --all`) at the end. A failed `run` stops its own virtual machine.

## JSON answers

With `--json` a command prints exactly one JSON object on stdout. Output of compilers goes to stderr. Fields
are only ever added, never renamed or removed.

Success: `{"ok": true, "command": "<name>", ...fields below...}`

Failure: `{"ok": false, "command": "<name>", "error": {"code": "<word>", "message": "...", "fix": "..."}}`

| Command | Fields on success |
|---|---|
| `doctor` | `ready` (bool), `checks` (list of `{name, ok, detail, fix}`), `sdk_root`, `build_dir` |
| `new` | `dir`, `id`, `name`, `template`, `files` (list), `next` |
| `build` | `id`, `name`, `version`, `dir`, `arch`, `elf` (path of the program), `size` (bytes), `permissions` (list) |
| `run` | `session`, `app_id`, `app_pid`, `qemu_pid`, `installed` (list of files), `boot_seconds`, `screen` (`[800, 600]`), `log` (path of the console log), `next` |
| `preview` | `id`, `shot` (the PNG's path, or null) |
| `screenshot` | `session`, `file`, `width`, `height` |
| `click` | `session`, `x`, `y`, `button`, `double` |
| `key` | `session`, `keys` (list) |
| `type` | `session`, `typed` (number of characters) |
| `log` | `session`, `text` (from `--since` on), `next` (byte offset for `--since`), `running`; with `--wait-for` also `found` (the text that was waited for) |
| `shell` | `session`, `command_line`, `output` |
| `status` | `session`, `running`, `qemu_pid`, `app_id`, `app_running`, `app_pids`, `app_rss_kb`, `processes` (list of `{pid, rss_kb, system, app_id, exe}`), `uptime_seconds` |
| `sessions` | `sessions` (list of `{name, running, app_id, qemu_pid, started, log}`) |
| `package` | `id`, `version`, `file`, `size`, `arch`, `key`, `test_key` (bool), `public_key`, `summary` (the package tool's line), `note` |
| `stop` | `session`, `was_running`, `stopped`, `log`; with `--all`: `stopped` (list of those objects) |

A `log --wait-for` that times out carries the console text in `error.text` and the offset in `error.next`.

### Error codes

| `error.code` | Meaning | Exit code |
|---|---|---|
| `usage`, `bad-id`, `bad-name`, `bad-template`, `bad-manifest`, `bad-key`, `bad-text`, `bad-position`, `bad-command`, `bad-path`, `bad-session`, `exists`, `no-app` | the command line or the app directory is wrong | 2 |
| `build-failed` | the compiler reported errors (on stderr) | 1 |
| `preview-failed` | the previewed app ended with an error, or without writing its picture | 1 |
| `unsupported-host` | `preview` on a computer other than a Mac with Apple Silicon | 3 |
| `app-not-running`, `package-failed`, `install-failed`, `screenshot-failed`, `sdk-link`, `io` | the operation failed | 1 |
| `missing-tool`, `host-compiler`, `no-meoos`, `abi-mismatch`, `qemu-failed`, `socket-path`, `not-available` | the environment is not ready, or the feature is not in this SDK | 3 |
| `no-session` | no running session, or several and none named | 4 |
| `timeout`, `boot-timeout`, `login-failed` | something did not happen in time | 5 |

## Exit codes

| Code | Meaning |
|---|---|
| 0 | success |
| 1 | the operation failed (compile error, app not running) |
| 2 | wrong usage (bad argument, not an app directory) |
| 3 | the environment is not ready (missing tool; run `meoapp doctor`) |
| 4 | no such session |
| 5 | timeout |
