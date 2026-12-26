//! The windows that are open, for a program with the "See open windows" permission (`win::list` of the C
//! interface, include/win.h). Not to be confused with [`crate::win`], the app's own windows.

use alloc::string::String;
use alloc::vec::Vec;

/// One window that has a chip on the top bar. There is no title and nothing of the content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    /// Names the window for [`icon`]; it is not a handle to act on it.
    pub id: i32,
    /// It has the keyboard focus.
    pub active: bool,
    pub minimized: bool,
    /// The frame's corner on the screen and the size of the client area.
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub app_id: String,
    /// The name the system has for the app, not one the app gave itself. At most 31 bytes.
    pub app_name: String,
}

/// The open windows of the signed-in user, back to front; empty while the screen is locked. `None`: the user
/// does not allow it. A sandboxed app is asked by the first call. After a call, `Ui::windows_changed` says
/// when the answer would be another.
pub fn list() -> Option<Vec<Window>> {
    crate::sys::window_list()
}

/// The icon of the app of a listed window, as [`crate::appicon`] draws it. `None`: the app has none.
pub fn icon(id: i32) -> Option<Vec<u8>> {
    crate::sys::window_icon(id)
}

/// A small picture of a listed window: `w` by `h` pixels, 0x00RRGGBB, row by row. The long side is at most 240
/// and the window is reduced at least four times.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumbnail {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u32>,
}

/// Why there is no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoThumbnail {
    /// Not allowed, or not of this window: its content is private, the screen is locked, or it is gone.
    Refused,
    /// Ask again after a frame.
    Later,
}

/// The picture of a window of [`list`], with the `window-thumbnails` permission on top of `windows`. A window
/// gives a new one about once a second.
pub fn thumbnail(id: i32) -> Result<Thumbnail, NoThumbnail> {
    crate::sys::window_thumbnail(id)
}
