//! The apps that "All apps" shows (include/win.h, `win_app_list_at`): the system's own, those of the app
//! folders and installed packages. For programs of the system image only: any other gets an empty list.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use crate::appicon;

/// `struct win_app`. Must match win.h field by field.
#[repr(C)]
struct RawApp {
    name: [u8; 48],
    cmd: [u8; 128],
    icon_len: u32,
    icon: [u8; appicon::BYTES],
}

extern "C" {
    fn win_app_list_at(index: i32, out: *mut RawApp) -> i32;
}

/// One app.
pub struct App {
    /// As shown.
    pub name: String,
    /// What `sys::launch` takes.
    pub cmd: String,
    /// Its icon, for `appicon::draw`.
    pub icon: Option<Vec<u8>>,
}

/// The apps in the order of "All apps".
pub fn all() -> Vec<App> {
    let mut raw = Box::new(RawApp { name: [0; 48], cmd: [0; 128], icon_len: 0, icon: [0; appicon::BYTES] });
    let text = |b: &[u8]| String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).into_owned();
    let mut out = Vec::new();
    while unsafe { win_app_list_at(out.len() as i32, &mut *raw) } == 1 {
        let len = (raw.icon_len as usize).min(appicon::BYTES);
        out.push(App { name: text(&raw.name), cmd: text(&raw.cmd), icon: (len > 0).then(|| raw.icon[..len].to_vec()) });
    }
    out
}
