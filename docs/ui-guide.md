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

On a fresh disk the QEMU window asks for the first account; create it there and the desktop starts. Lock with Leader+L or Ctrl+Alt+L; see [login-lock.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/login-lock.md). Leader is the Cmd or Win key;
its shortcuts are in [text-input.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/text-input.md#global-shortcuts), and in an app it works wherever Ctrl does.
The terminal has its own login (`root`, no password); apps started there appear once somebody is signed in
on the screen (`useradd tester` and `session login tester` do that from the terminal):

```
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
that keeps its size: its third title bar button stays in place in the line colour, without hover or click, and a double-click on the title bar does nothing, as on a dialog. `ui.min_size(w, h)` raises the smallest size where the layout needs more room.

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
- While a question of `run_over` is open, a close request, every request to open a file and a hand-off are kept and
  reach the app after the question closes. The window under the question takes no input and is not greyed out.
- One instance: `ui.open_requested()` gives the argument of a second start of the app, for one frame
  (`open_requested_path()` when it names a file, `open_requested_from()` for the argument as given with the caller's folder, `open_requested_args()` for all of several arguments). Several starts waiting at once are given one per frame, in order.
  Never drop unsaved work for it. An app with
  `multiple_instances` calls `ui.set_document(path)` so that a file is not opened twice
  ([apps.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/apps.md#one-instance)).
- Hand-off: `ui.handoff_requested()` is true once after another app handed something over; fetch
  it with `handoff::take()` ([handoff.md](handoff.md)), which also belongs at the start of the app. It carries no
  data, and one item waits per app, so leave the next one with the system while you still hold one.
- Drawing goes to a back buffer; only finished rows are copied to the window, so nothing half drawn is shown.
- The display server draws the window's frame line over the outermost columns and the last row of the window's
  pixels. `ui.w`, `ui.h`, the pointer and `canvas()` are the area inside that line, so a window asked for as
  w x h gives w-2 x h-1 to draw in; a maximized window keeps the line, and only a full screen one has none and gives all of it. Apps that draw with the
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

`ui.confirm_frames()` makes the toolkit ask when each published frame reaches the screen;
`ui.frame_unconfirmed()` is true until then, and the answer wakes the closure. An animation or a player that
draws its next picture only then does not run ahead of the screen ([frame-timing.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/frame-timing.md)).

`ui.double_buffer()` draws into a second buffer of the window and swaps it in, so that the screen never shows a
half drawn frame. It takes the place of the private back buffer and is given back in a pause like it; the next
frame waits only until the server has taken the last swap, so one frame can be on its way to the screen and one
queued. Without the buffer the toolkit goes on with one. Video's player uses it.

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
  secondary text, `disabled_fg()`, `hover_bg()`, `accent()` with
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
| `footer_switch(label, &mut bool, on_color)` | `bool` changed | a switch pinned under a list: a line, then a 24 px row with a small label; `on_color` fills the track while on |
| `spaced_rows(count, &mut Option<usize>, inset, paint)` | `bool` changed | selectable rows with a gap above each, for a table drawn to a design of its own; the app paints the cells. Up, Down, Home, End; one Tab stop |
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
| `dialog(title, message, &["Cancel", "OK"])` | `Option<usize>` pressed | a sheet in the window: `title` is the bold one-line question, `message` at most one dim line; the last button has the focus when it opens, so Enter confirms; Esc presses the first |
| `dialog_danger(title, message, &["Cancel", "Delete"])` | `Option<usize>` pressed | for a confirmation that deletes, resets or loses data: the last button is red and the focus starts on the first (Cancel), so Enter and Esc cancel; Tab then Enter, or a click, confirms |
| `form_dialog(window, title, width, body_h, &["Cancel", "Add"], danger, \|ui\| ...)` | `Option<usize>` pressed | a dialog with content of its own: `width` px (`theme::FORM_W`, 360, for one with fields), a title bar named `window`, `body_h` px for the content (rows of 24 px 4 px apart); Esc and the red dot press the first button |
| `form_window(...)`, the arguments of `form_dialog` | `Option<usize>` pressed | the same dialog as a window of its own over this one (`ui/form_window.rs`): system title bar; with no buttons it cannot be closed; the body may run more than once in a frame. A window whose loop the app runs itself shows `form_dialog` |
| `error_label(text)` | - | what is wrong, as a line of its own in the error colour |
| `form_error(text)` (in the body of a `form_dialog` or `form_window`) | | what is wrong, in the error colour at the left of the buttons; the dialog keeps its size |
| `choice(side, chosen, \|ui, x, y\| ...)` | `bool` clicked | a square to pick among several, painted by the closure; the chosen one has the accent line around it |
| `button_at(x, y, label)` | `bool` clicked | a button outside the layout, for a row taller than a button |
| `pixels(x, y, side, &[u32])` | | draw an opaque square picture |
| `progress_dialog(title, message, percent, "Cancel")` | `bool` button or Esc pressed | a sheet for work in progress, with a progress bar; call it every frame while the work runs, with `request_frame()` |
| `section_row(name, open)` | `true` when chosen | the heading of a section that opens and closes: a 24 px row with a line on top (8 px short of both ends), a chevron and the name in bold |
| `run_over(title, w, h, f)` | - | a question as a window of its own over this one: runs `f` like `ui::run` and returns when that window closes; this window takes no input meanwhile and is not greyed out. It keeps the picture it had, cut or filled with the background if it is resized and stretched if the interface size changes. A question opened in the first frame stands over what that frame drew before the call. The new window has no cell of its own in the top bar and is raised and minimized with this one (`win_set_over`) |
| `run_over_with(&win::Opts, f)` | - | `run_over` for a question that needs a place or flags of its own, in a window that keeps its size (its third title bar button is grey): the desktop's questions stand in the middle of the desktop and have no icon in the bar (`win::NO_CHIP`) |
| `run_over_yielding(&win::Opts, f)` | - | `run_over_with` for a question that gives way: when this window is asked to close (its button, sign out, shut down, restart) the question closes and the app gets `close_requested` in its next frame |
| `run_over_behind(&win::Opts, behind, f)` | - | `run_over_with` where `behind` draws this window: it runs when the question opens and whenever this window is resized or the theme or interface size changes, without input. `behind` opens no dialog and changes nothing of the app. Use it when the picture must follow those changes |
| `dialog`, `dialog_danger`, `prompt` | the button pressed | a question as a window of its own over the asking one (`ui/dialog.rs`): title bar with the app's name, one question, the consequence under it (wrapped), buttons. Ask in every frame while it stands; only the same question gets its answer. Escape and the close button answer the first button (Cancel); it takes no press or key for its first 300 ms. A window whose loop the app runs itself shows the sheet inside the window instead |
| `focus_next()` | - | the next widget drawn takes the keyboard focus, so Enter presses it; call it in a window's first frame |
| `frames_shown()` | `u32` | how many frames of this window reached the screen; use it, not a count of closure runs, to do something only once a frame is visible |
| `set_fullscreen(on)`, `is_fullscreen()`, `hide_pointer()` | `bool`, `bool`, - | cover the whole screen or give the frame back ([gui.md, "Full screen"](https://github.com/tuanvu0995/MeoOS/blob/main/docs/gui.md#full-screen)): entering works only right after a key press or click in the window, and the system also ends it, so ask `is_fullscreen()` every frame; the pointer can be hidden only while full screen, until it moves |
| `prompt(title, message, &mut String, "OK")` | `Option<bool>` | modal with a text field: `Some(true)` = OK / Enter, `Some(false)` = Cancel / Esc |
| `icon_grid(&[GridItem], &mut Selection, GridOptions, height)` | `GridResponse` | tiles with names: flow or placed cells, multi-selection with rubber band, keyboard, rename in the cell, names on plates for a picture behind (`plates`), `badges` marks shortcuts, events as of a table |
| `popup_menu(x, y, &["Open\tEnter", "-", "!Paste\tCtrl+V"])` | `Option<Option<usize>>` | context menu: `-` separator, `!` disabled, `#` heading, `+` checked, `=` checkable and off, the shortcut after a tab, drawn as the menu bar draws it (Ctrl or Ctrl+Shift and one character show the paw of the Leader key); `Some(None)` = dismissed, also when the window loses the focus (which closes drop-downs and text menus too) |
| `popup_menu_row(x, y, cells, &mut draw, items)` | `Option<Option<MenuChoice>>` | the same menu with one row of `cells` small pictures above the items; `draw(surface, i, cell, fill)` draws a 16 x 16 picture in the middle of the 28 x 28 `cell`, over `fill`; `MenuChoice::Picture(i)` or `Item(i)`. Left/Right move in the row, Down goes to the first item, Up from it returns to the row |
| `status_bar(text)`, `status_bar_parts(left, right, is_error)`, `status_bar_warning(yellow_text, right)` | | after `reserve_bottom(theme::STATUS_H)` |
| `ctrl_key('s')`, `key_pressed()`, `char_typed()`, `clicked_right()` | | keyboard and mouse queries |
| `autofocus()`, `has_focus()`, `is_active()`, `modal_open()` | | focus the next focusable widget; state queries |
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

Text fields and the text area have a right-click menu of their own (Cut, Copy, Paste, Select all; the text
area also Undo and Redo; a password field never cuts or copies). Items that cannot be used are dim. A right
click does not move the caret.

**Edit commands from the menu bar.** For an app whose fields are inside the toolkit (no `Editor` of its own to
call), one call asks what is possible and one sends a command to the field that has the keyboard:

```rust
let can = ui.edit_state(); // every frame, while declaring the menus
ui.menubar("Contacts", &[Menu::new("Edit")
    .item_hint("Copy", "Ctrl+C").enabled(can.copy)
    .item_hint("Paste", "Ctrl+V").enabled(can.paste)]);
if ui.menu_item("Edit/Copy") {
    ui.edit_command(EditCommand::Copy); // false: no field took it
}
```

`edit_state` is asked in every frame, before the menus, and `edit_command` only works after that.

The commands are Undo, Redo, Cut, Copy, Paste and SelectAll. The field carries one out with the code of its
shortcut, keeps the focus and the selection, and the right-click menu enables its items by the same rule
(`textmodel::edit_state`, host tests there). A password field allows only Paste and Select all and keeps no
undo copy. An app that does not call these is unchanged: its Edit menu keeps its own meaning, as the file
commands of Files do.

**Menus.** The system apps declare none yet: they call `ui.menubar("Name", &[])` and make every action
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
rectangle; `area(rect)` tells what the pointer does on a rectangle the app drew (`hover`, `pressed`, `clicked`, `double`,
`menu`). `pressed` holds while the primary button is down, was pressed on the rectangle and the pointer is still
on it; an app draws the hover fill and the pressed (line) fill from the two. `track(rect, &mut value, max)` is a slider without a number (`dragging`, `released`);
`end_inset(px)` keeps the right end of the next text field free for something drawn inside it;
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
* In `scroll_area`, `height_available` and `FILL` give the room left in the view as if it were not scrolled: a
  table that fills the view keeps its size, and `footer_row` goes right under the content when it has no room
  at the bottom.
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

**In `meoapp preview`** the system's bar is not drawn: the window has the Mac's own title bar, and below it the
top 26 rows hold the app's tabs, at the columns they have in MeoOS; the space at the left, where MeoOS has the
window buttons, stays empty. The bar as a whole can only be seen in MeoOS (`meoapp run`).

A `Tab` has a title, a 12 pixel picture (an icon by name or the app's own pixels), `loading` (a still clock: a
spinner would keep the machine awake) and `sound`. The list behind the arrow is the widget's own (a dropdown's
list has no pictures): it closes on a click beside it or Esc, and Up, Down and Enter choose in it. `Ui::title_tabs_with` takes a function that draws one tab
from a `TabLook`, for an app that wants another shape; system apps do not use it. In full screen the widget draws
nothing. How the system shares the bar with the app: [gui.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/gui.md#tabs-in-the-title-bar). The sample is
`rust/c3apps/src/apps/tabsdemo.rs`.

A window of `run_two` carries tabs when its `TwoWindows::title_tabs` says so: its `main_window` then calls
`Ui::title_tabs`, or `Ui::no_title_tabs` while there is nothing to show (the system draws the title), in every
frame and first. The strip is a drag target when `drop_rows` is called before `title_tabs`: the item is the tab
under the pointer, and the tab an accepting answer names (`Lit::Item`) is drawn in the hover color with a ring.
An app that closes tabs declares "Close tab" with the key `Leader+W` in its File menu while it has two or more:
the display server then gives it that key ([text-input.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/text-input.md#global-shortcuts)).

### Drag and drop

**Experimental.** Source: `ui/dragdrop.rs`, its arithmetic in `dragmodel.rs` (host test
`tools/test_dragmodel.rs`), the calls of `include/win.h` in `ui/dragsys.rs`.

The display server owns the pointer during a drag, draws the plate (icon, name or "3 items", one word) and
tells only the window under the pointer. A window that declares no target refuses, and is not drawn again
because a drag passes over it.

An app that opens dropped files needs one call for each window:

```rust
if let Some(items) = ui.accept_files(area, DragWord::Open, |name| name.ends_with(".txt")) {
    for item in items { /* item.name(), item.open() */ }
}
```

Call it after drawing what is in `area`, in every frame. It rings the area while a drop is possible, answers and
takes the files. A program of the system is told the names while the pointer is over the window, so a drop is
possible only when all of them are wanted; a sandboxed app learns them with the drop, and what `wants` refuses
is left out.

#### The detailed interface

For programs that drag things themselves or move files about (Files, the desktop).

A source:

```rust
ui.drag_source();                          // the next table, list, icon grid or sidebar
let event = ui.table_multi(..);
if let Some(item) = ui.drag_started() {    // held and moved 4 px
    ui.start_drag(&paths_of_the_selection, Icon::File);
}
```

A press on one of several selected items keeps the selection; a release without a drag selects that item
alone. Draw the dragged items faded while `drag_running()` is true. `drag_ended()` tells what the target did.

A target:

```rust
ui.drop_rows(ZONE, DropKinds::Files);      // or drop_rect(ZONE, kinds, rect) after drawing it
let event = ui.table_multi(..);
if let Some(over) = ui.drop_over(ZONE) {
    let lit = over.item.map_or(Lit::Zone, Lit::Item);
    ui.drop_answer(ZONE, lit, DragOp::Copy, DragWord::Copy);
    if ui.drag_held(800) { /* open the folder under the pointer */ }
    if let Some(drop) = ui.dropped(ZONE) {
        for item in drop.take() { /* item.name(), item.path(), item.open() */ }
    }
}
```

| Call | Does |
|---|---|
| `drag_source()` | the next list widget's items can be dragged |
| `drag_started() -> Option<usize>` | the item whose drag begins in this frame |
| `start_drag(paths, icon) -> bool` | drags files and folders |
| `start_private_drag(data, label, icon) -> bool` | drags something that only this window is told of, also outside it |
| `drag_running()`, `drag_ended()` | the source's own drag |
| `drop_rows(zone, kinds)`, `drop_rect(zone, kinds, rect)` | declare a target, every frame |
| `drop_over(zone) -> Option<DragOver>` | the drag over it: item, rectangles, pointer, modifiers, kind, count, allowed operations |
| `drag_paths()` | the paths before the drop; only programs of the system are told |
| `drop_answer(zone, lit, op, word)` | what a drop would do; `DragOp::None` refuses and lights nothing |
| `drag_held(ms) -> bool` | once, when the pointer has stayed that long on the item the answer named, lit or refused |
| `drop_row(zone, i) -> Option<Rect>` | where a row of a sidebar target stands |
| `sidebar_marks(&[RowMark])`, `sidebar_mark_chosen() -> Option<usize>` | a mark at the right end of rows of the next sidebar (a 12 px icon in a 16 px box): a small button, or a still sign; the row clicked on its button is not chosen |
| `ui::wake_windows()` | from another thread of the program: every window runs its closure again, soon |
| `sidebar_menu() -> Option<usize>` | the sidebar row a right click fell on |
| `sidebar_middle()`, `row_middle()` | the sidebar row, or the row or item of the last table or icon grid, a middle click fell on (pressed and let go on it); it neither selects nor opens. A right click is the second button only |
| `dropped(zone) -> Option<Dropped>` | the drop; `take()` gives the items, once |

A private drag is over every target that takes its kind, also with the pointer outside it: a window with several
such targets answers only for the one whose rectangle (`DragOver::rect`) holds the pointer.

The widgets light an item (hover color and ring), ring a whole target, draw the 2 px line between rows (ring and
line in `theme::accent_line()`) and
scroll while the pointer is near their top or bottom edge. A sidebar that does not fit scrolls, and
`dim_rows` before it draws rows faded. A selected row or tile has no selection fill while it is a target, or
while it is faded in the window whose drag is running; the fill returns afterwards. A sidebar row that is
selected and faded otherwise has the hover color. A sandboxed app is given base names and, for
regular files, open descriptors; it can't start a file drag.

## 7. Drawing yourself and the C API

`ui.canvas()` returns a `gfx::Surface` with `blit` (a picture of the app's own; the version number it takes
must change when the pixels do), anti-aliased `rrect`, `border`, `circle`, `line`,
alpha-blended `fill`, `text(Font::{Body,Bold,Small,Large}, ..)` and `clip`. Window titles use `theme::FONT_BAR`.
Colors are `0xAARRGGBB` (`gfx::rgb`, `gfx::rgba`). Text is UTF-8 in JetBrains Mono (Latin, Latin Extended and the
Vietnamese range); regenerate or extend the glyph atlas with `tools/genfont.py` (SIL OFL font).

C code can use the same thing directly: `include/gfx.h` (drawing) and `include/win.h` (windows:
`win_create`, `win_surface`, `win_present`, `win_wait` ...); see `gui/app_gtest.c` for a 30-line C
example. The kernel has no floating point, so all of it is integer math.

The pointer is the arrow over your window unless you ask otherwise: the text widgets ask for the I-beam
themselves, and a widget you draw calls `ui.set_pointer_shape(meokit::win::Pointer::Grab)` (or another shape) in
every frame in which it applies. The shapes and their rules: [pointer.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/pointer.md#shapes-and-motion).

## 8. Menus, theme and settings

An app declares its menus every frame, first thing in the closure. The display server shows them in the top bar
(File, Edit, View, the app's own, Window, Help; it adds "Close window", "Quit", the window items and all of Help:
[gui.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/gui.md#the-top-bar)) and tells the app which item was chosen:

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

A shortcut is written as `Ctrl+O`, which the paw presses too. `Leader+W` is one that only the paw presses.

A shortcut is written `[Ctrl+][Alt+][Shift+]key`, the key being one character, `F1` to `F12`, `Delete`,
`Insert`, `Enter`, `Home`, `End`, `PgUp` or `PgDn`. The pressed modifiers must be exactly those, and a single
character needs Ctrl or Alt.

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
| `desktop` | `apps/desktop/` | a window at the bottom level (`ui::attach`), `icon_grid` at chosen places with name plates, popup menu with submenus, question windows |
| `explorer` | `apps/explorer.rs` | edge-to-edge layout, toolbar, `table_view` with sorting, prompts, context menu, file operations |
| `editor` | `apps/text_editor.rs` | text area with undo/redo, prompts, unsaved-changes flow |
| `calendar` | `bin/calendar/` | views drawn on the canvas with hit areas, a scrolling time grid, a context menu, form dialogs, an editor in a second window (`run_over`), keys and timed frames ([calendar.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/calendar.md)) |
| `capture` | `bin/capture/` | windows of its own without the toolkit: its own drawing and event loop, a covering window ([capture-design.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/capture-design.md)) |
| `clock` | `apps/clock/` | list rows laid out with `area` and `canvas`, a picker dialog, a second window (`run_over`), timed frames ([clock.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/clock.md)) |
| `music` | `apps/music.rs`, `apps/music/` | a layout of its own with `region` and `area`, scroll views, playing sound without a thread ([music.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/music.md)) |
| `photos` | `apps/photos/` | a picture drawn by the app (`blit`, `pointer_area`), tool toolbars, dialogs as windows (`run_over`); see [images.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/images.md) |
| `taskmgr` | `apps/taskmgr.rs` | meters, a dense table, a context menu, sampling with `request_frame_in`, End task |
| `terminal` | `apps/terminal.rs` | the shell on a pty, drawn without the toolkit (own glyph atlas); see `docs/terminal.md` |
| `prefs` | `apps/prefs.rs`, `apps/prefs/`, `ui_extra.rs` | sidebar, panels, switches, dropdowns, footer buttons, settings API, dialogs |

System Settings has a **Sharing** page after Network: every shared folder in one place ([sharing.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/sharing.md)).

### Print

Every app prints with the same dialog, `printkit::dialog::print`: a preview at the left and the choices at the
right, "Save as PDF" as the only printer today ([print.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/print.md)).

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
// or: chooser::choose_save_as(ui, folder, "lake.jpg", &FORMATS, 0, 85)?   (below)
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

**A sandboxed app** calls `choose_open` the same way, right after the user's click or key press; the system
starts the chooser for it as a trusted window ([sandbox-design.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/sandbox-design.md#a-file-the-user-picks)).
Its `Choice` has no path: `path()` is empty, `name()` is the base name and `file()` gives the file, open for
reading. `folder` is not used, and `choose_save` is not offered to it yet. The chooser of a system app is an
ordinary window, which injected input can drive and another app can cover: acceptable only while the asker may
open any file itself.

- **Window:** 560 x 360 as drawn, resizable and never smaller than that (Places and Devices as in Files, without the Trash; list or icons;
  the view settings are those of Files), opened over the asking window, which takes no input meanwhile (its title bar still works); the chooser has no
  cell in the top bar and moves, goes and closes with that window. It takes no click and no key for the first 300 ms.
- **Open:** Enter, double-click or Open takes the selected file and enters a folder. The list at the bottom
  left switches between the asked kind (`Text files`, `Pictures`) and `All files`.
- **Save as:** files are dimmed; clicking one puts its name in the field. A name that exists asks
  `Replace <name>?` with Cancel focused. A bad name, a folder that may not be written and a full disk that
  already shows when the file is begun are said in a dialog; writing can still fail later, so the app reports
  that itself. The button in the toolbar makes a folder.
- **Save as with formats** (`choose_save_as(ui, folder, name, formats, format, quality)`, each format a
  `Format { label, ext, quality }`): the strip at the bottom is 64 px with the name on one row and, below it, the
  format, the quality (1 to 100 %) for a format that has one, and the buttons. Changing the format changes a
  listed ending of the name and keeps any other name; typing a listed ending chooses its format; on Save a name
  without a listed ending gets that of the chosen format (`a.b` becomes `a.b.jpg`), and the Replace question
  names that file. Enter saves, Escape cancels. `Choice::format()` and `quality()` tell what was chosen. At most
  four formats, a label of up to 11 bytes (four long ones do not fit beside the quality), an ending of up to
  8 letters and digits; a format beyond that is left out. With one format or none the window is the plain one.
- **Filters go by the name's ending.** The app that opens the file still checks its content.

The question travels in the chooser's arguments and the answer over a pipe, the path with its length before it,
after the format and quality where formats were offered (each side holds what it reads to the limits)
(`meokit/src/chooserproto.rs`, host-tested by `tools/test_chooser.rs`).

**Sizes of files and apps** are written the same way everywhere: `meokit::size::short(bytes)`. Units are B, K,
M and G in steps of 1024; one decimal below 100 (`4.1K`, `38.2M`), none from 100 up (`225K`, `212M`), so
everything below 1M stays in K (`920K`). The value is cut off, not rounded. Tested by `tools/test-input.sh`.

## 11. Files and Editor

**Files** (`explorer [folder]`) follows the Files pattern of design-system.md. Toolbar: back, forward and up
as icon buttons, the path field (type a path, Enter) and a search field that lists the matching names of the
folder and of the folders below it (below, "Search"). Sidebar: Places (Home; Documents, Downloads, Music, Pictures and Videos, each when the home folder has it; and Trash; the Open and Save window has the same rows without the Trash) and Devices (System,
the root folder; other volumes are not listed, because the system has no call that reports mounts). Table: Name, Size and
Modified ("24 Dec 09:15", with the year instead of the time when it is another year; empty when unknown, and the
column is left out while no listed time is known); click a
header to sort (again to reverse); double-click or Enter opens a folder, or a file in its app (the table of `assoc_rules.rs`: videos in Video, pictures in Photos, songs in Music (`mp3`, `flac`, `ogg`, `opus`, `wav`, `m4a`, `aac`), `.c3pkg` in Software, text in Editor; an archive is extracted by Archiver, **Share...** under Open in a folder's menu shares it on the local network ([sharing.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/sharing.md)); and Compress and Extract here stand in the menu; the folder is reread when the window gets the focus back and for two seconds after a job went to Archiver). A picture never opens as text, also one that no app here shows (TIFF, QOI, SVG, HEIC, AVIF, ICO). A type whose app is not installed (which only system apps may ask, `sys::app_exists`), or that no app shows, opens in none; right-click
for a menu (the table in `apps/explorer_menu.rs`). On an item: Open, Open in new tab (a folder), Open with, Show in folder (a search result), Pin to sidebar (a folder), Open in Terminal (a folder), Preview, Share... (a folder) | Cut, Copy, Paste, Copy path, Rename, Duplicate | Compress, Extract here | Move to Trash | Info. On empty space: New | Paste, Copy path | Open in Terminal | Select all, Refresh. The window's menus: File (New folder, New window, New tab, Close tab (with two tabs or more), Open, Rename, Duplicate, Info, Share..., Compress, Move
to Trash, Restore, Empty Trash), Edit (Undo, Redo, Cut, Copy, Paste, Copy path, Select all), View (List, Icons, the three icon sizes, sort
by name, size or modified, Hidden files, File extensions, Refresh; the toolbar has no options button) and Go (Home, Trash, Go to path..., Open in Terminal). Status bar: `7 items, 1 selected (4.1K)` at the left (no size when a folder is selected), free space at the right. In the icon view pictures, videos (with a small play mark) and songs with a cover show a
thumbnail ([images.md, "Previews"](https://github.com/tuanvu0995/MeoOS/blob/main/docs/images.md#previews-thumbs)).

**Search.** The open folder is filtered at once: every typed word has to occur in the name, in any order, with
case and accents ignored (the matching of quick search; the Trash and the file chooser filter the same way).
From two characters on, 200 ms after the last key, the folders below are searched too
([search.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/search.md#search-in-files)). Matches are listed in the list's own order (folders first, then the
chosen column), a few times a second; the selected row stays selected and in view. In the list the name of a
match is followed by its folder, from the open one, dim and cut at its start when there is no room, and left out
when fewer than about six characters of it would fit; the icon view shows names only. While nothing has matched
yet the list stays empty; "Nothing found" is said once the search is over. The status bar says "12 found", "12 found, searching..." while it runs, and "1000+ found" when not every
match is listed (at most 1000). Every command works on the item where it is: Open, Preview, Info, Rename,
Duplicate (beside each original), Cut, Copy, Copy path, Compress, Share, Trash, drag and Undo, and the menu
adds **Show in folder**, which goes to the item's folder and selects it (of an item of the open folder: it ends the search and selects it). Paste, New and a drop on empty space are
off while results are listed. After a rename, a move, the Trash or an undone step only the rows concerned change;
the folders are not searched again (Refresh does). Escape empties the field and brings the folder back with the
selection and scroll place it had; a new key or leaving the folder stops a search under way.

**Commands on the selection.**

- **Open with** (right-click only; the menu bar has no submenus) lists the installed apps that open every
  selected file, by the table of `assoc_rules.rs`: the app a double click would start first, then the others
  by name. It is not there with a folder selected or when no app opens them all. It shows the files and does
  not change which app is the usual one. Installed packages declare no file types, so only system apps are
  listed.
- **Duplicate** (Ctrl+D) copies the selection into its own folder through the paste job, under the names a
  Ctrl drag onto its own folder gives ("a (copy).txt"), and selects the copies.
- **Copy path** puts the full paths on the clipboard as text, one a line; with nothing selected, the folder's.
  A path with control characters is refused: a line break would make two lines of it.

- **Open in Terminal** starts a Terminal window whose shell is in the folder: the one clicked, or from Go and
  the empty space the one shown. A search result's own path is used.

**Undo and redo** (Edit menu; Ctrl+Z and Ctrl+Shift+Z, not while a name is typed or a text field has the
keyboard) take back and repeat moves, renames, moves to the Trash, restores, copies, duplicates and new
folders and files. A step is one action, however many items. Each window has a list of its own, in memory, of
at most 20 steps: the window that did the work can undo it (after a drag that is the target's), and the list is
gone with the window. A new action clears what could be redone.

- Undoing a copy or a new item moves it to the Trash; nothing is deleted for good.
- An item moves only while it is still the one that was left there (drive, type and file number; size where the
  file system gives no number) and the place it goes to is free. Otherwise it stays, the status bar says why,
  and it leaves the step.
- Moves between drives go through the copy job.
- Not covered, and left in the list as it is: Empty Trash, deleting for good, Compress, Extract, and items that
  replaced others.

Code: `undo.rs` (the list, host test `tools/test_undo.rs`) and `apps/explorer_undo.rs`.

Only a paste after Cut empties the clipboard, and only while it still holds what was cut; a move by drag
leaves it alone (`Transfers::paste_cut`).

**Preview.** Space, or Preview in an item's menu, opens a second window for the selected item, in the list and
the icon view (not in the Trash). A picture or a frame of a video is shown in a window sized to its ratio, at
most 358 px on a side and never enlarged; a song with its cover, title, artist and album; anything else with its
tile and name. The status bar says which item of how many, and what is known of it. It follows the selection;
the arrows go to the next or previous item; Space and Escape close it, in either window. Space stays part of a name while one is
being typed to jump to it or to rename. A video has a play mark that opens it in Video. It closes when the
folder is left, when Files closes and when a paste needs the second window.

**Tabs.** A window has one tab until a second is made; then the tabs are in its title bar
(the toolkit's strip, [gui.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/gui.md#tabs-in-the-title-bar)), and the bar goes again with the last but one. A tab
is called like its folder ("Home", "Trash", "System", else the folder's name, a drive's by its name) and has the
folder's sidebar icon. **New tab** (paw+T, or "+") opens the current tab's folder; **Open in new tab** in a
folder's menu opens it right of the current tab, in the background. **Close tab** is paw+W (each tab also has a
close button), and **Close window** is then paw+Shift+W; with one tab paw+W closes the window. Ctrl+PgDn and
Ctrl+PgUp change tabs. At most 32.

Each tab has its own folder, Back and Forward, selection, scroll place, view (list or icons, sort) and search;
the clipboard, Undo and the copies under way are the window's, so a copy goes on when its tab is changed or
closed. A tab that is not shown keeps only these, no list of files: its folder is read again, and its search
made again, when it is shown. A name being edited is given up, as by a click elsewhere. A tab whose folder is
gone shows the nearest folder above it and says why. A **middle click** on a folder of the list or the icons, or on
a folder's row of the sidebar, opens it in a tab behind; on a tab of the title bar it does nothing. Code: `apps/explorer_tabs.rs`, `tablist.rs` (the list, host test `tools/test_tablist.rs`).

**Drag and drop.** Rows and tiles are dragged, one or several; a press on one of several selected items keeps
the selection. They stay where they are, icon and name at 55 % without the selection fill, until the drag ends;
the selection shows again when nothing took them. Targets: a folder (row or tile), the empty
part of the list or icons (the folder shown), the sidebar's folders and Trash, the tabs, and anywhere in the Trash view. On
the same drive the items move, to another drive they are copied; Ctrl copies, Shift moves; on Trash they are moved
to the Trash. A folder on itself or into its own subfolder is refused, and so are items onto the folder they are in,
except with Ctrl, which makes copies. A tab under the pointer for 0.8 s is shown and the drag goes on there; the tab of the items' own folder is not
lit, but is shown too. A folder under the pointer for 0.8 s opens and the drag goes on there; the next one
opens only once the pointer has moved at least 4 px since. The
rules are `drag_rules.rs` (host test `tools/test_drag_rules.rs`; `judge` is what Files and the desktop ask); moving and copying is the same code as paste,
with its progress window and its question about a name that is taken. A window that lost items to another program
is looked at again for two seconds after the drop, and whenever it gets the focus.

**Drives.** Devices lists "System" and then, by disk and partition, a row for each volume of an outside disk that
can be mounted and for each mounted volume of another disk; the rules are `drives_rules.rs` (host test
`tools/test_drives.rs`), what is asked of the system is `drives.rs`, and what the window does is
`apps/explorer_drives.rs`. A row is named by the volume's label, else the disk's model. A click mounts a volume
that is not mounted and opens it. A mounted row has an **eject mark** at its right end; "Eject" is also in the row's
right-click menu (Open, Open in new tab | Eject | Info; paw+E and paw+I act on that drive while it is open, and
paw+I also when the sidebar has the keyboard) and in the File menu with paw+E, which is off unless the
folder shown is on a drive (on one, Ctrl+E still renames). While the window writes to the drive (a copy into it
or a move out of it), or the eject waits for the last writes, a still clock stands in place of the mark and Eject
is off. A long name is cut before the mark.

- **Eject** takes every mounted volume of the disk. First every tab of this window in it goes to Home, the preview
  closes and the thumbnail helpers stop; the unmounting runs in a thread of its own. Afterwards the disk has no row
  in any window until it is plugged in again or Disks mounts it. A file held open by another program gives
  "<name> is in use" with "Try again" (the system does not say which file); a write that fails is said in a dialog,
  as the last changes may not be on the drive.
- **A drive that is pulled out** loses its row. A tab in it shows "Folder not found" and its path, also when another
  drive with the same label is mounted on that folder later; Back does not lead into it again. If files were being
  copied or moved, "<name> was removed" says how many items were not, and their rows leave the Copying window.
- **A read-only drive** (the volume's own flag) shows "Read only, <free> free" in the status bar. New, Paste, Rename,
  Duplicate, Compress, Extract, Move to Trash and Cut are off, and a drop on it is refused; copying from it works.

The list is asked for, and a drive mounted, in a thread, so that a disk that answers slowly or was just pulled
does not hold the window. Windows are told of drives by a watch on `/volumes` ([disks-design.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/disks-design.md)) and also ask when they
get the focus. The free space in the status bar is that of the volume the folder is on.

A copy or move **to a drive is stored before it is shown as done**: at its end the volume is synced (an fsync of
one file of it, in a thread), and a failure of that is the job's error. Until then the job is under way, so the
drive cannot be ejected from the window. Should it be pulled, an item counts as copied or
moved only if the volume was synced after it, and Undo offers no other. A move removes a source only after what replaces it is synced,
folders included, also where that is the system's volume and the source is on another drive.

**Pinned folders.** A sidebar group "Pinned" between Places and Devices, shown while something is pinned. Folders
are pinned by dragging them between two pinned rows (the upper or lower quarter of a row), under the last place
while nothing is pinned, or with **Pin to sidebar** in their menu; a 2 px line shows the place. Rows are reordered by
dragging, and removed by dragging them out of the sidebar or with **Unpin** in their menu; neither touches the
folder. At most 32. They are stored per user in `<home>/.appdata/files/pins`, one path on each line; the setting
`files.pins` counts the changes so that every window reads them again. A pin follows a rename or a move made in
Files (`pins::renamed`, for other programs too) and goes when its folder is moved to the Trash. A pinned folder
that is not there stays, at 55 %, takes no drops, and a click shows "Folder not found" with **Unpin**. A sidebar
that does not fit scrolls.

**Closing during a paste.** While a copy or move runs, logging out, shutting down and restarting wait for it
([lifecycle.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/lifecycle.md)): the panel lists Files with "Copying 3 items" or "Moving 1 item". The paste's
window opens at once, Files' main window closes, and the paste's window goes when the work is done.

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
list and icons buttons, Restore and Empty Trash; the right-click menu Restore and Delete permanently
(also Del and Shift+Del there, both asking first). The status bar shows the number of items, the number
selected and the size of everything in the trash. There is no New, Paste, Rename, Info or Open inside the Trash,
and hidden files are always listed there. Alt+Left, Alt+Right and Backspace leave it as they leave a folder.
Empty Trash takes everything and therefore ends a search first. The Trash is read again when the window gets
the focus, and an action on an item that has since been replaced by another of the same stored name does
nothing. Every dialog acts on the items captured when it opened, its focus is
on Cancel, and Enter never deletes. Code: `apps/explorer_trash.rs`; texts and checks: `trash_rules.rs`
(host-tested by `tools/test-trash.sh`); test on a running system: `tools/files-trash-test.py`.

**Editor** (`editor [file]`) follows the Editor pattern. Its commands are in the window's menus: File (New, Open,
Save, Save as, Print, Close a tab), Edit (Undo, Redo, the clipboard, Select all, Find, Replace, Go to line), Code
(the carets and line commands) and View (Line numbers, Syntax colours, Word wrap, Next and Previous tab, which
are dimmed with one tab, and Language..., the same list as the status bar's). Ctrl+N / O / S / Shift+S / P / W,
Ctrl+Z / Y or Shift+Z / X / C / V / A, Ctrl+F find, Ctrl+H replace, F3 and Shift+F3 next and previous match, Ctrl+G
go to line, Alt+Z word wrap. Print shows the shared dialog ([print.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/print.md)) for the tab in front: its text
as stored, without colors; what another program asks to open arrives once the dialog is closed, and closing the
window closes the dialog first and then asks about unsaved changes (`apps/text_editor/print.rs`).
A file that is not UTF-8 is shown with replacement characters and is read only; Save asks for another name, which
makes a UTF-8 copy, and nothing writes over the file itself.
A file of an installed language is colored, indented and has line numbers ([languages.md](https://github.com/tuanvu0995/MeoOS/blob/main/docs/languages.md)).

Files dragged onto the window open in tabs ("Open" on the plate): those Files would open in the Editor, with the
limits and messages of Open. A picture or another app's file is refused.

**Tabs.** One window holds up to 16 files. Ctrl+N makes a new tab, Ctrl+W closes the one in front (the last one
closes the window), Ctrl+PgDn and Ctrl+PgUp step through them, a click on a tab brings it to the front; the tabs
show once there are two. Open puts a file in a new tab, or in the empty one in front, and a file already open goes
to its tab (a link and its target are one file). There is one Editor: opening a file from Files, the Desktop or
search raises its window and opens a tab there, and a launch without a file only raises it; what arrives while a
question or the file chooser is up opens once that is answered. A program typed at a shell is a new process of its
own, as for every app ([apps.md, "One instance"](https://github.com/tuanvu0995/MeoOS/blob/main/docs/apps.md#one-instance)). Each tab keeps its own text, carets, undo steps, scroll position and language; Word wrap and Syntax
colours belong to the window. Unsaved changes show as ` *`; closing a tab asks for it alone, and closing the
window, logging out and shutting down ask for every unsaved one in turn ("2 documents have unsaved changes").
Save as onto the file of another tab closes that tab once the file is written; if it has unsaved changes nothing is
written and the status bar says that the file is open there.
The open texts hold at most 64 MB together (with line numbers and undo steps a text takes up to twice its size);
a file that would pass that is not opened and the status bar says why. Code: `apps/text_editor/tabs.rs`.

**Find and replace** is a bar above the text: the words to find (Enter next, Shift+Enter previous, both going
round at the ends), how many there are, `Aa` (upper and lower case differ), `W` (whole words only), up, down and
close; Replace adds the replacement with Replace (this match, then the next) and All (every match, one step of
Undo). Tab goes from the words to find to the replacement and then to the buttons, Shift+Tab back. Plain words, no patterns; a selection within one line is what Find starts with; Esc closes the bar and
returns to the text. The other matches lie on the line color, and so do the other places of a selected word. The current
line stays lit with selections, under an open menu and in Go to line, not while finding. Ctrl+G shows the same kind of bar for a line number. The search reads the text where it is
(`find.rs`, host-tested by `tools/test_find.rs`); matches are counted up to 9999.

**Several carets.** Ctrl+D selects the word, then adds the next place with the same text (same case, going round);
Ctrl+Shift+L selects all of them; Ctrl+Alt+Up or Down adds a caret a line above or below; Alt+click adds a caret,
or takes away the one clicked (never the last); Shift+Alt+drag selects a column, in characters as displayed (rows
that end before it get no caret); Ctrl+Alt+drag adds a selection. Ctrl+U takes back the caret added last, Esc
returns to one. Typing, Backspace, Delete, Enter, Tab, the arrows, Home, End, word steps, Shift selection, Cut,
Copy and Paste act on all of them; a paste with as many lines as there are carets gives a line to each. One action
is one step of undo, which brings every caret back. The status bar shows the number of selections; at most 10,000.

**Mouse.** A double click and drag selects by words, a triple click by lines, a press on the line numbers selects
lines, a drag past the edge scrolls, Alt and the wheel scroll five times as fast. Dragging the selection moves it,
with Ctrl held at the release copies it, as one step of undo; a drop inside itself, Esc and a drag that loses the
window change nothing.

**Lines** (the Code menu): Alt+Up and Down move them, Ctrl+Shift+D duplicates, Ctrl+Shift+K deletes, Tab and
Shift+Tab indent and unindent a selection, Ctrl+/ comments the lines out and back.

All of this belongs to a multi-line editor that asks for it (`Editor::allow_carets`; code:
`textmodel/multi.rs`, `ui/textmouse.rs`); other text areas only gain the triple click that selects a line.

Open and Save As use the file chooser (above). Status bar: `Ln 12, Col 4` at the left; at the right the language (a click lists them),
the encoding (`UTF-8` or `Not UTF-8`) and the line ending found in the file (`LF`,
`CRLF` or `Mixed`). An unsaved document shows ` *` after its name in the title. 
A file of up to 16 MB opens (and of up to 4 million lines; 4 MB when it is not UTF-8). Saving writes a temporary file beside the target and renames it over the old one, so an error
(a full disk) leaves the file as it was and the text unsaved; a folder that may not be changed refuses the save,
also when the file itself may be written. Closing, New and Open ask
before unsaved changes are lost. Files are read and written as UTF-8 without any change to their bytes: a file whose
lines all end in CRLF is edited with LF and saved with CRLF again, one with both kinds is left as it is
(`eol.rs`, tested by `tools/test_eol.rs`); a
file that is not valid UTF-8 is shown with replacement characters and Save then asks for a new name, so the
original is not overwritten by accident. Files up to 4 MB are opened.
