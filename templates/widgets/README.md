# {{name}}

A to-do list: a toolbar with a text field and buttons, a switch, a list, a status bar and a confirmation dialog. Made with the SenOS App SDK (`senapp new --template widgets`).

This folder is your project: change anything, and publish it under the licence you choose (no licence file is
included). The template code it started from is under the MIT licence (Copyright (c) 2026 Pixalab Team) and may
be used freely.

## Run it

```sh
senapp run                  # build, start SenOS in a virtual machine, start the app
senapp screenshot -o shot.png
senapp log                  # what the app printed
senapp stop
```

`senapp package` makes a signed package (`target/{{id}}.c3pkg`).

## Files

| File | What it is |
|---|---|
| `src/main.rs` | the app |
| `package.conf` | id, name, version, permissions, icon |
| `icon.txt` | the icon, drawn as text |
| `AGENTS.md` | instructions for an AI tool working on this app |
| `.sdk` | a link to the SDK, made by `senapp`; not part of the project |

The API reference and the tutorial are in `.sdk/docs/` (start at `sdk.md`;
`senapp.md`, `package-conf.md`, `permissions.md`, `sdk-api.md`, `sdk-tutorial.md`).
