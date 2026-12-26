//! Desktop notifications (kernel side: include/notify.h, docs/notifications.md).
//!
//! ```ignore
//! use crate::notify::{notify, notify_kind, Kind};
//! let _ = notify("Saved", "notes.txt was written");
//! let _ = notify_kind(Kind::Error, "Save failed", "The disk is full");
//! ```
//! The kind (info, success, warning, error) picks the color of the strip. The notification is shown under the app's own name as a small toast and kept in the history panel.
//! The call never waits for the display. Text is cut to `TITLE_MAX` / `BODY_MAX` bytes.

use core::ffi::c_int;

extern "C" {
    fn notify_post_n(kind: c_int, title: *const u8, title_len: c_int, body: *const u8, body_len: c_int) -> c_int;
}

/// What the kernel puts in front of an installed app's name (`NOTIFY_APP_PREFIX`).
const APP_PREFIX: &str = "app:";

/// Longest title kept, in bytes of UTF-8 (longer text is cut at a character boundary).
pub const TITLE_MAX: usize = 47;
/// Longest body kept, in bytes of UTF-8.
pub const BODY_MAX: usize = 95;

/// Why a notification was not shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NotifyError {
    /// The title is empty.
    Empty,
    /// The app has no permission to post notifications.
    Denied,
    /// The user switched this app's notifications off.
    Muted,
    /// The app posted too many in a short time; this one was dropped.
    RateLimited,
}

/// What a notification is about; it picks the color of the strip (`enum notify_kind` in include/notify.h).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Kind {
    #[default]
    Info = 0,
    Success = 1,
    Warning = 2,
    Error = 3,
}

/// Post an info notification: a short title and one short body line (may be empty). It is shown as a small
/// toast under the app's own name and kept in the history.
pub fn notify(title: &str, body: &str) -> Result<(), NotifyError> {
    notify_kind(Kind::Info, title, body)
}

/// Post a notification of the given kind.
pub fn notify_kind(kind: Kind, title: &str, body: &str) -> Result<(), NotifyError> {
    let r = unsafe { notify_post_n(kind as c_int, title.as_ptr(), title.len() as c_int, body.as_ptr(), body.len() as c_int) };
    match r {
        0 => Ok(()),
        -2 => Err(NotifyError::Denied),
        -3 => Err(NotifyError::Muted),
        -4 => Err(NotifyError::RateLimited),
        _ => Err(NotifyError::Empty),
    }
}

// ---- for settings UIs: which apps are known, and the per-app switch ----

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::c_char;

/// `NOTIFY_APP_MAX` of include/notify.h: an app id of up to 31 characters and its terminating 0.
const APP_MAX: usize = 32;

/// `struct notify_item`
#[repr(C)]
struct Item {
    app: [u8; APP_MAX],
    title: [u8; 48],
    body: [u8; 96],
    at_s: u32,
    kind: u8,
    system: u8,
    reserved: [u8; 2],
}

/// Who posts notifications. The name alone does not say who: an installed app may have the id of a system
/// poster ("system"), so the kernel's own knowledge of where the program came from is part of the identity.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Poster {
    pub name: String,
    /// The system or a program of its image; false: an installed app.
    pub system: bool,
}

impl Poster {
    /// The name to show: an installed app never looks like a part of the system.
    pub fn shown_name(&self) -> String {
        let mut s = String::from(if self.system { "" } else { APP_PREFIX });
        s.push_str(&self.name);
        s
    }
}

extern "C" {
    fn notify_get(index: c_int, out: *mut Item) -> bool;
    fn notify_muted(app: *const c_char, system: bool) -> bool;
    fn notify_set_muted(app: *const c_char, system: bool, muted: bool) -> c_int;
    fn settings_list(index: c_int, key: *mut u8, max: c_int) -> c_int;
}

/// Settings keys of the mute switches: the system's own posters, installed apps (`notify_mute_key`).
const MUTE_SYSTEM: &str = "notify.mute.";
const MUTE_APP: &str = "notify.mute:";
/// Settings key of the global switch (bool): no toasts while on, notifications still go to the history.
pub const DND_KEY: &str = "notify.dnd";

fn cstr(b: &[u8]) -> &str {
    let n = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    core::str::from_utf8(&b[..n]).unwrap_or("")
}

/// 0-terminated copy. A name that is too long keeps one byte too many, so the kernel refuses it instead of
/// acting on a shortened name.
fn z(app: &str) -> [u8; APP_MAX + 1] {
    let mut b = [0u8; APP_MAX + 1];
    let n = app.len().min(APP_MAX);
    b[..n].copy_from_slice(&app.as_bytes()[..n]);
    b
}

/// Apps the user can switch: every app in the notification history and every app that was ever muted,
/// sorted by name. (There is no registry of installed apps yet, so an app that never posted is not listed.)
pub fn known_apps() -> Vec<Poster> {
    let mut v: Vec<Poster> = Vec::new();
    let mut it = Item { app: [0; APP_MAX], title: [0; 48], body: [0; 96], at_s: 0, kind: 0, system: 0, reserved: [0; 2] };
    let mut i = 0;
    while unsafe { notify_get(i, &mut it) } {
        v.push(Poster { name: String::from(cstr(&it.app)), system: it.system != 0 });
        i += 1;
    }
    let mut key = [0u8; MUTE_SYSTEM.len() + APP_MAX];
    i = 0;
    while unsafe { settings_list(i, key.as_mut_ptr(), key.len() as c_int) } == 0 {
        for (prefix, system) in [(MUTE_SYSTEM, true), (MUTE_APP, false)] {
            if let Some(name) = cstr(&key).strip_prefix(prefix) {
                v.push(Poster { name: String::from(name), system });
            }
        }
        i += 1;
    }
    v.retain(|a| !a.name.is_empty());
    v.sort();
    v.dedup();
    v
}

/// Has the user switched this app's notifications off?
pub fn is_muted(app: &Poster) -> bool {
    unsafe { notify_muted(z(&app.name).as_ptr() as *const c_char, app.system) }
}

/// Has the user switched off the notifications of the calling app? (`is_muted` about others is for system apps.)
pub fn is_self_muted() -> bool {
    unsafe { notify_muted(b"\0".as_ptr() as *const c_char, false) }
}

/// Switch an app's notifications off or on (the same switch as Mute / Unmute in the history panel).
pub fn set_muted(app: &Poster, muted: bool) -> bool {
    unsafe { notify_set_muted(z(&app.name).as_ptr() as *const c_char, app.system, muted) == 0 }
}
