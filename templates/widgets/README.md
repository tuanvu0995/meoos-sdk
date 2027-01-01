# {{name}}

A to-do list: app menus, a toolbar with a text field and buttons, a switch, a list, a status bar and a confirmation dialog. Made with the MeoOS App SDK (`meoapp new --template widgets`).

This folder is your project: change anything, and publish it under the licence you choose (no licence file is
included). The template code it started from is under the MIT licence (Copyright (c) 2026 Pixalab Team) and may
be used freely.

## Run it

```sh
meoapp run                  # build, start MeoOS in a virtual machine, start the app
meoapp screenshot -o shot.png
meoapp log                  # what the app printed
meoapp stop
```

`meoapp package` makes a signed package (`target/{{id}}.c3pkg`).

## Files

| File | What it is |
|---|---|
| `src/main.rs` | the app |
| `package.conf` | id, name, version, permissions, icon |
| `icon.png` | the icon: 16, 24, 32, 48 and 96 px side by side, 216x96 |
| `AGENTS.md` | instructions for an AI tool working on this app |
| `.sdk` | a link to the SDK, made by `meoapp`; not part of the project |

The API reference and the tutorial are in `.sdk/docs/` (start at `sdk.md`;
`meoapp.md`, `package-conf.md`, `permissions.md`, `sdk-api.md`, `sdk-tutorial.md`).
