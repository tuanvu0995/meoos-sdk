//! c3ui: a small immediate-mode GUI toolkit.
//!
//! You describe the interface in a closure that runs once per event. Widgets are function calls that
//! draw themselves and tell you what the user did:
//!
//! ```ignore
//! let mut n = 0;
//! c3ui::run("Counter", 280, 170, |ui| {
//!     ui.title(&format!("{}", n));
//!     ui.row(|ui| {
//!         if ui.button("−") { n -= 1; }
//!         if ui.primary_button("+") { n += 1; }
//!     });
//! });
//! ```
//!
//! Layout is automatic: widgets stack from the top; `row` puts them side by side. Widget state (focus,
//! cursor, scroll position) is matched to widgets by call order, so keep the order of stateful widgets
//! stable from one call to the next (put optional ones last, or use `id_skip`).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::intake::{Kind, Notice};
use crate::editor::{self, Cursor, Editor, History, Opts, Outcome, SystemClipboard};
use crate::gfx::{char_width, font_height, text_width, Color, Font, Surface, ICON10};
use crate::scrollmodel;
use crate::textmodel;
use crate::sys;

mod buffer;
mod dialog;
mod frame;
mod layout;
mod scroll;
mod tools;
mod area;
mod title_tabs;
pub use title_tabs::{run_with_title_tabs, Tab, TabArea, TabColors, TabLook, TabPicture, TabSound, TabsEvent, TitleTabs, MAX_TABS};
pub use tools::Pointer;
pub use crate::layoutmodel::Size;
pub use area::{Area, Track};
pub use scroll::ScrollView;

// ---- window system types (win.h) ----
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct RawEvent {
    kind: u8,
    button: u8,
    mods: u8,
    down: u8,
    x: i32,
    y: i32,
    key: u32,
    ch: u32,
}

extern "C" {
    fn win_create(title: *const u8, w: i32, h: i32) -> i32;
    fn win_set_over(id: i32, base: i32) -> i32;
    fn win_close(id: i32);
    fn win_present(id: i32);
    fn win_set_no_capture(id: i32, on: bool) -> i32;
    fn win_present_rect(id: i32, x: i32, y: i32, w: i32, h: i32);
    fn win_wait(id: i32, ev: *mut RawEvent, timeout_ms: u32) -> i32;
    fn win_set_title(id: i32, title: *const u8);
    fn win_set_menus(id: i32, spec: *const u8);
    fn win_is_fullscreen(id: i32) -> bool;
    fn win_set_resizable(id: i32);
    fn win_set_min_size(id: i32, w: i32, h: i32);
    fn win_hold_close(id: i32, text: *const u8) -> i32;
    fn win_pointer_info(id: i32) -> i32;
    fn win_text_input(id: i32, mode: i32);
    fn win_screen_size(w: *mut i32, h: *mut i32);
}

const EV_CHAR: u8 = 1;
const EV_KEY: u8 = 2;
const EV_MOVE: u8 = 3;
const EV_DOWN: u8 = 4;
const EV_UP: u8 = 5;
const EV_SCROLL: u8 = 6;
const EV_CLOSE: u8 = 7;
const EV_FOCUS: u8 = 8;
const EV_MENU: u8 = 9;
const EV_RESIZE: u8 = 10;
const EV_MOUSE_LEAVE: u8 = 13;
// 11 to 13 (moved, session, mouse leave) are not this event
const EV_OPEN: u8 = 14;
use crate::win::EV_HANDOFF;
const SECRETS: usize = 16; // password texts a window remembers
const EV_WINDOWS: u8 = 17; // only an app that called windows::list is sent it
const EV_THEME: u8 = 16; // the colors come from the settings, not from the event (theme::refresh)

/// `WIN_HOLD_MAX`: bytes of a hold text, with its terminating 0.
const HOLD_MAX: usize = 96;

/// Why the window was asked to close (`WIN_CLOSE_*`). The system sets it; an app cannot.
///
/// SDK: stable (window)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloseReason {
    /// The window only: its close button, or [`Ui::request_close`].
    #[default]
    Close,
    /// The user is logging out.
    SignOut,
    /// The machine is being switched off.
    Shutdown,
    /// The machine is restarting.
    Restart,
}

pub use crate::menumodel::Menu;

/// What was chosen in a menu with a row of cells: an index into `items` or into the row.
///
/// SDK: hidden
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MenuChoice {
    Item(usize),
    Picture(usize),
}
use crate::menumodel::{self, RowStep, PICTURE_CELL};
pub use crate::textmodel::{key, Key, MOD_ALT, MOD_CTRL, MOD_SHIFT};

/// Colors, the spacing scale and control sizes live in one file: `theme.rs`.
pub use crate::theme;
use theme::*;

mod icon_grid;
mod jobs;
mod picker;
mod properties;
pub use jobs::{job_row_height, Last, FOOTER_H};
pub use icon_grid::{GridItem, GridOptions, GridResponse};
pub use picker::{PickEvent, PickRow, PickTexts, PICKER_H, PICKER_W};
pub use properties::{CHOICE_ROW_H, GROUP_PAD_Y, HEADER_H, VALUE_ROW_H};

/// A rectangle in window pixels, as `Ui::place` returns it.
///
/// SDK: stable (layout)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    /// Is the point inside the rectangle?
    ///
    /// SDK: stable (layout)
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

/// The small picture of a list row or an icon button. Row tiles (16 px, colored): `Folder` to `Up`, `Key`,
/// `Picture`, `Archive`, `Music` and `Bin`. Line glyphs (10 px, in the text color) for icon buttons: the others.
///
/// SDK: stable (controls)
#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    None,
    // Row tiles (16 px, colored): folder, any file, text document, app, package, system volume,
    // parent folder.
    Folder,
    File,
    Text,
    App,
    Package,
    System,
    Up,
    // A secret: a yellow row tile with the key.
    Key,
    // Line glyphs (10 px, in the text color) for icon buttons.
    Back,
    Forward,
    Parent,
    // View options: the sliders of the quick controls.
    ViewOptions,
    // The X of a button that cancels or closes.
    Close,
    // Tiles of more kinds of file: pictures, archives, music.
    Picture,
    Archive,
    Music,
    // The buttons that switch between a list and an icon view.
    ListView,
    GridView,
    // The tile of the Trash.
    Bin,
    // The button that makes a new folder.
    NewFolder,
    /// With `Up`, the two buttons that move a row in a list.
    Down,
}

/// One row of `list`: an icon (`Icon::{None, Folder, File, Text, App, Up}`), a text and a detail shown small at the
/// right (`""` for none).
///
/// SDK: stable (controls)
pub struct ListItem {
    pub icon: Icon,
    pub text: String,
    pub detail: String,
}

impl ListItem {
    /// A row from an icon, a text and a detail.
    ///
    /// SDK: stable (controls)
    pub fn new(icon: Icon, text: &str, detail: &str) -> ListItem {
        ListItem { icon, text: String::from(text), detail: String::from(detail) }
    }
}

/// What the user did with a `list` in this call.
///
/// SDK: stable (controls)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ListEvent {
    None,
    Select(usize),
    Open(usize),
}

/// One row of `Ui::nav`.
pub struct NavItem<'a> {
    pub label: &'a str,
    pub color: Color,
    pub glyph: &'a str,
    pub count: Option<usize>,
}

/// What the pointer did on a `title_strip`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum StripEvent {
    None,
    /// The button with this index was pressed.
    Button(usize),
    /// The strip was pressed outside its buttons: the place to drag the window by.
    Drag,
}

/// What the user did with a table in this call: `Select(row)`, `Header(column)`, and the others as their names say.
///
/// SDK: stable (controls)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TableEvent {
    None,
    Select(usize),
    Header(usize),
    /// Double-click or Enter on a row.
    Open(usize),
    /// Right click (on a row, or on empty space): show a context menu.
    Menu(Option<usize>),
    /// A key the table does not handle itself was pressed while it had the focus.
    Key(Key),
    /// A character was typed while the table had the focus.
    Char(char),
}

#[derive(Default, Clone, Copy)]
struct MenuState {
    cursor: Option<usize>,
    /// The cell of the row the keyboard or pointer is on (then `cursor` is none), and the one pressed.
    picture: Option<usize>,
    held: Option<usize>,
    sub: Option<usize>,
    leaving: Option<u32>,
    mouse: (i32, i32),
}

/// How long the pointer may cross other rows before an open submenu gives way, in milliseconds.
const SUBMENU_GRACE_MS: u32 = 200;
/// How a table looks, passed to `Ui::table_view_with`. The default (a header row, rows of `TABLE_ROW_H`,
/// every column alike) is what the other table calls draw.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TableOpts {
    /// Show the header row. Without it there is no `TableEvent::Header`.
    pub header: bool,
    /// The height of a row in pixels.
    pub row_h: i32,
    /// A column drawn as secondary text (small face, dim), by its index.
    pub dim_small: Option<usize>,
    /// The first column is a title and the second its companion: a title may run up to the second column
    /// (whose left padding is the gap), and takes the whole row where the second cell is empty.
    pub first_yields: bool,
}

impl Default for TableOpts {
    fn default() -> TableOpts {
        TableOpts { header: true, row_h: TABLE_ROW_H, dim_small: None, first_yields: false }
    }
}

/// The selection of a multi-selection table (`Ui::table_multi`): any number of marked rows, the row
/// the keyboard is on (`cursor`) and the row a Shift range starts from (`anchor`).
#[derive(Default, Clone)]
pub struct Selection {
    pub cursor: Option<usize>,
    pub anchor: Option<usize>,
    marks: Vec<bool>,
}

impl Selection {
    pub fn new() -> Selection {
        Selection::default()
    }
    pub fn is_selected(&self, i: usize) -> bool {
        self.marks.get(i).copied().unwrap_or(false)
    }
    pub fn count(&self) -> usize {
        self.marks.iter().filter(|m| **m).count()
    }
    /// The selected rows, in order.
    pub fn indices(&self) -> Vec<usize> {
        self.marks.iter().enumerate().filter(|(_, m)| **m).map(|(i, _)| i).collect()
    }
    pub fn clear(&mut self) {
        self.marks.clear();
        self.cursor = None;
        self.anchor = None;
    }
    /// Select exactly row `i`.
    pub fn set(&mut self, i: usize) {
        self.marks.clear();
        self.marks.resize(i + 1, false);
        self.marks[i] = true;
        self.cursor = Some(i);
        self.anchor = Some(i);
    }
    /// Add or remove row `i` (Ctrl+click).
    pub fn toggle(&mut self, i: usize) {
        if self.marks.len() <= i {
            self.marks.resize(i + 1, false);
        }
        self.marks[i] = !self.marks[i];
        self.cursor = Some(i);
        self.anchor = Some(i);
    }
    /// Also mark row `i`, without changing the others.
    pub fn add(&mut self, i: usize) {
        if self.marks.len() <= i {
            self.marks.resize(i + 1, false);
        }
        self.marks[i] = true;
    }
    /// Select the rows from the anchor to `i` (Shift+click, Shift+arrows).
    pub fn extend_to(&mut self, i: usize) {
        let a = self.anchor.unwrap_or(i);
        self.marks.clear();
        self.marks.resize(a.max(i) + 1, false);
        for m in &mut self.marks[a.min(i)..=a.max(i)] {
            *m = true;
        }
        self.cursor = Some(i);
        self.anchor = Some(a);
    }
    pub fn select_all(&mut self, n: usize) {
        self.marks.clear();
        self.marks.resize(n, true);
        if n > 0 {
            self.cursor = Some(self.cursor.unwrap_or(0).min(n - 1));
            self.anchor = Some(0);
        }
    }
    /// Drop marks beyond `n` rows (call after the rows changed).
    pub fn truncate(&mut self, n: usize) {
        self.marks.truncate(n);
        self.cursor = self.cursor.filter(|c| *c < n);
        self.anchor = self.anchor.filter(|c| *c < n);
    }
}

/// The width of a push button with this label, for a layout that places buttons against an edge.
pub fn text_button_width(label: &str) -> i32 {
    text_width(Font::Small, label) + 2 * (BTN_PAD + BORDER)
}

/// Width of a `segmented` control with these names.
pub fn segmented_width(names: &[&str]) -> i32 {
    // every segment is its label with BTN_PAD on both sides; the lines between and around them come on top
    names.iter().map(|n| text_width(Font::Small, n) + 2 * BTN_PAD).sum::<i32>() + (names.len() as i32 + 1) * BORDER
}

/// Use as the height of `list` or `text_area` to take all the height that is left.
///
/// SDK: stable (layout)
pub const FILL: i32 = -1;

/// The sizes of a table: the row and header height and the padding at each side of a cell.
#[derive(Clone, Copy)]
struct TableMetrics {
    row_h: i32,
    head_h: i32,
    pad: i32,
    /// No outline and the body color: the panel around it is the table's frame.
    bare: bool,
}

/// A table of its own (`table_view`, `table_multi`).
const TABLE: TableMetrics = TableMetrics { row_h: TABLE_ROW_H, head_h: HEAD_H, pad: CELL_PAD, bare: false };
/// A table inside a panel (`table_dense`): the dense rows of the design.
const DENSE_TABLE: TableMetrics = TableMetrics { row_h: DENSE_ROW_H, head_h: DENSE_ROW_H, pad: SP2, bare: false };
/// A list of a few things inside a panel of a settings page (`table_panel`): rows like the panel's own.
const PANEL_TABLE: TableMetrics = TableMetrics { row_h: ROW_H, head_h: ROW_H - 2 * BORDER, pad: CELL_PAD, bare: true };

#[derive(Default)]
struct WState {
    cur: Cursor,
    hist: History,
    sx: i32,
    sy: i32,
    #[allow(dead_code)]
    want_x: i32,
    /// A row's layout in the last frame: (number of flexible widgets, width of all the others with their gaps).
    row_last: (i32, i32),
    /// A scroll area: the height of its content in the last frame, and the focus it last brought into view.
    content_h: i32,
    revealed: u32,
}

struct RowState {
    x: i32,
    y: i32,
    h: i32,
    min_h: i32,
    /// Widget id of the row (0: a toolbar, which keeps no layout memory).
    id: u32,
    x_start: i32,
    /// Flexible widgets (text inputs) placed so far, and the width of the other widgets with their gaps.
    flex: i32,
    fixed: i32,
    /// The widget being placed is flexible.
    placing_flex: bool,
}

/// Input kept away from the widgets under a modal dialog until the dialog itself asks for it.
#[derive(Default, Clone, Copy)]
struct Held {
    mouse: (i32, i32),
    pressed: bool,
    released: bool,
    double: bool,
    right_pressed: bool,
    ch: Option<u32>,
    key: Option<Key>,
    scroll: i32,
}

/// The list of an open dropdown. It is drawn at the end of the frame, over everything else, and takes the
/// frame's input the way a dialog does.
struct DropList {
    /// The dropdown it belongs to and where that control is.
    id: u32,
    x: i32,
    y: i32,
    w: i32,
    items: Vec<String>,
    chosen: usize,
    /// The highlighted row.
    hot: usize,
    /// Opened in this frame: the click that opened it is not for the list.
    fresh: bool,
    /// Its dropdown was drawn in this frame (a list whose control is gone closes).
    seen: bool,
    /// How far a list longer than `DROP_ROWS` is scrolled, in pixels.
    sy: i32,
}

/// Rows a dropdown list shows at once; a longer one scrolls.
const DROP_ROWS: i32 = 10;

/// The context menu of a text widget (Cut, Copy, Paste ...). Like the dropdown list it is drawn at the
/// end of the frame and takes the frame's input.
struct TextMenu {
    id: u32,
    x: i32,
    y: i32,
    items: Vec<String>,
    fresh: bool,
    seen: bool,
}

pub struct Ui {
    surf: Surface,
    front: Surface,
    #[allow(dead_code)]
    /// The window's size; empty while the app has nothing to draw (`ui/frame.rs`).
    back: buffer::Buffer,
    /// When the last frame was drawn.
    drawn_at: u32,
    win: i32,
    pub w: i32,
    pub h: i32,
    /// Columns at the left and right and rows at the bottom of the window that lie under its frame line; the
    /// interface (`surf`, `w`, `h`, the pointer) is what is inside them. 0 for a window without a frame.
    edge: i32,
    screen_w: i32,
    // input of the current frame
    pub mouse: (i32, i32),
    pub mouse_down: bool,
    pressed: bool,
    released: bool,
    double: bool,
    right_pressed: bool,
    /// Modifier keys held at the last mouse press (MOD_SHIFT, MOD_CTRL ...).
    press_mods: u8,
    ch: Option<u32>,
    key: Option<Key>,
    /// Further characters typed in the same frame (fast typing into a text field).
    more_chars: Vec<u32>,
    /// Tab order of the frame (see focus.rs).
    tab: crate::focus::Traversal,
    /// The focus changed at the end of the frame without a key: one more frame is due.
    focus_moved: bool,
    /// A double-click selected a word: the rest of that press is not a drag.
    word_selected: bool,
    /// What the keyboard is typing into, told to the display server for input methods:
    /// 0 nothing, 1 text, 2 a password.
    text_mode: u8,
    text_mode_sent: u8,
    /// When the event being applied was taken from the window's queue.
    ev_time: u32,
    /// The widget `click_area` last looked at has the keyboard focus (see `ring`).
    ring: bool,
    /// The next text field is drawn in its error state.
    field_error: bool,
    /// `form_error`: the line beside the buttons of the form dialog being drawn.
    form_note: Option<String>,
    /// The open dropdown list, and the choice made in it for its dropdown to pick up.
    drop: Option<DropList>,
    drop_pick: Option<(u32, usize)>,
    /// The open list of all title bar tabs (`ui/title_tabs.rs`).
    tab_list: Option<title_tabs::TabList>,
    /// The open context menu of a text widget, and the item chosen in it for its widget to carry out.
    text_menu: Option<TextMenu>,
    text_menu_pick: Option<(u32, usize)>,
    scroll: i32,
    close_req: bool,
    /// The argument this frame brought from a second launch of the app, and the caller's directory.
    open_req: Option<(Vec<String>, String)>,
    /// Something was handed to the app and it has not asked yet (`handoff_requested`).
    handoff_req: Notice,
    windows_changed: bool,
    /// Something secret is in this frame (`no_capture`), and what the display server was last asked.
    secret_shown: bool,
    capture_off: bool,
    /// The texts a password field has edited (by where the `String` is): shown by another field, they are still
    /// secrets, as long as the `String` stays in place; a copy of it needs `no_capture`. At most `SECRETS`, then
    /// the window stays private for good.
    secrets: Vec<usize>,
    secrets_full: bool,
    /// The document last told to the display server.
    document: String,
    close_reason: CloseReason,
    pub focused: bool,
    clicks: u8, // click count of the latest press of the primary button (2 = double click)
    last_input: u32,
    // widget bookkeeping
    active: u32,
    focus: u32,
    next_id: u32,
    consumed: bool,
    states: Vec<(u32, WState)>,
    autofocus: bool,
    /// Where the last widget was placed (`last_rect`).
    placed: Rect,
    /// The open popup menu: the row the keyboard or pointer chose, the parent whose submenu is open, since
    /// when the pointer has been on another row, and where it was.
    menu: MenuState,
    /// Rows of the next table that are drawn faded (`dim_rows`).
    dimmed: Vec<bool>,
    /// The next list or grid drawn scrolls its cursor into view (`reveal_selection`).
    reveal: bool,
    /// The rubber band of a grid, and the grid item whose name field is open.
    band: Option<icon_grid::Band>,
    renaming: Option<(u32, usize)>,
    scroll_drag: Option<(u32, i32)>,
    /// Where the focused control was drawn, for a scroll area to bring into view.
    focus_rect: Option<Rect>,
    // modal dialogs
    modal_prev: bool,
    modal_now: bool,
    modal_fresh: bool,
    /// The window's loop can run a dialog window beside this one.
    hosted: bool,
    /// A sheet that stands in for a dialog window takes no press and no key until then.
    sheet_deaf_until: Option<u32>,
    /// The question this frame asked for a window of its own, and what came back from the open one.
    asked: Option<dialog::Question>,
    answer: Option<(u32, usize, Option<String>)>,
    /// What stands in the field of the open prompt.
    typed: Option<(u32, String)>,
    /// The name dialog windows carry: the app's in the top bar, else the window's title.
    app_name: String,
    /// Which modal showed in the last frame and which shows in this one (0 none): a prompt that follows
    /// a menu or another dialog is a new one and takes the focus like any dialog that opens.
    modal_key_prev: u32,
    modal_key_now: u32,
    held: Option<Held>,
    /// A dialog was closed while the button was still down: ignore the mouse-up that follows.
    swallow_up: bool,
    // layout
    cx: i32,
    cy: i32,
    x0: i32,
    x1: i32,
    row: Option<RowState>,
    reserve: i32,
    gap: i32,
    pad_b: i32,
    flat: bool,
    // menu bar
    menu_spec: String,
    menu_entries: Vec<menumodel::Entry>,
    menu_click: Option<String>,
    // control
    quit: bool,
    intercept: bool,
    animate: bool,
    /// The soonest `request_frame_in` of this frame, in milliseconds.
    frame_in: Option<u32>,
    /// The smallest size last asked for with `min_size`.
    min_size: (i32, i32),
    /// This run of the closure draws (else it only handles input and hashes its commands).
    drawing: bool,
    /// The command hash of the frame on screen.
    shown: u64,
    published: u32,
    /// The pixels on screen are not those of the last frame (none yet, a resize): draw and present all.
    redraw: bool,
    /// The setting `ui.full_redraw`, for debugging: draw and present all on every wake.
    full_redraw: bool,
    /// The commands of the frame on screen, for an app that asked for `redraw_changed_only`.
    shown_list: Option<Vec<crate::repaint::Command>>,
    /// The area being redrawn, while a frame of such an app is drawn.
    limit: Option<crate::repaint::Damage>,
    caret: Option<frame::Caret>,
    /// This frame asked to sleep until the next event (`sleep_until_input`).
    sleep: bool,
    pub now: u32,
}

/// Break `text` into lines no wider than `maxw` pixels (at spaces; "\n" forces a break).
pub fn wrap_text(font: Font, text: &str, maxw: i32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let mut cand = line.clone();
            if !cand.is_empty() {
                cand.push(' ');
            }
            cand.push_str(word);
            if text_width(font, &cand) > maxw && !line.is_empty() {
                out.push(line);
                line = String::from(word);
            } else {
                line = cand;
            }
        }
        out.push(line);
    }
    out
}

impl Ui {
    // ------------------------------------------------------------------ frame handling
    fn begin(&mut self) {
        self.now = sys::now_ms();
        self.next_id = 1;
        self.consumed = false;
        self.cx = PAD_X;
        self.cy = PAD_Y;
        self.x0 = PAD_X;
        self.x1 = self.w - PAD_X;
        self.row = None;
        self.reserve = 0;
        self.gap = GAP;
        self.pad_b = PAD_Y;
        self.flat = false;
        self.modal_now = false;
        self.held = None;
        self.sleep = false;
        if self.modal_prev {
            // a dialog is open: the widgets under it see no input this frame
            self.held = Some(Held { mouse: self.mouse, pressed: self.pressed, released: self.released, double: self.double, right_pressed: self.right_pressed, ch: self.ch, key: self.key, scroll: self.scroll });
            self.mouse = (-1, -1);
            self.pressed = false;
            self.released = false;
            self.double = false;
            self.right_pressed = false;
            self.ch = None;
            self.key = None;
            self.scroll = 0;
        }
        self.text_mode = 0;
        self.ring = false;
        self.frame_in = None;
        self.animate = false;
        self.focus_rect = None;
        self.surf.set_draw(self.drawing);
        if self.drawing {
            self.caret = None; // the widget that has it draws it again
        }
        // focus traversal sees the real key even while a dialog withholds it from the widgets under it
        let key = self.held.as_ref().map_or(self.key, |h| h.key);
        self.tab.begin(self.focus, key);
        theme::refresh();
        self.surf.set_bounds(None);
        self.surf.clear(bg());
    }

    /// The window was resized (maximized or restored): take the new surface and make a new back buffer.
    /// Layout is computed from `w` and `h` every frame, so the app simply redraws at the new size.
    fn resize(&mut self) {
        if let Some(f) = Surface::of_window(self.win) {
            if f.w > 0 && f.h > 0 {
                self.front = f;
                self.back.release(); // the next drawn frame maps one of the new size
                self.edge = frame_edge(f.w, self.screen_w);
                self.surf = Surface::detached(f.w - 2 * self.edge, f.h - self.edge);
                self.w = self.surf.w;
                self.h = self.surf.h;
                self.redraw = true;
                self.caret = None;
            }
        }
    }

    /// Give the input of this frame to a modal dialog (called at the start of every dialog). The caller
    /// then calls `focus_trap` before the dialog's own widgets.
    fn modal_begin(&mut self, key: u32) {
        // While a list of one of the dialog's own controls is open, the input of the frame is the list's
        // (`drop_list` takes it at the end): without this a row of it could not be clicked.
        let listed = self.drop.is_some();
        if let Some(h) = if listed { None } else { self.held.take() } {
            self.mouse = h.mouse;
            self.pressed = h.pressed;
            self.released = h.released;
            self.double = h.double;
            self.right_pressed = h.right_pressed;
            self.ch = h.ch;
            self.key = h.key;
            self.scroll = h.scroll;
        } else if !self.modal_prev {
            // first frame: the event that opened the dialog must not also act inside it
            self.pressed = false;
            self.released = false;
            self.double = false;
            self.right_pressed = false;
            self.ch = None;
            self.key = None;
            self.active = 0;
        }
        self.modal_fresh = self.modal_key_prev != key;
        self.modal_key_now = key;
        self.modal_now = true;
        self.surf.clip_reset();
    }

    fn end(&mut self) {
        self.drop_list();
        self.tab_list_frame();
        self.text_menu_frame();
        if let Some(h) = self.held.take() {
            self.mouse = h.mouse; // the dialog was closed by the app: drop the input, keep the pointer
        }
        if self.pressed && !self.consumed {
            self.focus = 0;
        }
        if let Some(id) = self.tab.end(self.focus) {
            // Tab or Shift+Tab moved the keyboard focus, or a dialog opened or closed (then draw once
            // more, so the focus ring is where the focus now is)
            self.focus_moved = id != self.focus && !self.tab.moving();
            self.focus = id;
        }
        if self.released || !self.mouse_down {
            self.active = 0;
            self.scroll_drag = None;
        }
        if self.modal_prev && !self.modal_now {
            self.swallow_up = self.mouse_down; // closed by a press: its release belongs to nobody
        }
        self.modal_prev = self.modal_now;
        self.modal_key_prev = self.modal_key_now;
        self.modal_key_now = 0;
        self.pressed = false;
        self.released = false;
        self.double = false;
        self.right_pressed = false;
        self.ch = None;
        self.more_chars.clear();
        self.key = None;
        self.scroll = 0;
        self.close_req = false;
        self.open_req = None;
        self.close_reason = CloseReason::Close;
        self.windows_changed = false;
        self.menu_click = None;
        self.autofocus = false;
        // tell the display server whether a text field has the keyboard (input methods work on text only)
        if self.text_mode != self.text_mode_sent {
            self.text_mode_sent = self.text_mode;
            unsafe { win_text_input(self.win, self.text_mode as i32) }
        }
        if self.drawing {
            self.publish();
            // A whole frame without a secret is in the window now: take the mark back. It holds until the next
            // present, so present one pixel again, lest a window that rests keeps it.
            if self.capture_off && !self.secret_shown && !self.secrets_full {
                self.capture_off = false;
                unsafe {
                    win_set_no_capture(self.win, false);
                    win_present_rect(self.win, 0, 0, 1, 1);
                }
            }
        }
        self.secret_shown = false;
    }

    /// The size of the back buffer, which is the window's: the content and the strip around it.
    fn window_size(&self) -> (i32, i32) {
        (self.surf.w + 2 * self.edge, self.surf.h + self.edge)
    }

    /// The strip under the frame line repeats the pixels next to it, so that nothing else shows where the
    /// line leaves it visible (the rounded bottom corners).
    fn fill_edge(&mut self) {
        let (w, h) = self.window_size();
        let (w, h, edge) = (w as usize, h as usize, self.edge as usize);
        if edge == 0 {
            return;
        }
        let back = self.back.pixels();
        for row in back.chunks_exact_mut(w).take(h - edge) {
            let (left, right) = (row[edge], row[w - edge - 1]);
            row[..edge].fill(left);
            row[w - edge..].fill(right);
        }
        for y in h - edge..h {
            back.copy_within((h - edge - 1) * w..(h - edge) * w, y * w);
        }
    }

    fn apply(&mut self, e: &RawEvent) {
        match e.kind {
            EV_CHAR => {
                self.ch = Some(e.ch);
                self.last_input = sys::now_ms();
            }
            EV_KEY => {
                if e.down != 0 {
                    self.key = Some(Key { code: e.key, mods: e.mods });
                    self.last_input = sys::now_ms();
                }
            }
            EV_MOVE => self.mouse = (e.x - self.edge, e.y),
            EV_MOUSE_LEAVE => self.mouse = (-1, -1), // nothing is under the pointer: hover marks go
            EV_DOWN => {
                self.mouse = (e.x - self.edge, e.y);
                self.press_mods = e.mods;
                self.tab.keyboard = false;
                if e.button == 1 {
                    self.pressed = true;
                    self.mouse_down = true;
                    // the display server counts clicks (mouse.double_click_ms): key = 2 for a double click
                    self.clicks = if e.key >= 2 { 2 } else { 1 };
                    self.double = self.clicks == 2;
                    if !self.double {
                        self.word_selected = false;
                    }
                } else {
                    self.right_pressed = true;
                }
            }
            EV_UP => {
                self.mouse = (e.x - self.edge, e.y);
                if e.button == 1 {
                    self.released = !self.swallow_up;
                    self.swallow_up = false;
                    self.mouse_down = false;
                }
            }
            EV_SCROLL => self.scroll = e.y,
            EV_CLOSE => {
                self.close_reason = match e.key {
                    1 => CloseReason::SignOut,
                    2 => CloseReason::Shutdown,
                    3 => CloseReason::Restart,
                    _ => CloseReason::Close,
                };
                if self.intercept {
                    self.close_req = true;
                } else {
                    self.quit = true;
                }
            }
            EV_FOCUS => {
                self.focused = e.down != 0;
                if !self.focused {
                    self.mouse_down = false;
                    // open lists and menus go, nothing chosen (popup_menu dismisses the app's own)
                    self.drop = None;
                    self.tab_list = None;
                    self.text_menu = None;
                }
            }
            EV_RESIZE => self.resize(),
            EV_OPEN => self.open_req = crate::sys::take_open(),
            EV_HANDOFF => self.handoff_req.raise(),
            EV_WINDOWS => self.windows_changed = true, // not input
            EV_THEME => theme::refresh(), // the frame that follows draws with the new colors; not input
            EV_MENU => self.menu_click = self.menu_entries.get(e.key as usize).map(|m| m.path.clone()).filter(|p| !p.is_empty()),
            _ => {}
        }
    }

    // ------------------------------------------------------------------ app control
    /// Declares the app's menus (`Menu` says what the system takes); `app` names the app and is not shown. Call it
    /// first in the closure, every time: it only talks to the system when the menus change.
    ///
    /// SDK: stable (window)
    pub fn menubar(&mut self, app: &str, menus: &[Menu]) {
        self.set_menus(app, menus);
    }

    /// Whether the window covers the screen now (the tab strip draws nothing then).
    fn is_fullscreen(&self) -> bool {
        unsafe { win_is_fullscreen(self.win) }
    }

    fn set_menus(&mut self, app: &str, menus: &[Menu]) {
        if self.app_name != app {
            self.app_name = String::from(app);
        }
        let (spec, entries) = menumodel::describe(app, menus);
        self.menu_entries = entries;
        if spec != self.menu_spec {
            let mut z: Vec<u8> = Vec::from(spec.as_bytes());
            z.push(0);
            unsafe { win_set_menus(self.win, z.as_ptr()) };
            self.menu_spec = spec;
        }
    }

    /// True when the menu item `path` ("Menu/Item", for example "File/Save") was chosen or its shortcut pressed.
    ///
    /// SDK: stable (window)
    pub fn menu_item(&self, path: &str) -> bool {
        if self.modal_prev {
            return false; // a dialog is open: menus and shortcuts wait
        }
        if self.menu_click.as_deref() == Some(path) {
            return true;
        }
        let pressed = |shortcut: &str| self.key.is_some_and(|k| menumodel::shortcut_matches(shortcut, k));
        self.menu_entries.iter().any(|m| m.path == path && pressed(&m.shortcut))
    }

    /// Behave as if the close button was pressed (honors `intercept_close`).
    pub fn request_close(&mut self) {
        if self.intercept {
            self.close_req = true;
        } else {
            self.quit = true;
        }
    }

    /// This window's id.
    pub fn window_id(&self) -> i32 {
        self.win
    }

    /// Take no click and no key in this frame: for a window in which what was meant for the window under it
    /// must press nothing just after it opened. Call it before the widgets.
    pub fn ignore_input(&mut self) {
        (self.pressed, self.released, self.double, self.right_pressed, self.ch, self.key) = (false, false, false, false, None, None);
        self.more_chars.clear();
        self.active = 0;
    }

    /// Open a second window over this one (a question) and run it until it closes. This window stays on the screen
    /// as it was last drawn. It takes no input meanwhile: what was clicked or typed into it is dropped.
    pub fn run_over(&mut self, title: &str, w: i32, h: i32, f: impl FnMut(&mut Ui)) {
        run_window(title, w, h, Some(self.win), true, f);
        self.drop_input();
    }

    /// `run_over` for a question that needs a place or flags of its own (`win::Opts`). The window keeps its
    /// size: its third title bar button is grey.
    pub fn run_over_with(&mut self, opts: &crate::win::Opts, f: impl FnMut(&mut Ui)) {
        match crate::win::create(opts) {
            Some(win) => {
                unsafe { win_set_over(win, self.win) };
                if let Some(window) = Window::open(win, true, false) {
                    drive(window, f);
                }
            }
            None => sys::print("cannot open a question window\n"),
        }
        self.drop_input();
    }

    /// Forget what was clicked or typed into this window while a question was open over it.
    fn drop_input(&mut self) {
        // a button that was down when the question opened was let go while it was up: that release is
        // dropped here, so this window must not wait for it or swallow the next one in its place
        self.mouse_down = false;
        self.swallow_up = false;
        self.active = 0;
        let mut ev = RawEvent::default();
        while unsafe { win_wait(self.win, &mut ev, 0) } == 1 {
            if matches!(ev.kind, EV_CLOSE | EV_FOCUS | EV_RESIZE | EV_MOUSE_LEAVE | EV_THEME | EV_HANDOFF) {
                self.apply(&ev);
                // ask for a frame: the app has to take a handed-over item before it expires
                self.animate |= ev.kind == EV_HANDOFF;
            }
        }
    }

    /// Give this window another size (`win::resize`); the frame after next has it.
    pub fn resize_window(&mut self, w: i32, h: i32) {
        crate::win::resize(self.win, w, h);
    }

    /// Call in every frame that draws something secret outside a password field (which does it on its own):
    /// the window is kept out of thumbnails from before this frame reaches the screen, and until a frame
    /// without the secret has been shown.
    ///
    /// SDK: stable (window)
    pub fn no_capture(&mut self, on: bool) {
        if !on {
            return;
        }
        self.secret_shown = true;
        if !self.capture_off {
            // a refusal leaves the field working; it is asked again in the next frame
            self.capture_off = unsafe { win_set_no_capture(self.win, true) } == 0;
        }
    }

    /// The list of open windows changed since the frame before: call `windows::list` again.
    pub fn windows_changed(&self) -> bool {
        self.windows_changed
    }

    /// True for one call after another app handed something over: fetch it with `handoff::take`
    /// (docs/handoff.md). It stays until it is asked for.
    pub fn handoff_requested(&mut self) -> bool {
        self.handoff_req.take()
    }

    /// Mark this window as trusted (`win::trust`). Call it first thing in every frame of a window that asks
    /// the user to decide something: the first call does it, before anything is shown.
    pub fn trust(&mut self) -> bool {
        crate::win::trust(self.win)
    }
    /// Closes the window after this call of the closure: `run` returns.
    ///
    /// SDK: stable (window)
    pub fn close(&mut self) {
        self.quit = true;
    }
    /// With `true` the close button no longer closes the window: the app decides (see `close_requested`).
    ///
    /// SDK: stable (window)
    pub fn intercept_close(&mut self, on: bool) {
        self.intercept = on;
    }
    /// True for one call after the window was asked to close while `intercept_close` is on, by its close button or
    /// by the system logging out, shutting down or restarting: ask about unsaved changes, then call `close`.
    ///
    /// SDK: stable (window)
    pub fn close_requested(&self) -> bool {
        self.close_req
    }
    /// `Some(argument)` when the app was started again while it runs, usually with a file. Read it every call. Not
    /// for apps with `instances = multiple`.
    ///
    /// SDK: stable (window)
    pub fn open_requested(&mut self) -> Option<String> {
        self.open_req.take().and_then(|r| r.0.into_iter().next())
    }
    /// `open_requested` for an app whose launch has several arguments (`--alarm <key>`): all of them.
    pub fn open_requested_args(&mut self) -> Option<Vec<String>> {
        self.open_req.take().map(|r| r.0)
    }
    /// Like `open_requested`, for an argument that names a file: a relative path is joined to the caller's
    /// directory.
    ///
    /// SDK: stable (window)
    pub fn open_requested_path(&mut self) -> Option<String> {
        let (args, dir) = self.open_req.take()?;
        let arg = args.into_iter().next()?;
        Some(if dir.is_empty() || arg.starts_with('/') { arg } else { crate::fs::join(&dir, &arg) })
    }
    /// For `instances = multiple`: the file this window shows (`""` for none). Starting the app with that file
    /// again raises this window.
    ///
    /// SDK: stable (window)
    pub fn set_document(&mut self, path: &str) {
        if path != self.document {
            self.document = String::from(path);
            crate::win::set_document(self.win, path);
        }
    }
    /// Why the close was asked for, in the call where `close_requested` is true: `Close`, `SignOut`, `Shutdown`
    /// or `Restart`.
    ///
    /// SDK: stable (window)
    pub fn close_reason(&self) -> CloseReason {
        self.close_reason
    }
    /// Says what keeps the window open ("notes.txt is not saved"): shown beside the app's name when the user is
    /// asked whether to log out, shut down or restart anyway. At most 95 bytes, without control characters;
    /// `""` clears it, and so does the user's "Cancel". It holds nothing back by itself: do not call `close`.
    ///
    /// SDK: stable (window)
    pub fn hold_close(&mut self, text: &str) {
        let mut end = text.len().min(HOLD_MAX - 1);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let mut t: Vec<u8> = Vec::from(&text.as_bytes()[..end]);
        t.push(0);
        unsafe { win_hold_close(self.win, t.as_ptr()) };
    }
    /// Changes the window title.
    ///
    /// SDK: stable (window)
    pub fn set_title(&mut self, title: &str) {
        let mut t: Vec<u8> = Vec::from(title.as_bytes());
        t.push(0);
        unsafe { win_set_title(self.win, t.as_ptr()) }
    }
    /// Direct access to the pixels of the window, for drawing your own widget in a rectangle from `place`.
    ///
    /// SDK: stable (window)
    pub fn canvas(&mut self) -> &mut Surface {
        &mut self.surf
    }
    /// The next `text_input`, `list` or `text_area` gets the keyboard. Call it once, in the first call of the
    /// closure.
    ///
    /// SDK: stable (window)
    pub fn autofocus(&mut self) {
        self.autofocus = true;
    }
    /// Give the keyboard focus to the next widget drawn, so that Enter presses it: the button a question
    /// opens on. Call it in the first frame only.
    pub fn focus_next(&mut self) {
        self.focus = self.next_id;
    }
    /// How many frames of this window have been sent to the screen. A closure may run twice for one event, so
    /// this, not a count of its runs, tells whether what it asked for is visible: 0 means nothing is yet.
    pub fn frames_shown(&self) -> u32 {
        self.published
    }
    /// Whether the window is minimised: what is drawn now is not seen.
    pub fn minimized(&self) -> bool {
        crate::win::minimized(self.win)
    }
    /// Run the closure again right away instead of waiting for the next event. Call it every frame
    /// while work is in progress (a long copy done a piece per frame, an animation).
    pub fn request_frame(&mut self) {
        self.animate = true;
    }
    /// Run the closure again in `ms` milliseconds at the latest, also without input. Call it every frame
    /// while something on screen changes on its own (a clock, figures read from the system, a timeout).
    /// The shortest request of a frame counts.
    pub fn request_frame_in(&mut self, ms: u32) {
        let ms = ms.max(1);
        self.frame_in = Some(self.frame_in.map_or(ms, |m| m.min(ms)));
    }
    /// The smallest size the user can drag the window to, where the default of 240 x 160 breaks the layout.
    /// Call it every frame or once; it only talks to the system when the size changes.
    pub fn min_size(&mut self, w: i32, h: i32) {
        if self.min_size != (w, h) {
            self.min_size = (w, h);
            unsafe { win_set_min_size(self.win, w, h) }
        }
    }
    /// Take the keyboard focus from whatever has it. For an app that replaces its whole interface: the focus
    /// goes by call order and would land on an unrelated widget of the new one.
    pub fn blur(&mut self) {
        self.focus = 0;
    }
    /// Does any widget have the keyboard focus?
    pub fn has_focus(&self) -> bool {
        self.focus != 0
    }
    /// Is a modal dialog (dialog, prompt, popup menu) open? Menu shortcuts should usually be ignored then.
    pub fn modal_open(&self) -> bool {
        self.modal_prev
    }

    // ------------------------------------------------------------------ input queries
    /// Was Ctrl+`letter` pressed in this call?
    ///
    /// SDK: stable (window)
    pub fn ctrl_key(&self, letter: char) -> bool {
        matches!(self.key, Some(k) if k.mods & MOD_CTRL != 0 && k.code == letter as u32)
    }
    /// The key of this call: `code` is a Unicode character or one of `ui::key::{ENTER, TAB, ESC, BACKSPACE, DELETE,
    /// LEFT, RIGHT, UP, DOWN, HOME, END, PGUP, PGDN}`; `mods` has `ui::MOD_SHIFT`, `ui::MOD_CTRL`, `ui::MOD_ALT`.
    ///
    /// SDK: stable (window)
    pub fn key_pressed(&self) -> Option<Key> {
        self.key
    }
    /// The character typed this frame (Shift and Caps Lock applied, input method applied). Never a
    /// control character, and nothing while Ctrl or Alt is held: those arrive through `key_pressed`.
    pub fn char_typed(&self) -> Option<char> {
        self.ch.and_then(char::from_u32)
    }
    /// For apps that handle the keyboard themselves but still take text (a terminal, a custom editor):
    /// call every frame while your text area has the focus to let input methods work on it.
    /// The built-in text widgets do this on their own. `password` bypasses input methods.
    pub fn text_input_active(&mut self, password: bool) {
        self.text_mode = if password { 2 } else { 1 };
    }
    /// Where the pointer is in the window's content, and whether the primary button is held: for what a
    /// widget does not do itself, such as moving icons by dragging.
    pub fn pointer(&self) -> (i32, i32, bool) {
        (self.mouse.0, self.mouse.1, self.mouse_down)
    }
    /// Was Ctrl or Shift held at the last press of a button?
    pub fn ctrl_or_shift(&self) -> bool {
        self.press_mods & (MOD_CTRL | MOD_SHIFT) != 0
    }
    pub fn clicked_right(&self) -> bool {
        self.right_pressed
    }
    /// The click count of the latest press of the primary button: 2 if it was the second press of a
    /// double click (as the system's Mouse settings define one), else 1. It stays until the next press,
    /// so it can be asked when a button reports its click: `if ui.button("..") && ui.click_count() == 2`.
    pub fn click_count(&self) -> u8 {
        self.clicks
    }
    /// Has a relative pointer (a mouse) moved since the system started? Only then does the pointer speed
    /// setting do anything. Run-time state of the display server, cheap to ask every frame.
    pub fn pointer_is_relative(&self) -> bool {
        let info = unsafe { win_pointer_info(self.win) };
        info > 0 && info & 1 != 0
    }

    // ------------------------------------------------------------------ layout
    /// The width that is left, in pixels.
    ///
    /// SDK: stable (layout)
    pub fn width_available(&self) -> i32 {
        match &self.row {
            Some(r) => self.x1 - r.x,
            None => self.x1 - self.cx,
        }
    }
    /// The height that is left, in pixels.
    ///
    /// SDK: stable (layout)
    pub fn height_available(&self) -> i32 {
        let y = match &self.row {
            Some(r) => r.y,
            None => self.cy,
        };
        (self.h - self.pad_b - self.reserve - y).max(0)
    }
    /// Keeps `px` pixels free at the bottom (`ui::theme::STATUS_BAR_H` for a `status_bar`). Call it first.
    ///
    /// SDK: stable (layout)
    pub fn reserve_bottom(&mut self, px: i32) {
        self.reserve = px;
    }

    /// From here on widgets span the whole window width with no margin and no gap between them, and
    /// lists, tables and text areas are drawn without a frame. This is the layout of a document window:
    /// toolbar, content, status bar. Call it first for a window without any margin.
    pub fn edge_to_edge(&mut self) {
        if self.cy == PAD_Y {
            self.cy = 0;
        }
        self.cx = 0;
        self.x0 = 0;
        self.x1 = self.w;
        self.gap = 0;
        self.pad_b = 0;
        self.flat = true;
    }
    /// Back to the normal layout with margins (after `edge_to_edge`).
    pub fn padded(&mut self) {
        if self.flat {
            self.cy += PAD_Y;
        }
        self.cx = PAD_X;
        self.x0 = PAD_X;
        self.x1 = self.w - PAD_X;
        self.gap = GAP;
        self.pad_b = PAD_Y;
        self.flat = false;
    }

    /// Reserves a rectangle of that size for your own drawing (see `canvas`) and moves the layout on.
    ///
    /// SDK: stable (layout)
    pub fn place(&mut self, w: i32, h: i32) -> Rect {
        self.placed = match &mut self.row {
            Some(r) => {
                let y = r.y + (r.min_h - h).max(0) / 2;
                let rect = Rect { x: r.x, y, w, h };
                r.x += w + ROW_GAP;
                if core::mem::take(&mut r.placing_flex) {
                    r.flex += 1;
                } else {
                    r.fixed += w + ROW_GAP;
                }
                r.h = r.h.max(h).max(r.min_h);
                rect
            }
            None => {
                let rect = Rect { x: self.cx, y: self.cy, w, h };
                self.cy += h + self.gap;
                rect
            }
        };
        self.placed
    }

    /// Where the widget created last was placed, to open a menu under a button.
    pub fn last_rect(&self) -> Rect {
        self.placed
    }

    /// Scroll the next table or grid so that its cursor is in view (after switching between them).
    pub fn reveal_selection(&mut self) {
        self.reveal = true;
    }

    /// Draw these rows of the next table at 55 % (hidden files). Indexed like the rows.
    pub fn dim_rows(&mut self, rows: &[bool]) {
        self.dimmed = rows.to_vec();
    }

    /// Puts the widgets created inside `f` side by side, in a row as high as a control.
    ///
    /// SDK: stable (layout)
    pub fn row(&mut self, f: impl FnOnce(&mut Ui)) {
        self.row_h(CTRL_H, f)
    }

    /// Like `row`, with a height of at least `min_h` pixels. A `text_input` takes the width that the row's other
    /// widgets leave free; inputs of one row share it.
    ///
    /// SDK: stable (layout)
    pub fn row_h(&mut self, min_h: i32, f: impl FnOnce(&mut Ui)) {
        let y = self.cy;
        let id = self.id();
        self.row = Some(RowState { x: self.cx, y, h: min_h, min_h, id, x_start: self.cx, flex: 0, fixed: 0, placing_flex: false });
        f(self);
        let h = self.end_row();
        self.cy = y + h + self.gap;
    }

    /// Close the open row, remember what its flexible widgets need to know next time and return its height.
    fn end_row(&mut self) -> i32 {
        let Some(r) = self.row.take() else { return 0 };
        let now = (r.flex, r.fixed);
        if r.id != 0 && now.0 > 0 && self.state(r.id).row_last != now {
            self.state(r.id).row_last = now;
            self.animate = true;
        }
        r.h
    }

    /// Width for a flexible widget (a text input) at the layout cursor: in a row its share of what the
    /// row's fixed widgets leave free, otherwise all that is left.
    fn flex_width(&mut self) -> i32 {
        let (id, x_start) = match &mut self.row {
            Some(r) => {
                r.placing_flex = true;
                (r.id, r.x_start)
            }
            None => return self.width_available(),
        };
        let (flex, fixed) = if id != 0 { self.state(id).row_last } else { (0, 0) };
        crate::layoutmodel::flex_share(self.x1 - x_start, ROW_GAP, flex, fixed).unwrap_or_else(|| self.width_available())
    }

    /// The strip of buttons and fields under the title bar. One text input stretches over all the width that is
    /// left, so put it last in the toolbar.
    ///
    /// SDK: stable (controls)
    pub fn toolbar(&mut self, f: impl FnOnce(&mut Ui)) {
        let (x0, x1, y) = (self.x0, self.x1, self.cy);
        // on the window body color, with a line under its height
        self.surf.fill(x0, y, x1 - x0, TOOLBAR_H, bg());
        self.surf.fill(x0, y + TOOLBAR_H, x1 - x0, BORDER, line());
        let cy = y + (TOOLBAR_H - CTRL_H) / 2;
        let id = self.id(); // its own: what follows a stretching input is remembered per toolbar
        self.row = Some(RowState { x: x0 + TOOLBAR_PAD_X, y: cy, h: CTRL_H, min_h: CTRL_H, id, x_start: x0 + TOOLBAR_PAD_X, flex: 0, fixed: 0, placing_flex: false });
        self.x1 = x1 - TOOLBAR_PAD_X;
        f(self);
        self.end_row();
        self.x1 = x1;
        self.cy = y + TOOLBAR_H + BORDER + self.gap;
    }

    /// Empty space of `px` pixels.
    ///
    /// SDK: stable (layout)
    pub fn spacer(&mut self, px: i32) {
        if let Some(r) = &mut self.row {
            r.x += px;
            r.fixed += px;
        } else {
            self.cy += px;
        }
    }

    /// A horizontal line.
    ///
    /// SDK: stable (layout)
    pub fn separator(&mut self) {
        let w = self.width_available();
        let r = self.place(w, BORDER);
        self.surf.fill(r.x, r.y, r.w, BORDER, line());
    }

    fn id(&mut self) -> u32 {
        let i = self.next_id;
        self.next_id += 1;
        i
    }

    /// Skip `n` widget ids: call it where a stateful widget is missing this frame so the others keep their state.
    pub fn id_skip(&mut self, n: u32) {
        self.next_id += n;
    }

    fn state(&mut self, id: u32) -> &mut WState {
        let i = match self.states.iter().position(|(k, _)| *k == id) {
            Some(i) => i,
            None => {
                self.states.push((id, WState::default()));
                self.states.len() - 1
            }
        };
        &mut self.states[i].1
    }

    fn hovered(&self, r: &Rect) -> bool {
        r.contains(self.mouse.0, self.mouse.1)
    }

    /// Press/release tracking shared by everything that behaves like a button: the widget is a Tab
    /// stop and Enter or Space press it while it has the focus. Returns (hover, held down, clicked).
    /// Draw the focus ring with `ring` once the widget is drawn.
    fn click_area(&mut self, id: u32, r: &Rect, enabled: bool) -> (bool, bool, bool) {
        let (hover, down, clicked) = self.press_area(id, r, enabled);
        self.ring = enabled && self.focusable(id);
        (hover, down, clicked || (enabled && self.key_activate(id)))
    }

    /// `click_area` for a part of a widget that is one Tab stop as a whole (a cell of a segmented
    /// control, a sidebar entry): mouse only.
    fn press_area(&mut self, id: u32, r: &Rect, enabled: bool) -> (bool, bool, bool) {
        let hover = enabled && self.hovered(r);
        if hover && self.pressed {
            self.active = id;
            self.consumed = true;
        }
        let down = self.active == id && hover;
        (hover, down, enabled && self.released && self.active == id && hover)
    }

    /// Draw the focus ring around `r` if the widget of the last `click_area` call has the focus.
    fn ring(&mut self, r: &Rect, on_accent_bg: bool) {
        if core::mem::take(&mut self.ring) {
            self.focus_ring(r, RADIUS, on_accent_bg);
        }
    }

    /// `ring` for a square widget (a row, a tab, a tile).
    fn ring_square(&mut self, r: &Rect, on_accent_bg: bool) {
        if core::mem::take(&mut self.ring) {
            self.focus_ring(r, RADIUS_NONE, on_accent_bg);
        }
    }

    // ------------------------------------------------------------------ keyboard focus
    /// Put widget `id` in the Tab order (call it once per frame, where the widget is drawn) and tell
    /// whether it has the keyboard focus. This one call is all a new widget needs to be reachable with
    /// Tab and Shift+Tab; draw `focus_ring` when it returns true and use `key_activate` for Enter/Space.
    pub(crate) fn focusable(&mut self, id: u32) -> bool {
        self.tab.visit(id, self.focus)
    }

    /// Was the focused widget `id` activated with Enter or Space this frame?
    pub(crate) fn key_activate(&self, id: u32) -> bool {
        self.tab.activates(id, self.focus, self.key, self.ch)
    }

    /// Draw the focus ring: `FOCUS_RING` wide, inside `r`, in `theme::focus_ring` (the accent line color,
    /// or the on-accent color on an accent-filled widget). Only after keyboard traversal (a mouse click
    /// shows no ring).
    pub(crate) fn focus_ring(&mut self, r: &Rect, radius: i32, on_accent_bg: bool) {
        if self.tab.keyboard {
            self.ring_at(r, radius, theme::focus_ring(on_accent_bg));
        }
    }

    /// `focus_ring` for a control that has a border of its own (`bordered`): the border takes the ring's color
    /// and the ring adds one border width inside it, `FOCUS_RING` wide in all. Without a border as `focus_ring`.
    fn focus_frame(&mut self, r: &Rect, radius: i32, bordered: bool) {
        if !bordered {
            self.focus_ring(r, radius, false);
        } else if self.tab.keyboard {
            self.frame_at(r, radius, theme::focus_ring(false));
        }
    }

    /// The two lines of a focused bordered control, on its edge.
    fn frame_at(&mut self, r: &Rect, radius: i32, c: Color) {
        self.focus_rect = Some(*r);
        if self.focused {
            // a window that is not the active one shows no ring anywhere
            self.surf.border(r.x, r.y, r.w, r.h, radius, FOCUS_RING, c);
        }
    }

    /// The ring of a control without a border: `FOCUS_RING` wide, one border width inside the widget's edge,
    /// so the edge of its fill frames it.
    fn ring_at(&mut self, r: &Rect, radius: i32, c: Color) {
        self.focus_rect = Some(*r);
        if self.focused {
            self.surf.border(r.x + BORDER, r.y + BORDER, r.w - 2 * BORDER, r.h - 2 * BORDER, (radius - BORDER).max(0), FOCUS_RING, c);
        }
    }

    /// Keyboard side of a one-of-many widget (segmented control, sidebar, swatches): the whole group is
    /// one Tab stop, `id` being its first item, and the `back`/`forward` keys move the selection.
    /// Returns (has the focus, selection changed).
    fn focus_choice(&mut self, id: u32, count: usize, selected: &mut usize, back: u32, forward: u32) -> (bool, bool) {
        if count == 0 || !self.focusable(id) {
            return (false, false);
        }
        let to = match self.widget_key() {
            Some(k) if k.plain() && k.code == back => selected.saturating_sub(1),
            Some(k) if k.plain() && k.code == forward => (*selected + 1).min(count - 1),
            _ => *selected,
        };
        let changed = to != *selected;
        *selected = to;
        (true, changed)
    }

    /// The key of this frame for a widget: nothing while the key is moving the focus.
    fn widget_key(&self) -> Option<Key> {
        if self.tab.moving() {
            None
        } else {
            self.key
        }
    }

    /// Start a modal dialog's widgets (call every frame the dialog is open, before them): Tab and
    /// Shift+Tab stay among the widgets that follow, the last of them gets the focus when the dialog
    /// opens (the first when `default_first`), and the focus returns to its old place when the dialog
    /// is gone. The dialogs of this toolkit do this themselves.
    pub(crate) fn focus_trap(&mut self, default_first: bool) {
        self.tab.trap(self.focus, default_first);
    }

    /// For apps that handle the keyboard themselves (a terminal): call every frame, before the widgets.
    /// Tab then is not used to move the focus and Enter/Space do not press buttons; every key reaches
    /// the app through `key_pressed` and `char_typed`.
    pub fn grab_keyboard(&mut self) {
        self.tab.grab();
    }

    // ------------------------------------------------------------------ scroll bars
    /// Geometry of a vertical scroll bar along the right edge of `r`: (track x, thumb y, thumb height).
    fn sb_geom(r: &Rect, sy: i32, max_scroll: i32, total: i32) -> (i32, i32, i32) {
        let min_h = SP6 as i64; // shortest thumb
        let bar_h = ((r.h as i64 * r.h as i64) / (total.max(1) as i64)).clamp(min_h, (r.h as i64).max(min_h)) as i32;
        let travel = (r.h - bar_h).max(0);
        let bar_y = r.y + if max_scroll > 0 { (travel as i64 * sy.clamp(0, max_scroll) as i64 / max_scroll as i64) as i32 } else { 0 };
        (r.x + r.w - SCROLL_W, bar_y, bar_h)
    }

    /// Mouse handling of a scroll bar: dragging the thumb scrolls, a click on the track scrolls one page
    /// towards the pointer. The one scroll bar of lists, tables and the text area. Returns the new offset and
    /// whether the pointer is using the bar, in which case the widget must ignore the press.
    fn sb_input(&mut self, id: u32, r: &Rect, sy: i32, max_scroll: i32, total: i32) -> (i32, bool) {
        if max_scroll <= 0 {
            return (0, false);
        }
        let (bx, by, bh) = Self::sb_geom(r, sy, max_scroll, total);
        let (mx, my) = self.mouse;
        let mut sy = sy;
        if self.pressed && mx >= bx && mx < r.x + r.w && my >= r.y && my < r.y + r.h {
            self.consumed = true;
            if my >= by && my < by + bh {
                self.scroll_drag = Some((id, my - by)); // on the thumb: drag it
            } else {
                // on the track: one page towards the pointer
                sy = (sy + if my < by { -r.h } else { r.h }).clamp(0, max_scroll);
                return (sy, true);
            }
        }
        let dragging = matches!(self.scroll_drag, Some((i, _)) if i == id);
        if dragging && self.mouse_down {
            let grab = self.scroll_drag.map(|d| d.1).unwrap_or(0);
            let travel = (r.h - bh).max(1);
            sy = (((my - grab - r.y) as i64 * max_scroll as i64) / travel as i64).clamp(0, max_scroll as i64) as i32;
        }
        (sy, dragging)
    }

    fn sb_draw(&mut self, id: u32, r: &Rect, sy: i32, max_scroll: i32, total: i32) {
        if max_scroll <= 0 {
            return;
        }
        let (bx, by, bh) = Self::sb_geom(r, sy, max_scroll, total);
        let hot = matches!(self.scroll_drag, Some((i, _)) if i == id) || (self.mouse.0 >= bx && self.mouse.0 < bx + SCROLL_W && self.mouse.1 >= by && self.mouse.1 < by + bh);
        // track on SURFACE; thumb centred in it with round ends, LINE (DIM while the pointer is on it or drags it)
        self.surf.fill(bx, r.y, SCROLL_W, r.h, bar_bg());
        self.surf.rrect(bx + (SCROLL_W - SCROLL_THUMB) / 2, by, SCROLL_THUMB, bh, SCROLL_THUMB / 2, if hot { text2() } else { line() });
    }

    /// Scrolling for rows of widgets the caller draws itself: `area` shows whole rows of `row_h` pixels out of
    /// `total`. Returns the first row to show. The wheel over the area moves it, and so do the scroll bar at its
    /// right edge (drawn only when there is more than fits) and Up and Down while the area has the focus.
    pub fn scroll_rows(&mut self, area: Rect, row_h: i32, total: usize) -> usize {
        let id = self.id();
        let visible = (area.h / row_h.max(1)) as usize;
        let max_scroll = total.saturating_sub(visible) as i32 * row_h;
        // the rows are whole ones; the scroll bar fills the height of the area
        let body = Rect { h: visible as i32 * row_h, ..area };
        let mut sy = self.state(id).sy;
        if max_scroll > 0 {
            sy = self.sb_input(id, &area, sy, max_scroll, total as i32 * row_h).0;
            if self.hovered(&body) {
                sy -= self.take_wheel(max_scroll) * row_h;
            }
            if self.focusable(id) {
                match self.widget_key() {
                    Some(k) if k.plain() && k.code == key::UP => sy -= row_h,
                    Some(k) if k.plain() && k.code == key::DOWN => sy += row_h,
                    _ => {}
                }
            }
        }
        sy = sy.clamp(0, max_scroll);
        self.state(id).sy = sy;
        self.sb_draw(id, &area, sy, max_scroll, total as i32 * row_h);
        ((sy + row_h / 2) / row_h.max(1)) as usize
    }

    /// A list of apps, one row each: the app's icon (its letter tile without one) and its name, the chosen one
    /// on the accent. Items are (id, name, icon bytes). `rows` rows are shown, the rest scroll. One Tab stop; Up and Down change the choice.
    /// Returns true when another app was chosen. No border and no background of its own.
    pub fn app_list(&mut self, apps: &[(&str, &str, Option<&[u8]>)], selected: &mut usize, rows: i32) -> bool {
        let w = self.width_available();
        let r = self.place(w, rows * ROW_H);
        let first = self.scroll_rows(r, ROW_H, apps.len());
        let (focused, mut changed) = self.focus_choice(self.next_id, apps.len(), selected, key::UP, key::DOWN);
        let fh = font_height(Font::Body);
        for (i, (app, name, icon)) in apps.iter().enumerate().skip(first).take(rows.max(0) as usize) {
            let id = self.id();
            let row = Rect { x: r.x, y: r.y + (i - first) as i32 * ROW_H, w: r.w, h: ROW_H };
            let (hover, _, clicked) = self.press_area(id, &row, true);
            if clicked && *selected != i {
                *selected = i;
                changed = true;
            }
            let chosen = *selected == i;
            if chosen {
                self.surf.fill(row.x, row.y, row.w, row.h, accent());
            } else if hover {
                self.surf.fill(row.x, row.y, row.w, row.h, hover_bg());
            }
            let x = row.x + CELL_PAD;
            crate::appicon::draw(&mut self.surf, x, row.y + (ROW_H - ICON_TILE) / 2, ICON_TILE, *icon, app, name);
            let tx = x + ICON_TILE + LABEL_GAP;
            let shown = fit_text(Font::Body, name, row.x + row.w - tx - SP2);
            self.surf.text(Font::Body, tx, row.y + (ROW_H - fh) / 2, &shown, if chosen { on_accent() } else { fg() });
            if focused && chosen {
                self.focus_ring(&row, RADIUS_NONE, true);
            }
        }
        changed
    }

    // ------------------------------------------------------------------ text
    /// Normal text.
    ///
    /// SDK: stable (text)
    pub fn label(&mut self, text: &str) {
        self.text_in_font(Font::Body, text, fg());
    }
    /// Small gray text.
    ///
    /// SDK: stable (text)
    pub fn muted(&mut self, text: &str) {
        self.text_in_font(Font::Small, text, text2());
    }
    /// Bold text.
    ///
    /// SDK: stable (text)
    pub fn bold(&mut self, text: &str) {
        self.text_in_font(Font::Bold, text, fg());
    }
    /// A large heading: bold body text.
    ///
    /// SDK: stable (text)
    pub fn title(&mut self, text: &str) {
        self.text_in_font(Font::Bold, text, fg());
    }
    /// Normal text in a color from `ui::theme`, so that it stays readable on the background.
    ///
    /// SDK: stable (text)
    pub fn colored(&mut self, text: &str, color: Color) {
        self.text_in_font(Font::Body, text, color);
    }
    /// A section heading.
    ///
    /// SDK: stable (text)
    pub fn heading(&mut self, text: &str) {
        self.spacer(SP1);
        self.text_in_font(Font::Bold, text, fg());
    }
    /// One line of dim body text centred in the space that is left: what an empty list or page shows
    /// ("This folder is empty").
    pub fn empty_state(&mut self, text: &str) {
        let (w, h) = (self.width_available(), self.height_available());
        let r = self.place(w, h);
        let tw = text_width(Font::Body, text);
        self.surf.text(Font::Body, r.x + (r.w - tw) / 2, r.y + (r.h - font_height(Font::Body)) / 2, text, text2());
    }
    /// A status dot with its text: `color` is `theme::green()` (ok), `yellow()` (waiting), `red()`
    /// (failed) or `disabled_fg()` (off).
    pub fn status_dot(&mut self, color: Color, text: &str) {
        let fh = font_height(Font::Body);
        let r = self.place(STATUS_DOT + SP3 + text_width(Font::Body, text), fh);
        self.surf.circle(r.x + STATUS_DOT / 2, r.y + fh / 2, STATUS_DOT / 2, color);
        self.surf.text(Font::Body, r.x + STATUS_DOT + SP3, r.y, text, fg());
    }
    /// A count badge: a pill filled with `color` (`accent()` for a count, `red()` for alerts, `teal()`
    /// for "new").
    pub fn badge(&mut self, text: &str, color: Color) {
        let tw = text_width(Font::Small, text);
        let r = self.place(tw + 2 * SP2, BADGE_H);
        self.surf.rrect(r.x, r.y, r.w, r.h, BADGE_H / 2, color);
        self.surf.text(Font::Small, r.x + SP2, r.y + (r.h - font_height(Font::Small)) / 2, text, on_accent());
    }
    /// A tag: dim small text in a thin outline.
    pub fn tag(&mut self, text: &str) {
        let tw = text_width(Font::Small, text);
        let r = self.place(tw + 2 * SP3, TAG_H);
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, line());
        self.surf.text(Font::Small, r.x + SP3, r.y + (r.h - font_height(Font::Small)) / 2, text, text2());
    }

    fn text_in_font(&mut self, font: Font, text: &str, color: Color) {
        let w = text_width(font, text);
        let h = font_height(font);
        let r = self.place(w, h);
        self.surf.text(font, r.x, r.y, text, color);
    }

    /// Normal text wrapped to the width, drawn dim. For content (a message, a document); the system's own interface
    /// has no explanatory text.
    ///
    /// SDK: stable (text)
    pub fn paragraph(&mut self, text: &str) {
        let maxw = self.width_available();
        for l in wrap_text(Font::Body, text, maxw) {
            self.text_in_font(Font::Body, &l, text2());
        }
    }

    // ------------------------------------------------------------------ buttons
    /// A button, `true` only in the one call in which it was clicked: act on it right there. Outside a row it is as
    /// wide as its label, on a line of its own. A click on an enabled button leaves the keyboard with the focused
    /// text input; a click on an empty part of the window takes the focus away.
    ///
    /// SDK: stable (controls)
    pub fn button(&mut self, label: &str) -> bool {
        self.button_styled(label, Style::Normal, true)
    }
    /// The button of the main action, one per window or dialog at most; `true` when clicked.
    ///
    /// SDK: stable (controls)
    pub fn primary_button(&mut self, label: &str) -> bool {
        self.button_styled(label, Style::Primary, true)
    }
    /// `primary_button` that is gray and inactive while `enabled` is false.
    ///
    /// SDK: stable (controls)
    pub fn primary_button_enabled(&mut self, label: &str, enabled: bool) -> bool {
        self.button_styled(label, Style::Primary, enabled)
    }
    /// `button` that is gray and inactive while `enabled` is false.
    ///
    /// SDK: stable (controls)
    pub fn button_enabled(&mut self, label: &str, enabled: bool) -> bool {
        self.button_styled(label, Style::Normal, enabled)
    }
    /// The width `button` and its kinds take for this label, for a row that gives the rest to a field.
    pub fn button_width(&self, label: &str) -> i32 {
        text_width(Font::Small, label) + 2 * (BTN_PAD + BORDER)
    }
    /// A destructive action.
    pub fn danger_button(&mut self, label: &str) -> bool {
        self.button_styled(label, Style::Danger, true)
    }
    /// A destructive action that has nothing to act on while `enabled` is false.
    pub fn danger_button_enabled(&mut self, label: &str, enabled: bool) -> bool {
        self.button_styled(label, Style::Danger, enabled)
    }
    /// A button of a `toolbar`; `true` when clicked.
    ///
    /// SDK: stable (controls)
    pub fn tool_button(&mut self, label: &str) -> bool {
        self.button_styled(label, Style::Normal, true)
    }
    /// `tool_button` that is inactive while `enabled` is false.
    ///
    /// SDK: stable (controls)
    pub fn tool_button_enabled(&mut self, label: &str, enabled: bool) -> bool {
        self.button_styled(label, Style::Normal, enabled)
    }
    /// A divider between groups of buttons in a `toolbar`.
    ///
    /// SDK: stable (controls)
    pub fn tool_sep(&mut self) {
        let r = self.place(BORDER, CTRL_H - 2 * SP2);
        self.surf.fill(r.x, r.y, BORDER, r.h, line());
    }
    /// A button that holds one line glyph (`Icon::Back`, `Forward`, `Parent`).
    pub fn icon_button(&mut self, icon: Icon, enabled: bool) -> bool {
        self.icon_button_impl(icon, enabled, false)
    }
    /// An icon button for a view or mode that is on: filled with the accent.
    pub fn icon_button_toggled(&mut self, icon: Icon, on: bool) -> bool {
        self.icon_button_impl(icon, true, on)
    }

    fn icon_button_impl(&mut self, icon: Icon, enabled: bool, on: bool) -> bool {
        let id = self.id();
        let r = self.place(ICON_BTN_W, CTRL_H);
        let (hover, down, clicked) = self.click_area(id, &r, enabled);
        let ink = if !enabled {
            disabled_fg()
        } else if on {
            on_accent()
        } else {
            fg()
        };
        if on {
            self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, accent());
        } else {
            self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, if down { line() } else if hover { hover_bg() } else { ctrl() });
        }
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, line());
        draw_glyph(&mut self.surf, icon, r.x + (r.w - ICON10) / 2, r.y + (r.h - ICON10) / 2, ink);
        if on {
            self.ring(&r, true);
        } else if core::mem::take(&mut self.ring) {
            self.focus_frame(&r, RADIUS, true);
        }
        clicked
    }

    /// Push button (design-system.md, "Push button"): fill / border / label per kind and state.
    /// A button with its top left corner at (x, y), outside the layout: for a row taller than a button.
    pub fn button_at(&mut self, x: i32, y: i32, label: &str) -> bool {
        let w = self.button_width(label);
        self.button_in(Some((x, y)), label, w, Style::Normal, true)
    }

    fn button_styled(&mut self, label: &str, style: Style, enabled: bool) -> bool {
        let w = self.button_width(label);
        self.button_in(None, label, w, style, enabled)
    }

    /// A button `w` pixels wide with its label in the middle, for a design that gives buttons one width: a
    /// row of equal buttons, or small cells that are on (`primary`) or off.
    pub fn button_w(&mut self, label: &str, w: i32, primary: bool, enabled: bool) -> bool {
        self.button_in(None, label, w, if primary { Style::Primary } else { Style::Normal }, enabled)
    }

    fn button_in(&mut self, at: Option<(i32, i32)>, label: &str, w: i32, style: Style, enabled: bool) -> bool {
        let id = self.id();
        let tw = text_width(Font::Small, label);
        // the padding is inside the 1 px border (a filled button has the same width)
        let r = match at {
            Some((x, y)) => Rect { x, y, w, h: CTRL_H },
            None => self.place(w, CTRL_H),
        };
        let (hover, down, clicked) = self.click_area(id, &r, enabled);
        // fill, border (none on a filled button) and label of every kind and state
        let (fill, edge, ink) = match (style, enabled) {
            (Style::Primary, true) => (if down { accent_down() } else if hover { accent_hover() } else { accent() }, None, on_accent()),
            (Style::Primary, false) => (default_disabled(), None, on_default_disabled()),
            (Style::Danger, true) => (if down { danger_down() } else if hover { danger_hover() } else { danger() }, None, on_danger()),
            (Style::Danger, false) => (danger_disabled(), None, on_danger_disabled()),
            (Style::Normal, true) => (if down { line() } else if hover { hover_bg() } else { ctrl() }, Some(line()), fg()),
            (Style::Normal, false) => (ctrl_disabled(), Some(ctrl_disabled_line()), on_ctrl_disabled()),
        };
        self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, fill);
        if let Some(c) = edge {
            self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, c);
        }
        let fh = font_height(Font::Small);
        self.surf.text(Font::Small, r.x + (r.w - tw) / 2, r.y + (r.h - fh) / 2, label, ink);
        if core::mem::take(&mut self.ring) && self.tab.keyboard {
            match style {
                Style::Primary => self.ring_at(&r, RADIUS, on_accent()),
                Style::Danger => self.ring_at(&r, RADIUS, on_danger()),
                Style::Normal => self.focus_frame(&r, RADIUS, edge.is_some()),
            }
        }
        clicked
    }

    /// A check box with its label; `true` when it changed. A click on the label counts.
    ///
    /// SDK: stable (controls)
    pub fn checkbox(&mut self, label: &str, value: &mut bool) -> bool {
        let id = self.id();
        let tw = text_width(Font::Body, label);
        let r = self.place(CHECK + SP3 + tw, CTRL_H);
        let (hover, _, clicked) = self.click_area(id, &r, true);
        if clicked {
            *value = !*value;
        }
        let by = r.y + (r.h - CHECK) / 2;
        if *value {
            self.surf.rrect(r.x, by, CHECK, CHECK, CHECK_RADIUS, accent());
            draw_check(&mut self.surf, r.x, by, on_accent());
        } else {
            self.surf.rrect(r.x, by, CHECK, CHECK, CHECK_RADIUS, bg());
            self.surf.border(r.x, by, CHECK, CHECK, CHECK_RADIUS, BORDER, if hover { text2() } else { line() });
        }
        self.surf.text(Font::Body, r.x + CHECK + SP3, r.y + (r.h - font_height(Font::Body)) / 2, label, fg());
        self.ring(&r, false);
        clicked
    }

    /// Radio button: one of a group. Returns true when it was chosen (the caller unsets the others).
    pub fn radio(&mut self, label: &str, on: bool) -> bool {
        let id = self.id();
        let tw = text_width(Font::Body, label);
        let r = self.place(CHECK + SP3 + tw, CTRL_H);
        let (hover, _, clicked) = self.click_area(id, &r, true);
        let (cx, cy) = (r.x + CHECK / 2, r.y + r.h / 2);
        // a ring: a circle in the border color with a BG circle inside
        self.surf.circle(cx, cy, CHECK / 2, if on { accent_line() } else if hover { text2() } else { line() });
        self.surf.circle(cx, cy, CHECK / 2 - BORDER, bg());
        if on {
            self.surf.circle(cx, cy, RADIO_DOT / 2, accent_line());
        }
        self.surf.text(Font::Body, r.x + CHECK + SP3, r.y + (r.h - font_height(Font::Body)) / 2, label, fg());
        self.ring(&r, false);
        clicked && !on
    }

    /// A cell of an app grid: a colored tile with the first letter of `name` (what an app without an
    /// icon of its own gets) and the name below it, cut to the cell.
    pub fn tile(&mut self, name: &str, color: Color) -> bool {
        let id = self.id();
        let r = self.place(APPS_CELL, APPS_CELL);
        let (hover, _, clicked) = self.click_area(id, &r, true);
        if hover {
            self.surf.fill(r.x, r.y, r.w, r.h, hover_bg());
        }
        let sfh = font_height(Font::Small);
        let ix = r.x + (r.w - APP_ICON_M) / 2;
        let iy = r.y + (r.h - APP_ICON_M - SP2 - sfh) / 2;
        // the tile's radius is 6 of 32 at every size
        self.surf.rrect(ix, iy, APP_ICON_M, APP_ICON_M, APP_ICON_M * 6 / 32, color);
        if let Some(c) = name.chars().next() {
            let mut b = [0u8; 4];
            let letter = c.encode_utf8(&mut b);
            let lw = text_width(Font::Bold, letter);
            self.surf.text(Font::Bold, ix + (APP_ICON_M - lw) / 2, iy + (APP_ICON_M - font_height(Font::Bold)) / 2, letter, icon_dark());
        }
        let shown = fit_text(Font::Small, name, r.w - 2 * SP1);
        let tw = text_width(Font::Small, &shown);
        self.surf.text(Font::Small, r.x + (r.w - tw) / 2, iy + APP_ICON_M + SP2, &shown, fg());
        self.ring_square(&r, false);
        clicked
    }

    /// Draw `pixels` (`side` x `side`, 0xAARRGGBB, opaque) with its top left corner at (x, y).
    pub fn pixels(&mut self, x: i32, y: i32, side: i32, pixels: &[u32]) {
        for (i, p) in pixels.iter().enumerate().take((side * side) as usize) {
            self.surf.fill(x + i as i32 % side, y + i as i32 / side, 1, 1, *p);
        }
    }

    /// A square that can be chosen, `side` pixels: `draw` paints it, `chosen` puts the accent line around it
    /// (2 px, 2 px off). Returns true when it was clicked.
    pub fn choice(&mut self, side: i32, chosen: bool, draw: impl FnOnce(&mut Ui, i32, i32)) -> bool {
        let id = self.id();
        let r = self.place(side, side);
        let (_, _, clicked) = self.click_area(id, &r, true);
        draw(self, r.x, r.y);
        if chosen {
            self.surf.border(r.x - 4, r.y - 4, r.w + 8, r.h + 8, RADIUS_NONE, 2, accent_line());
        }
        self.ring_square(&r, false);
        clicked
    }

    /// Tab strip: one tab per document or view, across the available width. Returns true when another
    /// tab was chosen. One Tab stop; Left and Right change the tab.
    pub fn tabs(&mut self, names: &[&str], selected: &mut usize) -> bool {
        let mut changed = false;
        let w = self.width_available();
        let strip = self.place(w, TAB_H + BORDER);
        let r = Rect { x: strip.x, y: strip.y, w: strip.w, h: TAB_H };
        self.surf.fill(r.x, r.y, r.w, r.h, bar_bg());
        self.surf.fill(r.x, r.y + TAB_H, r.w, BORDER, line()); // the line under the strip, under every tab
        let (focused, moved) = self.focus_choice(self.next_id, names.len(), selected, key::LEFT, key::RIGHT);
        changed |= moved;
        let fh = font_height(Font::Small);
        let mut x = r.x;
        self.surf.clip(r.x, r.y, r.w, r.h);
        for (i, n) in names.iter().enumerate() {
            let id = self.id();
            let tw = text_width(Font::Small, n) + 2 * TAB_PAD;
            let cell = Rect { x, y: r.y, w: tw, h: r.h };
            let (hover, _, clicked) = self.press_area(id, &cell, true);
            if clicked && *selected != i {
                *selected = i;
                changed = true;
            }
            let active = *selected == i;
            if active {
                // on BG, with a mark on top
                self.surf.fill(cell.x, cell.y, cell.w, cell.h, bg());
                self.surf.fill(cell.x, cell.y, cell.w, TAB_MARK, accent_line());
            } else if hover {
                self.surf.fill(cell.x, cell.y, cell.w, cell.h, hover_bg());
            }
            self.surf.text(Font::Small, x + TAB_PAD, cell.y + (cell.h - fh) / 2, n, if active || hover { fg() } else { text2() });
            self.surf.fill(cell.x + cell.w, cell.y, BORDER, cell.h, line());
            if focused && active {
                self.focus_ring(&cell, RADIUS_NONE, false);
            }
            x += tw + BORDER;
        }
        self.surf.clip_reset();
        changed
    }

    /// Segmented control: a choice between two to four values. Returns true when the choice changed.
    /// One Tab stop; Left and Right change the choice.
    pub fn segmented(&mut self, names: &[&str], selected: &mut usize) -> bool {
        let mut changed = false;
        // LINE | segment | LINE | segment | LINE
        let cell_w = |n: &str| text_width(Font::Small, n) + 2 * BTN_PAD;
        let r = self.place(segmented_width(names), CTRL_H);
        let (focused, moved) = self.focus_choice(self.next_id, names.len(), selected, key::LEFT, key::RIGHT);
        changed |= moved;
        let fh = font_height(Font::Small);
        let mut x = r.x;
        for (i, n) in names.iter().enumerate() {
            let id = self.id();
            let w = cell_w(n);
            // the segment with the line at its left; the last one also takes the outline at the right
            let cell = Rect { x, y: r.y, w: BORDER + w + if i + 1 == names.len() { BORDER } else { 0 }, h: r.h };
            let (hover, _, clicked) = self.press_area(id, &cell, true);
            if clicked && *selected != i {
                *selected = i;
                changed = true;
            }
            let chosen = *selected == i;
            // every segment is cut out of the one rounded outline, so only the outer corners are round
            self.surf.clip(cell.x, cell.y, cell.w, cell.h);
            self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, if chosen { accent() } else if hover { hover_bg() } else { ctrl() });
            self.surf.clip_reset();
            self.surf.text(Font::Small, x + BORDER + BTN_PAD, cell.y + (cell.h - fh) / 2, n, if chosen { on_accent() } else { fg() });
            if i > 0 {
                self.surf.fill(cell.x, cell.y, BORDER, cell.h, line());
            }
            x += BORDER + w;
        }
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, line());
        if focused {
            self.focus_frame(&r, RADIUS, true);
        }
        changed
    }

    /// A table with a header row (`table_view_with` changes that and the row height). `cols` = (title, width in px or
    /// `FILL` for one flexible column, right-aligned). `icons` gives an icon per row (may be empty). `sort` =
    /// (column, descending) draws the sort arrow. Click selects, double-click or Enter opens, a click on a header
    /// returns `Header(col)`; keys the table does not use itself come back as `Key` / `Char` while it has the focus.
    #[allow(clippy::too_many_arguments)]
    pub fn table_view(&mut self, cols: &[(&str, i32, bool)], rows: &[Vec<String>], icons: &[Icon], selected: &mut Option<usize>, sort: Option<(usize, bool)>, height: i32) -> TableEvent {
        self.table_view_with(cols, rows, icons, selected, sort, height, TableOpts::default())
    }

    /// `table_view` with its looks chosen by `opts`: no header row, another row height, a column of secondary
    /// text, a first column that takes the room the second one leaves.
    #[allow(clippy::too_many_arguments)]
    pub fn table_view_with(&mut self, cols: &[(&str, i32, bool)], rows: &[Vec<String>], icons: &[Icon], selected: &mut Option<usize>, sort: Option<(usize, bool)>, height: i32, opts: TableOpts) -> TableEvent {
        let mut sel = Selection::new();
        if let Some(i) = *selected {
            sel.set(i);
        }
        let m = TableMetrics { row_h: opts.row_h, head_h: if opts.header { HEAD_H } else { 0 }, pad: CELL_PAD, bare: false };
        let ev = self.table_core(cols, rows, icons, &mut sel, false, sort, height, m, opts);
        *selected = sel.cursor;
        ev
    }

    /// `table_view` with multi-selection: click selects one row, Ctrl+click adds or removes a row,
    /// Shift+click and Shift+arrows select a range, Ctrl+A selects all. `sel` holds the selection.
    #[allow(clippy::too_many_arguments)]
    pub fn table_multi(&mut self, cols: &[(&str, i32, bool)], rows: &[Vec<String>], icons: &[Icon], sel: &mut Selection, sort: Option<(usize, bool)>, height: i32) -> TableEvent {
        self.table_core(cols, rows, icons, sel, true, sort, height, TABLE, TableOpts::default())
    }

    /// `table_view` for a list inside a panel: dense rows and narrow cell padding, no icons.
    pub fn table_dense(&mut self, cols: &[(&str, i32, bool)], rows: &[Vec<String>], selected: &mut Option<usize>, sort: Option<(usize, bool)>, height: i32) -> TableEvent {
        let mut sel = Selection::new();
        if let Some(i) = *selected {
            sel.set(i);
        }
        let ev = self.table_core(cols, rows, &[], &mut sel, false, sort, height, DENSE_TABLE, TableOpts::default());
        *selected = sel.cursor;
        ev
    }

    /// The table behind the calls above. A `head_h` of 0 draws no header row; of `looks` only the fields about
    /// the cells' text are read, the row and header sizes come from `m`.
    #[allow(clippy::too_many_arguments)]
    fn table_core(&mut self, cols: &[(&str, i32, bool)], rows: &[Vec<String>], icons: &[Icon], sel: &mut Selection, multi: bool, sort: Option<(usize, bool)>, height: i32, m: TableMetrics, looks: TableOpts) -> TableEvent {
        let row_h = m.row_h.max(1);
        let head_h = m.head_h;
        sel.truncate(rows.len());
        let id = self.id();
        self.focusable(id);
        let w = self.width_available();
        let h = if height == FILL { self.height_available().max(head_h + row_h) } else { height };
        let outer = self.place(w, h);
        let b = if self.flat || m.bare { 0 } else { 1 };
        let under_all = if m.bare { bg() } else { surface() };
        let r = Rect { x: outer.x + b, y: outer.y + b, w: outer.w - 2 * b, h: outer.h - 2 * b };
        // the header, a line under it, then the rows
        let rule = if head_h > 0 { BORDER } else { 0 };
        let (rows_y, rows_h) = scrollmodel::under_header(r.h, if head_h > 0 { head_h + rule } else { 0 });
        let body = Rect { x: r.x, y: r.y + rows_y, w: r.w, h: rows_h };
        let n = rows.len() as i32;
        let total = n * row_h;
        let max_scroll = (total - body.h).max(0);
        let has_icons = !icons.is_empty();
        // column positions: fixed widths, one FILL column takes the rest; room for the scroll bar only when
        // there is one, as drawn: a list that fits uses the full width
        let fixed: i32 = cols.iter().map(|c| if c.1 == FILL { 0 } else { c.1 }).sum();
        let gutter = if max_scroll > 0 { SCROLL_W } else { 0 };
        let flex = (r.w - gutter - fixed).max(60);
        let col_w = |c: &(&str, i32, bool)| if c.1 == FILL { flex } else { c.1 };
        let mut ev = TableEvent::None;
        if self.autofocus {
            self.focus = id;
            self.autofocus = false;
        }
        let mut sy = self.state(id).sy;
        let (nsy, on_bar) = self.sb_input(id, &body, sy, max_scroll, total);
        sy = nsy;
        let hover = self.hovered(&outer);
        if hover && self.scroll != 0 {
            sy -= self.take_wheel(max_scroll) * row_h * 3;
        }
        let (mx, my) = self.mouse;
        let row_at = |my: i32, sy: i32| scrollmodel::row_at(my - body.y, body.h, sy, row_h, rows.len());
        if hover && (self.pressed || self.right_pressed) && !on_bar {
            self.focus = id;
            self.consumed = true;
            if my < body.y {
                if self.pressed && head_h > 0 {
                    let mut x = r.x;
                    for (i, c) in cols.iter().enumerate() {
                        let cw = col_w(c);
                        if mx >= x && mx < x + cw {
                            ev = TableEvent::Header(i);
                        }
                        x += cw;
                    }
                }
            } else {
                let hit = row_at(my, sy);
                if self.right_pressed {
                    // a right click keeps a multi-selection it lands on, otherwise selects the row
                    if let Some(i) = hit {
                        if !sel.is_selected(i) {
                            sel.set(i);
                        }
                    }
                    ev = TableEvent::Menu(hit);
                } else {
                    match hit {
                        Some(i) if multi && self.press_mods & MOD_CTRL != 0 => sel.toggle(i),
                        Some(i) if multi && self.press_mods & MOD_SHIFT != 0 => sel.extend_to(i),
                        Some(i) => sel.set(i),
                        None => sel.clear(),
                    }
                    ev = match hit {
                        Some(i) if self.double && sel.count() == 1 => TableEvent::Open(i),
                        Some(i) => TableEvent::Select(i),
                        None => TableEvent::None,
                    };
                }
            }
        }
        let focused = self.focus == id;
        if focused && ev == TableEvent::None {
            if let Some(k) = self.widget_key() {
                let cur = sel.cursor.map(|s| s as i32).unwrap_or(-1);
                let shift = k.mods & MOD_SHIFT != 0;
                let page = scrollmodel::page_rows(body.h, row_h);
                let plain = k.mods & (MOD_CTRL | MOD_ALT) == 0;
                let next = match k.code {
                    key::DOWN if plain => Some(cur + 1),
                    key::UP if plain => Some(cur - 1),
                    key::HOME if plain => Some(0),
                    key::END if plain => Some(n - 1),
                    key::PGDN if plain => Some(cur + page),
                    key::PGUP if plain => Some(cur - page),
                    _ => None,
                };
                if let Some(nx) = next {
                    if n > 0 {
                        let nx = nx.clamp(0, n - 1);
                        if multi && shift {
                            sel.extend_to(nx as usize);
                        } else {
                            sel.set(nx as usize);
                        }
                        ev = TableEvent::Select(nx as usize);
                        if nx * row_h < sy {
                            sy = nx * row_h;
                        }
                        if (nx + 1) * row_h > sy + body.h {
                            sy = (nx + 1) * row_h - body.h;
                        }
                    }
                } else if k.code == key::ENTER && plain && sel.cursor.is_some() {
                    ev = TableEvent::Open(sel.cursor.unwrap_or(0));
                } else if multi && k.mods & MOD_CTRL != 0 && k.code == 'a' as u32 {
                    sel.select_all(rows.len());
                    ev = TableEvent::Select(sel.cursor.unwrap_or(0));
                } else {
                    ev = TableEvent::Key(k);
                }
            } else if let Some(c) = self.ch.and_then(char::from_u32) {
                ev = TableEvent::Char(c);
            }
        }
        if core::mem::take(&mut self.reveal) {
            if let Some(c) = sel.cursor {
                let y = c as i32 * TABLE_ROW_H;
                sy = sy.min(y).max(y + TABLE_ROW_H - body.h);
            }
        }
        sy = sy.clamp(0, max_scroll);
        self.state(id).sy = sy;
        // ---- draw ---- (design-system.md, "Table": no zebra rows, no grid lines)
        self.surf.fill(r.x, r.y, r.w, r.h, under_all);
        let clip_to = |s: &mut Surface, a: &Rect, x: i32, w: i32, y: i32, h: i32| {
            let x0 = x.max(a.x);
            let x1 = (x + w).min(a.x + a.w);
            let y0 = y.max(a.y);
            let y1 = (y + h).min(a.y + a.h);
            s.clip(x0, y0, (x1 - x0).max(0), (y1 - y0).max(0));
        };
        let active = self.focused; // the window is the active one
        let first = (sy / row_h).max(0) as usize;
        for i in first..rows.len() {
            let y = body.y + i as i32 * row_h - sy;
            if y >= body.y + body.h {
                break;
            }
            let row = &rows[i];
            let is_sel = sel.is_selected(i);
            let hot = !is_sel && hover && !on_bar && my >= y && my < y + row_h && my >= body.y;
            clip_to(&mut self.surf, &body, body.x, body.w, y, row_h);
            if is_sel {
                // selected: accent with on-accent content; LINE with normal text when the window is not active
                self.surf.fill(body.x, y, body.w, row_h, if active { accent() } else { line() });
            } else if hot {
                self.surf.fill(body.x, y, body.w, row_h, hover_bg());
            }
            let on_sel = is_sel && active;
            let faded = self.dimmed.get(i).copied().unwrap_or(false);
            let mut x = r.x;
            for (ci, c) in cols.iter().enumerate() {
                let mut cw = col_w(c);
                if let Some(cell) = row.get(ci) {
                    let mut tx = x + m.pad;
                    let mut room = cw - 2 * m.pad;
                    if ci == 0 && looks.first_yields && cols.len() > 1 {
                        if row.get(1).map_or(true, |s| s.is_empty()) {
                            cw = r.w - gutter;
                            room = cw - 2 * m.pad;
                        } else {
                            room = cw - m.pad;
                        }
                    }
                    if ci == 0 && has_icons {
                        clip_to(&mut self.surf, &body, x, cw, y, row_h);
                        let ty = y + (row_h - ICON_TILE) / 2;
                        draw_icon(&mut self.surf, icons.get(i).copied().unwrap_or(Icon::None), tx, ty, ICON_TILE, on_sel);
                        if faded {
                            self.fade(tx, ty, ICON_TILE, ICON_TILE, if on_sel { accent() } else if is_sel { line() } else if hot { hover_bg() } else { bg() });
                        }
                        tx += ICON_TILE + LABEL_GAP;
                        room -= ICON_TILE + LABEL_GAP;
                    }
                    let dim = looks.dim_small == Some(ci);
                    let font = if dim { Font::Small } else { Font::Body };
                    // a text that is too long is cut and ends in an ellipsis
                    let shown = fit_text(font, cell, room);
                    if c.2 {
                        tx = x + cw - m.pad - text_width(font, &shown);
                    }
                    clip_to(&mut self.surf, &body, x, cw, y, row_h);
                    let ink = if on_sel {
                        on_accent()
                    } else if dim {
                        text2()
                    } else {
                        fg()
                    };
                    let under = if on_sel { accent() } else if is_sel { line() } else if hot { hover_bg() } else { bg() };
                    let ink = if faded { mix(ink, under, FADED_ALPHA) } else { ink };
                    self.surf.text(font, tx, y + (row_h - font_height(font)) / 2, &shown, ink);
                }
                x += col_w(c);
            }
        }
        self.dimmed.clear();
        self.surf.clip_reset();
        if head_h > 0 {
            // header: no fill, dim titles in the body face, a line below; the sorted column in TEXT with its mark
            self.surf.fill(r.x, r.y, r.w, head_h, under_all);
            self.surf.fill(r.x, r.y + head_h, r.w, rule, line());
            let sfh = font_height(Font::Body);
            let mut x = r.x;
            for (i, c) in cols.iter().enumerate() {
                let cw = col_w(c);
                let mut title = String::from(c.0);
                let sorted = matches!(sort, Some((sc, _)) if sc == i);
                if let Some((_, desc)) = sort.filter(|_| sorted) {
                    title.push_str(if desc { " v" } else { " ^" });
                }
                let tw = text_width(Font::Body, &title);
                let tx = if c.2 { x + cw - m.pad - tw } else { x + m.pad };
                self.surf.clip(x, r.y, cw, head_h);
                let over = hover && my < r.y + head_h && my >= r.y && mx >= x && mx < x + cw;
                if over {
                    self.surf.fill(x, r.y, cw, head_h, hover_bg());
                }
                self.surf.text(Font::Body, tx, r.y + (head_h - sfh) / 2, &title, if sorted || over { fg() } else { text2() });
                self.surf.clip_reset();
                x += cw;
            }
        }
        self.sb_draw(id, &body, sy, max_scroll, total);
        if b > 0 {
            self.surf.border(outer.x, outer.y, outer.w, outer.h, RADIUS_NONE, BORDER, line());
        }
        if focused {
            self.focus_frame(&outer, RADIUS_NONE, b > 0);
        }
        ev
    }

    /// A table inside a titled panel: 24 px rows, no outline of its own.
    pub fn table_panel(&mut self, cols: &[(&str, i32, bool)], rows: &[Vec<String>], icons: &[Icon], selected: &mut Option<usize>, height: i32) -> TableEvent {
        let mut sel = Selection::new();
        if let Some(i) = *selected {
            sel.set(i);
        }
        let ev = self.table_core(cols, rows, icons, &mut sel, false, None, height, PANEL_TABLE, TableOpts::default());
        *selected = sel.cursor;
        ev
    }

    /// A table with column headers. A column is (title, width, right-aligned); `sort_col` marks a header.
    ///
    /// SDK: stable (controls)
    pub fn table(&mut self, cols: &[(&str, i32, bool)], rows: &[Vec<String>], selected: &mut Option<usize>, sort_col: Option<usize>, height: i32) -> TableEvent {
        self.table_view(cols, rows, &[], selected, sort_col.map(|c| (c, true)), height)
    }

    /// A line chart of `samples` (0..=100, oldest first) in `color` (take `theme::series(i)`).
    pub fn graph(&mut self, samples: &[i32], height: i32, color: Color) {
        let w = self.width_available();
        let r = self.place(w, height);
        self.surf.fill(r.x, r.y, r.w, r.h, surface());
        self.surf.clip(r.x + BORDER, r.y + BORDER, r.w - 2 * BORDER, r.h - 2 * BORDER);
        let n = samples.len();
        if n >= 2 {
            let ix = (r.w - 2).max(1);
            let mut prev: Option<(i32, i32)> = None;
            for px in 0..ix {
                // sample position for this pixel column (the newest sample is at the right edge)
                let pos = px * (n as i32 - 1) / ix.max(1);
                let rem = px * (n as i32 - 1) - pos * ix;
                let a = samples[(pos as usize).min(n - 1)].clamp(0, 100);
                let b = samples[(pos as usize + 1).min(n - 1)].clamp(0, 100);
                let v = a + (b - a) * rem / ix;
                let y = r.y + r.h - 2 - (r.h - 4) * v / 100;
                let x = r.x + 1 + px;
                if let Some((px0, py0)) = prev {
                    self.surf.line(px0, py0, x, y, 2 * BORDER, color);
                }
                prev = Some((x, y));
            }
        }
        self.surf.clip_reset();
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS_NONE, BORDER, line());
    }

    /// Two columns side by side: `left` in `left_w` pixels, `right` in the rest.
    ///
    /// SDK: stable (layout)
    pub fn columns(&mut self, left_w: i32, left: impl FnOnce(&mut Ui), right: impl FnOnce(&mut Ui)) {
        let (cx, cy, x0, x1) = (self.cx, self.cy, self.x0, self.x1);
        self.x1 = cx + left_w;
        left(self);
        let left_bottom = self.cy;
        self.cx = cx + left_w + if self.flat { SP0 } else { SP4 };
        self.x0 = self.cx;
        self.x1 = x1;
        self.cy = cy;
        right(self);
        self.cy = self.cy.max(left_bottom);
        self.cx = cx;
        self.x0 = x0;
        self.x1 = x1;
    }

    /// In a row: skip ahead so that a widget of width `w` ends at the right edge.
    pub fn push_right(&mut self, w: i32) {
        let avail = self.width_available() - w;
        if avail > 0 {
            self.spacer(avail);
        }
    }

    /// A switch at the right edge with its label at the left; `true` when it changed.
    ///
    /// SDK: stable (controls)
    pub fn toggle(&mut self, label: &str, value: &mut bool) -> bool {
        self.toggle_enabled(label, value, true)
    }

    /// `toggle` that may be disabled: drawn dim, and it takes no clicks and no focus.
    pub fn toggle_enabled(&mut self, label: &str, value: &mut bool, enabled: bool) -> bool {
        let id = self.id();
        let w = self.width_available();
        let r = self.place(w, ROW_H);
        let sw = Rect { x: r.x + r.w - SWITCH_W, y: r.y + (r.h - SWITCH_H) / 2, w: SWITCH_W, h: SWITCH_H };
        let (_, _, clicked) = self.click_area(id, &r, enabled);
        if clicked {
            *value = !*value;
        }
        self.surf.text(Font::Body, r.x, r.y + (r.h - font_height(Font::Body)) / 2, label, if enabled { fg() } else { disabled_fg() });
        // a pill with a LINE outline; off: SURFACE track, DIM knob at the left; on: GREEN, knob at the right
        self.surf.rrect(sw.x, sw.y, sw.w, sw.h, SWITCH_H / 2, line());
        self.surf.rrect(sw.x + BORDER, sw.y + BORDER, sw.w - 2 * BORDER, sw.h - 2 * BORDER, SWITCH_H / 2 - BORDER, if *value && enabled { green() } else { bar_bg() });
        let kr = SWITCH_KNOB / 2;
        let kx = if *value { sw.x + sw.w - BORDER - kr } else { sw.x + BORDER + kr };
        let knob = if !enabled { disabled_fg() } else if *value { on_accent() } else { text2() };
        self.surf.circle(kx, sw.y + sw.h / 2, kr, knob);
        self.ring_square(&r, false);
        clicked
    }

    /// A row of color swatches. Returns true when another one was chosen. One Tab stop; Left and Right
    /// change the choice.
    pub fn swatches(&mut self, colors: &[Color], selected: &mut usize) -> bool {
        let mut changed = false;
        let step = SWATCH + ROW_GAP;
        let m = SP1 + BORDER; // room for the focus ring around the chosen one
        let r = self.place(colors.len() as i32 * step - ROW_GAP + 2 * m, SWATCH + 2 * m);
        let (focused, moved) = self.focus_choice(self.next_id, colors.len(), selected, key::LEFT, key::RIGHT);
        changed |= moved;
        for (i, color) in colors.iter().enumerate() {
            let id = self.id();
            let cell = Rect { x: r.x + m + i as i32 * step, y: r.y + m, w: SWATCH, h: SWATCH };
            let (_, _, clicked) = self.press_area(id, &cell, true);
            if clicked && *selected != i {
                *selected = i;
                changed = true;
            }
            self.surf.rrect(cell.x, cell.y, SWATCH, SWATCH, RADIUS, *color);
            if *selected == i {
                // the chosen one carries its ring inside, so the row keeps its size
                self.surf.border(cell.x, cell.y, SWATCH, SWATCH, RADIUS, 2 * BORDER, fg());
                let o = Rect { x: cell.x - m, y: cell.y - m, w: SWATCH + 2 * m, h: SWATCH + 2 * m };
                if focused {
                    self.focus_ring(&o, RADIUS + m, false);
                }
            }
        }
        changed
    }

    /// A row of small pictures to choose one of: `count` tiles of `size`, `spacing` apart (between them,
    /// above and below), tile `i` drawn by `draw`. Each has a 2 px border, the chosen one in the accent. One
    /// Tab stop; Left and Right choose. An index past the end chooses none.
    pub fn picture_tiles(
        &mut self, count: usize, size: (i32, i32), spacing: (i32, i32), selected: &mut usize,
        mut draw: impl FnMut(&mut Surface, usize, Rect),
    ) -> bool {
        let ((w, h), (gap, pad)) = (size, spacing);
        let r = self.place(count as i32 * (w + gap) - gap, h + 2 * pad);
        let (focused, mut changed) = self.focus_choice(self.next_id, count, selected, key::LEFT, key::RIGHT);
        for i in 0..count {
            let id = self.id();
            let cell = Rect { x: r.x + i as i32 * (w + gap), y: r.y + pad, w, h };
            let (_, _, clicked) = self.press_area(id, &cell, true);
            if clicked && *selected != i {
                *selected = i;
                changed = true;
            }
            draw(&mut self.surf, i, cell);
            // the picture's corners outside the rounded border
            let under = bg();
            for (row, cut) in [(0, 2), (1, 1)] {
                for y in [cell.y + row, cell.y + cell.h - 1 - row] {
                    self.surf.fill(cell.x, y, cut, 1, under);
                    self.surf.fill(cell.x + cell.w - cut, y, cut, 1, under);
                }
            }
            let chosen = *selected == i;
            self.surf.border(cell.x, cell.y, w, h, RADIUS, 2 * BORDER, if chosen { accent_line() } else { line() });
            if chosen && focused {
                self.focus_ring(&cell, RADIUS, false);
            }
        }
        changed
    }

    /// The space below each widget from here on, instead of the usual one (a dialog with close rows).
    pub fn row_gap(&mut self, px: i32) {
        self.gap = px;
    }

    /// A sidebar: a list of pages or places on `SURFACE`, each with a colored tile. An item whose label
    /// is "-" is a separator between groups, one whose label starts with '#' a group heading (used only
    /// where the items need naming). It fills the column it is in down to the bottom of the window.
    /// Returns true when the selection changed. One Tab stop; Up and Down change the page.
    pub fn sidebar(&mut self, items: &[(&str, Color)], selected: &mut usize) -> bool {
        let with_icons: Vec<(&str, Color, Icon)> = items.iter().map(|i| (i.0, i.1, Icon::None)).collect();
        self.sidebar_tiles(&with_icons, selected)
    }

    /// `sidebar` with a glyph on each tile (`Icon::Folder`, `Text`, `App` ...; `Icon::None` for a plain
    /// tile).
    pub fn sidebar_tiles(&mut self, items: &[(&str, Color, Icon)], selected: &mut usize) -> bool {
        let rows: Vec<(&str, Option<Color>, Icon)> = items.iter().map(|i| (i.0, Some(i.1), i.2)).collect();
        self.sidebar_rows(&rows, selected)
    }

    /// `sidebar` with plain rows: labels only, no tiles.
    pub fn sidebar_plain(&mut self, items: &[&str], selected: &mut usize) -> bool {
        let rows: Vec<(&str, Option<Color>, Icon)> = items.iter().map(|&i| (i, None, Icon::None)).collect();
        self.sidebar_rows(&rows, selected)
    }

    fn sidebar_rows(&mut self, items: &[(&str, Option<Color>, Icon)], selected: &mut usize) -> bool {
        let mut changed = false;
        let w = self.width_available();
        let gap = self.gap;
        self.gap = 0;
        // the strip itself: SURFACE with a LINE at its right edge
        let (sx, sy, sh) = (self.cx, self.cy, self.height_available());
        self.surf.fill(sx, sy, w, sh, bar_bg());
        self.surf.fill(sx + w - BORDER, sy, BORDER, sh, line());
        let (focused, moved) = self.focus_choice(self.next_id, items.len(), selected, key::UP, key::DOWN);
        changed |= moved;
        // the arrow keys must not stop on a separator or a heading
        let fixed = |i: usize| items.get(i).map(|it| it.0 == "-" || it.0.starts_with('#')).unwrap_or(true);
        if moved && fixed(*selected) {
            let was = *selected;
            // keep going the way the key went; stay where the selection was if nothing lies that way
            let down = self.widget_key().map(|k| k.code == key::DOWN).unwrap_or(true);
            let mut to = was;
            loop {
                if down && to + 1 < items.len() {
                    to += 1;
                } else if !down && to > 0 {
                    to -= 1;
                } else {
                    to = if down { was.saturating_sub(1) } else { was + 1 };
                    break;
                }
                if !fixed(to) {
                    break;
                }
            }
            *selected = to.min(items.len().saturating_sub(1));
        }
        let fh = font_height(Font::Body);
        for (i, (label, color, icon)) in items.iter().enumerate() {
            let id = self.id();
            if *label == "-" {
                let r = self.place(w, 2 * SP2 + BORDER);
                self.surf.fill(r.x, r.y + SP2, r.w - BORDER, BORDER, line());
                continue;
            }
            if let Some(heading) = label.strip_prefix('#') {
                // a dense row right under the group before it; the first one has SP2 of air above
                let air = if i == 0 { SP2 } else { 0 };
                let r = self.place(w, air + DENSE_ROW_H);
                self.surf.text(Font::Small, r.x + CELL_PAD, r.y + air + (DENSE_ROW_H - font_height(Font::Small)) / 2, heading, text2());
                continue;
            }
            let r = self.place(w - BORDER, ROW_H);
            let (hover, _, clicked) = self.press_area(id, &r, true);
            if clicked && *selected != i {
                *selected = i;
                changed = true;
            }
            let sel = *selected == i;
            let active = sel && self.focused;
            if sel {
                self.surf.fill(r.x, r.y, r.w, r.h, if active { accent() } else { line() });
            } else if hover {
                self.surf.fill(r.x, r.y, r.w, r.h, hover_bg());
            }
            let mut tx = r.x + CELL_PAD;
            if let Some(color) = color {
                // the tile keeps its own color in every state
                draw_tile(&mut self.surf, *icon, tx, r.y + (r.h - ICON_TILE) / 2, ICON_TILE, *color);
                tx += ICON_TILE + LABEL_GAP;
            }
            let shown = fit_text(Font::Body, label, r.x + r.w - CELL_PAD - tx);
            self.surf.text(Font::Body, tx, r.y + (r.h - fh) / 2, &shown, if active { on_accent() } else { fg() });
            if sel && focused {
                self.focus_ring(&r, RADIUS_NONE, active);
            }
        }
        self.gap = gap;
        self.cy += gap;
        changed
    }

    /// A progress bar; `fraction_percent` is 0 to 100.
    ///
    /// SDK: stable (controls)
    pub fn progress(&mut self, fraction_percent: i32) {
        let w = self.width_available();
        let r = self.place(w, METER_H);
        self.bar(&r, fraction_percent, teal());
    }

    fn bar(&mut self, r: &Rect, percent: i32, color: Color) {
        self.surf.fill(r.x, r.y, r.w, r.h, bar_bg());
        let f = percent.clamp(0, 100);
        if f > 0 && r.w > 0 {
            self.surf.fill(r.x, r.y, (r.w * f / 100).max(BORDER), r.h, color);
        }
    }

    /// A flat outlined box of height `h`; `f` lays out the widgets inside.
    ///
    /// SDK: stable (layout)
    pub fn card(&mut self, h: i32, f: impl FnOnce(&mut Ui)) {
        let w = self.width_available();
        let r = self.place(w, h);
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS_NONE, BORDER, line());
        let saved = (self.cx, self.cy, self.x0, self.x1, self.row.take());
        self.cx = r.x + PANEL_PAD_X;
        self.cy = r.y + PANEL_PAD_BOTTOM;
        self.x0 = self.cx;
        self.x1 = r.x + r.w - PANEL_PAD_X;
        f(self);
        self.cx = saved.0;
        self.cy = saved.1;
        self.x0 = saved.2;
        self.x1 = saved.3;
        self.row = saved.4;
    }

    /// A titled panel: a thin outline with the title sitting on its top border; `f` lays out the
    /// content inside (label and control rows, meters, a table). `h` is the height of the box.
    pub fn group(&mut self, title: &str, h: i32, f: impl FnOnce(&mut Ui)) {
        let w = self.width_available();
        let th = font_height(Font::Small);
        let r = self.place(w, h + th / 2);
        let by = r.y + th / 2;
        self.surf.border(r.x, by, r.w, h, RADIUS_NONE, BORDER, line());
        if !title.is_empty() {
            let tw = text_width(Font::Small, title);
            // the border runs PANEL_PAD_X on from the corner, then SP2 of body color on each side of the title
            let tx = r.x + BORDER + PANEL_PAD_X + SP2;
            self.surf.fill(tx - SP2, r.y, tw + 2 * SP2, th, bg());
            self.surf.text(Font::Small, tx, r.y, title, text_teal());
        }
        let saved = (self.cx, self.cy, self.x0, self.x1, self.row.take(), self.gap);
        // the paddings are counted inside the 1 px border
        self.cx = r.x + BORDER + PANEL_PAD_X;
        self.cy = r.y + th + BORDER + PANEL_PAD_TOP;
        self.x0 = self.cx;
        self.x1 = r.x + r.w - BORDER - PANEL_PAD_X;
        self.gap = 0; // the rows of a panel touch
        f(self);
        self.cx = saved.0;
        self.cy = saved.1;
        self.x0 = saved.2;
        self.x1 = saved.3;
        self.row = saved.4;
        self.gap = saved.5;
    }

    /// The height `group` needs for `rows` label and control rows.
    pub fn group_height(rows: i32) -> i32 {
        font_height(Font::Small) / 2 + PANEL_PAD_TOP + rows * ROW_H + PANEL_PAD_BOTTOM + 2 * BORDER
    }

    /// A label and control row (in a panel, on a settings page): the label at the left, and at the
    /// right what `f` creates, in the common control width.
    pub fn label_row(&mut self, label: &str, f: impl FnOnce(&mut Ui)) {
        let (x, y, x1) = (self.cx, self.cy, self.x1);
        self.surf.text(Font::Body, x, y + (ROW_H - font_height(Font::Body)) / 2, label, fg());
        let cx = (x1 - FIELD_W).max(x);
        self.row = Some(RowState { x: cx, y, h: ROW_H, min_h: ROW_H, id: 0, x_start: cx, flex: 0, fixed: 0, placing_flex: false });
        f(self);
        self.row = None;
        self.cy = y + ROW_H + self.gap;
    }

    /// A label and value row: the value right-aligned in the dim color.
    pub fn value_row(&mut self, label: &str, value: &str) {
        let w = self.width_available();
        let r = self.place(w, ROW_H);
        let fh = font_height(Font::Body);
        self.surf.text(Font::Body, r.x, r.y + (r.h - fh) / 2, label, fg());
        let lw = text_width(Font::Body, label) + LABEL_GAP;
        let shown = fit_text(Font::Body, value, r.w - lw);
        self.surf.text(Font::Body, r.x + r.w - text_width(Font::Body, &shown), r.y + (r.h - fh) / 2, &shown, text2());
    }

    /// A meter: one row with a label, a bar in `color` and the value at the right
    /// (for example "Memory", 32 and "41 / 128 MB").
    pub fn meter(&mut self, label: &str, percent: i32, value: &str, color: Color) {
        let w = self.width_available();
        let r = self.place(w, ROW_H);
        let lw = text_width(Font::Body, label) + LABEL_GAP;
        let vw = text_width(Font::Small, value) + LABEL_GAP;
        self.surf.text(Font::Body, r.x, r.y + (r.h - font_height(Font::Body)) / 2, label, fg());
        self.surf.text(Font::Small, r.x + r.w - vw + LABEL_GAP, r.y + (r.h - font_height(Font::Small)) / 2, value, text2());
        let bar = Rect { x: r.x + lw, y: r.y + (r.h - METER_H) / 2, w: (r.w - lw - vw).max(0), h: METER_H };
        self.bar(&bar, percent, color);
    }

    /// A slider for a value from 0 to 100, with the value at its right. Returns true while it changes.
    /// A Tab stop; Left and Right change the value.
    pub fn slider(&mut self, value: &mut i32) -> bool {
        let id = self.id();
        let w = self.flex_width();
        let r = self.place(w, CTRL_H);
        let vw = text_width(Font::Small, "100%");
        let kr = SLIDER_KNOB / 2;
        let (tx0, tx1) = (r.x + kr, (r.x + r.w - vw - LABEL_GAP - kr).max(r.x + kr + 1));
        let old = *value;
        if self.hovered(&r) && self.pressed {
            self.active = id;
            self.focus = id;
            self.consumed = true;
        }
        let dragging = self.active == id && self.mouse_down;
        if dragging {
            *value = ((self.mouse.0 - tx0) * 100 / (tx1 - tx0)).clamp(0, 100);
        }
        if self.focusable(id) {
            match self.widget_key() {
                Some(k) if k.plain() && k.code == key::LEFT => *value = (*value - 1).max(0),
                Some(k) if k.plain() && k.code == key::RIGHT => *value = (*value + 1).min(100),
                _ => {}
            }
            self.focus_ring(&r, RADIUS, false);
        }
        let v = (*value).clamp(0, 100);
        let ty = r.y + (r.h - SLIDER_TRACK) / 2;
        let kx = tx0 + (tx1 - tx0) * v / 100;
        // track: SURFACE with a LINE outline, round ends; the part before the knob filled with the accent
        self.surf.rrect(tx0, ty, tx1 - tx0, SLIDER_TRACK, SLIDER_TRACK / 2, line());
        self.surf.rrect(tx0 + BORDER, ty + BORDER, tx1 - tx0 - 2 * BORDER, SLIDER_TRACK - 2 * BORDER, SLIDER_TRACK / 2 - BORDER, bar_bg());
        if kx > tx0 {
            self.surf.rrect(tx0, ty, kx - tx0, SLIDER_TRACK, SLIDER_TRACK / 2, accent());
        }
        // knob: BG with a DIM outline (TEXT while dragged)
        self.surf.circle(kx, r.y + r.h / 2, kr, if dragging { fg() } else { text2() });
        self.surf.circle(kx, r.y + r.h / 2, kr - BORDER, bg());
        let mut text = String::new();
        let _ = core::fmt::Write::write_fmt(&mut text, format_args!("{}%", v));
        self.surf.text(Font::Small, r.x + r.w - text_width(Font::Small, &text), r.y + (r.h - font_height(Font::Small)) / 2, &text, text2());
        *value != old
    }

    /// A bar along the bottom of the window. Call it after `reserve_bottom(ui::theme::STATUS_BAR_H)`.
    ///
    /// SDK: stable (controls)
    pub fn status_bar(&mut self, text: &str) {
        self.status_bar_parts(text, "", false);
    }

    /// A status bar with counts or the position at the left and a state at the right; `error` shows the
    /// left text as an error.
    pub fn status_bar_parts(&mut self, left: &str, right: &str, error: bool) {
        // a line, then the bar
        let y = self.h - STATUS_H;
        self.surf.clip_reset();
        self.surf.fill(0, y - BORDER, self.w, BORDER, line());
        self.surf.fill(0, y, self.w, STATUS_H, bar_bg());
        let ty = y + (STATUS_H - font_height(Font::Small)) / 2;
        let rw = if right.is_empty() { 0 } else { text_width(Font::Small, right) + CELL_PAD };
        let shown = fit_text(Font::Small, left, self.w - rw - 2 * CELL_PAD);
        self.surf.text(Font::Small, CELL_PAD, ty, &shown, if error { text_red() } else { text2() });
        if rw > 0 {
            self.surf.text(Font::Small, self.w - rw, ty, right, text2());
        }
    }

    // ------------------------------------------------------------------ single-line text input
    /// A single-line text field with selection, Ctrl+A/C/X/V and the mouse; returns (changed, submitted with
    /// Enter). It takes all the width that is left, so in a row put it last, or give it a line of its own and put
    /// the buttons in the next row. Widgets with memory (`text_input`, `list`, `text_area`) are recognised by their
    /// order in the closure: keep it the same from call to call, and put widgets that come and go after the others.
    ///
    /// SDK: stable (controls)
    pub fn text_input(&mut self, text: &mut String) -> (bool, bool) {
        self.text_field(text, false)
    }

    /// A text field for secrets: shows dots, cannot be copied or cut from, bypasses input methods, has
    /// no undo. `text` is given room for `editor::PASSWORD_MAX` bytes once and never reallocated, and
    /// bytes that are no longer part of it are zeroed. Erase it with `password_wipe` when it has been
    /// used; keep it in an `editor::SecretText` to have it erased when it is dropped.
    ///
    /// SDK: stable (controls)
    pub fn password_input(&mut self, text: &mut String) -> (bool, bool) {
        editor::password_prepare(text);
        let r = self.text_field(text, true);
        if self.text_mode == 2 {
            // this field has the keyboard: the characters typed this frame are in the password now and
            // must not linger in the frame's input buffers
            self.wipe_ch();
            self.more_chars.iter_mut().for_each(|c| *c = 0);
            self.more_chars.clear();
        }
        r
    }

    /// Forget the character typed this frame, and overwrite where it was held (`None` alone would leave
    /// the value in memory).
    fn wipe_ch(&mut self) {
        unsafe { core::ptr::write_volatile(&mut self.ch, Some(0)) };
        self.ch = None;
    }

    /// Erase a password field's text: every byte of its buffer is overwritten with zeros and the field is
    /// empty. For a field that stays on screen, e.g. right after each unlock attempt.
    pub fn password_wipe(&mut self, text: &mut String) {
        editor::wipe_password(text);
        self.wipe_ch();
        self.more_chars.iter_mut().for_each(|c| *c = 0);
        self.more_chars.clear();
    }

    /// A dropdown: shows the chosen option; a click opens the list of all of them under it.
    /// Returns true when another option was chosen. In a row it takes the width a text field would.
    pub fn dropdown(&mut self, options: &[&str], selected: &mut usize) -> bool {
        let w = self.flex_width();
        self.dropdown_w(options, selected, w)
    }

    /// A dropdown of a given width (for a toolbar, where what follows it is laid out after it).
    pub fn dropdown_w(&mut self, options: &[&str], selected: &mut usize, w: i32) -> bool {
        let id = self.id();
        let r = self.place(w, CTRL_H);
        let mut changed = false;
        if let Some((pid, i)) = self.drop_pick {
            if pid == id {
                self.drop_pick = None;
                if i < options.len() && *selected != i {
                    *selected = i;
                    changed = true;
                }
            }
        }
        let (hover, down, clicked) = self.click_area(id, &r, true);
        let open = matches!(&self.drop, Some(d) if d.id == id);
        if clicked && !open {
            let items = options.iter().map(|o| String::from(*o)).collect();
            // a long list opens with the chosen row in its middle
            let max = (options.len() as i32 - DROP_ROWS).max(0);
            let sy = (*selected as i32 - DROP_ROWS / 2).clamp(0, max) * MENU_ROW_H;
            self.drop = Some(DropList { id, x: r.x, y: r.y, w: r.w, items, chosen: *selected, hot: *selected, fresh: true, seen: true, sy });
        }
        if let Some(d) = &mut self.drop {
            if d.id == id {
                d.seen = true;
                d.x = r.x;
                d.y = r.y;
                d.w = r.w;
                self.modal_now = true; // while the list is open the other widgets get no input
            }
        }
        // closed control: SURFACE with a LINE border, the option, a dim letter "v" at the right
        self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, if down { line() } else if hover { hover_bg() } else { ctrl() });
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, line());
        let fh = font_height(Font::Small);
        let label = options.get(*selected).copied().unwrap_or("");
        let arrow_w = text_width(Font::Small, "v");
        let shown = fit_text(Font::Small, label, r.w - 2 * (CELL_PAD + BORDER) - arrow_w - CELL_PAD);
        self.surf.text(Font::Small, r.x + BORDER + CELL_PAD, r.y + (r.h - fh) / 2, &shown, fg());
        self.surf.text(Font::Small, r.x + r.w - BORDER - CELL_PAD - arrow_w, r.y + (r.h - fh) / 2, "v", text2());
        if core::mem::take(&mut self.ring) {
            self.focus_frame(&r, RADIUS, true);
        }
        changed
    }

    /// Draw the list of the open dropdown and let it take this frame's input (called at the end of the
    /// frame). A menu as wide as its control: the highlighted row filled with the accent, a check mark
    /// on the chosen one. A click or Enter chooses, a click elsewhere or Esc closes; Up and Down move.
    fn drop_list(&mut self) {
        let mut d = match self.drop.take() {
            Some(d) => d,
            None => return,
        };
        if !d.seen || d.items.is_empty() {
            return; // its dropdown is gone: closed
        }
        d.seen = false;
        // the input `begin` kept away from the widgets belongs to the list
        let held = self.held.take();
        if let Some(h) = &held {
            self.mouse = h.mouse;
        }
        let (pressed, key) = match (&held, d.fresh) {
            (Some(h), false) => (h.pressed || h.right_pressed, h.key),
            _ => (false, None),
        };
        let n = d.items.len() as i32;
        // a small window shows as many as it has room for and scrolls the rest
        let fit = (self.h - 2 * BORDER - 2 * MENU_PAD_Y) / MENU_ROW_H;
        let shown_rows = n.min(DROP_ROWS).min(fit.max(1));
        let h = 2 * BORDER + 2 * MENU_PAD_Y + shown_rows * MENU_ROW_H;
        // under the control, SP1 away; above it when there is no room below
        let below = d.y + CTRL_H + SP1;
        let y = if below + h <= self.h { below } else { (d.y - SP1 - h).max(0) };
        let area = Rect { x: d.x, y, w: d.w, h };
        self.surf.clip_reset();
        self.surf.fill(area.x, area.y, area.w, area.h, menu_bg());
        self.surf.border(area.x, area.y, area.w, area.h, RADIUS_NONE, BORDER, line());
        let (mx, my) = self.mouse;
        let inside = area.contains(mx, my);
        let body = Rect { x: area.x + BORDER, y: y + BORDER + MENU_PAD_Y, w: area.w - 2 * BORDER, h: shown_rows * MENU_ROW_H };
        let max_scroll = (n - shown_rows) * MENU_ROW_H;
        // the list owns the frame's press and wheel, its scrollbar included
        let was_pressed = core::mem::replace(&mut self.pressed, pressed);
        let (mut sy, on_bar) = self.sb_input(d.id, &body, d.sy, max_scroll, n * MENU_ROW_H);
        self.pressed = was_pressed;
        if let Some(h) = &held {
            sy -= h.scroll * MENU_ROW_H;
        }
        sy = sy.clamp(0, max_scroll);
        let row_w = if max_scroll > 0 { body.w - SCROLL_W } else { body.w };
        let over_rows = mx >= body.x && mx < body.x + row_w && my >= body.y && my < body.y + body.h;
        // the pointer picks the row only when it moved or clicks, so that the arrow keys can leave it
        if over_rows && !on_bar && key.is_none() {
            d.hot = (((my - body.y + sy) / MENU_ROW_H) as usize).min(d.items.len() - 1);
        }
        let mut close = false;
        let mut pick = None;
        match key {
            Some(k) if k.code == key::UP => d.hot = d.hot.saturating_sub(1),
            Some(k) if k.code == key::DOWN => d.hot = (d.hot + 1).min(d.items.len() - 1),
            Some(k) if k.code == key::ENTER => pick = Some(d.hot),
            Some(k) if k.code == key::ESC => close = true,
            _ => {}
        }
        if matches!(key, Some(k) if k.code == key::UP || k.code == key::DOWN) {
            // keep the highlighted row in view
            let top = d.hot as i32 * MENU_ROW_H;
            sy = sy.clamp((top + MENU_ROW_H - body.h).max(0), top);
        }
        d.sy = sy;
        if pressed && !on_bar {
            if over_rows {
                pick = Some(d.hot);
            } else if !inside {
                close = true;
            }
        }
        let fh = font_height(Font::Body);
        self.surf.clip(body.x, body.y, body.w, body.h);
        for (i, item) in d.items.iter().enumerate() {
            let ry = body.y + i as i32 * MENU_ROW_H - sy;
            if ry + MENU_ROW_H <= body.y || ry >= body.y + body.h {
                continue;
            }
            let hot = i == d.hot;
            if hot {
                self.surf.fill(body.x, ry, row_w, MENU_ROW_H, accent());
            }
            let ink = if hot { on_accent() } else { fg() };
            // the entries stand under the label of the closed control: CELL_PAD inside the border
            let shown = fit_text(Font::Body, item, row_w - 2 * CELL_PAD - ICON);
            self.surf.text(Font::Body, body.x + CELL_PAD, ry + (MENU_ROW_H - fh) / 2, &shown, ink);
            if i == d.chosen {
                draw_tick(&mut self.surf, body.x + row_w + BORDER - CELL_PAD - ICON, ry + (MENU_ROW_H - ICON) / 2, ink);
            }
        }
        self.surf.clip_reset();
        self.sb_draw(d.id, &body, sy, max_scroll, n * MENU_ROW_H);
        if let Some(i) = pick {
            self.drop_pick = Some((d.id, i));
            close = true;
        }
        if close {
            self.animate = true; // draw again at once: the dropdown takes its choice, the list is gone
        } else {
            d.fresh = false;
            self.drop = Some(d);
        }
    }

    /// Call in the body of a `form_dialog`: show what is wrong beside the buttons, at their left, for this frame.
    /// The dialog keeps its size.
    pub fn form_error(&mut self, text: &str) {
        self.form_note = Some(String::from(text));
    }

    /// Draw the next text field in its error state, for a row that shows the message elsewhere.
    pub fn mark_error(&mut self) {
        self.field_error = true;
    }

    /// A text field with a check: while `error` is not empty the field has the error border and the
    /// message stands under it. For a field that is not in a row.
    pub fn text_input_checked(&mut self, text: &mut String, error: &str) -> (bool, bool) {
        self.field_error = !error.is_empty();
        let result = self.text_field(text, false);
        if !error.is_empty() {
            self.text_in_font(Font::Small, error, text_red());
        }
        result
    }

    /// A text field of a given width (for a toolbar, where what follows the field is laid out after it).
    pub fn text_input_w(&mut self, text: &mut String, w: i32) -> (bool, bool) {
        let r = self.place(w, CTRL_H);
        self.text_input_at(r, text, false, false)
    }

    /// A search field for a toolbar: `SEARCH_W` wide, showing `placeholder` in the dim color while empty.
    pub fn search_field(&mut self, text: &mut String, placeholder: &str) -> (bool, bool) {
        let r = self.place(SEARCH_W, CTRL_H);
        let result = self.text_input_at(r, text, false, false);
        if text.is_empty() {
            self.surf.text(Font::Small, r.x + BORDER + CELL_PAD, r.y + (r.h - font_height(Font::Small)) / 2, placeholder, text2());
        }
        result
    }

    fn text_field(&mut self, text: &mut String, password: bool) -> (bool, bool) {
        let w = self.flex_width().max(60);
        let r = self.place(w, CTRL_H);
        self.text_input_at(r, text, false, password)
    }

    /// `search_field` of another width.
    pub fn search_field_w(&mut self, text: &mut String, placeholder: &str, w: i32) -> (bool, bool) {
        let r = self.place(w, CTRL_H);
        let result = self.text_input_at(r, text, false, false);
        if text.is_empty() {
            self.surf.text(Font::Small, r.x + BORDER + CELL_PAD, r.y + (r.h - font_height(Font::Small)) / 2, placeholder, text2());
        }
        result
    }

    /// The text field in a given rectangle. `select_all`: when it takes the focus through `autofocus`
    /// its whole text is selected, so typing replaces it (a prompt with a suggested name).
    pub(crate) fn text_input_at(&mut self, r: Rect, text: &mut String, select_all: bool, password: bool) -> (bool, bool) {
        self.text_input_padded(r, text, select_all, password, CELL_PAD)
    }

    /// `text_input_at` with `side` pixels between the border and the text, for a narrow field.
    pub(crate) fn text_input_padded(
        &mut self, r: Rect, text: &mut String, select_all: bool, password: bool, side: i32,
    ) -> (bool, bool) {
        let buffer = text as *const String as usize;
        if password && !self.secrets.contains(&buffer) {
            if self.secrets.len() < SECRETS {
                self.secrets.push(buffer);
            } else {
                self.secrets_full = true;
            }
        }
        if password || self.secrets.contains(&buffer) {
            self.no_capture(true);
        }
        let id = self.id();
        self.focusable(id);
        if self.focus == id {
            self.focus_rect = Some(r);
        }
        let hover = self.hovered(&r);
        let mut changed = false;
        let mut submitted = false;
        if self.autofocus {
            self.focus = id;
            self.autofocus = false;
            let st = self.state(id);
            st.cur = Cursor::at(text.len());
            if select_all {
                st.cur.anchor = Some(0);
            }
        }
        let pad = side + BORDER; // the padding is inside the border
        let font = Font::Small;
        let opts = Opts { multiline: false, password };
        // What is drawn: the text itself, or one `*` per character. `to_real` maps a byte offset in the
        // drawn string back to the text.
        const DOT: &str = "*";
        let mask = |t: &str| -> String { t.chars().map(|_| DOT).collect() };
        let to_real = |t: &str, shown_idx: usize| -> usize {
            if password {
                t.char_indices().nth(shown_idx / DOT.len()).map(|(i, _)| i).unwrap_or(t.len())
            } else {
                shown_idx.min(t.len())
            }
        };
        let (mx, _) = self.mouse;
        // context menu: Cut, Copy, Paste, Select All (a password is never cut or copied). A right click
        // opens it and leaves the caret and the selection where they are.
        const FIELD_CUT: usize = 0;
        const FIELD_COPY: usize = 1;
        const FIELD_PASTE: usize = 2;
        const FIELD_ALL: usize = 4;
        self.text_menu_seen(id);
        if let Some(choice) = self.text_menu_take(id) {
            let st = self.state(id);
            let mut cur = st.cur;
            let mut hist = core::mem::take(&mut st.hist);
            cur.clamp(text);
            match choice {
                FIELD_CUT => changed |= editor::cut(text, &mut cur, &mut hist, opts, &mut SystemClipboard),
                FIELD_COPY => {
                    editor::copy_selection(text, &cur, &hist, opts, &mut SystemClipboard);
                }
                FIELD_PASTE => changed |= editor::paste(text, &mut cur, &mut hist, opts, &mut SystemClipboard),
                FIELD_ALL => editor::select_all(text, &mut cur),
                _ => {}
            }
            let st = self.state(id);
            st.cur = cur;
            st.hist = hist;
            self.focus = id;
        }
        if hover && self.right_pressed {
            self.focus = id;
            self.consumed = true;
            let has_sel = self.state(id).cur.selection().is_some() && !password;
            let mark = |on: bool, s: &str| -> String { alloc::format!("{}{}", if on { "" } else { "!" }, s) };
            let items = alloc::vec![
                mark(has_sel, "Cut\tCtrl+X"),
                mark(has_sel, "Copy\tCtrl+C"),
                mark(sys::clipboard_text().is_some(), "Paste\tCtrl+V"),
                String::from("-"),
                mark(!text.is_empty(), "Select All\tCtrl+A"),
            ];
            self.text_menu_open(id, items);
        }
        // mouse: click places the caret, Shift+click and dragging select, double-click selects a word
        if (hover && self.pressed) || (self.active == id && self.mouse_down) {
            let sx = self.state(id).sx;
            let idx = if password {
                to_real(text, editor::index_at_x(&mask(text), font, mx - r.x - pad + sx))
            } else {
                editor::index_at_x(text, font, mx - r.x - pad + sx)
            };
            if self.pressed {
                self.focus = id;
                self.active = id;
                self.consumed = true;
                let (double, shift) = (self.double, self.press_mods & MOD_SHIFT != 0);
                let st = self.state(id);
                st.hist.seal();
                st.cur.clamp(text);
                if double {
                    self.word_selected = true;
                    let st = self.state(id);
                    let (a, b) = if password { (0, text.len()) } else { editor::word_at(text, idx) };
                    st.cur = Cursor { pos: b, anchor: Some(a) };
                } else if shift {
                    st.cur.go(idx, true);
                } else {
                    st.cur = Cursor { pos: idx, anchor: Some(idx) };
                }
            } else if !self.word_selected {
                self.state(id).cur.pos = idx;
            }
        }
        let focused = self.focus == id;
        // keyboard
        if focused {
            self.text_mode = if password { 2 } else { 1 };
            let (ch, key) = (self.ch, self.widget_key());
            let st = self.state(id);
            let mut cur = st.cur;
            let mut hist = core::mem::take(&mut st.hist);
            cur.clamp(text);
            let more = core::mem::take(&mut self.more_chars);
            for c in ch.iter().chain(more.iter()).filter_map(|c| char::from_u32(*c)) {
                changed |= editor::type_char(text, &mut cur, &mut hist, c, opts) == Outcome::Changed;
            }
            self.more_chars = more;
            if let Some(k) = key {
                match editor::handle_key(text, &mut cur, &mut hist, k, opts, &mut SystemClipboard) {
                    Outcome::Changed => changed = true,
                    Outcome::Submit => {
                        submitted = true;
                        self.key = None; // used up: a widget focused later in this frame must not see it
                    }
                    _ => {}
                }
            }
            let st = self.state(id);
            st.cur = cur;
            st.hist = hist;
        }
        // draw
        // design-system.md, "Text field": BG with a LINE border; focused: two lines in the accent, the border
        // and one inside it
        let error = core::mem::take(&mut self.field_error);
        self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, bg());
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, if error { red() } else { line() });
        if focused && !error {
            // a field that has the keyboard always shows it, however it got the focus
            self.frame_at(&r, RADIUS, accent_line());
        }
        let fh = font_height(font);
        let ty = r.y + (r.h - fh) / 2;
        let inner_w = r.w - 2 * pad;
        let masked;
        let shown: &str = if password {
            masked = mask(text);
            &masked
        } else {
            text
        };
        let to_shown = |p: usize| -> usize {
            if password {
                text[..p].chars().count() * DOT.len()
            } else {
                p
            }
        };
        let (pos, sel, mut sx) = {
            let st = self.state(id);
            st.cur.clamp(text);
            (to_shown(st.cur.pos), st.cur.selection().map(|(a, b)| (to_shown(a), to_shown(b))), st.sx)
        };
        let cx = text_width(font, &shown[..pos]);
        if cx - sx > inner_w - 2 {
            sx = cx - inner_w + 2;
        }
        if cx - sx < 0 {
            sx = cx;
        }
        if text_width(font, shown) <= inner_w {
            sx = 0;
        }
        self.state(id).sx = sx;
        self.surf.clip(r.x + pad, r.y + BORDER, inner_w, r.h - 2 * BORDER);
        self.surf.text(font, r.x + pad - sx, ty, shown, fg());
        if let Some((a, b)) = sel {
            // selected text: a solid accent fill with the text drawn again in the on-accent color
            let xa = (text_width(font, &shown[..a]) - sx).max(0);
            let xb = (text_width(font, &shown[..b]) - sx).min(inner_w);
            if xb > xa {
                self.surf.clip(r.x + pad + xa, r.y + BORDER, xb - xa, r.h - 2 * BORDER);
                self.surf.fill(r.x + pad + xa, ty, xb - xa, fh, select());
                self.surf.text(font, r.x + pad - sx, ty, shown, on_accent());
                self.surf.clip(r.x + pad, r.y + BORDER, inner_w, r.h - 2 * BORDER);
            }
        }
        if focused {
            self.draw_caret(r.x + pad + cx - sx, ty + BORDER, CARET_W, fh - 2 * BORDER, fg());
        }
        self.surf.clip_reset();
        (changed, submitted)
    }

    // ------------------------------------------------------------------ list
    /// A scrolling list of `height` pixels or `FILL`. `Select(i)`: clicked, or moved to with the keys; `Open(i)`:
    /// double click or Enter. It takes all the width that is left.
    ///
    /// SDK: stable (controls)
    pub fn list(&mut self, items: &[ListItem], selected: &mut Option<usize>, height: i32) -> ListEvent {
        let id = self.id();
        self.focusable(id);
        let w = self.width_available();
        let h = if height == FILL { self.height_available().max(2 * ROW_H) } else { height };
        let outer = self.place(w, h);
        let b = if self.flat { 0 } else { 1 };
        let r = Rect { x: outer.x + b, y: outer.y + b, w: outer.w - 2 * b, h: outer.h - 2 * b };
        let n = items.len() as i32;
        let total = n * ROW_H;
        let max_scroll = (total - r.h).max(0);
        let mut ev = ListEvent::None;
        if self.autofocus {
            self.focus = id;
            self.autofocus = false;
        }
        let mut sy = self.state(id).sy;
        let (nsy, on_bar) = self.sb_input(id, &r, sy, max_scroll, total);
        sy = nsy;
        let hover = self.hovered(&outer);
        if hover && self.scroll != 0 {
            sy -= self.take_wheel(max_scroll) * ROW_H * 3;
        }
        if hover && self.pressed && !on_bar {
            self.focus = id;
            self.consumed = true;
            let idx = (self.mouse.1 - r.y + sy) / ROW_H;
            if self.mouse.1 >= r.y && idx >= 0 && idx < n {
                *selected = Some(idx as usize);
                ev = if self.double { ListEvent::Open(idx as usize) } else { ListEvent::Select(idx as usize) };
            }
        }
        let focused = self.focus == id;
        if focused && n > 0 {
            if let Some(k) = self.widget_key() {
                let cur = selected.map(|s| s as i32).unwrap_or(-1);
                let page = (r.h / ROW_H - 1).max(1);
                let next = match k.code {
                    key::DOWN => Some(cur + 1),
                    key::UP => Some(cur - 1),
                    key::HOME => Some(0),
                    key::END => Some(n - 1),
                    key::PGDN => Some(cur + page),
                    key::PGUP => Some(cur - page),
                    _ => None,
                };
                if k.code == key::ENTER {
                    if let Some(s) = *selected {
                        ev = ListEvent::Open(s);
                    }
                }
                if let Some(nx) = next {
                    let nx = nx.clamp(0, n - 1);
                    *selected = Some(nx as usize);
                    ev = ListEvent::Select(nx as usize);
                    if nx * ROW_H < sy {
                        sy = nx * ROW_H;
                    }
                    if (nx + 1) * ROW_H > sy + r.h {
                        sy = (nx + 1) * ROW_H - r.h;
                    }
                }
            }
        }
        sy = sy.clamp(0, max_scroll);
        self.state(id).sy = sy;
        self.surf.fill(r.x, r.y, r.w, r.h, surface());
        let first = (sy / ROW_H).max(0) as usize;
        for (i, it) in items.iter().enumerate().skip(first) {
            let y = r.y + i as i32 * ROW_H - sy;
            if y >= r.y + r.h {
                break;
            }
            let y0 = y.max(r.y);
            let y1 = (y + ROW_H).min(r.y + r.h);
            self.surf.clip(r.x, y0, r.w, y1 - y0);
            let is_sel = *selected == Some(i);
            let hot = !is_sel && hover && !on_bar && self.mouse.1 >= y && self.mouse.1 < y + ROW_H;
            let on_sel = is_sel && self.focused; // selected in the active window
            if is_sel {
                self.surf.fill(r.x, y, r.w, ROW_H, if on_sel { accent() } else { line() });
            } else if hot {
                self.surf.fill(r.x, y, r.w, ROW_H, hover_bg());
            }
            let mut tx = r.x + CELL_PAD;
            if it.icon != Icon::None {
                draw_icon(&mut self.surf, it.icon, tx, y + (ROW_H - ICON_TILE) / 2, ICON_TILE, on_sel);
                tx += ICON_TILE + LABEL_GAP;
            }
            let dw = if it.detail.is_empty() { 0 } else { text_width(Font::Small, &it.detail) + CELL_PAD };
            let right = r.x + r.w - SCROLL_W;
            if dw > 0 {
                // secondary text: dim, but in TEXT on a hovered row
                let c = if on_sel {
                    on_accent()
                } else if hot || is_sel {
                    fg()
                } else {
                    text2()
                };
                self.surf.text(Font::Small, right - dw, y + (ROW_H - font_height(Font::Small)) / 2, &it.detail, c);
            }
            let room = (right - dw - SP2 - tx).max(0);
            let shown = fit_text(Font::Body, &it.text, room);
            self.surf.clip(tx, y0, room, y1 - y0);
            self.surf.text(Font::Body, tx, y + (ROW_H - font_height(Font::Body)) / 2, &shown, if on_sel { on_accent() } else { fg() });
        }
        self.surf.clip_reset();
        self.sb_draw(id, &r, sy, max_scroll, total);
        if b > 0 {
            self.surf.border(outer.x, outer.y, outer.w, outer.h, RADIUS_NONE, BORDER, line());
        }
        if focused {
            self.focus_frame(&outer, RADIUS_NONE, b > 0);
        }
        ev
    }

    /// A scrolling list whose rows have two lines: a bold title and a dim second line. Otherwise like
    /// `list`: click selects, double-click or Enter opens, Up, Down, Home and End move.
    /// Each row is `row_h` high with a line under it; `mark` is marked in both lines where it occurs.
    pub fn list_two_line(&mut self, rows: &[(String, String)], mark: &str, row_h: i32, selected: &mut Option<usize>, height: i32) -> ListEvent {
        let id = self.id();
        self.focusable(id);
        let w = self.width_available();
        let h = if height == FILL { self.height_available().max(2 * row_h) } else { height };
        let r = self.place(w, h);
        let n = rows.len() as i32;
        let total = n * row_h;
        let max_scroll = (total - r.h).max(0);
        let mut ev = ListEvent::None;
        if self.autofocus {
            self.focus = id;
            self.autofocus = false;
        }
        let mut sy = self.state(id).sy;
        let (nsy, on_bar) = self.sb_input(id, &r, sy, max_scroll, total);
        sy = nsy;
        let hover = self.hovered(&r);
        if hover && self.scroll != 0 {
            sy -= self.scroll * row_h;
        }
        if hover && self.pressed && !on_bar {
            self.focus = id;
            self.consumed = true;
            let i = (self.mouse.1 - r.y + sy) / row_h;
            if i >= 0 && i < n {
                *selected = Some(i as usize);
                ev = if self.double { ListEvent::Open(i as usize) } else { ListEvent::Select(i as usize) };
            }
        }
        let focused = self.focus == id;
        if focused && n > 0 {
            if let Some(k) = self.widget_key() {
                let cur = selected.map(|s| s as i32).unwrap_or(-1);
                let next = match k.code {
                    key::DOWN => Some(cur + 1),
                    key::UP => Some(cur - 1),
                    key::HOME => Some(0),
                    key::END => Some(n - 1),
                    _ => None,
                };
                if k.code == key::ENTER {
                    if let Some(s) = *selected {
                        ev = ListEvent::Open(s);
                    }
                }
                if let Some(to) = next {
                    let to = to.clamp(0, n - 1);
                    *selected = Some(to as usize);
                    ev = ListEvent::Select(to as usize);
                    sy = sy.min(to * row_h).max((to + 1) * row_h - r.h);
                }
            }
        }
        sy = sy.clamp(0, max_scroll);
        self.state(id).sy = sy;
        self.surf.fill(r.x, r.y, r.w, r.h, surface());
        let room = (r.w - 2 * CELL_PAD - SCROLL_W).max(0);
        for (i, (title, second)) in rows.iter().enumerate().skip((sy / row_h).max(0) as usize) {
            let y = r.y + i as i32 * row_h - sy;
            if y >= r.y + r.h {
                break;
            }
            self.surf.clip(r.x, y.max(r.y), r.w, (y + row_h).min(r.y + r.h) - y.max(r.y));
            let is_sel = *selected == Some(i);
            let hot = !is_sel && hover && !on_bar && self.mouse.1 >= y && self.mouse.1 < y + row_h;
            let on_sel = is_sel && self.focused;
            if is_sel {
                self.surf.fill(r.x, y, r.w, row_h, if on_sel { accent() } else { line() });
            } else if hot {
                self.surf.fill(r.x, y, r.w, row_h, hover_bg());
            }
            let ty = y + (row_h - font_height(Font::Bold) - font_height(Font::Small)) / 2;
            let dim = if on_sel { on_accent() } else if is_sel || hot { fg() } else { text2() };
            let ink = if on_sel { on_accent() } else { fg() };
            self.marked_text(Font::Bold, r.x + CELL_PAD, ty, &fit_text(Font::Bold, title, room), mark, ink);
            self.marked_text(Font::Small, r.x + CELL_PAD, ty + font_height(Font::Bold), &fit_text(Font::Small, second, room), mark, dim);
            self.surf.fill(r.x, y + row_h - BORDER, r.w, BORDER, line());
        }
        self.surf.clip_reset();
        self.sb_draw(id, &r, sy, max_scroll, total);
        if focused {
            self.focus_ring(&r, RADIUS_NONE, false);
        }
        ev
    }

    /// `text` with every place where `mark` occurs on a yellow ground in the dark ink.
    fn marked_text(&mut self, font: Font, x: i32, y: i32, text: &str, mark: &str, ink: Color) {
        self.surf.text(font, x, y, text, ink);
        for (a, b) in editor::find_all_ignore_case(text, mark) {
            let at = x + text_width(font, &text[..a]);
            self.surf.fill(at, y, text_width(font, &text[a..b]), font_height(font), yellow());
            self.surf.text(font, at, y, &text[a..b], on_accent());
        }
    }

    // ------------------------------------------------------------------ title strip
    /// The strip a window without a title bar draws for itself, `ICON_TILE` high below the frame line, in
    /// `fill`: square buttons with a 10 px line icon, those before `left` at the left edge and the rest at the
    /// right. Returns what the left mouse button did on it. With `buttons` false only the strip is drawn (a window that is not the active one).
    pub fn title_strip(&mut self, icons: &[&str], left: usize, buttons: bool, fill: Color, ink: Color) -> StripEvent {
        // the window's frame line lies over the first row of pixels: the strip is `ICON_TILE` below it
        let r = self.place(self.width_available(), BORDER + ICON_TILE);
        self.surf.fill(r.x, r.y, r.w, r.h, fill);
        let mut ev = StripEvent::None;
        if !buttons {
            return ev;
        }
        let bw = ICON_TILE + SP2;
        let (mut at_left, mut at_right) = (r.x, r.x + r.w - bw * (icons.len() - left.min(icons.len())) as i32);
        for (i, name) in icons.iter().enumerate() {
            let at = if i < left { &mut at_left } else { &mut at_right };
            let b = Rect { x: *at, y: r.y + BORDER, w: bw, h: ICON_TILE };
            *at += b.w;
            if self.hovered(&b) && self.pressed {
                ev = StripEvent::Button(i);
            }
            self.surf.icon10(name, b.x + (b.w - ICON10) / 2, b.y + (b.h - ICON10) / 2, ink);
        }
        if self.pressed && self.hovered(&r) {
            self.consumed = true;
            if ev == StripEvent::None {
                ev = StripEvent::Drag;
            }
        }
        ev
    }

    // ------------------------------------------------------------------ toolbar icons, search, sidebar, menu rows
    /// A search field `width` wide: `placeholder` while it is empty, a ring in the accent while it has the
    /// focus, and a cross inside it that clears it. Returns true when the text changed.
    pub fn search_box(&mut self, text: &mut String, placeholder: &str, width: i32) -> bool {
        let r = self.place(width, CTRL_H);
        let cross = Rect { x: r.x + r.w - CTRL_H, y: r.y, w: CTRL_H, h: r.h };
        let clearing = !text.is_empty() && self.pressed && self.hovered(&cross);
        if clearing {
            text.clear();
            self.pressed = false;
            self.consumed = true;
        }
        let (changed, _) = self.text_input_at(r, text, false, false);
        if text.is_empty() {
            self.surf.text(Font::Small, r.x + BORDER + CELL_PAD, r.y + (r.h - font_height(Font::Small)) / 2, placeholder, text2());
        } else {
            // inside the two lines of a focused field, so the cross never paints over them
            self.surf.fill(cross.x, cross.y + FOCUS_RING, cross.w - FOCUS_RING, cross.h - 2 * FOCUS_RING, bg());
            self.surf.icon10("close", cross.x + (cross.w - ICON10) / 2, cross.y + (cross.h - ICON10) / 2, text2());
        }
        changed || clearing
    }

    /// The sidebar of places: `width` wide on the surface color down to the bottom, a line at its right. Each
    /// row has a filled tile with a 10 px icon, a label and, right-aligned, a count. An item with the label
    /// "-" is a separator. Returns true when another row was chosen (click, or Up and Down with the focus).
    pub fn nav(&mut self, items: &[NavItem], selected: &mut usize, width: i32) -> bool {
        let id = self.id();
        let (x, y, h) = (self.cx, self.cy, self.height_available());
        let mut changed = false;
        self.surf.fill(x, y, width, h, bar_bg());
        self.surf.fill(x + width - BORDER, y, BORDER, h, line());
        if self.focusable(id) {
            let step = match self.widget_key() {
                Some(k) if k.plain() && k.code == key::UP => -1,
                Some(k) if k.plain() && k.code == key::DOWN => 1,
                _ => 0,
            };
            let mut to = *selected as i32 + step;
            while step != 0 && to >= 0 && (to as usize) < items.len() {
                if items[to as usize].label != "-" {
                    *selected = to as usize;
                    changed = true;
                    break;
                }
                to += step;
            }
        }
        let mut ry = y + SP2;
        for (i, it) in items.iter().enumerate() {
            if it.label == "-" {
                self.surf.fill(x, ry + SP2, width - BORDER, BORDER, line());
                ry += 2 * SP2 + BORDER;
                continue;
            }
            let row = Rect { x, y: ry, w: width - BORDER, h: ROW_H };
            ry += ROW_H;
            if self.hovered(&row) && self.pressed {
                self.focus = id;
                self.consumed = true;
                if *selected != i {
                    *selected = i;
                    changed = true;
                }
            }
            let on = *selected == i;
            if on {
                self.surf.fill(row.x, row.y, row.w, row.h, accent());
            } else if self.hovered(&row) {
                self.surf.fill(row.x, row.y, row.w, row.h, hover_bg());
            }
            let ty = row.y + (row.h - ICON_TILE) / 2;
            self.surf.fill(row.x + CELL_PAD, ty, ICON_TILE, ICON_TILE, it.color);
            self.surf.icon10(it.glyph, row.x + CELL_PAD + (ICON_TILE - ICON10) / 2, ty + (ICON_TILE - ICON10) / 2, on_accent());
            let count = it.count.map_or_else(String::new, |n| alloc::format!("{n}"));
            let cw = text_width(Font::Small, &count);
            let lx = row.x + CELL_PAD + ICON_TILE + LABEL_GAP;
            let ink = if on { on_accent() } else { fg() };
            self.surf.text(Font::Body, lx, row.y + (row.h - font_height(Font::Body)) / 2, &fit_text(Font::Body, it.label, row.x + row.w - lx - cw - 2 * CELL_PAD), ink);
            self.surf.text(Font::Small, row.x + row.w - CELL_PAD - cw, row.y + (row.h - font_height(Font::Small)) / 2, &count, if on { on_accent() } else { text2() });
        }
        changed
    }

    /// A row of color squares of which `current` carries a check mark, spread over `width`: the first at the
    /// left end, the last ending at the right end. Returns the one that was clicked.
    pub fn color_row(&mut self, colors: &[Color], current: usize, width: i32) -> Option<usize> {
        let r = self.place(width, MENU_ROW_H);
        let gaps = (colors.len() as i32 - 1).max(1);
        let mut picked = None;
        for (i, color) in colors.iter().enumerate() {
            let cell = Rect { x: r.x + i as i32 * (width - SWATCH) / gaps, y: r.y + (r.h - SWATCH) / 2, w: SWATCH, h: SWATCH };
            if self.hovered(&cell) && self.pressed {
                self.consumed = true;
                picked = Some(i);
            }
            self.surf.rrect(cell.x, cell.y, SWATCH, SWATCH, RADIUS, *color);
            if i == current {
                draw_tick10(&mut self.surf, cell.x + (SWATCH - ICON10) / 2, cell.y + (SWATCH - ICON10) / 2, on_accent());
            }
        }
        picked
    }

    /// A row of a menu in a window of its own: the label across the width, filled with the accent under the
    /// pointer. True when it was clicked, or activated from the keyboard.
    pub fn menu_row(&mut self, label: &str) -> bool {
        let id = self.id();
        let w = self.width_available();
        let r = self.place(w, MENU_ROW_H);
        let (hover, _, clicked) = self.click_area(id, &r, true);
        if hover {
            self.surf.fill(r.x, r.y, r.w, r.h, accent());
        }
        self.surf.text(Font::Body, r.x + CELL_PAD, r.y + (r.h - font_height(Font::Body)) / 2, label, if hover { on_accent() } else { fg() });
        self.ring_square(&r, hover);
        clicked
    }

    /// Call it every frame in which nothing on screen changes by itself: the app then sleeps until the next
    /// event instead of being woken twice a second. Only for a window run with `attach`.
    pub fn sleep_until_input(&mut self) {
        self.sleep = true;
    }

    // ------------------------------------------------------------------ multi-line text area
    /// A multi-line editor over `ed`, of `height` pixels or `FILL`: selection, clipboard, undo and redo, word and
    /// document movement with Ctrl, scrolling. `true` when the text changed. It takes all the width that is left.
    ///
    /// SDK: stable (controls)
    pub fn text_area(&mut self, ed: &mut Editor, height: i32) -> bool {
        let id = self.id();
        self.focusable(id);
        let w = self.width_available();
        let font = Font::Body;
        let lh = font_height(font);
        let h = if height == FILL { self.height_available().max(2 * lh) } else { height };
        let outer = self.place(w, h);
        // round corners bring a frame of their own, also where the window has no margins
        let radius = ed.radius;
        let b = if self.flat && radius == RADIUS_NONE { 0 } else { 1 };
        let r = Rect { x: outer.x + b, y: outer.y + b, w: outer.w - 2 * b, h: outer.h - 2 * b };
        // what is drawn over the background stays between the corners' rows
        let inset = (radius - b).max(0);
        let inner = Rect { x: r.x, y: r.y + inset, w: r.w, h: r.h - 2 * inset };
        let mut changed = false;
        if self.autofocus {
            self.focus = id;
            self.autofocus = false;
        }
        ed.cursor.clamp(&ed.text);
        // the line index is built once and then follows the edits: a frame costs the visible lines only
        ed.hist.sync_lines(&ed.text);
        // Masked, the text is never handed to measuring or drawing: widths come from character counts
        let masked = ed.is_masked();
        let adv = char_width(font);
        let width_of = |part: &str| -> i32 { if masked { part.chars().count() as i32 * adv } else { text_width(font, part) } };
        // the gutter is GUTTER_W wide (four digits), and wider only when the line numbers need more room
        let gutter_for = |n: usize| -> i32 {
            let mut digits = 1;
            let mut v = n;
            while v >= 10 {
                digits += 1;
                v /= 10;
            }
            (digits * text_width(Font::Body, "0")).max(GUTTER_W)
        };
        let gutter = if ed.line_numbers && !ed.wrap { gutter_for(ed.hist.lines().count()) } else { 0 };
        let (pad_x, top) = ed.pad.unwrap_or((CELL_PAD, SP2)); // `top`: air above the first line
        let text_x = r.x + gutter + pad_x;
        let view_w = (r.w - gutter - pad_x - SCROLL_W).max(8);
        let view_h = r.h;
        // the rows on screen: with wrapping a table made from the text, otherwise its lines, as indexed
        let cols = if ed.wrap && !masked { (view_w / char_width(font).max(1)).max(1) as usize } else { 0 };
        let wrapped = |text: &str| (cols > 0).then(|| editor::layout_rows(text, cols));
        let mut rows = wrapped(&ed.text);
        let total_h = top + row_count(&rows, ed) as i32 * lh + SP2;
        let max_scroll = (total_h - view_h).max(0);
        let (nsy, on_bar) = self.sb_input(id, &inner, ed.scroll_y, max_scroll, total_h);
        ed.scroll_y = nsy;
        let hover = self.hovered(&outer);
        // mouse: position -> byte offset
        let pos_at = |ed: &Editor, rows: &Option<Vec<(usize, usize)>>, mx: i32, my: i32| -> usize {
            let li = (((my - r.y - top + ed.scroll_y) / lh).max(0) as usize).min(row_count(rows, ed) - 1);
            let (a, e) = row(rows, ed, li);
            let x = mx - text_x + ed.scroll_x;
            let line = &ed.text[a..e];
            let p = a + if masked {
                textmodel::byte_of_char(line, if x <= 0 { 0 } else { ((x - adv / 2 + adv - 1) / adv) as usize })
            } else {
                editor::index_at_x(line, font, x)
            };
            // past the end of a wrapped row is the start of the next one: stay on the row clicked
            if p == e && e > a && li + 1 < row_count(rows, ed) && row(rows, ed, li + 1).0 == e { editor::prev_char(&ed.text, e) } else { p }
        };
        // context menu: Undo, Redo, Cut, Copy, Paste, Select All. A right click opens it and leaves the
        // caret and the selection where they are.
        const AREA_UNDO: usize = 0;
        const AREA_REDO: usize = 1;
        const AREA_CUT: usize = 3;
        const AREA_COPY: usize = 4;
        const AREA_PASTE: usize = 5;
        const AREA_ALL: usize = 7;
        self.text_menu_seen(id);
        if let Some(choice) = self.text_menu_take(id) {
            let before = ed.text.len();
            match choice {
                AREA_UNDO => changed |= ed.undo(),
                AREA_REDO => changed |= ed.redo(),
                AREA_CUT => ed.cut(),
                AREA_COPY => {
                    ed.copy();
                }
                AREA_PASTE => ed.paste(),
                AREA_ALL => ed.select_all(),
                _ => {}
            }
            changed |= ed.text.len() != before;
            if changed {
                ed.hist.sync_lines(&ed.text);
                rows = wrapped(&ed.text);
            }
            ed.cursor.clamp(&ed.text);
            self.focus = id;
        }
        if hover && self.right_pressed && !on_bar {
            self.focus = id;
            self.consumed = true;
            let has_sel = ed.has_selection();
            let mark = |on: bool, s: &str| -> String { alloc::format!("{}{}", if on { "" } else { "!" }, s) };
            let items = alloc::vec![
                mark(ed.can_undo(), "Undo\tCtrl+Z"),
                mark(ed.can_redo(), "Redo\tCtrl+Y"),
                String::from("-"),
                mark(has_sel && !masked, "Cut\tCtrl+X"),
                mark(has_sel && !masked, "Copy\tCtrl+C"),
                mark(sys::clipboard_text().is_some(), "Paste\tCtrl+V"),
                String::from("-"),
                mark(!ed.text.is_empty(), "Select All\tCtrl+A"),
            ];
            self.text_menu_open(id, items);
        }
        if hover && self.pressed && !on_bar {
            self.focus = id;
            self.active = id;
            self.consumed = true;
            let p = pos_at(ed, &rows, self.mouse.0, self.mouse.1);
            ed.hist.seal();
            if self.double {
                self.word_selected = true;
                // a word's ends would show where the spaces are: masked, the line is selected
                let (a, e) = if masked { row(&rows, ed, row_of(&rows, ed, p)) } else { editor::word_at(&ed.text, p) };
                ed.cursor = Cursor { pos: e, anchor: Some(a) };
            } else if self.press_mods & MOD_SHIFT != 0 {
                ed.cursor.go(p, true);
            } else {
                ed.cursor = Cursor { pos: p, anchor: Some(p) };
            }
            ed.want_x = width_of(&ed.text[row(&rows, ed, row_of(&rows, ed, p)).0..p]);
        } else if self.active == id && self.mouse_down && !on_bar && !self.word_selected {
            ed.cursor.pos = pos_at(ed, &rows, self.mouse.0, self.mouse.1);
            ed.reveal = true;
        }
        if hover && self.scroll != 0 {
            ed.scroll_y -= self.take_wheel(max_scroll) * lh * 3;
        }
        let focused = self.focus == id;
        if focused {
            self.text_mode = if masked { 2 } else { 1 };
            self.tab.keep_tab(id); // Tab indents here; Shift+Tab and Ctrl+Tab leave the text area
            let before = ed.cursor.pos;
            let opts = ed.opts();
            let more = core::mem::take(&mut self.more_chars);
            for c in self.ch.iter().chain(more.iter()).filter_map(|c| char::from_u32(*c)) {
                changed |= editor::type_char(&mut ed.text, &mut ed.cursor, &mut ed.hist, c, opts) == Outcome::Changed;
            }
            self.more_chars = more;
            if ed.is_secret() {
                // a secret editor: what was typed this frame is in its buffer now and must not linger here
                self.wipe_ch();
                self.more_chars.iter_mut().for_each(|c| *c = 0);
                self.more_chars.clear();
            }
            let mut vertical = false;
            if let Some(k) = self.widget_key() {
                match editor::handle_key(&mut ed.text, &mut ed.cursor, &mut ed.hist, k, opts, &mut SystemClipboard) {
                    Outcome::Changed => changed = true,
                    // Up, Down and the page keys depend on the pixel layout, so they are handled here
                    Outcome::Ignored if k.mods & (MOD_CTRL | MOD_ALT) == 0 && matches!(k.code, key::UP | key::DOWN | key::PGUP | key::PGDN) => {
                        vertical = true;
                        let page = (view_h / lh - 1).max(1);
                        let n = match k.code {
                            key::UP => -1,
                            key::DOWN => 1,
                            key::PGUP => -page,
                            _ => page,
                        };
                        let want = ed.want_x;
                        ed.hist.seal();
                        if masked {
                            textmodel::vertical_by_chars(&ed.text, &mut ed.cursor, n, (want / adv) as usize, k.mods & MOD_SHIFT != 0);
                        } else if ed.wrap {
                            let col = ((want + char_width(font) / 2) / char_width(font).max(1)).max(0) as usize;
                            editor::move_rows(&ed.text, rows.as_deref().unwrap_or(&[]), &mut ed.cursor, n, col, k.mods & MOD_SHIFT != 0);
                        } else {
                            editor::vertical(&ed.text, &mut ed.cursor, n, want, font, k.mods & MOD_SHIFT != 0);
                        }
                    }
                    _ => {}
                }
            }
            if changed {
                ed.dirty = true;
                ed.hist.sync_lines(&ed.text);
                rows = wrapped(&ed.text);
            }
            if changed || ed.cursor.pos != before {
                ed.reveal = true;
                if !vertical {
                    let a = row(&rows, ed, row_of(&rows, ed, ed.cursor.pos)).0;
                    ed.want_x = width_of(&ed.text[a..ed.cursor.pos]);
                }
            }
        }
        // the text may also have been changed by the app (undo, paste, replace) since the last frame
        ed.cursor.clamp(&ed.text);
        ed.hist.sync_lines(&ed.text);
        rows = wrapped(&ed.text);
        let total_h = top + row_count(&rows, ed) as i32 * lh + SP2;
        let max_scroll = (total_h - view_h).max(0);
        let cur_line = row_of(&rows, ed, ed.cursor.pos) as i32;
        let cur_a = row(&rows, ed, cur_line as usize).0;
        let cur_x = width_of(&ed.text[cur_a..ed.cursor.pos]);
        if ed.reveal {
            ed.reveal = false;
            if cur_line * lh < ed.scroll_y {
                ed.scroll_y = cur_line * lh;
            }
            if top + (cur_line + 1) * lh > ed.scroll_y + view_h - inset {
                ed.scroll_y = top + (cur_line + 1) * lh - view_h + inset;
            }
            if cur_x < ed.scroll_x {
                ed.scroll_x = (cur_x - 24).max(0);
            }
            if cur_x > ed.scroll_x + view_w - 4 {
                ed.scroll_x = cur_x - view_w + 40;
            }
        }
        ed.scroll_y = ed.scroll_y.clamp(0, max_scroll);
        ed.scroll_x = if ed.wrap { 0 } else { ed.scroll_x.max(0) };
        // ---- draw ----
        let (back, ink) = ed.paper.unwrap_or((surface(), fg()));
        if radius == RADIUS_NONE {
            self.surf.fill(r.x, r.y, r.w, r.h, back);
        } else {
            self.surf.rrect(r.x, r.y, r.w, r.h, inset, back);
        }
        self.surf.clip(inner.x, inner.y, inner.w, inner.h);
        let first = ((ed.scroll_y - top) / lh).max(0) as usize;
        let sel = ed.cursor.selection();
        let marks = ed.mark.as_deref().map_or_else(Vec::new, |m| editor::find_all_ignore_case(&ed.text, m));
        // the end of the first line, for a note whose title is bold (the faces have one advance)
        let bold_to = if ed.bold_first { ed.text.find('\n').unwrap_or(ed.text.len()) } else { 0 };
        for i in first..row_count(&rows, ed) {
            let (a, e) = row(&rows, ed, i);
            let y = r.y + top + i as i32 * lh - ed.scroll_y;
            if y >= r.y + r.h {
                break;
            }
            let is_cur = i as i32 == cur_line;
            if is_cur && focused && sel.is_none() && ed.paper.is_none() {
                self.surf.fill(r.x, y, r.w, lh, hover_bg());
            }
            if gutter > 0 {
                let mut num = String::new();
                let _ = core::fmt::Write::write_fmt(&mut num, format_args!("{}", i + 1));
                // right-aligned to the gutter's edge, in the body face so that the digits line up
                let nw = text_width(Font::Body, &num);
                self.surf.text(Font::Body, r.x + gutter - nw, y, &num, text2());
            }
            self.surf.clip(r.x + gutter, inner.y, r.w - gutter - SCROLL_W, inner.h);
            let line = &ed.text[a..e];
            let mut sel_x: Option<(i32, i32)> = None;
            if let Some((sa, sb)) = sel {
                if sb > a && sa <= e {
                    let s0 = sa.max(a) - a;
                    let s1 = sb.min(e) - a;
                    let x0 = width_of(&line[..s0]);
                    let mut x1 = width_of(&line[..s1]);
                    if sb > e && ed.text[e..].starts_with('\n') {
                        x1 += SP3; // the line break is selected too
                    }
                    sel_x = Some((text_x + x0 - ed.scroll_x, x1 - x0));
                }
            }
            // the visible part of the line (a very long line is not drawn whole)
            let stars;
            let (part, part_x) = if masked {
                // only the asterisks in view, made from the number of characters
                let first = (ed.scroll_x / adv - 1).max(0);
                let count = (line.chars().count() as i32 - first).clamp(0, view_w / adv + 4);
                stars = textmodel::mask_of(count as usize);
                (stars.as_str(), text_x + first * adv - ed.scroll_x)
            } else if line.len() <= 512 {
                (line, text_x - ed.scroll_x)
            } else {
                let s0 = editor::prev_char(line, editor::index_at_x(line, font, ed.scroll_x));
                let x0 = text_width(font, &line[..s0]);
                let rest = &line[s0..];
                let s1 = editor::next_char(rest, editor::index_at_x(rest, font, ed.scroll_x - x0 + view_w + SCROLL_W));
                (&rest[..s1], text_x + x0 - ed.scroll_x)
            };
            let face = if ed.bold_first && a <= bold_to { Font::Bold } else { font };
            self.surf.text(face, part_x, y, part, ink);
            for &(ma, mb) in marks.iter().filter(|m| m.1 > a && m.0 < e) {
                // found words: yellow behind dark text, the same in both themes
                let (s0, s1) = (ma.max(a) - a, mb.min(e) - a);
                let x0 = text_x + text_width(font, &line[..s0]) - ed.scroll_x;
                let x1 = text_x + text_width(font, &line[..s1]) - ed.scroll_x;
                self.surf.fill(x0, y, x1 - x0, lh, yellow());
                self.surf.text(face, x0, y, &line[s0..s1], on_accent());
            }
            if let Some((sx0, sw)) = sel_x {
                // selected text: a solid accent fill with the text drawn again in the on-accent color
                let a0 = sx0.max(r.x + gutter);
                let a1 = (sx0 + sw).min(r.x + r.w - SCROLL_W);
                if a1 > a0 {
                    self.surf.clip(a0, y.max(inner.y), a1 - a0, (y + lh).min(inner.y + inner.h) - y.max(inner.y));
                    self.surf.fill(a0, y, a1 - a0, lh, select());
                    self.surf.text(face, part_x, y, part, on_accent());
                    self.surf.clip(r.x + gutter, inner.y, r.w - gutter - SCROLL_W, inner.h);
                }
            }
            // a sticky (a view on paper) sleeps while its window has no focus: no caret may stay behind
            if is_cur && focused && (ed.paper.is_none() || self.focused) {
                self.draw_caret(text_x + cur_x - ed.scroll_x, y + BORDER, EDITOR_CARET_W, lh - 2 * BORDER, ink);
            }
            self.surf.clip(inner.x, inner.y, inner.w, inner.h);
        }
        self.surf.clip_reset();
        self.sb_draw(id, &inner, ed.scroll_y, max_scroll, total_h);
        if b > 0 {
            self.surf.border(outer.x, outer.y, outer.w, outer.h, radius, BORDER, if focused && self.focused { accent_line() } else { line() });
        }
        changed
    }

    // ------------------------------------------------------------------ modal dialogs
    /// A message box over the window; returns the index of the pressed button, if one was. The last button
    /// confirms: it has the focus when the dialog opens, so Enter presses it; Esc presses the first (Cancel). Call
    /// it last in the closure and only while it should show; the widgets under it get no input meanwhile.
    ///
    /// SDK: stable (controls)
    pub fn dialog(&mut self, title: &str, message: &str, buttons: &[&str]) -> Option<usize> {
        self.dialog_impl(title, message, buttons, false, None)
    }
    /// `dialog` for a confirmation that destroys something: the confirming button is red and the focus starts on
    /// Cancel.
    ///
    /// SDK: stable (controls)
    pub fn dialog_danger(&mut self, title: &str, message: &str, buttons: &[&str]) -> Option<usize> {
        self.dialog_impl(title, message, buttons, true, None)
    }
    /// A dialog with a text field. Returns Some(true) for OK / Enter (with `text` edited in place),
    /// Some(false) for Cancel / Esc.
    ///
    /// SDK: stable (controls)
    pub fn prompt(&mut self, title: &str, message: &str, text: &mut String, ok_label: &str) -> Option<bool> {
        self.dialog_impl(title, message, &["Cancel", ok_label], false, Some(text)).map(|i| i == 1)
    }

    /// While the sheet that stands in for a dialog window is new, what was meant for what lay under it (the
    /// second click of a double click) is dropped, as the window does (ui/dialog.rs).
    fn deafen_sheet(&mut self) {
        match self.sheet_deaf_until {
            Some(until) if (until.wrapping_sub(sys::now_ms()) as i32) > 0 => {
                (self.pressed, self.released, self.double, self.right_pressed, self.ch, self.key) = (false, false, false, false, None, None);
                self.active = 0;
            }
            _ => self.sheet_deaf_until = None,
        }
    }

    /// The buttons of a dialog, right-aligned in `r`, the confirming one rightmost.
    fn dialog_buttons(&mut self, r: Rect, buttons: &[&str], danger: bool) -> Option<usize> {
        let mut pressed = None;
        let bw: i32 = buttons.iter().map(|b| text_width(Font::Small, b) + 2 * (BTN_PAD + BORDER) + ROW_GAP).sum::<i32>() - ROW_GAP;
        let saved = (self.cx, self.cy, self.x0, self.x1, self.row.take());
        self.cx = r.x + r.w - bw;
        self.cy = r.y;
        self.x1 = r.x + r.w;
        self.row_h(r.h, |ui| {
            for (i, b) in buttons.iter().enumerate() {
                let last = i == buttons.len() - 1;
                let style = if !last { Style::Normal } else if danger { Style::Danger } else { Style::Primary };
                // Enter never presses the red button, also with the ring on it: it cancels (Space presses it)
                let enter = matches!(ui.key, Some(k) if k.code == key::ENTER);
                if ui.button_styled(b, style, true) {
                    pressed = Some(if matches!(style, Style::Danger) && enter { 0 } else { i });
                }
            }
        });
        (self.cx, self.cy, self.x0, self.x1, self.row) = saved;
        pressed
    }

    /// Ask in a window of its own (ui/dialog.rs): the widgets under it get no input, and the answer arrives
    /// in the frame that asks the same question.
    fn ask(&mut self, title: &str, message: &str, buttons: &[&str], danger: bool, mut input: Option<&mut String>) -> Option<usize> {
        let key = dialog::key_of(title, message, buttons, danger, input.is_some());
        self.modal_begin(key);
        self.consumed = true;
        if let (Some(text), Some((of, typed))) = (input.as_deref_mut(), &self.typed) {
            if *of == key {
                text.clone_from(typed);
            }
        }
        self.asked = Some(dialog::Question {
            key,
            title: String::from(title),
            message: String::from(message),
            buttons: buttons.iter().map(|&b| String::from(b)).collect(),
            danger,
            input: input.as_deref().cloned(),
        });
        match self.answer.take() {
            Some((of, i, text)) if of == key => {
                if let (Some(into), Some(text)) = (input, text) {
                    *into = text;
                }
                self.typed = None;
                Some(i)
            }
            _ => None,
        }
    }

    /// A dialog drawn inside the window over the veil (a sheet): a bold one-line question (`title`), at
    /// most one dim line under it (`message`), then the buttons right-aligned with the confirming one
    /// rightmost. A prompt has a text field between the message and the buttons.
    fn dialog_impl(&mut self, title: &str, message: &str, buttons: &[&str], danger: bool, input: Option<&mut String>) -> Option<usize> {
        if self.hosted {
            return self.ask(title, message, buttons, danger, input);
        }
        self.modal_begin(modal_key(title));
        self.deafen_sheet();
        let (x, y, _, inner) = self.sheet(if message.is_empty() { 0 } else { 1 }, if input.is_some() { CTRL_H + GAP } else { 0 });
        let lh = font_height(Font::Body);
        self.surf.text(Font::Bold, x + DIALOG_PAD, y + DIALOG_PAD, &fit_text(Font::Bold, title, inner), fg());
        let mut ty = y + DIALOG_PAD + font_height(Font::Bold);
        if !message.is_empty() {
            self.surf.text(Font::Body, x + DIALOG_PAD, ty, &fit_text(Font::Body, message, inner), text2());
            ty += lh;
        }
        ty += GAP;
        let mut pressed = None;
        // The dialog's widgets are a Tab cycle of their own. The focus starts on the text field of a
        // prompt (its first widget), on Cancel in a danger dialog, otherwise on the confirm button;
        // Enter then goes to the focused widget only.
        self.focus_trap(danger || input.is_some());
        if self.tab.cancels(self.key) && !buttons.is_empty() {
            pressed = Some(0);
        }
        if let Some(text) = input {
            if self.modal_fresh {
                self.autofocus = true;
            }
            let r = Rect { x: x + DIALOG_PAD, y: ty, w: inner, h: CTRL_H };
            let (_, enter) = self.text_input_at(r, text, true, false);
            if enter {
                pressed = Some(buttons.len().saturating_sub(1));
            }
            ty += CTRL_H + GAP;
        }
        if let Some(i) = self.dialog_buttons(Rect { x: x + DIALOG_PAD, y: ty, w: inner, h: CTRL_H }, buttons, danger) {
            pressed = Some(i);
        }
        self.consumed = true;
        pressed
    }

    /// A dialog with widgets of the caller's own, `width` pixels wide (`theme::FORM_W` for one with fields): a title bar named `window` over the bold
    /// question (`title`), `body_h` pixels that `body` lays out (rows of 24 px, 4 px apart), then the buttons
    /// right-aligned with the confirming one rightmost. Returns the button pressed; Esc and the red dot press
    /// the first. Call it last in every frame in which it is open.
    pub fn form_dialog(&mut self, window: &str, title: &str, width: i32, body_h: i32, buttons: &[&str], danger: bool, body: impl FnOnce(&mut Ui)) -> Option<usize> {
        self.modal_begin(modal_key(title));
        self.surf.fill(0, 0, self.w, self.h, scrim());
        let w = width.min(self.w - 2 * DIALOG_PAD);
        let head = ROW_H;                                   // the question and the space under it
        let h = FORM_BAR_H + DIALOG_PAD + head + body_h + FORM_FOOT + CTRL_H + DIALOG_PAD + BORDER;
        let (x, y) = ((self.w - w) / 2, ((self.h - h) / 2).max(0));
        // every fill stays inside the rounded frame
        self.surf.rrect(x, y, w, h, WIN_RADIUS, bar_bg());
        self.surf.rrect(x, y + FORM_BAR_H, w, h - FORM_BAR_H, WIN_RADIUS, bg());
        self.surf.fill(x, y + FORM_BAR_H, w, WIN_RADIUS, bg());
        self.surf.fill(x, y + FORM_BAR_H - BORDER, w, BORDER, line());
        let dot = Rect { x: x + FORM_DOT_X, y: y + (FORM_BAR_H - FORM_DOT) / 2, w: FORM_DOT, h: FORM_DOT };
        // it cannot be resized or maximized: the third button is grey, as on a window that cannot
        for (i, color) in [red(), yellow(), line()].into_iter().enumerate() {
            self.surf.rrect(dot.x + i as i32 * FORM_DOT_STEP, dot.y, FORM_DOT, FORM_DOT, FORM_DOT / 2, color);
        }
        let tw = text_width(FONT_BAR, window);
        self.surf.text(FONT_BAR, x + (w - tw) / 2, y + (FORM_BAR_H - font_height(FONT_BAR)) / 2, window, fg());
        self.surf.border(x, y, w, h, WIN_RADIUS, BORDER, accent_line());
        self.surf.text(Font::Bold, x + DIALOG_PAD + BORDER, y + FORM_BAR_H + DIALOG_PAD + (CTRL_H - font_height(Font::Bold)) / 2,
            &fit_text(Font::Bold, title, w - 2 * DIALOG_PAD), fg());
        self.focus_trap(true);
        let shut = self.pressed && self.hovered(&dot);
        let mut pressed = if (shut || self.tab.cancels(self.key)) && !buttons.is_empty() { Some(0) } else { None };
        let saved = (self.cx, self.cy, self.x0, self.x1, self.row.take(), self.gap);
        self.cx = x + DIALOG_PAD + BORDER;
        self.x0 = self.cx;
        self.x1 = x + w - DIALOG_PAD - BORDER;
        self.cy = y + FORM_BAR_H + DIALOG_PAD + head;
        self.gap = SP2;
        body(self);
        let bw: i32 = buttons.iter().map(|b| text_width(Font::Small, b) + 2 * (BTN_PAD + BORDER) + ROW_GAP).sum::<i32>() - ROW_GAP;
        self.row = None;
        if let Some(note) = self.form_note.take() {
            // on the buttons' line, from the left edge of the content
            let ny = y + h - BORDER - DIALOG_PAD - CTRL_H + (CTRL_H - font_height(Font::Small)) / 2;
            let room = w - 2 * (DIALOG_PAD + BORDER) - bw - ROW_GAP;
            self.surf.text(Font::Small, x + DIALOG_PAD + BORDER, ny, &fit_text(Font::Small, &note, room), text_red());
        }
        self.cx = x + w - DIALOG_PAD - BORDER - bw;
        self.cy = y + h - BORDER - DIALOG_PAD - CTRL_H;
        self.x1 = x + w;
        self.row_h(CTRL_H, |ui| {
            for (i, b) in buttons.iter().enumerate() {
                let last = i == buttons.len() - 1;
                let style = if !last { Style::Normal } else if danger { Style::Danger } else { Style::Primary };
                // Enter never presses the red button, also with the ring on it: it cancels (Space presses it)
                let enter = matches!(ui.key, Some(k) if k.code == key::ENTER);
                if ui.button_styled(b, style, true) {
                    pressed = Some(if matches!(style, Style::Danger) && enter { 0 } else { i });
                }
            }
        });
        self.cx = saved.0;
        self.cy = saved.1;
        self.x0 = saved.2;
        self.x1 = saved.3;
        self.row = saved.4;
        self.gap = saved.5;
        self.consumed = true;
        pressed
    }

    /// Draw the veil over the window and, centred on it, the box of a sheet with room for the bold
    /// question, `lines` body lines, `extra` pixels of content and the button row. Returns the box's
    /// (x, y, width) and the width inside its padding.
    fn sheet(&mut self, lines: i32, extra: i32) -> (i32, i32, i32, i32) {
        self.surf.fill(0, 0, self.w, self.h, scrim());
        let w = DIALOG_W.min(self.w - 2 * PAD_X).max(2 * DIALOG_PAD);
        let h = DIALOG_PAD + font_height(Font::Bold) + lines * font_height(Font::Body) + GAP + extra + CTRL_H + DIALOG_PAD;
        let (x, y) = ((self.w - w) / 2, ((self.h - h) / 2).max(0));
        self.surf.rrect(x, y, w, h, WIN_RADIUS, bg());
        self.surf.border(x, y, w, h, WIN_RADIUS, BORDER, accent_line());
        (x, y, w, w - 2 * DIALOG_PAD)
    }

    /// A sheet for work in progress: what is being done (`title`), a short state line, a progress bar
    /// and one button (normally "Cancel"). Returns true when the button or Esc was pressed. Call it last
    /// in the frame while the work runs, together with `request_frame()`.
    pub fn progress_dialog(&mut self, title: &str, message: &str, percent: i32, button: &str) -> bool {
        self.modal_begin(MODAL_PROGRESS);
        let (x, y, w, inner) = self.sheet(1, METER_H + GAP);
        self.surf.text(Font::Bold, x + DIALOG_PAD, y + DIALOG_PAD, &fit_text(Font::Bold, title, inner), fg());
        let mut ty = y + DIALOG_PAD + font_height(Font::Bold);
        self.surf.text(Font::Body, x + DIALOG_PAD, ty, &fit_text(Font::Body, message, inner), text2());
        ty += font_height(Font::Body) + GAP;
        self.bar(&Rect { x: x + DIALOG_PAD, y: ty, w: inner, h: METER_H }, percent, teal());
        ty += METER_H + GAP;
        self.focus_trap(false);
        let mut pressed = self.tab.cancels(self.key);
        let bw = text_width(Font::Small, button) + 2 * (BTN_PAD + BORDER);
        let saved = (self.cx, self.cy, self.x0, self.x1, self.row.take());
        self.cx = x + w - DIALOG_PAD - bw;
        self.cy = ty;
        self.x1 = x + w;
        self.row_h(CTRL_H, |ui| {
            if ui.button_styled(button, Style::Normal, true) {
                pressed = true;
            }
        });
        self.cx = saved.0;
        self.cy = saved.1;
        self.x0 = saved.2;
        self.x1 = saved.3;
        self.row = saved.4;
        self.consumed = true;
        pressed
    }

    /// Lay the background over what was just drawn, leaving it at 55 %.
    fn fade(&mut self, x: i32, y: i32, w: i32, h: i32, under: Color) {
        self.surf.fill(x, y, w, h, (under & 0x00FF_FFFF) | (255 - FADED_ALPHA) << 24);
    }

    /// A context menu at (x, y) inside the window (where the right click happened).
    /// An item that starts with '-' is a separator, one that starts with '!' is disabled, one that starts
    /// with '#' is a heading. '+' marks a checked item and '=' one that could be checked; a menu with either
    /// keeps a slot for the check mark in front of every label.
    /// Returns None while it is open, `Some(None)` when dismissed (click elsewhere, Esc) and
    /// `Some(Some(i))` when item `i` was chosen. Call it last in the frame while it should show.
    ///
    /// SDK: stable (controls)
    pub fn popup_menu(&mut self, x: i32, y: i32, items: &[&str]) -> Option<Option<usize>> {
        self.popup_menu_at(x, y, 0, &mut no_cells, items).map(item_only)
    }

    /// [`popup_menu`](Ui::popup_menu) with one row of `cells` small pictures to click above the items. `draw`
    /// is called for each cell with its number, its 28 x 28 area and the colour just filled into it (menu,
    /// hover or pressed): draw a 16 x 16 picture in the middle, over that colour. Left and Right move in the
    /// row; Up and Down go between it and the items.
    ///
    /// SDK: hidden
    pub fn popup_menu_row(&mut self, x: i32, y: i32, cells: usize, draw: &mut dyn FnMut(&mut Surface, usize, Rect, Color), items: &[&str]) -> Option<Option<MenuChoice>> {
        self.popup_menu_at(x, y, cells, draw, items)
    }

    fn popup_menu_at(&mut self, x: i32, y: i32, cells: usize, draw: &mut dyn FnMut(&mut Surface, usize, Rect, Color), items: &[&str]) -> Option<Option<MenuChoice>> {
        // a window that lost the focus keeps no menu open: a click elsewhere never reaches it
        if !self.focused {
            self.request_frame(); // what showed the menu as open is drawn again
            return Some(None);
        }
        self.modal_begin(MODAL_MENU);
        if self.modal_fresh {
            self.menu = MenuState::default();
        }
        self.focus_trap(false);
        let (pick, dismiss, esc) = (self.pressed || self.released, self.pressed || self.right_pressed, self.tab.cancels(self.key));
        let result = self.menu_box(x, y, cells, draw, items, pick, dismiss, esc);
        self.consumed = true;
        result
    }

    /// Draw a menu at (x, y) with its open submenu and tell what happened in it: `Some(Some(i))` item `i` of
    /// `items` was chosen, `Some(None)` it was dismissed, `None` it stays open. `pick`: a click that chooses the
    /// row under the pointer happened; `dismiss`: a click that closes the menu when it is outside; `esc`: Escape.
    /// design-system.md, "Menu": BAR_BG with a LINE border, square; rows MENU_ROW_H with the label in the
    /// body face and the shortcut right-aligned in the small face; the row chosen by the pointer or the arrow
    /// keys filled with the accent; a disabled item in the disabled color; a separator is a LINE with SP2 above
    /// and below. An item that starts with '>' has a submenu: the items that follow it and start with '.'.
    #[allow(clippy::too_many_arguments)]
    fn menu_box(&mut self, x: i32, y: i32, cells: usize, draw: &mut dyn FnMut(&mut Surface, usize, Rect, Color), items: &[&str], pick: bool, dismiss: bool, esc: bool) -> Option<Option<MenuChoice>> {
        let top: Vec<usize> = (0..items.len()).filter(|&i| !items[i].starts_with('.')).collect();
        let children = |p: usize| -> Vec<usize> { (p + 1..items.len()).take_while(|&i| items[i].starts_with('.')).collect() };
        let selectable = |i: usize| !items[i].trim_start_matches('.').starts_with(&['-', '#', '!'][..]);
        self.surf.clip_reset();

        // ---- the keyboard ----
        let mut result = None;
        let mut esc = esc;
        let code = self.key.map(|k| k.code);
        let in_sub = self.menu.cursor.is_some_and(|c| items.get(c).is_some_and(|s| s.starts_with('.')));
        if let Some(code) = code {
            let level = match (in_sub, self.menu.sub) {
                (true, Some(p)) => children(p),
                _ => top.clone(),
            };
            let rows: Vec<usize> = level.into_iter().filter(|&i| selectable(i)).collect();
            let at = self.menu.cursor.and_then(|c| rows.iter().position(|&i| i == c));
            let parent = self.menu.cursor.filter(|&c| items.get(c).is_some_and(|s| s.starts_with('>')));
            let step = if in_sub { None } else { menumodel::row_key(code, self.menu.picture, at, cells, rows.len()) };
            if let Some(step) = step {
                self.menu.sub = None;
                (self.menu.picture, self.menu.cursor) = match step {
                    RowStep::Picture(i) => (Some(i), None),
                    RowStep::FirstItem => (None, rows.first().copied()),
                    RowStep::LastItem => (None, rows.last().copied()),
                    RowStep::Choose(i) => {
                        result = Some(Some(MenuChoice::Picture(i)));
                        (Some(i), None)
                    }
                };
            } else {
                match code {
                    key::DOWN if !rows.is_empty() => self.menu.cursor = Some(rows[at.map_or(0, |a| (a + 1) % rows.len())]),
                    key::UP if !rows.is_empty() => self.menu.cursor = Some(rows[at.map_or(rows.len() - 1, |a| (a + rows.len() - 1) % rows.len())]),
                    key::RIGHT | key::ENTER if parent.is_some() => {
                        self.menu.sub = parent;
                        self.menu.cursor = parent.and_then(|p| children(p).into_iter().find(|&i| selectable(i)));
                    }
                    key::ENTER => result = self.menu.cursor.map(|i| Some(MenuChoice::Item(i))),
                    key::LEFT if in_sub => self.menu.cursor = self.menu.sub.take(),
                    _ => {}
                }
            }
        }
        if esc && self.menu.sub.is_some() {
            // Escape closes the submenu first
            self.menu.cursor = self.menu.sub.take();
            esc = false;
        }

        // ---- the menu, then its submenu over it ----
        let moved = self.mouse != self.menu.mouse;
        self.menu.mouse = self.mouse;
        let (area, rows) = self.menu_level(x, y, None, cells, items, &top);
        // the row of cells, whose room `menu_level` left free; the submenu goes over it
        let (row_x, row_y) = (area.x + BORDER + CELL_PAD, area.y + BORDER + MENU_PAD_Y);
        for i in 0..cells {
            let cell = Rect { x: row_x + i as i32 * PICTURE_CELL, y: row_y, w: PICTURE_CELL, h: PICTURE_CELL };
            let fill = match self.menu.picture == Some(i) {
                true if self.menu.held == Some(i) => line(),
                true => hover_bg(),
                false => menu_bg(),
            };
            self.surf.fill(cell.x, cell.y, cell.w, cell.h, fill);
            draw(&mut self.surf, i, cell, fill);
        }
        let sub = self.menu.sub.and_then(|p| rows.iter().find(|r| r.0 == p).map(|r| (p, r.1)));
        let sub = sub.map(|(p, row_y)| self.menu_level(area.x + area.w - BORDER, row_y - BORDER - MENU_PAD_Y, Some(area), 0, items, &children(p)));
        let hit = |ui: &Ui, rows: &[(usize, i32)], a: &Rect| rows.iter().find(|r| ui.hovered(&Rect { x: a.x + BORDER, y: r.1, w: a.w - 2 * BORDER, h: MENU_ROW_H })).map(|r| r.0);
        let over_sub = sub.as_ref().and_then(|(a, rows)| hit(self, rows, a));
        let over_top = if sub.as_ref().is_some_and(|(a, _)| self.hovered(a)) { None } else { hit(self, &rows, &area) };

        // ---- the pointer ----
        let over_picture = menumodel::row_cell(self.mouse.0 - row_x, self.mouse.1 - row_y, cells)
            .filter(|_| !sub.as_ref().is_some_and(|(a, _)| self.hovered(a)) && self.hovered(&area));
        if let Some(i) = over_picture {
            if moved && self.menu.picture != Some(i) {
                (self.menu.picture, self.menu.cursor, self.menu.sub) = (Some(i), None, None);
                self.request_frame();
            }
            if self.pressed {
                (self.menu.picture, self.menu.cursor, self.menu.held) = (Some(i), None, Some(i));
            }
            if self.released {
                result = Some(Some(MenuChoice::Picture(i)));
            }
        }
        if self.released {
            self.menu.held = None;
        }
        match over_top {
            Some(i) if self.menu.sub.is_some_and(|p| p != i) => {
                // crossing other rows on the way into the submenu does not close it at once
                let since = *self.menu.leaving.get_or_insert(self.now);
                if self.now.wrapping_sub(since) >= SUBMENU_GRACE_MS {
                    self.menu.sub = items[i].starts_with('>').then_some(i);
                    self.menu.leaving = None;
                    self.request_frame(); // drawn with the old submenu: show the new one
                } else {
                    self.request_frame_in(SUBMENU_GRACE_MS);
                }
            }
            Some(i) => {
                self.menu.leaving = None;
                if items[i].starts_with('>') && self.menu.sub != Some(i) {
                    self.menu.sub = Some(i);
                    self.request_frame();
                }
            }
            None => self.menu.leaving = None,
        }
        if let Some(i) = over_sub.or(over_top).filter(|&i| selectable(i)) {
            if moved && self.menu.cursor != Some(i) {
                (self.menu.cursor, self.menu.picture) = (Some(i), None);
                self.request_frame();
            }
            if pick && !items[i].starts_with('>') {
                result = Some(Some(MenuChoice::Item(i)));
            }
        }
        let inside = self.hovered(&area) || sub.as_ref().is_some_and(|(a, _)| self.hovered(a));
        if result.is_none() && ((dismiss && !inside) || esc) {
            result = Some(None);
        }
        result
    }

    /// Draw one menu: the items `shown` (indices into `items`). `beside` is the menu a submenu opens from: it
    /// then stands at its right edge, at the left one when there is no room. Returns where it stands and the
    /// top of every row that can be chosen.
    #[allow(clippy::too_many_arguments)]
    fn menu_level(&mut self, x: i32, y: i32, beside: Option<Rect>, cells: usize, items: &[&str], shown: &[usize]) -> (Rect, Vec<(usize, i32)>) {
        let sep_h = 2 * SP2 + BORDER;
        let text = |i: usize| items[i].trim_start_matches('.');
        // "!Label\tShortcut" -> (enabled, label, shortcut)
        let parts = |s: &str| -> (bool, String, String) {
            let enabled = !s.starts_with('!');
            let mut it = s.trim_start_matches(&['!', '#', '+', '=', '>'][..]).splitn(2, '\t');
            (enabled, String::from(it.next().unwrap_or("")), String::from(it.next().unwrap_or("")))
        };
        // room for the check mark and the gap after it
        let slot = if shown.iter().any(|&i| text(i).starts_with('+') || text(i).starts_with('=')) { CHECK_SLOT + SP3 } else { 0 };
        let width = |s: &str| -> i32 {
            let (_, label, shortcut) = parts(s);
            let gap = if slot > 0 { SP3 } else { SP6 };
            let sw = if shortcut.is_empty() { 0 } else { text_width(Font::Small, &shortcut) + gap };
            let lead = if s.starts_with('#') { 0 } else { slot };
            let arrow = if s.starts_with('>') { ICON + SP3 } else { 0 };
            lead + text_width(Font::Body, &label) + sw + arrow + 2 * CELL_PAD
        };
        let row_w = if cells == 0 { 0 } else { cells as i32 * PICTURE_CELL + 2 * CELL_PAD };
        let longest = shown.iter().map(|&i| width(text(i))).max().unwrap_or(0).max(row_w) + 2 * BORDER;
        let w = longest.max(MENU_W).min(self.w);
        let row_h = |s: &str| if s.starts_with('-') { sep_h } else if s.starts_with('#') { DENSE_ROW_H } else { MENU_ROW_H };
        let h: i32 = shown.iter().map(|&i| row_h(text(i))).sum::<i32>() + 2 * MENU_PAD_Y + 2 * BORDER;
        let h = h + if cells == 0 { 0 } else { PICTURE_CELL + sep_h };
        let x = match beside {
            Some(a) if x + w > self.w => (a.x - w + BORDER).max(0),
            _ => x.min(self.w - w).max(0),
        };
        let y = y.min(self.h - h).max(0);
        let area = Rect { x, y, w, h };
        self.surf.fill(x, y, w, h, menu_bg());
        self.surf.border(x, y, w, h, RADIUS_NONE, BORDER, line());
        let mut rows = Vec::new();
        let mut iy = y + BORDER + MENU_PAD_Y;
        let (fh, sfh) = (font_height(Font::Body), font_height(Font::Small));
        if cells > 0 {
            iy += PICTURE_CELL;
            self.surf.fill(x + BORDER, iy + SP2, w - 2 * BORDER, BORDER, line());
            iy += sep_h;
        }
        for &i in shown {
            let it = text(i);
            if it.starts_with('-') {
                self.surf.fill(x + BORDER, iy + SP2, w - 2 * BORDER, BORDER, line());
                iy += sep_h;
                continue;
            }
            let (enabled, label, shortcut) = parts(it);
            let r = Rect { x: x + BORDER, y: iy, w: w - 2 * BORDER, h: MENU_ROW_H };
            if it.starts_with('#') {
                self.surf.text(Font::Small, r.x + CELL_PAD, iy + (DENSE_ROW_H - sfh) / 2, &label, text2());
                iy += DENSE_ROW_H;
                continue;
            }
            rows.push((i, iy));
            // the parent of the open submenu stays marked
            let hot = enabled && (self.menu.cursor == Some(i) || self.menu.sub == Some(i));
            if hot {
                self.surf.fill(r.x, r.y, r.w, r.h, accent());
            }
            let (ink, dim) = if !enabled {
                (disabled_fg(), disabled_fg())
            } else if hot {
                (on_accent(), on_accent())
            } else {
                (fg(), text2())
            };
            let sw = text_width(Font::Small, &shortcut);
            let arrow = if it.starts_with('>') { ICON + SP3 } else { 0 };
            if it.starts_with('+') {
                draw_menu_tick(&mut self.surf, r.x + CELL_PAD, iy + (MENU_ROW_H - CHECK_SLOT) / 2 + 2 * BORDER, ink);
            }
            if arrow > 0 {
                self.surf.icon12(icon_name(Icon::Forward), r.x + r.w - CELL_PAD - ICON, iy + (MENU_ROW_H - ICON) / 2, ink);
            }
            self.surf.text(Font::Body, r.x + CELL_PAD + slot, iy + (MENU_ROW_H - fh) / 2, &fit_text(Font::Body, &label, r.w - 2 * CELL_PAD - slot - sw - arrow), ink);
            if !shortcut.is_empty() {
                self.surf.text(Font::Small, r.x + r.w - CELL_PAD - sw, iy + (MENU_ROW_H - sfh) / 2, &shortcut, dim);
            }
            iy += MENU_ROW_H;
        }
        (area, rows)
    }

    /// Open the context menu of text widget `id` at the pointer (called by the widget on a right click).
    fn text_menu_open(&mut self, id: u32, items: Vec<String>) {
        self.text_menu = Some(TextMenu { id, x: self.mouse.0, y: self.mouse.1, items, fresh: true, seen: true });
        self.modal_now = true;
    }

    /// Is the context menu of text widget `id` open? (Call every frame from the widget: a menu whose
    /// widget is gone closes, and while it is open the other widgets get no input.)
    fn text_menu_seen(&mut self, id: u32) {
        if let Some(m) = &mut self.text_menu {
            if m.id == id {
                m.seen = true;
                self.modal_now = true;
            }
        }
    }

    /// The item chosen in the context menu of text widget `id` since the last frame, if any.
    fn text_menu_take(&mut self, id: u32) -> Option<usize> {
        match self.text_menu_pick {
            Some((pid, i)) if pid == id => {
                self.text_menu_pick = None;
                Some(i)
            }
            _ => None,
        }
    }

    /// Draw the open context menu of a text widget and give it this frame's input (called at the end
    /// of the frame).
    fn text_menu_frame(&mut self) {
        let mut m = match self.text_menu.take() {
            Some(m) => m,
            None => return,
        };
        if !m.seen {
            return; // its widget is gone
        }
        m.seen = false;
        let held = self.held.take();
        if let Some(h) = &held {
            self.mouse = h.mouse;
        }
        let (pick, dismiss, esc) = match (&held, m.fresh) {
            (Some(h), false) => (h.pressed || h.released, h.pressed || h.right_pressed, matches!(h.key, Some(k) if k.code == key::ESC)),
            _ => (false, false, false),
        };
        let items: Vec<&str> = m.items.iter().map(|s| s.as_str()).collect();
        match self.menu_box(m.x, m.y, 0, &mut no_cells, &items, pick, dismiss, esc).map(item_only) {
            Some(choice) => {
                if let Some(i) = choice {
                    self.text_menu_pick = Some((m.id, i));
                }
                self.animate = true; // draw again at once: the widget carries the choice out
            }
            None => {
                m.fresh = false;
                self.text_menu = Some(m);
            }
        }
    }
}

/// How a push button is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Normal,
    /// The default button: filled with the accent.
    Primary,
    /// A destructive action.
    Danger,
}

/// `text` if it is at most `maxw` pixels wide in `font`, otherwise cut so that it fits with "…" as its
/// last character. Text is never clipped in the middle of a character.
pub fn fit_text(font: Font, text: &str, maxw: i32) -> String {
    if text_width(font, text) <= maxw {
        return String::from(text);
    }
    let room = maxw - text_width(font, "\u{2026}");
    let mut end = 0;
    for (i, c) in text.char_indices() {
        let next = i + c.len_utf8();
        if text_width(font, &text[..next]) > room {
            break;
        }
        end = next;
    }
    let mut out = String::from(&text[..end]);
    if maxw > 0 {
        out.push('\u{2026}');
    }
    out
}

// The glyph drawings below are shapes on the design's icon grids (16 px tile with a 10 px glyph, 12 px
// line glyph, 14 px check box). Their coordinates are drawing data, not sizes of components.

/// The check mark of a `CHECK` px box whose top-left corner is (x, y).
fn draw_check(s: &mut Surface, x: i32, y: i32, c: Color) {
    s.line(x + 3, y + 7, x + 6, y + 10, 2, c);
    s.line(x + 6, y + 10, x + 11, y + 4, 2, c);
}

/// The drawing of a menu that has no row of cells.
fn no_cells(_: &mut Surface, _: usize, _: Rect, _: Color) {}

/// The answer of a menu that has no row of cells.
fn item_only(choice: Option<MenuChoice>) -> Option<usize> {
    match choice {
        Some(MenuChoice::Item(i)) => Some(i),
        _ => None,
    }
}

/// Keys of the modals for `modal_begin`: a menu, the progress sheet, and a dialog by its title.
const MODAL_MENU: u32 = 1;
const MODAL_PROGRESS: u32 = 2;
fn modal_key(title: &str) -> u32 {
    // FNV-1a; 0 to 2 are taken
    title.bytes().fold(0x811C_9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193)).max(3)
}

/// A check mark on the 12 px glyph grid whose top-left corner is (x, y): the chosen item of a list.
/// `c` at `alpha` (of 255) over `under`, as one opaque colour.
fn mix(c: Color, under: Color, alpha: u32) -> Color {
    let part = |shift: u32| (((c >> shift & 0xFF) * alpha + (under >> shift & 0xFF) * (255 - alpha)) / 255) << shift;
    0xFF00_0000 | part(16) | part(8) | part(0)
}

/// The check mark of a menu item, in its slot: 7 px wide, as drawn.
fn draw_menu_tick(s: &mut Surface, x: i32, y: i32, c: Color) {
    s.line(x + 1, y + 3, x + 3, y + 5, 1, c);
    s.line(x + 3, y + 5, x + 7, y + 1, 1, c);
}

fn draw_tick(s: &mut Surface, x: i32, y: i32, c: Color) {
    s.line(x + 2, y + 6, x + 5, y + 9, 1, c);
    s.line(x + 5, y + 9, x + 10, y + 3, 1, c);
}

/// The rows of a text area: the wrapped `rows`, or the lines of the text.
fn row_count(rows: &Option<Vec<(usize, usize)>>, ed: &Editor) -> usize {
    rows.as_ref().map_or_else(|| ed.hist.lines().count(), Vec::len)
}

/// Start and end of row `i`, without its line break.
fn row(rows: &Option<Vec<(usize, usize)>>, ed: &Editor, i: usize) -> (usize, usize) {
    rows.as_ref().map_or_else(|| ed.hist.lines().line(i), |r| r[i])
}

/// The row the byte offset `pos` is on.
fn row_of(rows: &Option<Vec<(usize, usize)>>, ed: &Editor, pos: usize) -> usize {
    rows.as_ref().map_or_else(|| ed.hist.lines().line_of(pos), |r| editor::row_of(r, pos))
}

/// `draw_tick` in a 10 px box, the size of the design's small glyphs (the chosen color of a sticky).
fn draw_tick10(s: &mut Surface, x: i32, y: i32, c: Color) {
    s.line(x + 1, y + 4, x + 4, y + 7, 1, c);
    s.line(x + 4, y + 7, x + 8, y + 2, 1, c);
}

/// The name of an icon among the design's shared icons (include/icons.h).
fn icon_name(icon: Icon) -> &'static str {
    match icon {
        Icon::Folder => "files",
        Icon::File | Icon::Text => "edit",
        Icon::App => "apps",
        Icon::Package | Icon::Key => "key",
        Icon::System => "gear",
        Icon::Up | Icon::Parent => "up",
        Icon::ViewOptions => "quick",
        Icon::Close => "close",
        Icon::Picture => "pic",
        Icon::Archive => "zip",
        Icon::Music => "note",
        Icon::ListView => "list",
        Icon::GridView => "grid",
        Icon::Bin => "bin",
        Icon::NewFolder => "newfolder",
        Icon::Down => "down",
        Icon::Back => "back",
        Icon::Forward => "fwd",
        Icon::None => "",
    }
}

/// The 10 px line icon of an icon button, in the color of the text beside it.
pub fn draw_glyph(s: &mut Surface, icon: Icon, x: i32, y: i32, c: Color) {
    s.icon10(icon_name(icon), x, y, c);
}

/// The color of the tile of an icon; `None` for a glyph that has no tile.
fn tile_color(icon: Icon) -> Option<Color> {
    Some(match icon {
        Icon::Folder | Icon::Up | Icon::Key => yellow(),
        Icon::File | Icon::Text | Icon::Bin => blue(),
        Icon::App | Icon::Package | Icon::Picture => green(),
        Icon::System | Icon::Music => teal(),
        Icon::Archive => red(),
        _ => return None,
    })
}

/// The tile of a row: a square of `size` (`ICON_TILE`) px in the color of its kind, with its icon in the
/// on-accent color. Folders are yellow, documents blue, apps and packages green, the system volume teal.
/// The tile keeps its color in every state of the row, so `_selected` changes nothing.
pub fn draw_icon(s: &mut Surface, icon: Icon, x: i32, y: i32, size: i32, _selected: bool) {
    let color = match tile_color(icon) {
        Some(c) => c,
        None => return,
    };
    draw_tile(s, icon, x, y, size, color);
}

/// A square tile of `size` px in `color` with the shared icon of `icon` on it in the on-accent color.
pub fn draw_tile(s: &mut Surface, icon: Icon, x: i32, y: i32, size: i32, color: Color) {
    let g = (size - ICON10) / 2; // the design draws a glyph in a tile at 10 px, centred
    s.fill(x, y, size, size, color);
    s.icon10(icon_name(icon), x + g, y + g, on_accent());
}

/// The width of the strip of a window's pixels that the display server draws its frame line over: the design
/// has the content inside that line. A maximized window, as wide as the screen, has no frame.
fn frame_edge(width: i32, screen_w: i32) -> i32 {
    if width >= screen_w {
        0
    } else {
        BORDER
    }
}

// ---------------------------------------------------------------------- running an app
/// Opens a window and runs the app until the window is closed; `false` at once if there is no display. `f` builds
/// and draws the whole interface, and your own local variables are the state. It is called once per event (pointer
/// move, click, key, scroll), and without one only when the app asked for a frame or the settings changed. It may
/// run twice for one event, so do not count its runs or rely on how often it runs.
///
/// SDK: stable (run)
pub fn run(title: &str, w: i32, h: i32, f: impl FnMut(&mut Ui)) -> bool {
    run_window(title, w, h, None, true, f)
}

/// `run` for a window that keeps its size: no maximize and no resizing by its edges. For a window whose
/// content has one size, like a grid of tiles.
pub fn run_fixed(title: &str, w: i32, h: i32, f: impl FnMut(&mut Ui)) -> bool {
    run_window(title, w, h, None, false, f)
}

/// `run`; with `over`, for a question of that window (`Ui::run_over`).
fn run_window(title: &str, w: i32, h: i32, over: Option<i32>, resizable: bool, f: impl FnMut(&mut Ui)) -> bool {
    let Some(window) = Window::create(title, w, h, over, resizable) else { return false };
    drive(window, f)
}

/// `run` on a window the app has created itself (`win::create`: no title bar, a place of its own). The
/// window is closed when this returns. `focused`: false for a window opened with `win::NO_FOCUS`, which
/// gets no focus event until it is clicked.
pub fn attach(win: i32, focused: bool, f: impl FnMut(&mut Ui)) -> bool {
    let Some(window) = Window::new(win, focused) else { return false };
    drive(window, f)
}

/// The loop of an app with one window.
fn drive(mut window: Window, mut f: impl FnMut(&mut Ui)) -> bool {
    window.ui.hosted = true;
    while window.step(u32::MAX, &mut f) {}
    window.close();
    true
}

/// An app with a window and a second one that comes and goes (a progress window). The process lives while
/// either is open or there is work, so closing the main window does not stop it.
pub trait TwoWindows {
    fn main_window(&mut self, ui: &mut Ui);
    /// The title and size of the second window while it should be open.
    fn side_wanted(&mut self) -> Option<(&'static str, i32, i32)>;
    /// Draws the second window. It decides what its close button does (`intercept_close`).
    fn side_window(&mut self, ui: &mut Ui);
    /// Is the second window a question of the first one now? It then has no cell of its own in the top bar
    /// and is raised and minimized with the first (as `Ui::run_over`).
    fn side_is_question(&self) -> bool {
        false
    }
    /// Do a piece of background work; true while there is more.
    fn work(&mut self) -> bool;
}

/// How long one window may wait while the other is open, in milliseconds.
const BOTH_WAIT_MS: u32 = 30;

/// While there is work a window without input is run again this often: the second window shows the progress,
/// the first one only follows what the work changes. A frame costs time the work could have had.
const PROGRESS_FRAME_MS: u32 = 250;
const IDLE_FRAME_MS: u32 = 500;

/// A window of `run_two` and when it had its last turn.
struct Timed {
    window: Window,
    turned: u32,
}

impl Timed {
    fn open(title: &str, w: i32, h: i32, over: Option<i32>, resizable: bool) -> Option<Timed> {
        Window::create(title, w, h, over, resizable).map(|mut window| {
            window.ui.hosted = true;
            Timed { window, turned: 0 }
        })
    }

    /// Is a turn of this window wanted now, with work waiting? An event that is waiting is taken along.
    fn wanted(&mut self, every: u32) -> bool {
        self.window.poll();
        let answered = self.window.poll_dialog();
        let now = sys::now_ms();
        let window = &mut self.window;
        let wanted = answered || window.pending.is_some() || window.woke.0 != 0 || window.settle || now.wrapping_sub(self.turned) >= every;
        if !wanted {
            // no turn, so its own loop cannot give the back buffer back
            window.ui.now = now;
            window.ui.release_if_idle();
        }
        wanted
    }
}

/// `run` for an app with two windows. The windows are closed when this returns.
pub fn run_two(title: &str, w: i32, h: i32, app: &mut impl TwoWindows) -> bool {
    let mut main = match Timed::open(title, w, h, None, true) {
        Some(t) => Some(t),
        None => return false,
    };
    // the second window, with what it was opened as: its size and the window it is a question of
    let mut side: Option<(Timed, ((i32, i32), Option<i32>))> = None;
    loop {
        let working = app.work();
        // the second window opens, closes and changes its size (a new window: there is no resize call)
        let wanted = app.side_wanted();
        let over = main.as_ref().filter(|_| app.side_is_question()).map(|m| m.window.id());
        let kind = wanted.map(|(_, w, h)| ((w, h), over));
        if side.as_ref().map(|s| s.1) != kind {
            if let Some((old, _)) = side.take() {
                old.window.close();
            }
            if let Some((title, w, h)) = wanted {
                // its content has one size
                side = Timed::open(title, w, h, over, false).map(|t| (t, ((w, h), over)));
            }
        }
        if main.is_none() && side.is_none() {
            if !working {
                break;
            }
            sys::sleep_ms(1); // no window yet (a short job after the main window closed): let others run
            continue;
        }
        // with work to do nothing is waited for
        let longest = if working { 0 } else if main.is_some() && side.is_some() { BOTH_WAIT_MS } else { u32::MAX };
        if let Some(t) = main.as_mut() {
            if !working || t.wanted(IDLE_FRAME_MS) {
                t.turned = sys::now_ms();
                if !t.window.step(longest, &mut |ui| app.main_window(ui)) {
                    if let Some(t) = main.take() {
                        t.window.close();
                    }
                }
            }
        }
        if let Some((t, _)) = side.as_mut() {
            let longest = if main.is_some() { 0 } else { longest };
            if !working || t.wanted(PROGRESS_FRAME_MS) {
                t.turned = sys::now_ms();
                if !t.window.step(longest, &mut |ui| app.side_window(ui)) {
                    if let Some((t, _)) = side.take() {
                        t.window.close();
                    }
                }
            }
        }
    }
    true
}

/// One window of an app, taken apart from the loop that waits for it, for an app with several windows. A
/// turn is `turn` (show what the closure draws), then waiting (`wait_ms`, `woken`) and `handle`:
/// `attach` is that loop for one window, and an app with more waits for all of them with `win::wait_any`
/// (see `apps/sticky.rs`).
pub struct Window {
    ui: Ui,
    /// An event read ahead, with the time it was read.
    pending: Option<(RawEvent, u32)>,
    /// The event that ended the wait.
    woke: (i32, RawEvent),
    /// Draw in the next turn even if the first run of the closure looks like the frame on screen.
    settle: bool,
    /// The settings the last frame was built from.
    seen: u32,
    /// When the app asked to run again (`request_frame_in`).
    due: Option<u32>,
    /// The window that asks a question over this one.
    dialog: Option<Box<dialog::Dialog>>,
}

impl Window {
    /// Take over a window the app has created. `None`: it has no pixels (it is gone).
    pub fn new(win: i32, focused: bool) -> Option<Window> {
        Window::open(win, focused, true)
    }

    /// Create a window with a title bar for the toolkit; with `over`, for a question of that window.
    fn create(title: &str, w: i32, h: i32, over: Option<i32>, resizable: bool) -> Option<Window> {
        let mut t: Vec<u8> = Vec::from(title.as_bytes());
        t.push(0);
        let win = unsafe { win_create(t.as_ptr(), w, h) };
        if win < 0 {
            sys::print("no display (is the GUI running? start QEMU with -device ramfb)\n");
            return None;
        }
        if let Some(base) = over {
            unsafe { win_set_over(win, base) };
        }
        let mut window = Window::open(win, true, resizable)?;
        window.ui.app_name = String::from(title); // until the app names itself in the top bar
        Some(window)
    }

    /// `new`; `resizable` false for a window that keeps its size.
    fn open(win: i32, focused: bool, resizable: bool) -> Option<Window> {
        let front = Surface::of_window(win)?;
        let (mut sw, mut sh) = (0, 0);
        unsafe { win_screen_size(&mut sw, &mut sh) };
        let edge = frame_edge(front.w, sw);
        let surf = Surface::detached(front.w - 2 * edge, front.h - edge);
        let ui = Ui {
            w: surf.w,
            h: surf.h,
            edge,
            screen_w: sw,
            surf,
            front,
            back: buffer::Buffer::new(),
            drawn_at: 0,
            win,
            mouse: (-1, -1),
            mouse_down: false,
            pressed: false,
            released: false,
            double: false,
            right_pressed: false,
            press_mods: 0,
            ch: None,
            key: None,
            more_chars: Vec::new(),
            tab: Default::default(),
            focus_moved: false,
            word_selected: false,
            text_mode: 0,
            text_mode_sent: 0,
            ev_time: 0,
            ring: false,
            field_error: false,
            form_note: None,
            drop: None,
            drop_pick: None,
            tab_list: None,
            text_menu: None,
            text_menu_pick: None,
            scroll: 0,
            close_req: false,
            open_req: None,
            handoff_req: Default::default(),
            windows_changed: false,
            secret_shown: false,
            capture_off: false,
            secrets: Vec::new(),
            secrets_full: false,
            document: String::new(),
            close_reason: CloseReason::Close,
            focused,
            clicks: 0,
            last_input: 0,
            active: 0,
            focus: 0,
            next_id: 1,
            consumed: false,
            states: Vec::new(),
            autofocus: false,
            placed: Rect { x: 0, y: 0, w: 0, h: 0 },
            menu: MenuState::default(),
            dimmed: Vec::new(),
            reveal: false,
            band: None,
            renaming: None,
            scroll_drag: None,
            focus_rect: None,
            modal_prev: false,
            modal_now: false,
            modal_fresh: false,
            hosted: false,
            sheet_deaf_until: None,
            asked: None,
            answer: None,
            typed: None,
            app_name: String::new(),
            modal_key_prev: 0,
            modal_key_now: 0,
            held: None,
            swallow_up: false,
            gap: GAP,
            pad_b: PAD_Y,
            flat: false,
            cx: 0,
            cy: 0,
            x0: 0,
            x1: 0,
            row: None,
            reserve: 0,
            menu_spec: String::new(),
            menu_entries: Vec::new(),
            menu_click: None,
            quit: false,
            intercept: false,
            animate: false,
            frame_in: None,
            min_size: (0, 0),
            drawing: false,
            shown: 0,
            published: 0,
            redraw: true,
            full_redraw: false,
            shown_list: None,
            limit: None,
            caret: None,
            sleep: false,
            now: 0,
        };
        if resizable {
            unsafe { win_set_resizable(win) }; // this toolkit handles EV_RESIZE, so the window may be maximized
        }
        // the first frame, and then whatever wakes the loop
        Some(Window { ui, pending: None, woke: (0, RawEvent::default()), settle: true, seen: 0, due: None, dialog: None })
    }

    pub fn id(&self) -> i32 {
        self.ui.win
    }

    /// Draw again at the next `turn`, for a change that came from outside the window (another window's menu).
    pub fn invalidate(&mut self) {
        self.settle = true;
    }

    /// Run the closure and show what changed. False when the app closed the window.
    pub fn turn(&mut self, f: &mut impl FnMut(&mut Ui)) -> bool {
        let version = crate::settings::version();
        if version != self.seen {
            self.seen = version;
            self.ui.full_redraw = crate::settings::get_bool("ui.full_redraw", false);
        }
        self.ui.cycle(self.settle, f);
        if self.ui.quit {
            return false;
        }
        self.due = self.ui.frame_in.map(|ms| self.ui.now.wrapping_add(ms));
        // input shows the caret at once, also when the frame looks the same
        self.ui.now = sys::now_ms();
        self.ui.blink();
        self.serve_dialog();
        true
    }

    /// Is an event already here, so that there is nothing to wait for?
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// How long the wait may last as far as this window is concerned.
    pub fn wait_ms(&self) -> u32 {
        if self.pending.is_some() || self.ui.animate {
            return 0;
        }
        let now = sys::now_ms();
        let wait = match self.due {
            Some(d) => ((d.wrapping_sub(now) as i32).max(0) as u32).min(frame::POLL_MS - now % frame::POLL_MS),
            None if self.ui.sleep => u32::MAX, // `sleep_until_input`: nothing to do before the next event
            None => frame::POLL_MS - now % frame::POLL_MS,
        };
        // and no longer than the back buffer is to be kept
        match self.ui.release_due_in() {
            Some(left) => wait.min(left.max(1)),
            None => wait,
        }
    }

    /// A wait ended: `r` and `ev` are what `win_wait(id, ev, ..)` gave for this window (0 and nothing when
    /// the wait was for something else). True: go on with `handle` and `turn`. False: keep waiting.
    fn woken(&mut self, r: i32, ev: RawEvent) -> bool {
        self.ui.now = sys::now_ms();
        self.ui.ev_time = self.ui.now;
        let timer = self.due.is_some_and(|d| self.ui.now.wrapping_sub(d) as i32 >= 0);
        if r != 0 || self.ui.animate || timer || self.ui.full_redraw || crate::settings::version() != self.seen {
            self.woke = (r, ev);
            return true;
        }
        if r == 0 && !self.ui.animate {
            self.ui.release_if_idle();
        }
        self.ui.blink();
        false
    }

    /// After a wait for several windows: take this window's event, if it has one, without waiting. True as
    /// for `woken`.
    pub fn poll(&mut self) -> bool {
        if self.pending.is_some() {
            return true;
        }
        let mut ev = RawEvent::default();
        let r = unsafe { win_wait(self.ui.win, &mut ev, 0) };
        self.woken(r, ev)
    }

    /// Wait for the next event of this window, or for what changes without one, at most `longest` ms.
    fn wait(&mut self, longest: u32) {
        let started = sys::now_ms();
        // an event already here, or one `poll` took, is not waited over
        while !self.has_pending() && self.woke.0 == 0 {
            let left = longest.saturating_sub(sys::now_ms().wrapping_sub(started));
            let mut ev = RawEvent::default();
            let r = unsafe { win_wait(self.ui.win, &mut ev, self.wait_ms().min(left)) };
            if self.woken(r, ev) || sys::now_ms().wrapping_sub(started) >= longest {
                break;
            }
        }
    }

    /// A whole round of the loop of one window: show, wait at most `longest` ms, apply. False when the window
    /// is to close or is gone.
    fn step(&mut self, longest: u32, f: &mut impl FnMut(&mut Ui)) -> bool {
        if !self.turn(f) {
            return false;
        }
        if self.dialog.is_some() {
            self.wait_with_dialog(longest);
        } else {
            self.wait(longest);
        }
        self.handle()
    }

    /// Apply what ended the wait. False when the window is gone.
    pub fn handle(&mut self) -> bool {
        let (mut r, mut ev) = core::mem::take(&mut self.woke);
        if let Some((e, t)) = self.pending.take() {
            ev = e;
            r = 1;
            self.ui.ev_time = t;
            // the slot that held the event keeps no copy of it
            unsafe { core::ptr::write_volatile(&mut self.pending, Some((RawEvent::default(), 0))) };
            self.pending = None;
        }
        // a frame asked for right away must be seen to the end, a timer or a setting only if it shows
        self.settle = self.ui.animate;
        if r < 0 {
            return false;
        }
        if r == 1 {
            self.ui.apply(&ev);
            // Take what else is waiting and belongs to this frame (intake.rs): characters going into a
            // text field join it, pointer moves are applied at once, anything else waits for the next
            // frame. An app that is slower than the input then catches up instead of falling behind.
            let kind_of = |e: &RawEvent| match e.kind {
                EV_CHAR => Kind::Char,
                EV_KEY => Kind::Key,
                EV_MOVE => Kind::Move,
                _ => Kind::Other,
            };
            let text = self.ui.text_mode_sent != 0;
            let mut chars = core::mem::take(&mut self.ui.more_chars);
            let mut last_move: Option<RawEvent> = None; // only the latest position matters
            let taken = crate::intake::gather(
                kind_of(&ev),
                text,
                &mut chars,
                kind_of,
                |e| e.ch,
                || {
                    let mut next = RawEvent::default();
                    if unsafe { win_wait(self.ui.win, &mut next, 0) } == 1 { Some(next) } else { None }
                },
                |m| last_move = Some(*m),
            );
            self.ui.more_chars = chars;
            if let Some(m) = last_move {
                self.ui.apply(&m);
            }
            // an event taken out of the queue starts the next frame, with the time it was read at
            self.pending = taken.map(|e| (e, sys::now_ms()));
            if self.pending.is_none() && matches!(ev.kind, EV_DOWN | EV_UP) {
                // Clicking faster than frames are drawn: when the next event is already waiting, its
                // frame shows this one's result too. Reading it now also gives it its true time, which
                // is what makes a double-click a double-click when a frame is slow.
                let mut next = RawEvent::default();
                if unsafe { win_wait(self.ui.win, &mut next, 0) } == 1 {
                    self.pending = Some((next, sys::now_ms()));
                }
            }
            // A click or key press (or a drag) can change what the interface is built from before the
            // widget that took it: draw, unless the next event is already here and its frame will show
            // the result anyway. A move with no button held draws only if something looks different.
            self.settle |= (ev.kind != EV_MOVE || self.ui.mouse_down) && self.pending.is_none();
            // The event has been applied: what was typed (possibly into a password field) does not stay
            // in this variable until the next event overwrites it.
            unsafe { core::ptr::write_volatile(&mut ev, RawEvent::default()) };
        }
        true
    }

    /// Close the window.
    pub fn close(mut self) {
        self.close_dialog(); // a question goes with its window
        unsafe { win_close(self.ui.win) };
    }
}
