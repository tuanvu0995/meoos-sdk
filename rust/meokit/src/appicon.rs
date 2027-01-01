//! App, file and drive icons (include/appicon.h), drawn by the one implementation the display server
//! uses too (lib/appicon.c). An app without an icon gets a gradient tile that follows from its id,
//! with the first letter of its name.
use crate::gfx::Surface;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};

extern "C" {
    fn appicon_draw(
        s: *mut Surface,
        x: c_int,
        y: c_int,
        size: c_int,
        icon: *const c_void,
        len: usize,
        id: *const c_char,
        name: *const c_char,
    );
    fn appicon_builtin(app: *const c_char) -> *const c_void;
}

/// A buffer for any icon (APPICON_BYTES: header, 256 colors, a byte a pixel at 16, 24, 32, 48 and 96 px).
pub const BYTES: usize = 8 + 4 * 256 + 16 * 16 + 24 * 24 + 32 * 32 + 48 * 48 + 96 * 96;

fn c_string(s: &str) -> Vec<u8> {
    let mut v: Vec<u8> = s.bytes().filter(|b| *b != 0).collect();
    v.push(0);
    v
}

/// A system icon by name: an app's command ("explorer", "prefs" ...) or a kind of item ("item-folder").
pub fn builtin(app: &str) -> Option<&'static [u8]> {
    let name = c_string(app);
    let p = unsafe { appicon_builtin(name.as_ptr() as *const c_char) };
    if p.is_null() {
        None
    } else {
        // an entry of the built-in table is BYTES long and lives as long as the program
        Some(unsafe { core::slice::from_raw_parts(p as *const u8, BYTES) })
    }
}

/// Draw an icon as a `size` x `size` tile (16 or more, in logical pixels) with its top left corner at (x, y).
/// `icon`: the bytes of its icon as far as they were read, or None. They are checked before use and
/// never read past the end of the slice; without a usable icon the tile shows the first letter of
/// `name` (or of `id`) on the colors that belong to `id`.
pub fn draw(s: &mut Surface, x: i32, y: i32, size: i32, icon: Option<&[u8]>, id: &str, name: &str) {
    let (id, name) = (c_string(id), c_string(name));
    let (ptr, len) = match icon {
        Some(b) => (b.as_ptr() as *const c_void, b.len()),
        None => (core::ptr::null(), 0),
    };
    s.record_bytes(icon.unwrap_or(&[]));
    s.record_bytes(&id);
    s.record_bytes(&name);
    if s.record(11, &[x, y, size]) {
        unsafe { appicon_draw(s, x, y, size, ptr, len, id.as_ptr() as *const c_char, name.as_ptr() as *const c_char) }
    }
}

/// Draw a system icon by name (nothing for a name the system does not have). Its bytes are the image's and
/// never change, so the name stands for them in the record of the frame.
pub fn draw_system(s: &mut Surface, x: i32, y: i32, size: i32, name: &str) {
    let (Some(icon), id) = (builtin(name), c_string(name)) else { return };
    s.record_bytes(&id);
    if s.record(11, &[x, y, size]) {
        unsafe {
            let id = id.as_ptr() as *const c_char;
            appicon_draw(s, x, y, size, icon.as_ptr() as *const c_void, icon.len(), id, id)
        }
    }
}
