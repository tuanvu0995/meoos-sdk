# The app manifest: `package.conf`

Every app made with the [SDK](sdk.md) has a `package.conf` in its folder. It gives the app its identity and
lists what it may ask for. `meoapp` and the package tool read it.

```
# one "key = value" per line; a comment is a line of its own
id = my-app
name = My App
version = 0.1.0
permissions = documents, clipboard
instances = single
```

| Key | Rule |
|---|---|
| `id` | required. `a-z`, `0-9` and `-`, 1 to 31 characters, not starting with `-`; not `dev-...`, `file-...` or `meo-...` (reserved for the system); not the name of a system app or shell command |
| `name` | required. At most 31 bytes of UTF-8, without `=` |
| `version` | required. `1`, `1.2` or `1.2.3`, each part 0-1023, not all zero |
| `permissions` | optional. Comma separated keys from the table in [permissions.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/permissions.md); empty or absent means none |
| `icon` | optional. The app's icon, a path relative to `package.conf`: a text file drawn pixel by pixel or a binary `.c3icon` (the format is described at the top of `tools/c3pkg.py`; `rust/pkg-samples/hello-pkg/icon.txt` is an example). It goes into the package; `meoapp run` does not install it |
| `instances` | optional. `single` (the default): starting the running app again brings it forward, with `ui.open_requested()` for the argument. `multiple`: each start is a new instance |
| `glyph`, `color` | optional. A Start menu glyph name (up to 15 lower-case letters) and a tile color `RRGGBB`; these two will change |

The list is closed: any other key is an error, here and in the package tool. Keys starting with `task.` are
reserved.

`id` is the app's identity: the command that starts it, the folder it is installed in (`/data/apps/<id>/`)
and the name of its data folder. `permissions` lists what the app may ever ask the user for; the keys are in
[permissions.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/permissions.md).
