//! Window calls of include/win.h that the toolkit's `ui::run` does not use: windows without a title bar or
//! without a chip on the top bar, placed by the app, and moving and resizing a window from the app. Made
//! for Sticky Notes. A window created here is driven with the calls of win.h directly; `ui::run` does not
//! take one yet. The rules of each call are at its prototype in win.h and in docs/gui.md.

use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

/// `struct win_opts`. Must match win.h field by field.
#[repr(C)]
struct RawOpts {
    size: u32,
    flags: u32,
    title: *const u8,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// `struct win_rect`: `x`, `y` is the top left corner of the frame on the screen, `w`, `h` the client size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

extern "C" {
    fn ui_scale_prepare(percent: i32) -> i32;
    fn win_create_ex(opts: *const RawOpts) -> i32;
    fn win_set_over(id: i32, base: i32) -> i32;
    fn win_close(id: i32);
    fn win_begin_move(id: i32) -> i32;
    fn win_get_rect(id: i32, out: *mut Rect) -> i32;
    fn win_resize(id: i32, w: i32, h: i32) -> i32;
    fn win_set_trusted(id: i32) -> i32;
    fn win_set_min_size(id: i32, w: i32, h: i32);
    fn win_raise(id: i32) -> i32;
    fn win_minimized(id: i32) -> bool;
    fn win_screen_size(w: *mut i32, h: *mut i32);
    fn win_work_area(out: *mut Rect);
    fn win_set_document(id: i32, path: *const core::ffi::c_char) -> i32;
    fn win_wait_any(ids: *const i32, n: i32, timeout_ms: u32) -> i32;
    fn win_set_cursor(id: i32, shape: i32) -> i32;
    fn win_wait(id: i32, ev: *mut Event, timeout_ms: u32) -> i32;
    fn win_present(id: i32);
    fn win_set_menus(id: i32, spec: *const u8);
    fn win_set_recording(id: i32, on: bool) -> i32;
}

/// The pointer's shape over a window's content: `enum win_cursor` of win.h, in its order.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pointer {
    #[default]
    Default,
    Text,
    TextVertical,
    Link,
    ContextMenu,
    Help,
    Progress,
    Busy,
    Cell,
    Crosshair,
    Alias,
    Copy,
    Move,
    NotAllowed,
    Remove,
    Grab,
    Grabbing,
    ZoomIn,
    ZoomOut,
    Camera,
    ResizeColumn,
    ResizeRow,
    ResizeE,
    ResizeEw,
    ResizeNs,
    ResizeNesw,
    ResizeNwse,
}

/// Ask for a shape of the pointer over the content of the caller's window `id`, until the next call. For an
/// app with its own event loop; with `ui::run` use `Ui::set_pointer_shape`.
pub fn set_pointer(id: i32, shape: Pointer) -> bool {
    unsafe { win_set_cursor(id, shape as i32) == 0 }
}

/// `struct win_event`, for an app that runs its own event loop. `kind` is an `EV_*` value.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Event {
    pub kind: u8,
    pub button: u8,
    pub mods: u8,
    pub down: u8,
    pub x: i32,
    pub y: i32,
    pub key: u32,
    pub ch: u32,
    pub spare: u32,
    /// When the input that caused it arrived, in microseconds of the monotonic clock.
    pub time_us: u64,
}

pub const EV_KEY: u8 = 2;
pub const EV_MOUSE_MOVE: u8 = 3;
pub const EV_MOUSE_DOWN: u8 = 4;
pub const EV_MOUSE_UP: u8 = 5;
/// A menu item was chosen: `key` is the number of its line in the spec of `set_menus`.
pub const EV_MENU: u8 = 9;
pub const EV_CLOSE: u8 = 7;
pub const EV_SESSION: u8 = 12;
pub const EV_MOUSE_LEAVE: u8 = 13;
pub const EV_OPEN: u8 = 14;
/// Something was handed to this app: fetch it with `handoff::take`.
pub const EV_HANDOFF: u8 = 24;
/// The answer of the Open dialog of a sandboxed app (`chooser`); button 1: a file was chosen.
pub const EV_FILE_PICKED: u8 = 25;
/// While the pointer is locked (`Ui::pointer_lock`): `x`, `y` = how far the mouse moved, not scaled.
pub const EV_RAW_MOTION: u8 = 26;
/// `down` 0: the system ended the pointer lock.
pub const EV_POINTER_LOCK: u8 = 27;
/// A request of `keyapp` ended; button: its result, key: its number.
pub const EV_KEYAPP: u8 = 28;
pub const MOD_SHIFT: u8 = 1;
pub const KEY_ENTER: u32 = 0x102;
pub const KEY_ESC: u32 = 0x103;
pub const KEY_LEFT: u32 = 0x105;
pub const KEY_RIGHT: u32 = 0x106;
pub const KEY_UP: u32 = 0x107;
pub const KEY_DOWN: u32 = 0x108;

/// The next event of window `id`: `Ok(None)` when nothing happened within `timeout_ms` (`u32::MAX`: no
/// limit), `Err` when the window is gone.
pub fn wait(id: i32, timeout_ms: u32) -> Result<Option<Event>, ()> {
    let mut ev = Event::default();
    match unsafe { win_wait(id, &mut ev, timeout_ms) } {
        0 => Ok(None),
        1 => Ok(Some(ev)),
        _ => Err(()),
    }
}

/// Declare the menus of a window of an app with its own event loop; `spec` is the text of `win_set_menus`
/// (include/win.h). Declaring the same text again costs nothing.
pub fn set_menus(id: i32, spec: &str) {
    let mut z = Vec::from(spec.as_bytes());
    z.push(0);
    unsafe { win_set_menus(id, z.as_ptr()) };
}

/// Let window `id` stand for a screen recording: it is hidden and the top bar has the "Stop recording" cell,
/// whose click sends the window `EV_CLOSE`. System programs only.
pub fn set_recording(id: i32, on: bool) -> bool {
    unsafe { win_set_recording(id, on) == 0 }
}

/// Show what was drawn into the window's surface (`Surface::of_window`).
pub fn present(id: i32) {
    unsafe { win_present(id) }
}

/// `WIN_F_COVER`: the whole screen, the top bar included. System apps only.
pub const COVER: u32 = 128;

/// The arguments of a second launch of this app (`EV_OPEN`), without the program's name.
pub fn take_open() -> Option<Vec<alloc::string::String>> {
    crate::sys::take_open().map(|(args, _)| args)
}

/// Width and height of the screen.
pub fn screen_size() -> (i32, i32) {
    let (mut w, mut h) = (0, 0);
    unsafe { win_screen_size(&mut w, &mut h) };
    (w, h)
}

/// The part of the screen for windows: below the top bar and beside the dock.
pub fn work_area() -> Rect {
    let mut r = Rect::default();
    unsafe { win_work_area(&mut r) };
    r
}

/// Sleep until one of these windows (at most 8) has an event or is gone and return its id; 0 when nothing
/// happened within `timeout_ms` (`u32::MAX`: wait as long as it takes), -1 for a list it cannot wait on.
pub fn wait_any(ids: &[i32], timeout_ms: u32) -> i32 {
    unsafe { win_wait_any(ids.as_ptr(), ids.len() as i32, timeout_ms) }
}

/// `WIN_F_FRAMELESS`: no title bar and no buttons, only a 1 pixel border.
pub const FRAMELESS: u32 = 1;
/// `WIN_F_NO_CHIP`: no chip on the top bar.
pub const NO_CHIP: u32 = 2;
/// `WIN_F_NO_FOCUS`: open below the focused window, without taking the keyboard focus.
pub const NO_FOCUS: u32 = 4;
/// `WIN_F_POPUP`: with `FRAMELESS`, a menu: square corners and a border in the normal border color.
pub const POPUP: u32 = 8;
/// `WIN_F_BOTTOM`: the desktop's window, under all others and covering the whole screen, the top bar over it. At most
/// one at a time; for programs of the system image only.
pub const BOTTOM: u32 = 16;
/// `WIN_F_OVERLAY`: a window that is not an app's place (a search box): never in the dock, and the top bar keeps
/// the menus of the window behind it. For programs of the system image only.
pub const OVERLAY: u32 = 32;
/// `WIN_F_FLOATING`: a floating panel: a frameless one keeps the line color as border with the focus, and with
/// `NO_FOCUS` it opens on top. For programs of the system image only.
pub const FLOATING: u32 = 64;
/// `WIN_F_TITLE_TABS`: tabs in the title bar (`ui::run_with_title_tabs`). The client area begins at the top of
/// the frame, so every size includes the bar.
pub const TITLE_TABS: u32 = 256;
/// `WIN_POS_AUTO`.
const POS_AUTO: i32 = i32::MIN;
/// `WIN_EV_MOVE`: the user finished dragging the window; the event's `x`, `y` is its new position.
pub const EV_WINDOW_MOVED: u8 = 11;

/// Options of a new window.
#[derive(Clone, Copy, Debug, Default)]
pub struct Opts<'a> {
    pub title: &'a str,
    /// Top left corner of the frame on the screen; `None` lets the display server pick.
    pub pos: Option<(i32, i32)>,
    /// Client size.
    pub size: (i32, i32),
    /// `FRAMELESS`, `NO_CHIP`, `NO_FOCUS`, `BOTTOM`, `OVERLAY`, `COVER`.
    pub flags: u32,
}

/// Create a window and return its id. `None`: no display, no free window (one app may have 8), no memory,
/// or an option this system does not know.
pub fn create(opts: &Opts) -> Option<i32> {
    let real = if LOGICAL.load(Ordering::Relaxed) { 0 } else { REAL_PIXELS };
    let mut title: Vec<u8> = Vec::with_capacity(opts.title.len() + 1);
    title.extend_from_slice(opts.title.as_bytes());
    title.push(0);
    let (x, y) = opts.pos.unwrap_or((POS_AUTO, POS_AUTO));
    let raw = RawOpts {
        size: core::mem::size_of::<RawOpts>() as u32,
        flags: opts.flags | real,
        title: title.as_ptr(),
        x,
        y,
        w: opts.size.0,
        h: opts.size.1,
    };
    let id = unsafe { win_create_ex(&raw) };
    (id >= 0).then_some(id)
}

/// `WIN_F_REAL_PIXELS` (include/win_scale.h): the toolkit draws a window's pixels at the interface size.
const REAL_PIXELS: u32 = 512;
static LOGICAL: AtomicBool = AtomicBool::new(false);

/// For a program that writes pixels itself (`Surface::row_mut`, pictures of its own that must stay sharp): the
/// windows it opens **from now on** keep logical pixels, and the system stretches them at another interface
/// size (docs/ui-scale.md). Call it first in `main`.
pub fn logical_pixels() {
    LOGICAL.store(true, Ordering::Relaxed);
}

/// A window with a title bar, as `win_create` makes it, for the toolkit. Negative: none.
pub(crate) fn create_window(title: &str, w: i32, h: i32) -> i32 {
    create(&Opts { title, pos: None, size: (w, h), flags: 0 }).unwrap_or(-1)
}

/// Unpack the atlases of an interface size before drawing a `Surface::sample` at it; false: no memory.
pub fn prepare_scale(percent: i32) -> bool {
    unsafe { ui_scale_prepare(percent) == 0 }
}

/// Let the user drag the window. Call it for a press of the left button on the part of the window that
/// acts as a handle; false when that button is no longer held or the window is maximized.
pub fn begin_move(id: i32) -> bool {
    unsafe { win_begin_move(id) == 0 }
}

/// Make window `id` a question of window `base`: no cell of its own in the top bar, raised and minimized
/// with it. `base` is a window of this program, or the one that the program which started this one named for it
/// (`process::Command::over_window`); otherwise nothing happens.
/// False when the display server refuses.
pub fn set_over(id: i32, base: i32) -> bool {
    unsafe { win_set_over(id, base) == 0 }
}

/// Close a window that no toolkit loop owns.
pub fn close(id: i32) {
    unsafe { win_close(id) }
}

/// Where the window is and how large its client area is; `None` when it is gone.
pub fn rect(id: i32) -> Option<Rect> {
    let mut r = Rect::default();
    (unsafe { win_get_rect(id, &mut r) } == 0).then_some(r)
}

/// Bring one of this app's windows to the front, restoring it if minimized, and focus it. Works only while
/// this app has the focused window; false when refused or when the window is gone.
pub fn raise(id: i32) -> bool {
    unsafe { win_raise(id) == 0 }
}

/// The smallest client size the user can drag this window to.
pub fn set_min_size(id: i32, w: i32, h: i32) {
    unsafe { win_set_min_size(id, w, h) }
}

/// The file window `id` shows (`Ui::set_document` calls this).
pub(crate) fn set_document(id: i32, path: &str) {
    let mut z = alloc::vec::Vec::from(path.as_bytes());
    z.push(0);
    unsafe { win_set_document(id, z.as_ptr().cast()) };
}

/// Whether one of the app's own windows is minimised, so that nothing of it is seen.
pub fn minimized(id: i32) -> bool {
    unsafe { win_minimized(id) }
}

/// Ask for a new client size. The display server clamps it and sends a resize event; false when the window
/// is gone or there is no memory.
pub fn resize(id: i32, w: i32, h: i32) -> bool {
    unsafe { win_resize(id, w, h) == 0 }
}

/// Mark the window as one the user decides in alone (a permission prompt, a password dialog): it stays above
/// every ordinary window, a new window does not take the keyboard from it, and injected input never reaches
/// it. For programs of the system image only: false for any other.
pub fn trust(id: i32) -> bool {
    unsafe { win_set_trusted(id) == 0 }
}
