//! Window calls of include/win.h that the toolkit's `ui::run` does not use: windows without a title bar or
//! without a chip on the top bar, placed by the app, and moving and resizing a window from the app. Made
//! for Sticky Notes. A window created here is driven with the calls of win.h directly; `ui::run` does not
//! take one yet. The rules of each call are at its prototype in win.h and in docs/gui.md.

use alloc::vec::Vec;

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
    fn win_set_document(id: i32, path: *const core::ffi::c_char) -> i32;
    fn win_wait_any(ids: *const i32, n: i32, timeout_ms: u32) -> i32;
}

/// Width and height of the screen.
pub fn screen_size() -> (i32, i32) {
    let (mut w, mut h) = (0, 0);
    unsafe { win_screen_size(&mut w, &mut h) };
    (w, h)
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
/// `WIN_F_BOTTOM`: the desktop's window, under all others and covering the screen below the top bar. At most
/// one at a time; for programs of the system image only.
pub const BOTTOM: u32 = 16;
/// `WIN_F_TITLE_TABS`: tabs in the title bar (`ui::run_with_title_tabs`). The client area begins at the top of
/// the frame, so every size includes the bar.
pub const TITLE_TABS: u32 = 256;
/// `WIN_POS_AUTO`.
const POS_AUTO: i32 = i32::MIN;
/// `WIN_EV_MOVE`: the user finished dragging the window; the event's `x`, `y` is its new position.
pub const EV_WINDOW_MOVED: u8 = 11;
/// `WIN_EV_HANDOFF`: something was handed to this app; fetch it with `handoff::take`.
pub const EV_HANDOFF: u8 = 24;

/// Options of a new window.
#[derive(Clone, Copy, Debug, Default)]
pub struct Opts<'a> {
    pub title: &'a str,
    /// Top left corner of the frame on the screen; `None` lets the display server pick.
    pub pos: Option<(i32, i32)>,
    /// Client size.
    pub size: (i32, i32),
    /// `FRAMELESS`, `NO_CHIP`, `NO_FOCUS`, `BOTTOM`.
    pub flags: u32,
}

/// Create a window and return its id. `None`: no display, no free window (one app may have 8), no memory,
/// or an option this system does not know.
pub fn create(opts: &Opts) -> Option<i32> {
    let mut title: Vec<u8> = Vec::with_capacity(opts.title.len() + 1);
    title.extend_from_slice(opts.title.as_bytes());
    title.push(0);
    let (x, y) = opts.pos.unwrap_or((POS_AUTO, POS_AUTO));
    let raw = RawOpts {
        size: core::mem::size_of::<RawOpts>() as u32,
        flags: opts.flags,
        title: title.as_ptr(),
        x,
        y,
        w: opts.size.0,
        h: opts.size.1,
    };
    let id = unsafe { win_create_ex(&raw) };
    (id >= 0).then_some(id)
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
