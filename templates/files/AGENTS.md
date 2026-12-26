# {{name}}

A MeoOS app, built with the MeoOS App SDK. Everything is done with the `meoapp` command; it never asks
questions, and every command takes `--json`.

| Do | Command |
|---|---|
| Check the tools | `meoapp doctor` |
| Build | `meoapp build` |
| Start it in a virtual machine (no window) | `meoapp run` |
| See it | `meoapp screenshot -o shot.png` |
| Use it | `meoapp click X Y`, `meoapp type "text"`, `meoapp key enter` |
| Read its output (`println!`, panics) | `meoapp log` |
| Stop the virtual machine | `meoapp stop` |
| Make a signed package | `meoapp package` |

Run the commands in this directory. Always `meoapp stop` when you are done.

- The app is `src/main.rs`. Its id, name, version and permissions are in `package.conf`.
- The interface is described inside `ui::run`: the closure runs once per event; each widget call draws the
  widget and returns what the user did. State is ordinary local variables.
- Use `meosdk::prelude::*`. The program is `no_std`: `String`, `Vec`, `format!` and `vec!` come from the
  prelude; there is no `std`, no threads and no floating point.
- Use colors from `ui::theme`, never literal colors, so the app follows dark mode and the accent color.
- API reference: `.sdk/docs/sdk-api.md`. Every command: `.sdk/docs/meoapp.md`. The manifest:
  `.sdk/docs/package-conf.md`, permissions: <https://github.com/tuanvu0995/MeoOS/blob/main/docs/permissions.md>. Overview: `.sdk/docs/sdk.md`. Tutorial:
  `.sdk/docs/sdk-tutorial.md`.
