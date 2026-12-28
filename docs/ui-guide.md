# GUI guide (ARM64 / QEMU)

MeoOS has a window system and a small GUI toolkit. The kernel stays in C; apps are written in Rust
(`no_std`, in `rust/meokit`; the system apps are in `rust/c3apps`). Each app is a program of its own and runs as a user process
([syscall-design.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/syscall-design.md)); `win_*` and `gfx_*` below come from the C library for apps
(`user/lib`), which draws straight into window pixels shared with the display server.

```
 Rust app  ──►  c3ui toolkit (rust/meokit/src/ui.rs)  ──►  win_* / gfx_* (C, include/win.h, include/gfx.h)
                                                              │
                              display server task "gui" (gui/compositor.c)
                                                              │
                        ramfb framebuffer + virtio keyboard/tablet (drivers/display.c, vinput.c)
```

## 1. Build and run

One-time setup (macOS, Homebrew):

```sh
brew install qemu aarch64-elf-gcc
rustup target add aarch64-unknown-none-softfloat      # rustup's cargo must be installed
```

```sh
make SOC=qemu-virt BUILD=build-arm64     # build-arm64/c3os.elf
make SOC=qemu-virt qemu         # opens the QEMU window; the shell is on the terminal that ran make
make SOC=qemu-virt qemu-nographic   # no window, shell only (Ctrl-A X quits)
```

On a fresh disk the QEMU window asks for the first account; create it there and the desktop starts with the
launcher. Lock with Super+L or Ctrl+Alt+L; see [login-lock.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/login-lock.md).
The terminal has its own login (`root`, no password); apps started there appear once somebody is signed in
on the screen (`useradd tester` and `session login tester` do that from the terminal):

```
root@meoos:~# launcher &       # tiles for the apps below; the "MeoOS" label in the top bar opens it too
root@meoos:~# explorer &       # Files
root@meoos:~# editor /notes.txt &
root@meoos:~# counter &        # example
root@meoos:~# hellogui &       # example
```

The files live on a 64 MB disk image (`build/disk.img`, a virtio-blk device); delete the image to start
from an empty disk. Without a disk device the root filesystem is a RAM disk. The display server takes the
screen size from the display when it starts. With QEMU's ramfb the size is ours to choose: 800x600 by
default, `make SOC=qemu-virt SOC_CFLAGS="-DGUI_W=1024 -DGUI_H=768"` for another one.

Mouse (a virtio tablet, so the pointer follows the host pointer), keyboard (US layout), mouse wheel,
full text editing shortcuts ([text-input.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/text-input.md)) are supported. Windows are moved by their title bar and closed with the first (pink) button.

## 2. Hello window in 20 lines

`rust/c3apps/src/apps/hello.rs`:

```rust
use meokit::ui;
use alloc::string::String;
use alloc::vec::Vec;

pub fn main(_args: Vec<String>) {
    let mut name = String::from("MeoOS");
    let mut greeting = String::new();
    ui::run("Hello", 360, 220, |ui| {
        ui.title("Hello!");
        ui.label("What is your name?");
        let (_, enter) = ui.text_input(&mut name);
        ui.row(|ui| {
            if ui.primary_button("Say hello") || enter {
                greeting = alloc::format!("Hello, {}!", name);
            }
        });
        if !greeting.is_empty() {
            ui.bold(&greeting);
        }
    });
}
```

A new system app is a folder under `rust/c3apps/src/bin/` that edits no shared file:
[app-layout.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/app-layout.md). The steps below are the older layout, the one `hello` uses:

1. Create `rust/c3apps/src/apps/myapp.rs` with `pub fn main(args: Vec<String>)` and add `pub mod myapp;` to
   `apps/mod.rs`.
2. Create `rust/c3apps/src/bin/myapp.rs` (the program; its file name is the command name):

   ```rust
   #![no_std]
   #![no_main]
   meokit::app!(c3apps::apps::myapp::main);
   ```
3. `make` and run `myapp &`. The build puts every program of `src/bin` into the system image
   (`/system/apps/myapp`); `cat /proc/procs` shows it running with its memory use.

## 3. How the toolkit works (event model)

A window of `ui::run` can be maximized and resized by its edges (the user can take it down to 240 x 160, or
the size it was opened with if that is smaller), so lay out from `ui.w` and `ui.h`. `ui::run_fixed` opens one
that keeps its size; `ui.min_size(w, h)` raises the smallest size where the layout needs more room.

`ui::run(title, w, h, closure)` opens a window and calls your closure for every event (mouse move,
click, key press, scroll), and without one only when you ask or a setting changed ("What is drawn" below).
Inside the closure you describe the
whole interface by calling widget functions. Each widget draws itself immediately and returns what the
user did (a button returns `true` on the frame it is clicked). There are no callbacks to register and no
widget objects to keep: your own variables are the state.

Consequences worth knowing:

- Only one thing happens per call, so a click and a key press never arrive in the same frame.
- Stateful widgets (`text_input`, `list`, `text_area`) keep their focus/cursor/scroll by **call order**.
  Do not add or remove such widgets *before* others from one frame to the next; put optional ones last,
  or call `ui.id_skip(n)` in the branch where they are absent.
- Closing: the close button ends `run` unless you call `ui.intercept_close(true)`; then
  `ui.close_requested()` is true for one frame and you decide (`ui.close()`), as Editor does to ask
  about unsaved changes. Logging out, restarting and shutting down send the same request; `ui.close_reason()`
  tells them apart and `ui.hold_close(text)` says what keeps the window open ([lifecycle.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/lifecycle.md)).
  A panic or a `kill` only removes that app and its window.
- One instance: `ui.open_requested()` gives the argument of a second start of the app, for one frame
  (`open_requested_path()` when it names a file, `open_requested_from()` for the argument as given with the caller's folder, `open_requested_args()` for all of several arguments). Never drop unsaved work for it. An app with
  `multiple_instances` calls `ui.set_document(path)` so that a file is not opened twice
  ([apps.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/apps.md#one-instance)).
- Drawing goes to a back buffer; only finished rows are copied to the window, so nothing half drawn is shown.
- The display server draws the window's frame line over the outermost columns and the last row of the window's
  pixels. `ui.w`, `ui.h`, the pointer and `canvas()` are the area inside that line, so a window asked for as
  w x h gives w-2 x h-1 to draw in; a maximized window has no line and gives all of it. Apps that draw with the
  `win_*` calls themselves see every pixel.
- Long work must not block the closure, or the window stops answering. Do a slice of it per frame and
  call `ui.request_frame()`: the closure then runs again at once instead of waiting for an event (Files
  copies this way, with `progress_dialog` on top). Keep a slice well under a second.

### What is drawn

A window is only drawn when it would look different, and only the changed rectangle is sent to the screen:

1. Every wake runs the closure with drawing off. It handles the input, and every `Surface` command is folded
   into one hash of the frame.
2. If the hash is that of the frame on screen, that is all. After a click, a key or a drag, and while
   `request_frame()` is on, the frame is drawn anyway, because a widget drawn before the one that reacted
   can only show it in the next run.
3. Else the closure runs again and draws into the back buffer. The rows that differ from the window's pixels
   are copied over and their rectangle is presented (`win_present_rect`).

A large window that changes in small places calls `ui.redraw_changed_only()` in its closure (the desktop
does). The commands of the two frames are then compared, and drawing, comparing and presenting stay inside the
rectangle around those that differ. The app must paint its whole background first in every frame, and keep the
order of what overlaps; its closure runs once more for every drawn frame, and while a text caret is shown the
whole frame is drawn.

The text caret blinks by patching its own pixels; the app does not run for it. The back buffer is mapped
for drawing and given back a quarter of a second after the last drawn frame: a resting window keeps one copy of its
pixels, the one it shares with the display server. A change of theme or accent wakes every window with `WIN_EV_THEME` ([gui.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/gui.md)), so it shows at
once; the toolkit takes its colors from the settings, never from the event, and does not treat it as input. A
window that waits also wakes twice a second to look at the settings. The setting
`ui.full_redraw` (true) draws and presents every whole frame, to tell a repaint bug from a drawing bug.

**Changes without input.** An app whose window shows something that changes by itself (a clock, figures
read from the system, a timeout, an answer given in another window) says so every frame while that is so:
`ui.request_frame_in(ms)` runs the closure again after at most `ms` milliseconds, `ui.request_frame()` at
once (work done a piece per frame). Nothing else runs the closure without input.

Rules for a closure: it may run once or twice for one event, so do not count runs; do not keep pixels from
an earlier frame; pixels written directly (`row_mut`, `move_rows`) make every frame count as changed.

## 4. Theme: colors and spacing (`rust/meokit/src/theme.rs`)

The look is defined in [design-system.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/design-system.md): colors, the type faces, the spacing scale, the
heights and the drawing of every component in every state. `theme.rs` (also reachable as `ui::theme`) gives
those values the names widgets and apps use. It defines nothing itself: every constant and color is an alias
of a token in the generated `theme_tokens.rs`, which comes from `include/uitheme.h`. To change the look,
change the header, run `tools/gentheme.py` and update design-system.md.

Apps never write a color or the size of a shared component. They use:

* Colors, as functions because they follow dark mode and the accent setting (`ui.dark`, `ui.accent` in
  [settings.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/settings.md)): `bg()` window body and content, `bar_bg()` toolbar, sidebar and status bar,
  `ctrl()` normal button, `menu_bg()` menus, `line()` borders and a pressed control, `fg()`, `text2()`
  secondary text, `disabled_fg()`, `hover_bg()`, `scrim()` the veil under a dialog, `accent()` with
  `on_accent()` for what is written on it, `select()`, `accent_line()` thin accent lines and the focus
  ring, `danger()` with `on_danger()`.
* Accent fills, the same in both themes: `pink() teal() yellow() red() green() blue()`, with `on_accent()`
  content; `series(i)` gives the data-series order. For colored text and thin lines on a background use
  `text_pink() text_teal() text_yellow() text_red() text_green() text_blue()`.
* The spacing scale `SP0` ... `SP7` = 0, 2, 4, 6, 8, 12, 16, 24: the only paddings, margins and gaps.
* Sizes: `PAD_X`, `PAD_Y` (window padding 8 x 6), `GAP` 6 between controls, `PART_GAP` 4 inside a control,
  `LABEL_GAP` 8 to a label, `CTRL_H` 20, `ROW_H` 24, `TABLE_ROW_H` / `HEAD_H` 22, `DENSE_ROW_H` 20,
  `STATUS_H` 20, `TOOLBAR_H` 28, `TAB_H` 22, `MENU_ROW_H` 22, `RADIUS` 4, `BORDER` 1, `FOCUS_RING` 2,
  `BTN_PAD` 10, `CELL_PAD` 8, `SCROLL_W` 8, `ICON` 12 (line glyph), `ICON_TILE` 16 (row tile), `FIELD_W` 168,
  `SEARCH_W` 136, `SIDEBAR_W` 208, `DIALOG_W` 320, `CELL_W` 8 (one body character: give text-driven widths
  in cells). The full list is the file itself.

Controls and status text use the small face (`Font::Small`), content the body face (`Font::Body`,
`Font::Bold`). A text that does not fit its cell is cut and ends in "…" (`ui::fit_text`).

**Text in the interface.** No helper text, hints or captions: a label has to explain itself (put the expected
form in the label, as in "UTC offset (+07:00)"). What stays is real content: field and button labels, the
shortcut column of menus, status (counts, line and column, errors) and the question a dialog asks.

## 5. Layout

Widgets stack from the top with `PAD` margins and `GAP` between them. `ui.row(|ui| { ... })` places its
widgets side by side, vertically centered in a `CTRL_H` row (`row_h(h, ..)` for another height). A text input
in a row is flexible: the inputs of a row share the width its other widgets leave free, so a button after an
input stays inside the window (the row remembers the widths from the frame before). Outside a row inputs,
lists and text areas take the remaining width; `list(.., FILL)`, `table(.., FILL)` and `text_area(.., FILL)` take the
remaining height. `ui.reserve_bottom(px)` keeps room for what follows (`theme::STATUS_H` for `status_bar`,
which sits at the very bottom). `ui.spacer(px)`, `ui.separator()`, `ui.columns(left_w, |ui| .., |ui| ..)`.
For anything custom: `let r = ui.place(w, h); ui.canvas().fill(r.x, r.y, r.w, r.h, theme::surface());`.

**Document windows** (Files, Editor) use no margins at all: call `ui.edge_to_edge()` first, then
`ui.toolbar(|ui| ..)`, then the content with `FILL`, then the status bar. In this mode lists, tables and text
areas are drawn without a frame and touch the window edges. `ui.padded()` returns to the normal layout.

Windows can be maximized; the closure simply runs again with the new `ui.w` / `ui.h`, so a layout built from
`FILL` and `width_available()` needs no resize code.

### Flex and grid

For what rows and columns cannot say. The closure runs once per cell with the cell's size as the available
space; what does not fit is cut off.

```rust
use ui::{Size, FILL};
ui.flex_row(FILL, &[Size::Px(160), Size::Fr(1)], |ui, i| match i {
    0 => { ui.list(&rows, &mut selected, FILL); }
    _ => ui.scroll_area(FILL, |ui| details(ui)),
});
ui.grid(&[Size::Px(120), Size::Fr(1)], theme::CTRL_H, fields * 2, |ui, i| field(ui, i));
ui.grid_auto(96, 80, apps.len(), |ui, i| app_cell(ui, &apps[i]));
```

| Call | Cells |
|---|---|
| `flex_row(height, sizes, f)` | side by side; `Size::Px(n)` is fixed, `Size::Fr(w)` shares the rest by weight |
| `flex_column(height, sizes, f)` | one under the other, sharing `height` |
| `grid(columns, row_h, count, f)` | left to right, then the next row |
| `grid_auto(min_w, row_h, count, f)` | as many equal columns of at least `min_w` as fit |

## 6. Widget reference (`ui::Ui`)

| Call | Result | Notes |
|---|---|---|
| `title(s)`, `heading(s)`, `bold(s)`, `label(s)`, `muted(s)`, `colored(s, c)`, `paragraph(s)` | | text: bold title, section heading, bold, normal, small dim value, colored (pass a `theme::text_*` color), wrapped content. None of them is for explanations |
| `empty_state(s)`, `status_dot(color, s)`, `badge(s, color)`, `tag(s)` | | one dim line centred in the free space; dot and text; count pill; outlined tag |
| `button(label)`, `primary_button(label)`, `danger_button(label)`, `button_enabled(label, on)`, `danger_button_enabled(label, on)` | `bool` clicked | 20 high, small face; primary is the default button (one per window), danger for destructive actions; Enter or Space when focused |
| `button_w(label, w, primary, enabled)` | `bool` clicked | a button of a given width, for a row of equal buttons or small on/off cells (on = `primary`) |
| `toolbar(\|ui\| ..)` with `tool_button(label)`, `icon_button(Icon::Back, on)`, `icon_button_toggled(icon, on)`, `tool_sep()`, `text_input_w(&mut String, w)`, `search_field(&mut String, "Search")`, `push_right(w)` | | the 28 px strip under the title bar; `tool_button` is the normal button, an icon button holds one line glyph |
| `glyph_button("play", enabled, on)` | `bool` clicked | an icon button with the 10 px form of any icon that has one |
| `pointer_area(Rect)` | `Pointer` | the pointer on an area the app draws itself; `canvas().blit(..)` copies a picture there, `canvas().paint(..)` computes one row by row for the part being redrawn |
| `checkbox(label, &mut bool)`, `radio(label, on)`, `toggle(label, &mut bool)` | `bool` changed | check box; radio (true when chosen); switch in a label row. Space or Enter when focused |
| `tabs(&[names], &mut usize)` | `bool` changed | tab strip across the width, one tab per document or view |
| `segmented(&[names], &mut usize)`, `swatches(&[colors], &mut usize)`, `sidebar(&[(label, color)], &mut usize)` | `bool` changed | a choice of two to four values; color swatches; sidebar on `SURFACE` ("-" separator, "#Heading"; `sidebar_plain(&[label], &mut usize)` has no tiles). Each is one Tab stop and the arrow keys change the choice |
| `picture_tiles(count, size, spacing, &mut usize, draw)` | `bool` changed | a row of small pictures to choose one of; `row_gap(px)` sets the space between the widgets that follow |
| `dropdown(&[options], &mut usize)` | `bool` changed | shows the chosen option; a click opens the list under it (drawn over everything, takes the input like a dialog); Up, Down, Enter, Esc. A list of more than 10 options shows 10 rows, opens at the chosen one and scrolls (wheel, scroll bar, Up/Down) |
| `text_input_checked(&mut String, error)` | `(changed, enter_pressed)` | a field with a check: error border and the message under it while `error` is not empty |
| `slider(&mut i32)` | `bool` changed | 0 to 100 with the value at its right; Left and Right when focused |
| `text_input(&mut String)` | `(changed, enter_pressed)` | full editing: see section 9 |
| `password_input(&mut String)` | `(changed, enter_pressed)` | shows `*` per character, no copy or cut, bypasses input methods |
| `list(&[ListItem], &mut Option<usize>, height)` | `ListEvent::{None, Select(i), Open(i)}` | wheel, drag the scroll bar, Up/Down/Home/End/PgUp/PgDn, double-click or Enter opens |
| `scroll_rows(area, row_h, total)` | first row to show | scrolling for rows the caller draws with its own widgets: wheel, scroll bar, Up/Down |
| `table(cols, rows, &mut selected, sort_col, height)` | `TableEvent` | header + rows; `cols` = `(title, width or FILL, right_aligned)` |
| `table_view(cols, rows, icons, &mut selected, Some((col, descending)), height)` | `TableEvent::{Select, Open, Header, Menu, Key, Char}` | `table` plus an icon per row, the sort arrow, right-click (`Menu(Some(row))` or `Menu(None)`), and the keys it does not use itself (`Key`, `Char`) while focused |
| `table_dense(cols, rows, &mut selected, sort, height)` | `TableEvent` | `table_view` for a list inside a panel: 20 px rows and header, narrow cell padding, no icons |
| `table_panel(cols, rows, icons, &mut selected, height)` | `TableEvent` | a short list inside a titled panel: 24 px rows and header, no outline of its own |
| `table_multi(cols, rows, icons, &mut Selection, sort, height)` | `TableEvent` | `table_view` with multi-selection: Ctrl+click adds or removes a row, Shift+click and Shift+arrows select a range, Ctrl+A selects all; read it with `sel.indices()`, `sel.count()`, `sel.cursor` |
| `text_area(&mut Editor, height)` | `bool` changed | multi-line editor: selection (Shift+arrows, drag, double-click a word), clipboard, undo/redo (Ctrl+Z, Ctrl+Y), Ctrl+Left/Right by word, Ctrl+Home/End, line numbers, scrolling. `Editor::radius` (default `theme::RADIUS_NONE`) set to `theme::RADIUS` rounds background and frame; the area then has a frame also after `edge_to_edge`, and its content stays clear of the corner rows |
| `tile(name, color)` | `bool` clicked | a 64 px cell of an app grid: a 32 px letter tile and the name; Enter or Space when focused |
| `menu_button(label, open)`, `value_box(text, w)` | (clicked, rect); - | a button with a down mark for a menu under it; a boxed figure among buttons |
| `range_slider(&mut i32, min, max, track_w, text, text_w)`, `paint_swatches(&[colors], &mut usize)` | `bool` changed | a slider over a range with the caller's text after it; a row of paint colors with a ring around the chosen one |
| `dropdown_w(&[options], &mut usize, w)`, `blur()` | `bool` changed; - | a dropdown of a given width, for a toolbar; take the focus away when the whole interface is replaced |
| `progress(percent)`, `meter(label, percent, value_text, color)` | | 8 px flat bars; `meter` is one row: label, bar, value. `meter_row` and `meter_columns(label_w, row_h, ...)` keep fixed columns |
| `graph(&samples, height, color)` | | line chart of 0..=100 values; take the color from `theme::series(i)` |
| `group(title, height, \|ui\| ..)` with `label_row(label, \|ui\| ..)`, `value_row(label, value)`; `card(height, \|ui\| ..)` | | titled panel (`Ui::group_height(rows)` gives its height) made of 24 px rows: label left, control or dim value right; plain outlined box |
| `dialog(title, message, &["Cancel", "OK"])` | `Option<usize>` pressed | a sheet over the veil: `title` is the bold one-line question, `message` at most one dim line; the last button has the focus when it opens, so Enter confirms; Esc presses the first |
| `dialog_danger(title, message, &["Cancel", "Delete"])` | `Option<usize>` pressed | for a confirmation that deletes, resets or loses data: the last button is red and the focus starts on the first (Cancel), so Enter and Esc cancel; Tab then Enter, or a click, confirms |
| `form_dialog(window, title, width, body_h, &["Cancel", "Add"], danger, \|ui\| ...)` | `Option<usize>` pressed | a dialog with content of its own: `width` px (`theme::FORM_W`, 360, for one with fields), a title bar named `window`, `body_h` px for the content (rows of 24 px 4 px apart); Esc and the red dot press the first button |
| `form_error(text)` (in the body of a `form_dialog`) | | what is wrong, in the error colour at the left of the buttons; the dialog keeps its size |
| `choice(side, chosen, \|ui, x, y\| ...)` | `bool` clicked | a square to pick among several, painted by the closure; the chosen one has the accent line around it |
| `button_at(x, y, label)` | `bool` clicked | a button outside the layout, for a row taller than a button |
| `pixels(x, y, side, &[u32])` | | draw an opaque square picture |
| `progress_dialog(title, message, percent, "Cancel")` | `bool` button or Esc pressed | a sheet for work in progress, with a progress bar; call it every frame while the work runs, with `request_frame()` |
| `run_over(title, w, h, f)` | - | a question as a window of its own over this one: runs `f` like `ui::run` and returns when that window closes; this window takes no input meanwhile. The new window has no cell of its own in the top bar and is raised and minimized with this one (`win_set_over`) |
| `run_over_with(&win::Opts, f)` | - | `run_over` for a question that needs a place or flags of its own, in a window that keeps its size (its third title bar button is grey): the desktop's questions stand in the middle of the desktop and have no icon in the bar (`win::NO_CHIP`) |
| `dialog`, `dialog_danger`, `prompt` | the button pressed | a question as a window of its own over the asking one (`ui/dialog.rs`): title bar with the app's name, one question, the consequence under it (wrapped), buttons. Ask in every frame while it stands; only the same question gets its answer. Escape and the close button answer the first button (Cancel); it takes no press or key for its first 300 ms. A window whose loop the app runs itself shows the sheet inside the window instead |
| `focus_next()` | - | the next widget drawn takes the keyboard focus, so Enter presses it; call it in a window's first frame |
| `frames_shown()` | `u32` | how many frames of this window reached the screen; use it, not a count of closure runs, to do something only once a frame is visible |
| `prompt(title, message, &mut String, "OK")` | `Option<bool>` | modal with a text field: `Some(true)` = OK / Enter, `Some(false)` = Cancel / Esc |
| `icon_grid(&[GridItem], &mut Selection, GridOptions, height)` | `GridResponse` | tiles with names: flow or placed cells, multi-selection with rubber band, keyboard, rename in the cell, names on plates for a picture behind (`plates`), `badges` marks shortcuts, events as of a table |
| `popup_menu(x, y, &["Open\tEnter", "-", "!Paste\tCtrl+V"])` | `Option<Option<usize>>` | context menu: `-` separator, `!` disabled, `#` heading, `+` checked, `=` checkable and off, the shortcut after a tab; `Some(None)` = dismissed, also when the window loses the focus (which closes drop-downs and text menus too) |
| `popup_menu_row(x, y, cells, &mut draw, items)` | `Option<Option<MenuChoice>>` | the same menu with one row of `cells` small pictures above the items; `draw(surface, i, cell, fill)` draws a 16 x 16 picture in the middle of the 28 x 28 `cell`, over `fill`; `MenuChoice::Picture(i)` or `Item(i)`. Left/Right move in the row, Down goes to the first item, Up from it returns to the row |
| `status_bar(text)`, `status_bar_parts(left, right, is_error)` | | after `reserve_bottom(theme::STATUS_H)` |
| `ctrl_key('s')`, `key_pressed()`, `char_typed()`, `clicked_right()` | | keyboard and mouse queries |
| `autofocus()`, `has_focus()`, `modal_open()` | | focus the next focusable widget; state queries |
| `set_title(s)`, `close()` | | |

**Table options.** `table_view_with` is `table_view` with a `TableOpts` as its last argument. The other table
calls always draw the defaults.

| Field of `TableOpts` | Default | Meaning |
|---|---|---|
| `header` | `true` | show the header row; without it there is no `TableEvent::Header` |
| `row_h` | `TABLE_ROW_H` (22) | height of a row in pixels, for drawing, the pointer, the wheel, paging and the scroll bar |
| `dim_small` | `None` | `Some(i)`: column `i` in the small face, dim (on the accent in the selected row) |
| `first_yields` | `false` | the first column is a title, the second its companion: a title runs up to the second column, and takes the whole row where the second cell is empty |

```ignore
let opts = TableOpts { header: false, row_h: 24, dim_small: Some(1), first_yields: true };
ui.table_view_with(&cols, &rows, &icons, &mut selected, None, FILL, opts);
```

Text fields and the text area have a right-click menu of their own (Cut, Copy, Paste, Select All; the text
area also Undo and Redo; a password field never cuts or copies). Items that cannot be used are dim. A right
click does not move the caret.

**Window menus.** The system apps declare none yet: they call `ui.menubar("Name", &[])` and make every action
reachable by a toolbar button, a right-click menu or a key (`ui.ctrl_key('s')`), as Files and Editor do.
How to declare menus is in [section 8](#8-menus-theme-and-settings).

Modal widgets (`dialog`, `prompt`, `progress_dialog`, `popup_menu`) are called **last** in the frame, only
while they should show. While one is open the widgets under it receive no input and menu shortcuts are
ignored; the click or key that opens it cannot press one of its buttons, and the mouse-up after a press that
closed it is ignored. When it closes, the keyboard focus returns to the widget that had it.

**Dialogs: act on what was captured.** An action that asks first (delete, rename, end task, overwrite) must
store its target when the dialog opens and act on that stored target when the dialog is answered. Never read
the selection again at that point: it may have changed in between (a list that refreshes or sorts itself, a
process that ended, a later change to the toolkit). Keep the target in the state that says the dialog is open,
as Files does:

```rust
enum Modal { None, Rename(String), ConfirmDelete(Vec<String>, String, String) }   // name / paths captured on opening
// opening:   st.modal = Modal::ConfirmDelete(paths_of_the_selection, question, message);
// answering: Modal::ConfirmDelete(paths, question, msg) => if ui.dialog_danger(&question, &msg, ..) == Some(1) { delete(&paths) }
```

The message of the dialog names the captured target, so what the user reads is what is acted on.

### Fixed places

For a window laid out to a design of its own (the Music app): `region(rect, |ui| ..)` runs widgets inside a
rectangle; `area(rect)` tells what the pointer does on a rectangle the app drew (`hover`, `clicked`, `double`,
`menu`); `track(rect, &mut value, max)` is a slider without a number (`dragging`, `released`);
`search_field_w(text, placeholder, w)` is a search field of another width; `Icon::Glyph("name")` puts any shared
line icon (`include/icons.h`) on an icon button or a tile.

### Scroll areas

Content taller than its place goes into a scroll area. It has the scroll bar of lists and tables, takes the
wheel, clips to its view and, like every stateful widget, keeps its position by call order.

```rust
// widgets laid out as usual; their total height is the content
ui.scroll_area(FILL, |ui| {
    for p in &pages {
        ui.value_row(&p.name, &p.value);
    }
});

// content you draw yourself: only what is visible
ui.scroll_view(FILL, rows as i32 * ROW_H, ROW_H, |ui, view| {
    view.reveal(cursor as i32 * ROW_H, ROW_H);          // only when the cursor moved
    for i in view.visible_rows(ROW_H, rows) {
        let y = view.screen_y(i as i32 * ROW_H);
        ui.canvas().text(Font::Body, view.rect.x, y, &name[i], theme::fg());
    }
});
```

`ScrollView`: `rect` (visible part without the bar), `offset`, `id`, `screen_y(y)`, `content_y(y)` (the
pointer), `is_visible(y, h)`, `visible_rows(row_h, count)`, `reveal(y, h)`, `scroll_to(offset)`.

A widget of its own file in a `scroll_view` (inside the crate) uses `focusable(view.id)`,
`is_focused(view.id)`, `take_pointer(view.id)` on a press (focus, and the pointer while the button is held,
also outside the view) and `text_input_at(rect, ..)` for a rename field.

* Every `Surface::clip` and `clip_reset` inside an area stays inside its view.
* A click or hover on a part that is scrolled out of view reaches nothing. A drag that started inside keeps
  the pointer outside.
* A list or table inside an area takes the wheel while it has somewhere to scroll; otherwise the area does.
* In `scroll_area`, Tab into a control that is out of view scrolls it in.
* Dialogs and popup menus are called outside the area, last in the frame as always.

`ListItem::new(Icon::Folder, "name", "detail")`; icons: `None, Folder, File, Text, App, Package, System, Up, Key`.
A row tile is a 16 px square in the color of its kind with one of the design's shared icons on it, drawn at 10 px
(`include/icons.h`: `files`, `edit`, `apps`, `key`, `gear`, `up`); icon buttons draw `back`, `fwd` and `up`.
The toolkit has no shapes of its own. `gfx::Surface::icon12(name, x, y, color)` draws any of them, and
`appicon::draw(..)` the tile of an app (its icon, or a letter on the accent that belongs to its id).

Every widget is shown by the developer sample `uigallery` (`uigallery 2` and `uigallery 3` for its other pages).
It is not part of the system image: `make UI_GALLERY=1` builds an image that has it.

Files: `meokit::fs::{read_dir, read, read_to_string, write, create_dir, remove, rename, stat, exists, join,
parent, file_name}`, and `fs::File` for appending, seeking and `sync()`; clipboard: `sys::clipboard_text()` / `clipboard_set(..)`; other apps: `sys::launch("editor /a.txt")`;
console: `println!`.

`Editor` (`meokit::editor`): `Editor::new()`, `set_text(..)`, `.text`, `.dirty`, `.line_numbers`,
`line_col()`, `line_count()`, `insert(..)`, `undo()`, `redo()`, `can_undo()`, `cut()`, `copy()`, `paste()`,
`select_all()`, `goto_line(n)`. Positions are byte offsets kept on UTF-8 character boundaries, so text in any
language is never split inside a character. The line table is cached and only the visible lines are drawn: a
file of about 1 MB (25 000 lines) edits without delay in QEMU.

Files: `meokit::fs::{read_dir, read, read_limited, read_to_string, write, copy_file, copy_all, remove,
remove_all, create_dir, rename, stat, exists, join, parent, file_name, disk_usage}`. `read_limited` fails with
`Error::TOO_BIG` instead of returning a truncated file. Clipboard: `sys::clipboard_text()` / `clipboard_set(..)` (text, up to 1 MB, only while the window has the focus); other
apps: `sys::launch_args("editor", &[path])`, which quotes every argument so that a file name is never read
as a command and reports a line that would be too long for the launch call (159 bytes) instead of starting
anything; `sys::launch(line)` takes a command line of the app's own text only; console: `println!`.

### Tabs in the title bar

**Experimental.** A window with tabs carries them in its title bar. Open it with `ui::run_with_title_tabs` (the
height is that below the bar), keep one `ui::TitleTabs` for the window, and call `Ui::title_tabs` first in every
frame with the list and the active index. The app owns the list: the widget only says what the user did.

```rust
let mut strip = TitleTabs::default();
ui::run_with_title_tabs("Editor", 720, 400, move |ui| {
    let tabs: Vec<Tab> = docs.iter().map(|d| Tab::new(&d.name)).collect();
    match ui.title_tabs(&mut strip, &tabs, active) {
        TabsEvent::Select(i) => active = i,          // also a choice from the list behind the arrow
        TabsEvent::Close(i) => { /* remove it, or ask first */ }
        TabsEvent::New => { /* add one */ }
        TabsEvent::Move { from, to } => { /* move it */ }
        TabsEvent::Mute(i) => { /* mute or unmute its sound */ }
        TabsEvent::Menu { tab, x, y } => { /* the app's own menu for it: Ui::popup_menu */ }
        _ => {}
    }
});
```

A `Tab` has a title, a 12 pixel picture (an icon by name or the app's own pixels), `loading` (a still clock: a
spinner would keep the machine awake) and `sound`. The list behind the arrow is the widget's own (a dropdown's
list has no pictures): it closes on a click beside it or Esc, and Up, Down and Enter choose in it. `Ui::title_tabs_with` takes a function that draws one tab
from a `TabLook`, for an app that wants another shape; system apps do not use it. In full screen the widget draws
nothing. How the system shares the bar with the app: [gui.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/gui.md#tabs-in-the-title-bar). The sample is
`rust/c3apps/src/apps/tabsdemo.rs` in MeoOS.

**In `meoapp preview`** the system's bar is not drawn: the window has the Mac's own title bar, and below it the
top 26 rows hold the app's tabs, at the columns they have in MeoOS; the space at the left, where MeoOS has the
window buttons, stays empty. The bar as a whole can only be seen in MeoOS (`meoapp run`).

## 7. Drawing yourself and the C API

`ui.canvas()` returns a `gfx::Surface` with `blit` (a picture of the app's own; the version number it takes
must change when the pixels do), anti-aliased `rrect`, `border`, `circle`, `line`,
alpha-blended `fill`, `text(Font::{Body,Bold,Small,Large}, ..)` and `clip`. Window titles use `theme::FONT_BAR`.
Colors are `0xAARRGGBB` (`gfx::rgb`, `gfx::rgba`). Text is UTF-8 in JetBrains Mono (Latin, Latin Extended and the
Vietnamese range); regenerate or extend the glyph atlas with `tools/genfont.py` (SIL OFL font).

C code can use the same thing directly: `include/gfx.h` (drawing) and `include/win.h` (windows:
`win_create`, `win_surface`, `win_present`, `win_wait` ...); see `gui/app_gtest.c` for a 30-line C
example. The kernel has no floating point, so all of it is integer math.

## 8. Menus, theme and settings

An app declares its menus every frame, first thing in the closure. The display server draws them in the top
bar while the window has the focus and tells the app which item was chosen. The `widgets` template
(`meoapp new --template widgets`) is a complete example. `Menu` comes with `meosdk::prelude`.

```rust
ui.menubar("Editor", &[
    Menu::new("File").item("Open", "Ctrl+O").item("Save", "Ctrl+S").enabled(changed),
    Menu::new("Edit").item_hint("Copy", "Ctrl+C"),      // hint: shortcut shown only (the widget handles it)
    Menu::new("View").check("Line numbers", "Ctrl+Shift+L", numbers),
]);
if ui.menu_item("File/Save") { /* chosen from the menu, or Ctrl+S pressed */ }
```

| `Menu` method | The item |
|---|---|
| `item(label, shortcut)` | the toolkit also triggers it when the shortcut is pressed |
| `item_hint(label, shortcut)` | the shortcut is only shown: for keys a widget handles itself (Ctrl+C in a text field), so that the menu does not take them a second time |
| `check(label, shortcut, on)` | has a check mark while `on`; the app keeps the state |
| `enabled(on)` | applies to the item added last: disabled it is dimmed, and its shortcut does nothing |
| `sep()` | a separator |

A shortcut is written `[Ctrl+][Alt+][Shift+]key`, the key being one character, `F1` to `F12`, `Delete`,
`Insert`, `Enter`, `Home`, `End`, `PgUp` or `PgDn`. The pressed modifiers must be exactly those, and a single
character needs Ctrl or Alt.

The system adds its own items after the app's: "Close window" and "Quit" in "File", and the "Window" and
"Help" menus. Do not declare those yourself.

Limits: 4 menus besides "File", "Window" and "Help", their titles 34 characters together and 12 each; 20 lines
per menu, separators included, and 64 in all; a label of 39 bytes. What goes beyond is left out.

Colors come from `ui::theme` (section 4); `settings::*` reads and writes any setting, see
[settings.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/settings.md).

## 9. Keyboard and text (for app authors)

The full description is in [text-input.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/text-input.md). What an app author needs:

- **Text fields are complete as they are.** `text_input`, `password_input` and `text_area` handle caret and
  word movement, selection (keys and mouse), Ctrl+C/X/V with the system clipboard, undo/redo and word
  delete. Do not handle those keys yourself. An Edit menu should use `item_hint` (the shortcut is shown,
  the widget handles it) and call `Editor::undo/redo/cut/copy/paste` for the menu click.
- **Your own shortcuts still work.** A text field ignores every key that is not an editing key, so
  `ui.ctrl_key('s')` and `menu_item` shortcuts fire while a field has the focus. Avoid Ctrl+A, C, V, X, Y, Z
  for anything else.
- **Raw keys (terminals, games, custom editors).** Nothing in the display server takes keys away. If you
  call no text widget, you get everything:
  `ui.key_pressed() -> Option<Key>` for special keys (`key::ENTER`, `key::UP`, `key::ESC`, `key::F1` ..) and
  for any key held with Ctrl or Alt (`Key { code: 'c' as u32, mods: MOD_CTRL }` is Ctrl+C), and
  `ui.char_typed() -> Option<char>` for typed text. One of them per frame. If your app takes text, call
  `ui.text_input_active(false)` each frame while it has the keyboard, so that input methods apply to it;
  a terminal that wants plain keys simply does not call it.
- **Passwords.** Use `password_input`. It masks the text, cannot be copied or cut from, and is never seen
  by an input method. A custom password prompt calls `ui.text_input_active(true)`.
- **Clipboard.** `sys::clipboard_set(text)` and `sys::clipboard_text()` work only while your window has
  the focus; text only, up to 1 MB.

### Keyboard focus: Tab, Shift+Tab, Enter, Space

Every built-in control can be reached and used without the mouse. An app gets this for free.

- **Tab** moves the focus to the next control, **Shift+Tab** to the previous one, both wrap around. The
  order is the order in which the widgets are called in the frame. Disabled buttons are skipped.
- The focused control shows a 2 px **focus ring** in the accent color (`theme::focus_ring()`), drawn inside
  the control. The ring appears only after the keyboard moved the focus; a mouse click hides it again.
- **Enter or Space** press the focused button, tile, checkbox or toggle. Segmented controls, swatches and
  the sidebar are one Tab stop each; **arrow keys** change the choice.
- Keys go to the focused widget only. While a `list`, a `table` or a text field has the focus, Enter,
  Space, Escape and the arrows are its own (and stay visible to the app through `key_pressed()` and the
  `enter` result of `text_input`); no button reacts to them.
- In a `text_area` plain **Tab types an indent**. Shift+Tab and **Ctrl+Tab** leave the text area; Ctrl+Tab
  moves the focus from anywhere.
- An open **dialog** keeps Tab and Shift+Tab among its own buttons, and when it closes the focus returns
  to the control that had it. Where the focus starts is a rule of the design system:
  - `dialog`: on the confirm (last) button, so Enter confirms.
  - `dialog_danger`, for anything that deletes, resets or loses data: on **Cancel** (the first button), so
    Enter cancels and the user must press Tab or click to reach the red button. Use it for every
    destructive confirmation; put the safe button first and the destructive one last.
  - **Escape cancels** every dialog: it returns the first button's index.
- An app that handles the keyboard itself (a terminal) calls **`ui.grab_keyboard()`** every frame before
  its widgets: Tab then arrives as a key through `key_pressed()`, nothing moves the focus and Enter/Space
  press nothing.
- `ui.autofocus()` gives the next text field, list or text area the focus. Call it in the one frame where
  the field appears, not every frame, or Tab can never leave that field.

**Writing a new widget** (inside `ui.rs`): one line makes it part of the Tab order.

```rust
let id = self.id();
let (hover, down, clicked) = self.click_area(id, &r, enabled);   // mouse, Tab stop, Enter or Space
// ... draw ...
self.ring(&r, false);                                // the focus ring; true on an accent-colored widget
```

`click_area` is for everything that behaves like a button. A widget with its own keys (a list, a text
field) calls `self.focusable(id)` instead, draws its own focus state and reads `self.widget_key()`.

A widget with several choices uses `self.focus_choice(first_id, count, &mut selected, key::LEFT, key::RIGHT)`
instead, and a custom modal layer calls `self.focus_trap(default_first)` before its own widgets, as
`dialog` does (`true` = the focus starts on its first widget, as in `dialog_danger`). The
rules themselves are in `rust/meokit/src/focus.rs` (pure logic, tested on the host).

A window that is not the active one shows no focus ring: a focused text field has the plain border there.
In a dialog whose last button destroys something, Enter never presses that button: with the ring on it Enter
cancels, as it does before Tab, when Cancel has the focus. Space presses the button that has the ring.

## 10. Examples

| App | File | Shows |
|---|---|---|
| `hellogui` | `apps/hello.rs` | text input, buttons, labels |
| `counter` | `apps/counter.rs` | rows, checkbox, progress bar |
| `launcher` | `apps/launcher.rs` | tiles, starting other apps |
| `desktop` | `apps/desktop/` | a window at the bottom level (`ui::attach`), `icon_grid` at chosen places with name plates, popup menu with submenus, question windows |
| `explorer` | `apps/explorer.rs` | edge-to-edge layout, toolbar, `table_view` with sorting, prompts, context menu, file operations |
| `editor` | `apps/text_editor.rs` | text area with undo/redo, prompts, unsaved-changes flow |
| `clock` | `apps/clock/` | list rows laid out with `area` and `canvas`, a picker dialog, a second window (`run_over`), timed frames ([clock.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/clock.md)) |
| `music` | `apps/music.rs`, `apps/music/` | a layout of its own with `region` and `area`, scroll views, playing sound without a thread ([music.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/music.md)) |
| `photos` | `apps/photos/` | a picture drawn by the app (`blit`, `pointer_area`), tool toolbars, dialogs as windows (`run_over`); see [images.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/images.md) |
| `taskmgr` | `apps/taskmgr.rs` | meters, a dense table, a context menu, sampling with `request_frame_in`, End task |
| `terminal` | `apps/terminal.rs` | the shell on a pty, drawn without the toolkit (own glyph atlas); see `docs/terminal.md` |
| `prefs` | `apps/prefs.rs`, `apps/prefs/`, `ui_extra.rs` | sidebar, panels, switches, dropdowns, footer buttons, settings API, dialogs |

### The file chooser: Open and Save as

Every app asks for a file with the same window, `meokit::chooser`. It is a program of its own
(`filechooser`), so that a fault in it does not end the app that asked, and it runs as the signed-in user.
Only system apps can ask, as only they may start programs; on amd64, where apps cannot start programs yet,
Editor still asks for a typed path. **Planned:** asking from installed apps, which then get the open file.

The filter is `All`, `Text`, `Pictures`, or a list of the app's own: `Filter::Only("Subtitles", "srt,vtt")` lists
the files with these endings under that name, with "All files" as the other choice.

```rust
// ask once, keep the Chooser in the app's state
let mut chooser = chooser::choose_open(ui, Filter::Text, folder)?;       // "" = Documents, else the home folder
// or: chooser::choose_save(ui, Filter::Text, "untitled.txt", folder)?
// then in every frame, until it answers
match chooser.poll(ui) {
    Some(Answer::Chosen(choice)) => app.load(choice.path()),            // then drop the Chooser
    Some(Answer::Cancelled) => {}                                       // then drop the Chooser
    None => {}                                                          // still open
}
```

Asking returns at once and nothing blocks: the asking app keeps running and drawing while its window takes no
input. A change can still come from elsewhere, so an app checks that the answer may still be applied
(Editor asks about unsaved changes before it loads the chosen file). Keep one chooser per window. Dropping the `Chooser` closes the window, and so does
the end of the asking app. Cancel, Esc, the close button, a crash or a killed chooser are all `Cancelled`.

**Before sandboxed apps get files from it** the chooser has to be a trusted window: today injected input can
drive it and another app can cover it, which is acceptable only while the asker may open any file itself.

- **Window:** 560 x 360 as drawn, resizable and never smaller than that (Places and Devices as in Files, without the Trash; list or icons;
  the view settings are those of Files), opened over the asking window, which takes no input meanwhile (its title bar still works); the chooser has no
  cell in the top bar and moves, goes and closes with that window. It takes no click and no key for the first 300 ms.
- **Open:** Enter, double-click or Open takes the selected file and enters a folder. The list at the bottom
  left switches between the asked kind (`Text files`, `Pictures`) and `All files`.
- **Save as:** files are dimmed; clicking one puts its name in the field. A name that exists asks
  `Replace <name>?` with Cancel focused. A bad name, a folder that may not be written and a full disk that
  already shows when the file is begun are said in a dialog; writing can still fail later, so the app reports
  that itself. The button in the toolbar makes a folder.
- **Filters go by the name's ending.** The app that opens the file still checks its content.

The question travels in the chooser's arguments and the answer over a pipe, the path with its length before it
(`meokit/src/chooserproto.rs`, host-tested by `tools/test_chooser.rs`).

**Sizes of files and apps** are written the same way everywhere: `meokit::size::short(bytes)`. Units are B, K,
M and G in steps of 1024; one decimal below 100 (`4.1K`, `38.2M`), none from 100 up (`225K`, `212M`), so
everything below 1M stays in K (`920K`). The value is cut off, not rounded. Tested by `tools/test-input.sh`.

## 11. Files and Editor

**Files** (`explorer [folder]`) follows the Files pattern of design-system.md. Toolbar: back, forward and up
as icon buttons, the path field (type a path, Enter) and a search field that lists only the names containing
what is typed. Sidebar: Places (Home, Documents, Downloads and Pictures when the home folder has them, and Trash) and Devices (System,
the root folder; other volumes are not listed, because the system has no call that reports mounts). Table: Name and Size (a Modified column
appears when the file system keeps dates: `FS_HAS_MTIME` in folder.rs); click a
header to sort (again to reverse); double-click or Enter opens a folder, or a file in its app (the table of `assoc_rules.rs`: videos in Video, pictures in Photos, `.c3pkg` in Software, text in Editor; an archive is extracted by Archiver, and Compress and Extract here stand in the menu; the folder is reread when the window gets the focus back and for two seconds after a job went to Archiver). A type whose app is not installed (which only system apps may ask, `sys::app_exists`), or that no app shows, opens in none; right-click
for a menu (Open | Copy, Cut, Paste, Rename | Move to Trash | Info on an item; New, Paste, Select All,
Refresh on empty space). Status bar: `7 items, 1 selected (4.1K)` at the left (no size when a folder is selected), free space at the right. The file system
keeps no dates, so there is no Modified column; the list or icons switch of the pattern is left out until an
icon view exists.

Several items can be selected with Ctrl+click, Shift+click, Shift+arrows and Ctrl+A, then moved to the Trash, copied or
cut together; Open and Rename need exactly one. Delete permanently and Rename act on the items their dialog was opened
for. Paste never overwrites: an item whose name is taken is pasted as "name (copy)". A move inside the file
system is a rename; every other paste is copied a slice per frame (`fs::TreeCopy`) behind a progress dialog
with Cancel. A paste that is stopped or fails removes the file it was writing, keeps what was copied
completely and removes no original; a move by copying removes the originals only after everything was copied.

| Key | Action |
|---|---|
| Up, Down, Home, End, PgUp, PgDn; typing letters | move the selection; jump to a name |
| Enter / Backspace | open / go up |
| Alt+Left, Alt+Right | back, forward |
| Ctrl+N, F2 (or Ctrl+E) | new folder, rename |
| Del, Shift+Del | move to the Trash (no question), delete permanently (asks first; a folder goes with its content) |
| Ctrl+C, Ctrl+X, Ctrl+V | copy, cut, paste (a name that exists gets " (copy)" appended) |
| Ctrl+A, Shift+arrows, Esc | select all, extend the selection, clear it |
| Ctrl+L, Ctrl+R | edit the path, refresh |
| Ctrl+H, Alt+Home | show or hide hidden files, home folder |

**Trash.** Del and "Move to Trash" move the selected items one by one without asking; the status bar names
what could not be moved. An item whose drive has no Trash, or that finds the disk full, is offered for deleting
permanently instead ("This drive has no Trash." or "This cannot be undone."); it is never deleted without that
question. The Trash row of the sidebar shows what is in the user's trash ([trash.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/trash.md)): Name,
Original location and Deleted (newest first; click a header to sort), or the icon view. The toolbar has the
list and icons buttons (no View options), Restore and Empty Trash; the right-click menu Restore and Delete permanently
(also Del and Shift+Del there, both asking first). The status bar shows the number of items, the number
selected and the size of everything in the trash. There is no New, Paste, Rename, Info or Open inside the Trash,
and hidden files are always listed there. Alt+Left, Alt+Right and Backspace leave it as they leave a folder.
Empty Trash takes everything and therefore ends a search first. The Trash is read again when the window gets
the focus, and an action on an item that has since been replaced by another of the same stored name does
nothing. Every dialog acts on the items captured when it opened, its focus is
on Cancel, and Enter never deletes. Code: `apps/explorer_trash.rs`; texts and checks: `trash_rules.rs`
(host-tested by `tools/test-trash.sh`); test on a running system: `tools/files-trash-test.py`.

**Editor** (`editor [file]`) follows the Editor pattern. Toolbar: New, Open, Save (the default button,
enabled only while there are unsaved changes) and a Find field at the right: Enter selects the next occurrence from the caret on and starts again at the top
after the end. Save As, undo and redo and the clipboard are in the menus; Ctrl+N / O / S / Z / Y / X / C / V /
A, Ctrl+G go to line, Ctrl+W close. Open and Save As use the file chooser (above). Status bar: `Ln 12, Col 4` at the left; at the right `Plain text` (no
language is detected yet), the encoding (`UTF-8` or `Not UTF-8`) and the line ending found in the file (`LF`,
`CRLF` or `Mixed`). An unsaved document shows ` *` after its name in the title. There is no window menu: undo, redo,
the clipboard and Select All are in the editor's right-click menu; Ctrl+Shift+S saves under a new name,
Ctrl+Shift+L shows or hides the line numbers. **Planned:** one tab per open file,
keyword colors. A file of up to 16 MB opens (and of up to 4 million lines; 4 MB when it is not UTF-8). Saving writes a temporary file beside the target and renames it over the old one, so an error
(a full disk) leaves the file as it was and the text unsaved; a folder that may not be changed refuses the save,
also when the file itself may be written. Closing, New and Open ask
before unsaved changes are lost. Files are read and written as UTF-8 without any change to their bytes: a file whose
lines all end in CRLF is edited with LF and saved with CRLF again, one with both kinds is left as it is
(`eol.rs`, tested by `tools/test_eol.rs`); a
file that is not valid UTF-8 is shown with replacement characters and Save then asks for a new name, so the
original is not overwritten by accident. Files up to 4 MB are opened.
