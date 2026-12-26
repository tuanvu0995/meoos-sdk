# {{name}}

A SenOS app, built with the SenOS App SDK. Everything is done with the `senapp` command; it never asks
questions, and every command takes `--json`.

| Do | Command |
|---|---|
| Check the tools | `senapp doctor` |
| Build | `senapp build` |
| Start it in a virtual machine (no window) | `senapp run` |
| See it | `senapp screenshot -o shot.png` |
| Use it | `senapp click X Y`, `senapp type "text"`, `senapp key enter` |
| Read its output (`println!`, panics) | `senapp log` |
| Stop the virtual machine | `senapp stop` |
| Make a signed package | `senapp package` |

Run the commands in this directory. Always `senapp stop` when you are done.

- The app is `src/main.rs`. Its id, name, version and permissions are in `package.conf`.
- The interface is described inside `ui::run`: the closure runs once per event; each widget call draws the
  widget and returns what the user did. State is ordinary local variables.
- Use `sensdk::prelude::*`. The program is `no_std`: `String`, `Vec`, `format!` and `vec!` come from the
  prelude; there is no `std`, no threads and no floating point.
- Use colors from `ui::theme`, never literal colors, so the app follows dark mode and the accent color.
- API reference: `.sdk/docs/sdk-api.md`. Every command: `.sdk/docs/senapp.md`. The manifest:
  `.sdk/docs/package-conf.md`, permissions: <https://github.com/tuanvu0995/SenOS/blob/main/docs/permissions.md>. Overview: `.sdk/docs/sdk.md`. Tutorial:
  `.sdk/docs/sdk-tutorial.md`.
