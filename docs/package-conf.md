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
| `icon` | optional. The app's icon, a path relative to `package.conf`: a PNG picture, a binary `.c3icon` or a text file drawn pixel by pixel ([App icon](#app-icon)). It goes into the package; `meoapp run` does not install it |
| `instances` | optional. `single` (the default): starting the running app again brings it forward, with `ui.open_requested()` for the argument. `multiple`: each start is a new instance |
| `accepts` | optional. What other apps may hand to this one: `<open\|add> <MIME type>` entries separated by `,`, at most 32; the type may end in `/*`. Only an installed package receives; MeoOS 0.1.3 or newer ([handoff.md](handoff.md)) |
| `glyph`, `color` | optional. A Start menu glyph name (up to 15 lower-case letters) and a tile color `RRGGBB`; these two will change |

The list is closed: any other key is an error, here and in the package tool. Keys starting with `task.` are
reserved.

`id` is the app's identity: the command that starts it, the folder it is installed in (`/data/apps/<id>/`)
and the name of its data folder. `permissions` lists what the app may ever ask the user for; the keys are in
[permissions.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/permissions.md).

The permission `contacts` needs MeoOS 0.1.3 or newer: an older one does not install a package that declares it
([handoff.md](handoff.md#what-meoos-you-need)).

## App icon

The package tool accepts three kinds of file for `icon` and always writes a format 3 icon (full color, sizes 16,
24, 32, 48 and 96 px) into the package as `icon.c3icon`:

| Source | What it is |
|---|---|
| PNG picture | 8-bit, not interlaced: a square of at least 96x96 px, or a strip of 216x96 px with one drawing for each size, side by side from the left. It is cut to the rounded app tile |
| `.c3icon`, format 3 | used as it is. The layout is described at the top of `tools/c3icon.py` |
| Text file or `.c3icon`, format 2 | the older format of one accent and two colors (the templates' `icon.txt`), converted to format 3. The text form is described at the top of `tools/c3pkg.py` |

An icon can also be made on its own, and then named in `package.conf`:

```
python3 tools/c3pkg.py icon picture.png -o app.c3icon
python3 tools/c3pkg.py icon --glyph glyph.png --colours '#5FB4F7' '#2C6BE0' -o app.c3icon
```

The second form puts a glyph on a tile with a gradient between the two colors. Install the package on a MeoOS
release that knows format 3 icons; an older one refuses it.

The SDK's own drawing code (`lib/appicon.c`, `include/appicon.h`) still reads format 2 only, so an app built
with this SDK that draws another app's icon shows the letter tile for a format 3 icon.
