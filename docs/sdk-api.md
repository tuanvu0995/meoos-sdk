# `meosdk` API reference

Everything an app can call, by module. The crate is `meosdk/` (version 0.1.0). Start with
[sdk-tutorial.md](sdk-tutorial.md) if you have not written an app yet.

The tables of items are generated from the `///` comments of the source: change the comment, then run
`make docs-api` ([docs-site.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/docs-site.md#the-sdk-reference)). The rest of the page is written by hand.

Rules that hold everywhere:

- The program is `#![no_std]` with `alloc`. There is no `std`, no threads and **no floating point** (`f32`,
  `f64`): use integers.
- `use meosdk::prelude::*;` brings `String`, `ToString`, `Vec`, `vec!`, `format!`, `println!`, the modules
  `ui app fs gfx net notify random permission alarm tz clipboard process settings theme time`, and `Ui`, `Menu`, `ListItem`, `ListEvent`, `Icon`, `FILL`.
- Functions that can fail return `Result` or `Option`. Do not `unwrap()` anything that depends on files or on
  what the user typed.
- A panic ends only the app; the message appears on the console (`meoapp log`).
- Sizes and positions are pixels (`i32`). Colors are `u32` as `0xAARRGGBB`.

Apps made with this SDK are **third-party** apps. There is no API here for capturing the screen or sending
input to other apps, and there will not be one: those permissions (`screen`, `input`) belong to
first-party apps signed by MeoOS ([permissions.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/permissions.md#first-party-and-third-party-apps)).

Stability: **stable** items keep their names and meaning within one major version of `meosdk` unless this page announces a
change (before SDK 1 this may still happen often). Items marked **unstable** work today and may change with the toolkit; avoid them in apps you want to
keep building. Items under **Planned** do not exist yet.

## Entry point and manifest

```rust
#![no_std]
#![no_main]
use meosdk::prelude::*;

fn main(args: Vec<String>) {        // args[0] is the program's name
    ui::run("Title", 320, 200, |ui| { /* widgets */ });
}

meosdk::app!(main);                 // once, at the end of src/main.rs
```

<!-- api: entry -->
| Item | Meaning |
|---|---|
| `meosdk::app!(...)` | Makes `fn main(args: Vec<String>)` the entry point of the program and stores the app's manifest in it. Use it once, at the end of `src/main.rs`: `meosdk::app!(main);`<br>`args[0]` is the program's name. Returning from `main` ends the app with exit code 0. |
| `println!(...)` | Prints a line to the terminal the app was started from (`meoapp log` shows it). Same syntax as `std`'s. |
<!-- /api -->

## `ui`: windows and widgets (stable)

<!-- api: ui:run -->
| Item | Meaning |
|---|---|
| `ui::run(title: &str, w: i32, h: i32, f: impl FnMut(&mut Ui)) -> bool` | Opens a window and runs the app until the window is closed; `false` at once if there is no display. `f` builds and draws the whole interface, and your own local variables are the state. It is called once per event (pointer move, click, key, scroll), and without one only when the app asked for a frame or the settings changed. It may run twice for one event, so do not count its runs or rely on how often it runs. |
<!-- /api -->

Things to know:

- Do slow work (large files) outside the closure or in small steps: the window does not redraw while the
  closure runs.
- Widgets with memory (`text_input`, `list`, `text_area`) are recognised by their **order** in the closure.
  Keep that order the same from call to call; put widgets that come and go after the others.

### Layout

Widgets are placed from the top. The window's padding is `ui::theme::PAD_X` and `PAD_Y`, the gap between
stacked controls `ui::theme::GAP`.

<!-- api: ui:layout -->
| Item | Meaning |
|---|---|
| `ui::Rect { x: i32, y: i32, w: i32, h: i32 }` | A rectangle in window pixels, as `Ui::place` returns it. |
| `rect.contains(px: i32, py: i32) -> bool` | Is the point inside the rectangle? |
| `ui::FILL: i32 = -1` | Use as the height of `list` or `text_area` to take all the height that is left. |
| `ui.width_available() -> i32` | The width that is left, in pixels. |
| `ui.height_available() -> i32` | The height that is left, in pixels. |
| `ui.reserve_bottom(px: i32)` | Keeps `px` pixels free at the bottom (`ui::theme::STATUS_BAR_H` for a `status_bar`). Call it first. |
| `ui.place(w: i32, h: i32) -> Rect` | Reserves a rectangle of that size for your own drawing (see `canvas`) and moves the layout on. |
| `ui.row(f: impl FnOnce(&mut Ui))` | Puts the widgets created inside `f` side by side, in a row as high as a control. |
| `ui.row_h(min_h: i32, f: impl FnOnce(&mut Ui))` | Like `row`, with a height of at least `min_h` pixels. A `text_input` takes the width that the row's other widgets leave free; inputs of one row share it. |
| `ui.spacer(px: i32)` | Empty space of `px` pixels. |
| `ui.separator()` | A horizontal line. |
| `ui.columns(left_w: i32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui))` | Two columns side by side: `left` in `left_w` pixels, `right` in the rest. |
| `ui.card(h: i32, f: impl FnOnce(&mut Ui))` | A flat outlined box of height `h`; `f` lays out the widgets inside. |
<!-- /api -->

### Text

<!-- api: ui:text -->
| Item | Meaning |
|---|---|
| `ui.label(text: &str)` | Normal text. |
| `ui.muted(text: &str)` | Small gray text. |
| `ui.bold(text: &str)` | Bold text. |
| `ui.title(text: &str)` | A large heading: bold body text. |
| `ui.colored(text: &str, color: Color)` | Normal text in a color from `ui::theme`, so that it stays readable on the background. |
| `ui.heading(text: &str)` | A section heading. |
| `ui.paragraph(text: &str)` | Normal text wrapped to the width, drawn dim. For content (a message, a document); the system's own interface has no explanatory text. |
<!-- /api -->

### Controls

All label and text arguments of widgets are `&str`.

<!-- api: ui:controls -->
| Item | Meaning |
|---|---|
| `ui::Icon::{None, Folder, File, Text, App, Package, System, Up, Key, Video, Code, Pdf, DocumentsFolder, DownloadsFolder, PicturesFolder, MusicFolder, VideosFolder, Back, Forward, Parent, ViewOptions, Close, Picture, Archive, Music, ListView, GridView, Bin, NewFolder, Down}` | The small picture of a list row or an icon button. Row tiles (16 px, colored): `Folder` to `Up`, `Key`, `Picture`, `Archive`, `Music` and `Bin`. Line glyphs (10 px, in the text color) for icon buttons: the others.<br>`Video`: Kinds of files and the usual folders, drawn as their picture (`art_name`).<br>`Down`: With `Up`, the two buttons that move a row in a list; also the arrow to the next match. |
| `ui::ListItem { icon: Icon, text: String, detail: String }` | One row of `list`: an icon (`Icon::{None, Folder, File, Text, App, Up}`), a text and a detail shown small at the right (`""` for none). |
| `ui::ListItem::new(icon: Icon, text: &str, detail: &str) -> ListItem` | A row from an icon, a text and a detail. |
| `ui::ListEvent::{None, Select(usize), Open(usize)}` | What the user did with a `list` in this call. |
| `ui::TableEvent::{None, Select(usize), Header(usize), Open(usize), Menu(Option<usize>), Key(Key), Char(char)}` | What the user did with a table in this call: `Select(row)`, `Header(column)`, and the others as their names say.<br>`Open`: Double-click or Enter on a row.<br>`Menu`: Right click (on a row, or on empty space): show a context menu.<br>`Key`: A key the table does not handle itself was pressed while it had the focus.<br>`Char`: A character was typed while the table had the focus. |
| `ui.toolbar(f: impl FnOnce(&mut Ui))` | The strip of buttons and fields under the title bar. One text input stretches over all the width that is left, so put it last in the toolbar. |
| `ui.button(label: &str) -> bool` | A button, `true` only in the one call in which it was clicked: act on it right there. Outside a row it is as wide as its label, on a line of its own. A click on an enabled button leaves the keyboard with the focused text input; a click on an empty part of the window takes the focus away. |
| `ui.primary_button(label: &str) -> bool` | The button of the main action, one per window or dialog at most; `true` when clicked. |
| `ui.primary_button_enabled(label: &str, enabled: bool) -> bool` | `primary_button` that is gray and inactive while `enabled` is false. |
| `ui.button_enabled(label: &str, enabled: bool) -> bool` | `button` that is gray and inactive while `enabled` is false. |
| `ui.tool_button(label: &str) -> bool` | A button of a `toolbar`; `true` when clicked. |
| `ui.tool_button_enabled(label: &str, enabled: bool) -> bool` | `tool_button` that is inactive while `enabled` is false. |
| `ui.tool_sep()` | A divider between groups of buttons in a `toolbar`. |
| `ui.checkbox(label: &str, value: &mut bool) -> bool` | A check box with its label; `true` when it changed. A click on the label counts. |
| `ui.table(cols: &[(&str, i32, bool)], rows: &[Vec<String>], selected: &mut Option<usize>, sort_col: Option<usize>, height: i32) -> TableEvent` | A table with column headers. A column is (title, width, right-aligned); `sort_col` marks a header. |
| `ui.toggle(label: &str, value: &mut bool) -> bool` | A switch at the right edge with its label at the left; `true` when it changed. |
| `ui.progress(fraction_percent: i32)` | A progress bar; `fraction_percent` is 0 to 100. |
| `ui.status_bar(text: &str)` | A bar along the bottom of the window. Call it after `reserve_bottom(ui::theme::STATUS_BAR_H)`. |
| `ui.text_input(text: &mut String) -> (bool, bool)` | A single-line text field with selection, Ctrl+A/C/X/V and the mouse; returns (changed, submitted with Enter). It takes all the width that is left, so in a row put it last, or give it a line of its own and put the buttons in the next row. Widgets with memory (`text_input`, `list`, `text_area`) are recognised by their order in the closure: keep it the same from call to call, and put widgets that come and go after the others. |
| `ui.password_input(text: &mut String) -> (bool, bool)` | A text field for secrets: shows dots, cannot be copied or cut from, bypasses input methods, has no undo. `text` is given room for `editor::PASSWORD_MAX` bytes once and never reallocated, and bytes that are no longer part of it are zeroed. Erase it with `password_wipe` when it has been used; keep it in an `editor::SecretText` to have it erased when it is dropped. |
| `ui.list(items: &[ListItem], selected: &mut Option<usize>, height: i32) -> ListEvent` | A scrolling list of `height` pixels or `FILL`. `Select(i)`: clicked, or moved to with the keys; `Open(i)`: double click or Enter. It takes all the width that is left. |
| `ui.text_area(ed: &mut Editor, height: i32) -> bool` | A multi-line editor over `ed`, of `height` pixels or `FILL`: selection, clipboard, undo and redo, word and document movement with Ctrl, scrolling. `true` when the text changed. It takes all the width that is left. |
| `ui.dialog(title: &str, message: &str, buttons: &[&str]) -> Option<usize>` | A message box over the window; returns the index of the pressed button, if one was. The last button confirms: it has the focus when the dialog opens, so Enter presses it; Esc presses the first (Cancel). Call it last in the closure and only while it should show; the widgets under it get no input meanwhile. |
| `ui.dialog_danger(title: &str, message: &str, buttons: &[&str]) -> Option<usize>` | `dialog` for a confirmation that destroys something: the confirming button is red and the focus starts on Cancel. |
| `ui.prompt(title: &str, message: &str, text: &mut String, ok_label: &str) -> Option<bool>` | A dialog with a text field. Returns Some(true) for OK / Enter (with `text` edited in place), Some(false) for Cancel / Esc. |
| `ui.popup_menu(x: i32, y: i32, items: &[&str]) -> Option<Option<usize>>` | A context menu at (x, y) inside the window (where the right click happened). An item that starts with '-' is a separator, one that starts with '!' is disabled, one that starts with '#' is a heading. '+' marks a checked item and '=' one that could be checked; a menu with either keeps a slot for the check mark in front of every label. Returns None while it is open, `Some(None)` when dismissed (click elsewhere, Esc) and `Some(Some(i))` when item `i` was chosen. Call it last in the frame while it should show. |
<!-- /api -->

`Editor` (`meosdk::editor::Editor`) for `text_area` is the next section.

### Window

<!-- api: ui:window -->
| Item | Meaning |
|---|---|
| `ui::Menu` | One menu of an app, built as `Menu::new("File").item("Save", "Ctrl+S").sep().item("Close", "Ctrl+W")` (see `Ui::menubar`). The system takes 7 menus, "File", "Window" and "Help" included, and 20 lines in one menu, separators included ([ui-guide.md](ui-guide.md), section 8). |
| `ui::Menu::new(title: &str) -> Menu` | An empty menu. |
| `menu.item(label: &str, shortcut: &str) -> Menu` | Adds an item. `shortcut`, such as "Ctrl+S", is shown in the menu and also chooses the item. |
| `menu.item_hint(label: &str, shortcut: &str) -> Menu` | An item whose shortcut is only displayed (a widget handles the keys itself, e.g. Copy/Paste). |
| `menu.check(label: &str, shortcut: &str, on: bool) -> Menu` | Adds an item with a check mark in front of it while `on`. |
| `menu.enabled(on: bool) -> Menu` | Says whether the item added last can be chosen; one that cannot is dimmed and its shortcut does nothing. |
| `menu.sep() -> Menu` | Adds a divider. |
| `ui::MOD_SHIFT: u8 = 1` | The Shift bit of `Key::mods`. |
| `ui::MOD_CTRL: u8 = 2` | The Control bit of `Key::mods`. |
| `ui::MOD_ALT: u8 = 4` | The Alt bit of `Key::mods`. |
| `ui::MOD_LEADER: u8 = 8` | The Leader key, the system's own modifier. With a printable key `MOD_CTRL` is set too, so a `MOD_CTRL` shortcut answers to Leader without asking for this bit. |
| `ui::key::{BACKSPACE, TAB, ENTER, ESC, DELETE, LEFT, RIGHT, UP, DOWN, HOME, END, PGUP, PGDN, INSERT, PASTE, F1}` | Special keys (values above 0xFF; a printable key is the ASCII code of its unshifted character). |
| `ui::Key { code: u32, mods: u8 }` | A key press, as `Ui::key_pressed` returns it (`ui::Key`). |
| `ui::CloseReason::{Close, SignOut, Shutdown, Restart}` | Why the window was asked to close (`WIN_CLOSE_*`). The system sets it; an app cannot.<br>`Close`: The window only: its close button, or `Ui::request_close`.<br>`SignOut`: The user is logging out.<br>`Shutdown`: The machine is being switched off.<br>`Restart`: The machine is restarting. |
| `ui.menubar(app: &str, menus: &[Menu])` | Declares the app's menus (`Menu` says what the system takes); `app` names the app and is not shown. Call it first in the closure, every time: it only talks to the system when the menus change. |
| `ui.menu_item(path: &str) -> bool` | True when the menu item `path` ("Menu/Item", for example "File/Save") was chosen or its shortcut pressed. |
| `ui.no_capture(on: bool)` | Call in every frame that draws something secret outside a password field (which does it on its own): the window is kept out of thumbnails from before this frame reaches the screen, and until a frame without the secret has been shown. |
| `ui.close()` | Closes the window after this call of the closure: `run` returns. |
| `ui.intercept_close(on: bool)` | With `true` the close button no longer closes the window: the app decides (see `close_requested`). |
| `ui.close_requested() -> bool` | True for one call after the window was asked to close while `intercept_close` is on, by its close button or by the system logging out, shutting down or restarting: ask about unsaved changes, then call `close`. |
| `ui.open_requested() -> Option<String>` | `Some(argument)` when the app was started again while it runs, usually with a file. Read it every call. Not for apps with `instances = multiple`. |
| `ui.open_requested_path() -> Option<String>` | Like `open_requested`, for an argument that names a file: a relative path is joined to the caller's directory. |
| `ui.set_document(path: &str)` | For `instances = multiple`: the file this window shows (`""` for none). Starting the app with that file again raises this window. |
| `ui.close_reason() -> CloseReason` | Why the close was asked for, in the call where `close_requested` is true: `Close`, `SignOut`, `Shutdown` or `Restart`. |
| `ui.hold_close(text: &str)` | Says what keeps the window open ("notes.txt is not saved"): shown beside the app's name when the user is asked whether to log out, shut down or restart anyway. At most 95 bytes, without control characters; `""` clears it, and so does the user's "Cancel". It holds nothing back by itself: do not call `close`. |
| `ui.set_title(title: &str)` | Changes the window title. |
| `ui.canvas() -> &mut Surface` | Direct access to the pixels of the window, for drawing your own widget in a rectangle from `place`. |
| `ui.autofocus()` | The next `text_input`, `list` or `text_area` gets the keyboard. Call it once, in the first call of the closure. |
| `ui.set_fullscreen(on: bool) -> bool` | Make the window cover the whole screen, or give it back its frame and size. The new size arrives like every other. False when the system refuses: entering needs a real key press or click in this window within the last second (`win_set_fullscreen` in win.h). The system also ends full screen by itself; ask `is_fullscreen` rather than remember. |
| `ui.is_fullscreen() -> bool` | Whether the window covers the screen now. |
| `ui.hide_pointer()` | Hide the pointer until it moves next. Only a full screen window can. |
| `ui.pointer_lock(on: bool) -> bool` | Lock the pointer to the window, for a game that turns its view with the mouse: the pointer is hidden and stays, and `raw_motion` says how far the mouse moved. The same rule as `set_fullscreen`: false unless a real key press or click reached the window within the last second. The system ends it by itself (focus loss, Esc, the Super key, a prompt, the lock screen); ask `pointer_locked` rather than remember. |
| `ui.pointer_locked() -> bool` | The pointer is locked to the window (`pointer_lock`). |
| `ui.raw_motion() -> (i32, i32)` | How far the mouse moved in this frame while the pointer is locked, in its own counts (not scaled). |
| `ui.ctrl_key(letter: char) -> bool` | Was Ctrl+`letter` pressed in this call? |
| `ui.key_pressed() -> Option<Key>` | The key of this call: `code` is a Unicode character or one of `ui::key::{ENTER, TAB, ESC, BACKSPACE, DELETE, LEFT, RIGHT, UP, DOWN, HOME, END, PGUP, PGDN}`; `mods` has `ui::MOD_SHIFT`, `ui::MOD_CTRL`, `ui::MOD_ALT`, `ui::MOD_LEADER`. |
<!-- /api -->

### Colors and metrics: `ui::theme`

An app uses theme tokens, never color literals, so it follows dark mode and the accent color by itself.

| Token | Use |
|---|---|
| `theme::bg()` | window background |
| `theme::surface()` | background of inputs, lists, cards (today the same as `bg()`) |
| `theme::line()` | borders and separators |
| `theme::text2()` | secondary text |
| `theme::accent()` | the system accent color |
| `theme::fg()`, `theme::on_accent()`, `theme::danger()`, `theme::green()` | main text, text on the accent color, error red, success green. **Unstable names**: the new theme calls them `text`, `on_color` and named hues |
| `theme::PAD_X`, `PAD_Y`, `ROW_GAP`, `GAP`, `CTRL_H`, `RADIUS` | spacing constants, in pixels: window padding, gap between controls side by side, gap between stacked controls, height of a control, corner radius |
| `theme::is_dark() -> bool` | dark mode is on |

The values of the tokens and the look of the widgets belong to the system and change with it.

### Unstable parts of `ui`

Whatever this page does not list: for example `tabs`, `graph`, `swatches`, `sidebar`, `tile`, `push_right`,
`id_skip`, `clicked_right`, `draw_icon`, the field `Ui::now`, and everything about focus beyond `autofocus`.
They are reachable because the whole toolkit is re-exported; they are not part of the SDK's promise.

### Tabs in the title bar (experimental)

| Item | What it does |
|---|---|
| `ui::run_with_title_tabs(title, w, h, f) -> bool` | `ui::run` for a window with tabs in its title bar; `h` is the height below the bar. |
| `ui.title_tabs(&mut TitleTabs, &[Tab], active) -> TabsEvent` | Shows the tabs; call it first in every frame. |
| `ui.title_tabs_with(.., draw)` | The same with a function of the app that draws one tab from a `TabLook`. |

Rules and an example: [ui-guide.md](ui-guide.md#tabs-in-the-title-bar). The interface may still change.

## `theme`: dark or light, and the accent color (stable)

<!-- api: theme -->
| Item | Meaning |
|---|---|
| `theme::is_dark() -> bool` | Is the system in dark mode? Current at every call, inside `ui::run` or not. |
| `theme::accent() -> u32` | The accent color, as `0xAARRGGBB`: what selections and default buttons are drawn in. Current at every call. |
<!-- /api -->

Both are current at every call and need no permission. The user can change them while the app runs: **widgets of
the toolkit follow by themselves**, and `ui::run` calls the closure again at once. An app that keeps something
of its own that depends on the theme (a picture, a cached drawing) compares `theme::is_dark()` and
`theme::accent()` with what it used last, in the closure. An app that
draws with `gfx` takes its colors from `ui::theme` in every frame and keeps none from an earlier one:

```rust
let r = ui.place(200, 40);
let fill = ui::theme::surface();             // read now, not once at start
ui.canvas().fill(r.x, r.y, r.w, r.h, fill);
let picture = if theme::is_dark() { &NIGHT } else { &DAY };
```

## `editor`: the text of a `text_area` (stable)

<!-- api: editor -->
| Item | Meaning |
|---|---|
| `editor::Editor { text: String, dirty: bool, colors: bool }` | The text and editing state of `Ui::text_area`. `dirty` is set when the user changes the text; clear it yourself after saving.<br>`colors`: Draw the language's colors (indentation, brackets and comments work without). |
| `editor::Editor::new() -> Editor` | An empty editor. |
| `editor::Editor::with_text(t: &str) -> Editor` | An editor that starts with this text. |
| `editor.set_text(t: &str)` | Replaces the text. |
| `editor.line_col() -> (usize, usize)` | (line, column) of the cursor, counting from 1. |
| `editor.line_count() -> usize` | The number of lines. |
<!-- /api -->

The rest of the `editor` module is **unstable**.

## `gfx`: drawing your own widget (stable)

```rust
let r = ui.place(200, 80);
let c = ui.canvas();                         // &mut gfx::Surface
c.rrect(r.x, r.y, r.w, r.h, 8, ui::theme::surface());
c.text(gfx::Font::Bold, r.x + 12, r.y + 12, "Hello", ui::theme::accent());
```

<!-- api: gfx -->
| Item | Meaning |
|---|---|
| `gfx::Surface { w: c_int, h: c_int }` | The pixels of a window, as `Ui::canvas` returns them. Colors are `0xAARRGGBB`.<br>`w`: The size in logical pixels: what every drawing call and every layout uses. At 100 % it is the real one. |
| `gfx::rgb(r: u8, g: u8, b: u8) -> Color` | An opaque color, for one that must not follow the theme, such as in a chart. |
| `gfx::rgba(r: u8, g: u8, b: u8, a: u8) -> Color` | A color with alpha, for one that must not follow the theme. |
| `gfx::Font::{Body, Bold, Small, Large, SemiBold}` | A font of the system.<br>`SemiBold`: The small face's cell in a heavier weight. Name it by use: `theme_tokens::FONT_BAR`. |
| `surface.fill(x: i32, y: i32, w: i32, h: i32, c: Color)` | Fills a rectangle (alpha blended). |
| `surface.rrect(x: i32, y: i32, w: i32, h: i32, r: i32, c: Color)` | Fills a rounded rectangle. |
| `surface.border(x: i32, y: i32, w: i32, h: i32, r: i32, thickness: i32, c: Color)` | Outlines a rounded rectangle. |
| `surface.shadow(x: i32, y: i32, w: i32, h: i32, r: i32, blur: i32, dy: i32, c: Color)` | A soft shadow. |
| `surface.gradient(x: i32, y: i32, w: i32, h: i32, top: Color, bottom: Color)` | A vertical gradient. |
| `surface.line(x0: i32, y0: i32, x1: i32, y1: i32, thickness: i32, c: Color)` | A line. |
| `surface.circle(cx: i32, cy: i32, r: i32, c: Color)` | A filled circle. |
| `surface.text(font: Font, x: i32, y: i32, s: &str, c: Color) -> i32` | Draws text and returns the x after it. Text is UTF-8: Latin, Latin Extended and Vietnamese. |
| `surface.clip(x: i32, y: i32, w: i32, h: i32)` | Limits drawing to a rectangle. |
| `surface.clip_reset()` | Removes the limit of `clip`. |
| `gfx::text_width(font: Font, s: &str) -> i32` | The width of a text in pixels. |
| `gfx::font_height(font: Font) -> i32` | The height of a font in pixels. |
<!-- /api -->

## `app`: the app itself (stable)

<!-- api: app -->
| Item | Meaning |
|---|---|
| `app::data_dir() -> Option<String>` | The app's private folder, separate for every user: `<home>/.appdata/<app id>`. It survives updates of the app. The system creates it when the app starts. It needs no permission: it is the place for everything the app saves. `None` if the system gave the app no folder. |
| `app::home_dir() -> Option<String>` | The home folder of the user who runs the app (`/root`, `/home/<name>`), without a trailing slash except for `/` itself. `None` if the system did not say. Reading or changing the user's files needs the `documents`, `downloads` or `desktop` permission for the folder of that name in it (`disk` for anything else); the app's own `data_dir` needs none.<br>It is the `HOME` variable the system gives every program. |
| `app::exit(code: i32) -> !` | Ends the app at once with an exit code (0 = success). Its windows are closed by the system. |

For `app::data_dir`:

```rust
if let Some(dir) = app::data_dir() {
    let _ = fs::write(&fs::join(&dir, "notes.txt"), b"hello");
}
```
<!-- /api -->

## `fs`: files (stable)

Paths are absolute, separated by `/`, at most 127 bytes; names at most 63 bytes. All path arguments are `&str`.

**Symbolic links.** `read_dir` and `metadata` describe a link itself (`is_link`), also one whose target does not
exist; `is_dir` and `is_device` are false for it. This differs from Rust's `std::fs::metadata`, which follows.

Every open, read, write, copy and change of mode or owner follows a link, also one in the middle of a path. For
programs that must not be led elsewhere there are these (**experimental**, the names may change):

| Item | Meaning |
|---|---|
| `fs::followed_metadata(path)` | What the path leads to (`metadata` describes a link itself). |
| `fs::read_link(path)` | What a link says. |
| `fs::canonicalize(path)`, `canonicalize_for_write(path)` | The path without links, `.` or `..` of something that exists, checked as an open for reading or for writing. |
| `File::open_no_follow(path, mode)` | Refuses a link as the last name. |
| `File::create_new(path)` | A new file, never written through a link: for temporary files. |
| `file.set_mode(mode)`, `file.set_owner(uid, gid)` | Change the open file itself, whatever its name has become. |
| `fs::Folder` | A folder held open: names in it are never followed out of it. For walks that delete, copy or unpack: `open`, `open_dir`, `open_file`, `create_new`, `create_dir`, `remove_file`, `remove_dir`, `rename`, `metadata`, `read_link`, `entries`. A name is one entry's: empty, `.`, `..` and names with `/` are refused. |
| `error.is_link()` | A call that does not follow links met one. |

No program can create a link yet (`symlink` is **Planned**, [links-design.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/links-design.md)).

<!-- api: fs -->
| Item | Meaning |
|---|---|
| `fs::Error` | An error from the file system, a negative errno-style code. |
| `error.message() -> String` | A text for the user. |
| `fs::Result<T> = core::result::Result<T, Error>` | What the functions of `fs` that can fail return. Paths are absolute, separated by `/`, at most 1023 bytes; names at most 255 bytes. |
| `fs::Entry { name: String, size: u64, is_dir: bool, is_link: bool, mode: u16 }` | One entry of `read_dir`.<br>`is_link`: A symbolic link: the entry describes the link itself, whether or not what it names exists.<br>`mode`: Unix permission bits. |
| `fs::read_dir(path: &str) -> Result<Vec<Entry>>` | The entries of a folder: folders first, then names in order, ignoring case. |
| `fs::Metadata { size: u64, is_dir: bool, is_device: bool, is_link: bool, uid: u16, gid: u16, mode: u16 }` | What the file system knows of a file, without its dates.<br>`is_device`: Is it a device rather than a file or folder?<br>`is_link`: Is it a symbolic link? Then `is_dir` and `is_device` are false, whatever it leads to.<br>`uid`: The owner's user and group id and the Unix permission bits. |
| `fs::metadata(path: &str) -> Result<Metadata>` | What the file system knows of a file, without its dates; a symbolic link is not followed (unlike Rust's `std`). |
| `fs::stat(path: &str) -> Result<(u64, bool)>` | The size of a file and whether it is a folder. |
| `fs::exists(path: &str) -> bool` | Is there a file or folder at this path? |
| `fs::read(path: &str) -> Result<Vec<u8>>` | The whole file, at most 4 MB (a larger one gives an error). |
| `fs::read_to_string(path: &str) -> Result<String>` | The whole file as text, at most 4 MB; bytes that are not UTF-8 are replaced. |
| `fs::write(path: &str, data: &[u8]) -> Result<()>` | Creates or replaces the file. Nothing is on the disk at once: the system writes a closed file a few seconds later ([filesystem.md](filesystem.md), "Durability"), so a power cut in that time loses the change. For what must survive, use `save`. |
| `fs::save(path: &str, data: &[u8]) -> Result<()>` | Like `write`, but for what the user asked to save: the file is replaced all at once, and the new content under its name is on stable storage when this returns. The file keeps its owner and mode; where its group is one the user may not give, it gets the user's, and neither group nor others get more than both had. A temporary file is written beside it, so the folder must be writable. On an error (a full disk) the file is as it was; the one exception is an error from the wait after the rename, when the new content has the name already but may not survive a power cut. It waits for the disk twice: do not call it on every key press. |
| `fs::Replacement` | `save` for content that comes piece by piece: `new`, `write`, `commit`. Dropped without a successful `commit`, the temporary file is removed and the target is as it was. |
| `fs::Replacement::new(path: &str) -> Result<Replacement>` | Starts a new content for the file at `path`. |
| `replacement.write(data: &[u8]) -> Result<()>` | Appends to the new content. |
| `replacement.commit() -> Result<()>` | Puts the new content in place of the old, on stable storage. |
| `fs::Mode::{Read, Write, Append, ReadWrite}` | How `File::open` opens a file.<br>`Read`: Read an existing file.<br>`Write`: Write from the start: the file is created or emptied.<br>`Append`: Every write goes to the end; the file is created if it is missing (a log).<br>`ReadWrite`: Read and write an existing file in place, or a new one. |
| `fs::Seek::{Start(u64), Current(i64), End(i64)}` | Where `File::seek` counts from. |
| `fs::File` | An open file, closed when dropped. |
| `fs::File::open(path: &str, mode: Mode) -> Result<File>` | Opens a file. |
| `file.metadata() -> Result<Metadata>` | What the file system knows of the open file, also after it was renamed or removed. |
| `file.read(buf: &mut [u8]) -> Result<usize>` | Reads at the current position; 0 at the end. |
| `file.write_all(data: &[u8]) -> Result<()>` | Writes all of `buf` at the current position (at the end in `Append` mode). |
| `file.seek(to: Seek) -> Result<u64>` | Moves the position and returns the new one. |
| `file.sync() -> Result<()>` | Returns when everything written to this file is on the disk. |
| `fs::create_dir(path: &str) -> Result<()>` | Creates a folder. |
| `fs::remove(path: &str) -> Result<()>` | Deletes a file or an empty folder for good. |
| `fs::rename(from: &str, to: &str) -> Result<()>` | Renames or moves. |
| `fs::trash(path: &str) -> Result<()>` | Moves a file, or a folder with everything in it, to the Trash, where the user can get it back ([trash.md](trash.md)). Use it for what the user asked to delete. Outside the app's data folder it needs the folder's permission. |
| `fs::join(dir: &str, name: &str) -> String` | A folder and a name as one path. |
| `fs::parent(path: &str) -> String` | The folder a path is in; "." for a bare name. "/" is its own folder. What removes, moves or makes the entry a path names uses `crate::pathparts::split_entry`, which refuses "." and "..". |
| `fs::file_name(path: &str) -> &str` | The last part of a path. |
| `fs::disk_usage() -> Option<(u64, u64)>` | Used and total bytes of the disk. |
| `fs::write_atomic(path: &str, data: &[u8]) -> Result<()>` | The same as `save`, under the SDK's earlier name. New code calls `save`.<br>"Like `write`, but for what the user asked to save: the file is replaced all at once, and the new content under its name is on stable storage when this returns" (the OS's documentation of `save`). The one exception: an error from the wait after the rename, when the new content has the name already but may not survive a power cut. The folder must be writable. |
<!-- /api -->

`fs::modified(path: &str) -> Result<(i64, u32)>` gives the time the content of a file last changed, as seconds
since 1970 UTC and nanoseconds; for a folder, the time an entry was added, renamed or removed. SenFS keeps
whole seconds, so the nanoseconds are always 0 there: two changes within one second give the same value. A file
system that keeps no dates gives `(0, 0)`. It works through `meosdk` today, but it is **unstable**: the stability
promise does not cover it yet. `fs::metadata` and `fs::stat` give no dates.

Resources shipped in the app's `files/` directory are installed read-only at `/data/apps/<id>/<path>`.
Files outside the app's data folder need a permission: `documents`, `downloads` or `desktop` for that folder
of the user's home, `disk` for everything else.

## `settings`: system settings (stable)

Keys are `group.name`. System keys: `ui.dark` (bool), `ui.accent` (0-6), `menubar.clock24` (bool) and the
others in [settings.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/settings.md). An app may create keys of its own under its id (`my-app.size`).

<!-- api: settings -->
| Item | Meaning |
|---|---|
| `settings::get_int(key: &str, default: i32) -> i32` | The value of an integer setting, `default` if it is not set. Cheap: no system call while no setting changed. |
| `settings::get_bool(key: &str, default: bool) -> bool` | `get_int` as a truth value. |
| `settings::get_string(key: &str) -> Option<String>` | The text of a setting; `None` if it is not set. |
| `settings::set_int(key: &str, v: i32) -> bool` | Writes a setting; `false` if it was not changed. Needs the `settings` permission, also for keys of the app's own: for the app's own values prefer a file in its data folder.<br>The OS's apps learn why with `try_set_int`. |
| `settings::set_bool(key: &str, v: bool) -> bool` | `set_int` for a truth value; needs the `settings` permission. |
| `settings::set_string(key: &str, v: &str) -> bool` | Writes a text setting; `false` if it was not changed. Needs the `settings` permission. |
| `settings::version() -> u32` | Changes whenever any setting changes. |
<!-- /api -->

## `clipboard` (stable)

<!-- api: clipboard -->
| Item | Meaning |
|---|---|
| `clipboard::get() -> Option<String>` | The text on the clipboard; `None` if there is none, the app's window does not have the focus, or the app may not read it. Needs the `clipboard` permission. |
| `clipboard::set(text: &str) -> bool` | Puts text on the clipboard. Works only while the app's window has the focus; text over 1 MB is refused. Returns whether it was stored. |
<!-- /api -->

## `time` (stable)

<!-- api: time -->
| Item | Meaning |
|---|---|
| `time::now_ms() -> u32` | Milliseconds since the system started (wraps after 49 days). Use it to measure durations. |
| `time::sleep_ms(ms: u32)` | Lets the app sleep. Not inside the closure of `ui::run`: return from the closure instead, the toolkit waits for events. |
| `time::unix_time() -> Option<u32>` | Seconds since 1970-01-01 UTC, or `None` while the system clock is not set. |
| `time::format(unix_time: u32, utc: bool) -> Option<String>` | A time as text in the system's format, in local time or (`utc`) in UTC. |
<!-- /api -->

## `process` (stable)

<!-- api: process -->
| Item | Meaning |
|---|---|
| `process::launch(command_line: &str) -> bool` | Starts another app in the background from a command line such as `"editor /notes.txt"`. Needs the `launch` permission. Returns `false` if the app could not be started. |
<!-- /api -->

## `net`: the network (stable names, new)

Outgoing connections only. Needs the `network` permission; `UdpSocket::bind` with a port other than 0 is refused (`NetError`). Details and limits: [network.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/network.md).

<!-- api: net -->
| Item | Meaning |
|---|---|
| `net::ip_text(a: [u8; 4]) -> String` | An IPv4 address as text, for example `10.0.2.15`. |
| `net::NetError::{Resolve, NoSocket, Connect, Timeout, PortInUse, Io(i32)}` | `Resolve`: The host name could not be resolved (no DNS answer, or no network).<br>`NoSocket`: No socket could be opened (too many open, or out of memory).<br>`Connect`: The other side refused, did not answer, or is unreachable.<br>`Timeout`: Nothing arrived / nothing could be sent within the timeout set with `set_timeout`.<br>`PortInUse`: The port is taken by another program. Ask for a free one.<br>`Io`: Any other failure; the value is the kernel's errno. |
| `net::resolve(host: &str) -> Option<[u8; 4]>` | IPv4 address of a host: a dotted quad is parsed, anything else is asked from the DNS server the network configuration supplied. Waits for the answer (a few seconds at most). |
| `net::TcpStream` | A TCP connection. Closed when dropped. |
| `net::TcpStream::connect(host: &str, port: u16) -> Result<TcpStream, NetError>` | Resolve `host` and connect. Blocks until connected or failed (about 36 s if nobody answers). |
| `net::TcpStream::connect_ip(ip: [u8; 4], port: u16) -> Result<TcpStream, NetError>` | `connect` to an address that is already known. |
| `net::TcpStream::connect_within(ip: [u8; 4], port: u16, ms: u32) -> Result<TcpStream, NetError>` | `connect_ip` that gives up after `ms` with `NetError::Timeout` (0 = the system's limit). The limit stays on the stream, as after `set_timeout(ms)`. |
| `net::TcpStream::connect_timeout(ip: [u8; 4], port: u16, ms: u32) -> Result<TcpStream, NetError>` | Connect, waiting at most `ms` milliseconds (`NetError::Timeout`). 0, and any value above the TCP stack's own limit of about 10 s, waits as long as the stack does. `Io(1)` or `Io(13)` when the program may not use the network. |
| `stream.set_timeout(ms: u32)` | Longest time `read` and `write` may wait; 0 = wait forever (the default). |
| `stream.read(buf: &mut [u8]) -> Result<usize, NetError>` | Receive up to `buf.len()` bytes; waits for at least one. `Ok(0)` means the other side closed. |
| `stream.write(data: &[u8]) -> Result<usize, NetError>` | Send some of `data`; returns how many bytes were taken. |
| `stream.write_all(data: &[u8]) -> Result<(), NetError>` | Sends all of `data`. |
| `stream.shutdown_write()` | Tell the other side that nothing more will be sent; reading still works. |
| `net::UdpSocket` | A UDP socket. Closed when dropped. |
| `net::UdpSocket::bind(port: u16) -> Result<UdpSocket, NetError>` | `port` 0 lets the system pick a free port. A chosen port makes a server: the app needs `net-listen`, and a third-party app must have opened that port with `allow_inbound` first. |
| `socket.set_timeout(ms: u32)` | Longest time a send or receive may wait; 0 = wait forever. |
| `socket.send_to(data: &[u8], ip: [u8; 4], port: u16) -> Result<usize, NetError>` | Sends one datagram and returns how many bytes of it were taken. |
| `socket.recv_from(buf: &mut [u8]) -> Result<(usize, [u8; 4], u16), NetError>` | One datagram: its length (cut to `buf.len()`), the sender's address and port. |
| `net::Protocol::{Tcp, Udp}` | What the port carries. |
| `net::Scope::{Lan, Any}` | Who may connect to an opened port.<br>`Lan`: Computers on the same local network.<br>`Any`: Anyone. Refused for third-party apps. |
| `net::allow_inbound(port: u16, protocol: Protocol, scope: Scope) -> Result<u16, NetError>` | Asks the firewall to let others connect to `port`, and returns the port. With `port` 0 a free one is chosen (the one opened for this app before, if it is free); listen on the port returned. The first time, the user is asked and the call waits for the answer. The app needs the `net-listen` permission in its manifest. The port stays open until `close_inbound`, until the last socket listening on it is closed, or until the app ends.<br>`Err(NetError::PortInUse)`: another program has the port; nobody was asked. Any other error: refused (by the user, or because the app may not ask for this). |
| `net::close_inbound(port: u16, protocol: Protocol)` | Closes a port opened by `allow_inbound`. The user's yes is kept for the next time. |
<!-- /api -->

Network calls wait: do them outside the closure of `ui::run`, or with a short timeout.

## `notify`: notifications (stable names, new)

Details: [notifications.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/notifications.md).

<!-- api: notify -->
| Item | Meaning |
|---|---|
| `notify::TITLE_MAX: usize = 47` | Longest title kept, in bytes of UTF-8 (longer text is cut at a character boundary). |
| `notify::BODY_MAX: usize = 95` | Longest body kept, in bytes of UTF-8. |
| `notify::NotifyError::{Empty, Denied, Muted, RateLimited}` | Why a notification was not shown.<br>`Empty`: The title is empty.<br>`Denied`: The app has no permission to post notifications.<br>`Muted`: The user switched this app's notifications off.<br>`RateLimited`: The app posted too many in a short time; this one was dropped. |
| `notify::notify(title: &str, body: &str) -> Result<(), NotifyError>` | Post an info notification: a short title and one short body line (may be empty). It is shown as a small toast under the app's own name and kept in the history. |
<!-- /api -->

## `random`: random bytes (stable names, new)

<!-- api: random -->
| Item | Meaning |
|---|---|
| `random::fill(buf: &mut [u8]) -> bool` | Fill `buf` with random bytes, good for keys, salts and nonces. Returns false, without waiting, if the generator has no hardware entropy yet: the buffer is then unchanged and must not be used as random. Never substitute another source. |
| `random::bytes<const N: usize>() -> Option<[u8; N]>` | A fixed-size array of random bytes, or None if the generator is not seeded yet. |
<!-- /api -->

## `permission`: permissions at run time (stable names, new)

A call that needs a permission asks the user by itself the first time and fails if the answer is no. Use this
module to explain before asking or to show a hint instead of failing.

<!-- api: permission -->
| Item | Meaning |
|---|---|
| `permission::Permission::{Documents, FullDisk, Network, Clipboard, Launch, Settings, Screen, Input, Notifications, Camera, Microphone, KeychainOthers, Downloads, Desktop, Background, NetListen, DevInstall, Jit, Windows, WindowThumbnails, Gpu, Contacts}` | What an app can ask for, under `permissions` in `package.conf`.<br>`Documents`: The user's Documents folder.<br>`FullDisk`: Every file the Unix permission bits allow.<br>`Clipboard`: Read the clipboard (the app with the focused window may always write to it).<br>`Launch`: Start other apps.<br>`Settings`: Change system settings.<br>`KeychainOthers`: Ask the keychain app for a secret that another app stored.<br>`Downloads`: The user's Downloads folder.<br>`Desktop`: The user's Desktop folder.<br>`Background`: Keep background tasks registered with the service manager.<br>`NetListen`: Accept incoming network connections, asked for one port at a time with `net::allow_inbound`. A third-party app can be reached from the local network only.<br>`DevInstall`: Install development builds. Restricted: only apps of the OS vendor.<br>`Jit`: Run code created while running (a just-in-time compiler). Not declared in the manifest note but with the `jit` key of package.conf, which names the programs. `status` is the app's standing; a change applies to programs started afterwards.<br>`Windows`: See which windows are open, their apps and places (`win::list`). No titles, no content.<br>`WindowThumbnails`: See small pictures of the open windows (`windows::thumbnail`). Needs `Windows` too.<br>`Gpu`: Use the graphics processor for 3D work (`/dev/gpu0`). An app that declares it has it until the user says no.<br>`Contacts`: Read the user's contacts (`~/.appdata/contacts`, one vCard file per person). Read only. |
| `permission::Status::{Allowed, Denied, NotAsked}` | Where a permission stands for an app ([sandbox-design.md](sandbox-design.md)).<br>`NotAsked`: The user has not decided yet: the first use (or `request`) shows the prompt. |
| `permission::status(p: Permission) -> Status` | Where a permission stands for this app, without asking the user. |
| `permission::request(p: Permission) -> bool` | Asks for a permission now: shows the system's prompt if the user has not decided yet and waits for the answer, otherwise returns the stored decision. Always `false` for a permission `package.conf` does not list. |
| `permission::is_sandboxed() -> bool` | Is this app sandboxed? Apps made with the SDK are; system apps are not. |
<!-- /api -->

`Screen`, `Input` and `DevInstall` are restricted: a third-party app never gets them. A third-party app may hold
`NetListen`, for [incoming connections from the local network](#incoming-connections) only.

## `alarm`: reminders (stable names, new)

The system keeps the alarm and shows it as a notification under the app's name at its time, also when the app
is not running, and after a restart. Details and limits: [alarms.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/alarms.md). Setting an alarm needs no permission;
showing it needs `notifications`, so declare it in `package.conf`
([alarms.md, "Permission"](https://github.com/tuanvu0995/MeoOS/blob/main/docs/alarms.md#permission)).

```rust
let tea = alarm::Alarm::new("tea", alarm::Kind::Relative { seconds: 180 }, "Tea is ready");
if let Err(e) = alarm::set(&tea) {
    println!("my-app: could not set the alarm: {:?}", e);
}
```

<!-- api: alarm -->
| Item | Meaning |
|---|---|
| `alarm::Kind::{Wall { utc: u64 }, Relative { seconds: u64 }, Repeat { weekdays: u8, hour: u8, minute: u8 }}` | When an alarm fires.<br>`Wall`: Once, at this time (seconds since 1970, UTC). Waits if the clock is not set yet.<br>`Relative`: Once, this many seconds from now. Setting the clock does not move it.<br>`Repeat`: At `hour:minute` local time on the days in `weekdays` (bit 0 = Sunday ... bit 6 = Saturday); with `weekdays == 0`, once at the next such time. |
| `alarm::Alarm { key: String, kind: Kind, title: String, body: String, alert: bool, snooze_min: u8 }` | One alarm of this app. `key` is the app's own name for it: 1 to 31 characters from `a-z`, `0-9`, `-`.<br>`title`: Up to 47 bytes; longer text is cut at a character boundary.<br>`body`: Up to 95 bytes.<br>`alert`: Stay on screen until the user answers (the notification has a Stop button, and a Snooze button when `snooze_min` is not 0).<br>`snooze_min`: With `alert`: minutes that Snooze adds, 1 to 60; 0 = no Snooze. |
| `alarm::Alarm::new(key: &str, kind: Kind, title: &str) -> Alarm` | A plain alarm: that key, time and title, an empty body, no alert. |
| `alarm::State::{Armed, NoClock, Ringing, Snoozed}` | `Armed`: Waiting for its time.<br>`NoClock`: Waiting for the clock to be set.<br>`Ringing`: Ringing now: waiting for Stop or Snooze.<br>`Snoozed`: Snoozed: it rings again at `next_utc`. |
| `alarm::Listed { alarm: Alarm, next_utc: Option<u64>, state: State }` | An entry as `list` reports it. For a `Relative` alarm, `alarm.kind` holds 0 seconds and `next_utc` the time it fires.<br>`next_utc`: The next fire time (seconds since 1970, UTC), if it is known. |
| `alarm::Error::{Invalid, NotFound, Full, Io, NotPermitted}` | `Invalid`: A field is out of range (key characters, an empty title, a time in the past of 2025, ...).<br>`NotFound`: No alarm with that key.<br>`Full`: This app already has 16 alarms, or the user 64.<br>`Io`: The alarm store could not be read or written; nothing was changed.<br>`NotPermitted`: The caller has no app identity. |
| `alarm::set(a: &Alarm) -> Result<(), Error>` | Add an alarm, or replace the one with the same key. |
| `alarm::cancel(key: &str) -> Result<(), Error>` | Remove an alarm. |
| `alarm::list() -> Result<Vec<Listed>, Error>` | This app's alarms, the earliest first. |
| `alarm::dismiss(key: &str, snooze: bool) -> Result<(), Error>` | Stop (`snooze == false`) or snooze a ringing alarm, for an app that shows it in its own window. |
<!-- /api -->

A click on the notification while it is on screen starts an installed app with `--alarm <key>` in its
arguments; the entry kept in the notification list does not. Today this starts a second copy when the app is
already running, also with `instances = single`: make `main` work either way. Only the alarms of the signed-in
user ring.

## `windows`: the windows that are open (stable names, new)

For a program with the `windows` permission: a dock, a switcher. No titles and no content ([gui.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/gui.md),
"The list of open windows"). After the first `windows::list()`, `ui.windows_changed()` is true in the frame
after the answer would have changed.

<!-- api: windows -->
| Item | Meaning |
|---|---|
| `windows::Window { id: i32, active: bool, minimized: bool, x: i32, y: i32, w: i32, h: i32, app_id: String, app_name: String }` | One window that has a chip on the top bar. There is no title and nothing of the content.<br>`id`: Names the window for `icon`; it is not a handle to act on it.<br>`active`: It has the keyboard focus.<br>`x`: The frame's corner on the screen and the size of the client area.<br>`app_name`: The name the system has for the app, not one the app gave itself. At most 31 bytes. |
| `windows::list() -> Option<Vec<Window>>` | The open windows of the signed-in user, back to front; empty while the screen is locked. `None`: the user does not allow it. A sandboxed app is asked by the first call. After a call, `Ui::windows_changed` says when the answer would be another. |
| `windows::icon(id: i32) -> Option<Vec<u8>>` | The icon of the app of a listed window, as `crate::appicon` draws it. `None`: the app has none. |
| `windows::Thumbnail { w: i32, h: i32, pixels: Vec<u32> }` | A small picture of a listed window: `w` by `h` pixels, 0x00RRGGBB, row by row. The long side is at most 240 and the window is reduced at least four times. |
| `windows::NoThumbnail::{Refused, Later}` | Why there is no picture.<br>`Refused`: Not allowed, or not of this window: its content is private, the screen is locked, or it is gone.<br>`Later`: Ask again after a frame. |
| `windows::thumbnail(id: i32) -> Result<Thumbnail, NoThumbnail>` | The picture of a window of `list`, with the `window-thumbnails` permission on top of `windows`. A window gives a new one about once a second. |
<!-- /api -->

## `tz`: time zones (stable names, new)

<!-- api: tz -->
| Item | Meaning |
|---|---|
| `tz::system_table() -> Option<alloc::vec::Vec<u8>>` | The time zone table of the system (include/tz.h; read it with `crate::tz`). Every program may read it, no permission is needed. `None` if it cannot be had (a restricted process is refused). |
| `tz::ZoneId = u16` | A zone's number in one table build (its position in the sorted name list). Store the name, not this. |
| `tz::DateTime { year: u16, month: u8, day: u8, hour: u8, minute: u8, second: u8 }` | A calendar date and time of day with no zone attached.<br>`year`: 1970..<br>`month`: 1-12<br>`day`: 1-31 |
| `tz::Local { time: DateTime, weekday: u8, utoff: i32, dst: bool, abbr: &str }` | Local time in one zone, as `Table::utc_to_local` returns it.<br>`weekday`: 0 = Sunday<br>`utoff`: Seconds east of UTC, daylight saving included.<br>`dst`: True while daylight saving time is in effect.<br>`abbr`: "CEST", "+07" |
| `tz::City { name: &str, country: &str, zone: ZoneId }` | One row of the city list. |
| `tz::Table` | A checked table. Cheap to copy: it borrows the bytes. |
| `tz::Table::new(data: &[u8]) -> Option<Table>` | Check a table. `None` if the bytes are not a table this reader understands (wrong magic or version, or any offset outside the slice). After `Some` no other method can fail on the bytes. |
| `table.version() -> &str` | The tzdata release the table was built from ("2026f"). |
| `table.zone_count() -> usize` | Zones are numbered `0..zone_count()` in the byte order of their names. |
| `table.zone_name(zone: ZoneId) -> Option<&str>` | The IANA name of a zone; `None` for a bad number. |
| `table.find_zone(name: &str) -> Option<ZoneId>` | Exact IANA name ("Asia/Ho_Chi_Minh") to zone number. |
| `table.utc_to_local(zone: ZoneId, utc: u32) -> Option<Local>` | UTC seconds since 1970 to local time in the zone. `None` for a bad zone number. Before 2000 the zone's state at 2000-01-01 is used, after 2040 its state at the end of 2040. |
| `table.local_to_utc(zone: ZoneId, t: &DateTime) -> Option<u32>` | Local time in the zone to UTC seconds. A local time that the clocks skip (daylight saving starts) gives the first instant after the gap; a local time that happens twice (daylight saving ends) gives its first occurrence. `None` for a bad zone number, a field out of range or a result outside 1970..2106. |
| `table.city_count() -> usize` | Number of rows in the city list. |
| `table.city(index: usize) -> Option<City>` | A row of the city list, which is sorted by name without regard to case. |
| `table.search_cities(query: &str) -> impl Iterator<Item = City>` | The cities whose name or country contains `query`, ASCII case ignored, in list order. An empty query gives every city. |
| `table.find_cities(query: &str) -> impl Iterator<Item = City>` | The cities whose name, country or zone name contains `query`, ASCII case ignored, in list order (by city name). An empty query gives every city. For a picker: "europe/" and "viet" both find something. |
<!-- /api -->

`tz::system_table() -> Option<Vec<u8>>` gives the bytes of the system's table (about 54 KB: read it once and
keep it). Every app may; no permission and no manifest key. `None` only if the system refuses (a process that
restricted itself).

```rust
let bytes = tz::system_table().unwrap_or_default();
if let Some(table) = tz::Table::new(&bytes) {
    if let Some(local) = table.find_zone("Asia/Tokyo").and_then(|z| table.utc_to_local(z, now)) {
        println!("my-app: {:02}:{:02} {}", local.time.hour, local.time.minute, local.abbr);
    }
}
```

For the time in the system's own zone use `time::format`, which needs no table.

## Planned

Not in the crate yet.

| Item | Waits for |
|---|---|
| `notify::is_muted() -> bool` | "has the user switched my notifications off?", for the calling app only. Not exported yet: today's call takes an app name, which a third-party app must not choose and which the system cuts to 16 bytes. Waits for `is_muted_self` in the OS's app library. Until then a muted app learns it from `NotifyError::Muted` |
| HTTPS | the TLS client of the OS |
| threads, timers, IPC | the system calls |

## Versions

| `meosdk` | Change |
|---|---|
| 0.1.0 | first version; added later: `app::home_dir`, `fs::write_atomic`, `net`, `notify`, `random`, `permission`. `fs::write_atomic` is now `fs::save`; `File`, `Replacement`. Changed before any release: `clipboard::get` returns `Option<String>`, `clipboard::set` and `process::launch` return `bool` |

## Incoming connections

The [firewall](https://github.com/tuanvu0995/MeoOS/blob/main/docs/firewall.md) refuses connections from other computers. An app that serves them declares
`net-listen` in `package.conf` and asks for each port before it listens:

```rust
use meosdk::net::{allow_inbound, NetError, Protocol, Scope, UdpSocket};

let port = match allow_inbound(7000, Protocol::Udp, Scope::Lan) {
    Err(NetError::PortInUse) => allow_inbound(0, Protocol::Udp, Scope::Lan), // any free one
    other => other,
}?;
let socket = UdpSocket::bind(port)?;
```

| Item | Meaning |
|---|---|
| `allow_inbound(port, protocol, scope) -> Result<u16, NetError>` | the port that is now open; with `port` 0 a free one is chosen. Asks the user the first time and waits; `Scope::Any` is refused for third-party apps |
| `NetError::PortInUse` | from `allow_inbound` and `bind`: another program has the port. Nobody is asked and nothing says who has it |
| `close_inbound(port, protocol)` | closes the port; the user's yes is kept |
| `Protocol::{Tcp, Udp}`, `Scope::{Lan, Any}` | |

This one question also grants `net-listen`, so no `sandbox::request` is needed before it. The port closes by
itself when the last socket listening on it is closed or the app ends.

**The local network only.** A third-party app can be reached only from computers on the same network, whatever
its socket is bound to and whether the firewall is on or off; this covers `Scope::Any`, which it is refused.
**The user can refuse**, and a refusal is remembered until a restart: keep the app useful without the port, and
do not ask again in a loop. Ports below 1024, ports of system services and ports another program holds are
refused too.

**Testing with `meoapp run`:** the virtual machine has no port forwarded from the host, so a listening app
cannot be reached from your computer. `allow_inbound` and the user's question work there; the connection
itself can only be tried from inside the virtual machine.
