//! System settings (kernel registry, see include/settings.h): typed key/value pairs shared by all apps,
//! saved on the data partition. `version()` changes whenever any setting changes, so an app can
//! cheaply notice that it should re-read what it shows (`Ui` does this for the theme by itself).

use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int};

extern "C" {
    fn setting_get_int(key: *const c_char, def: c_int) -> c_int;
    fn setting_get_str(key: *const c_char, buf: *mut u8, max: c_int) -> c_int;
    fn setting_set_int(key: *const c_char, v: c_int) -> c_int;
    fn setting_set_str(key: *const c_char, v: *const c_char) -> c_int;
    fn settings_version() -> u32;
    fn settings_reset();
    fn settings_flush();
    fn setting_accent_rgb() -> u32;
    fn setting_accent_for(i: c_int) -> u32;
}

/// `SETTINGS_KEY_MAX` of include/settings.h: a key of up to 43 bytes and its terminating 0.
pub const KEY_MAX: usize = 44;

/// Why a setting was not changed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SetError {
    /// The key has `KEY_MAX` bytes or more. It is refused, never cut.
    KeyTooLong,
    /// Wrong type, value out of range, table full or no permission.
    Refused,
}

fn set_result(r: c_int) -> Result<(), SetError> {
    match r {
        0 => Ok(()),
        -2 => Err(SetError::KeyTooLong),
        _ => Err(SetError::Refused),
    }
}

fn z(s: &str) -> Vec<u8> {
    let mut v = Vec::from(s.as_bytes());
    v.push(0);
    v
}

/// The value of an integer setting, `default` if it is not set. Cheap: no system call while no setting changed.
pub fn get_int(key: &str, default: i32) -> i32 {
    unsafe { setting_get_int(z(key).as_ptr() as *const c_char, default) }
}

/// `get_int` as a truth value.
pub fn get_bool(key: &str, default: bool) -> bool {
    get_int(key, default as i32) != 0
}

/// The text of a setting; `None` if it is not set.
pub fn get_string(key: &str) -> Option<String> {
    let mut buf = [0u8; 256];
    let n = unsafe { setting_get_str(z(key).as_ptr() as *const c_char, buf.as_mut_ptr(), buf.len() as c_int) };
    if n < 0 {
        None
    } else {
        Some(String::from_utf8_lossy(&buf[..n as usize]).into_owned())
    }
}

/// Write a number, with the reason if it was not saved.
pub fn try_set_int(key: &str, v: i32) -> Result<(), SetError> {
    set_result(unsafe { setting_set_int(z(key).as_ptr() as *const c_char, v) })
}

/// Write a text, with the reason if it was not saved.
pub fn try_set_string(key: &str, v: &str) -> Result<(), SetError> {
    set_result(unsafe { setting_set_str(z(key).as_ptr() as *const c_char, z(v).as_ptr() as *const c_char) })
}

/// Writes a setting; `false` if it was not changed. Needs the `settings` permission, also for keys of the app's
/// own: for the app's own values prefer a file in its data folder.
///
/// The OS's apps learn why with `try_set_int`.
pub fn set_int(key: &str, v: i32) -> bool {
    try_set_int(key, v).is_ok()
}

/// `set_int` for a truth value; needs the `settings` permission.
pub fn set_bool(key: &str, v: bool) -> bool {
    set_int(key, v as i32)
}

/// Writes a text setting; `false` if it was not changed. Needs the `settings` permission.
pub fn set_string(key: &str, v: &str) -> bool {
    try_set_string(key, v).is_ok()
}

/// Changes whenever any setting changes.
pub fn version() -> u32 {
    unsafe { settings_version() }
}

/// Restore every setting to its default.
pub fn reset() {
    unsafe { settings_reset() }
}

/// Write to disk now (otherwise it happens within a third of a second).
pub fn flush() {
    unsafe { settings_flush() }
}

/// The accent color the user chose, as 0xRRGGBB.
pub fn accent_rgb() -> u32 {
    unsafe { setting_accent_rgb() }
}

extern "C" {
    fn sys_set_time_local(text: *const c_char) -> c_int;
    fn sys_user_add(name: *const c_char) -> c_int;
    fn sys_power(restart: c_int) -> c_int;
    fn sys_power_request(restart: c_int) -> c_int;
    fn sys_user_delete(name: *const c_char, delete_secrets: c_int) -> c_int;
    fn user_set_admin(name: *const c_char, on: bool) -> c_int;
    fn user_set_full_name(name: *const c_char, full: *const c_char) -> c_int;
    fn user_set_autologin(name: *const c_char, on: bool) -> c_int;
    fn user_set_picture(name: *const c_char, id: c_int) -> c_int;
    fn user_set_picture_image(name: *const c_char, pixels: *const u32) -> c_int;
    fn avatar_pixels(id: c_int, size: c_int, out: *mut u32) -> bool;
    fn user_create(name: *const c_char, password: *const c_char, admin: bool) -> c_int;
    fn user_set_password(name: *const c_char, password: *const c_char) -> c_int;
    fn time_now() -> u32;
    fn time_format(buf: *mut u8, n: usize, t: u32, utc: bool) -> c_int;
    fn time_zone_reload();
    fn time_sync_state() -> c_int;
    fn time_sync_now();
    fn time_server_set(server: *const c_char) -> c_int;
    fn sys_tz_table(buf: *mut u8, max: c_int) -> c_int;
}

/// Set the clock from "YYYY-MM-DD HH:MM[:SS]" in local time.
pub fn set_time_local(text: &str) -> bool {
    unsafe { sys_set_time_local(z(text).as_ptr() as *const c_char) == 0 }
}

/// What the last run of the time synchronisation came to (`TIME_SYNC_*` of include/c3os_syscall.h).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TimeSync {
    Idle,
    Running,
    Done,
    Failed,
}

/// The state of the time synchronisation. For the OS's own apps, like the two calls below.
pub fn time_sync() -> TimeSync {
    match unsafe { time_sync_state() } {
        1 => TimeSync::Running,
        2 => TimeSync::Done,
        3 => TimeSync::Failed,
        _ => TimeSync::Idle,
    }
}

/// Ask the time server now. Nothing while the setting "time.auto" is off.
pub fn sync_time() {
    unsafe { time_sync_now() }
}

/// Change the time server ("host" or "host:port", "" for the default) and ask it. `false`: not a server name.
pub fn set_time_server(server: &str) -> bool {
    unsafe { time_server_set(z(server).as_ptr() as *const c_char) == 0 }
}

/// The time in UTC, in seconds since 1970, or 0 while the clock is not set.
pub fn now_utc() -> u32 {
    unsafe { time_now() }
}

/// A time in the system's way of writing it, in local time, or None for no time (0).
pub fn time_text_of(t: u32) -> Option<String> {
    if t == 0 {
        return None;
    }
    let mut b = [0u8; 48];
    let n = unsafe { time_format(b.as_mut_ptr(), b.len(), t, false) };
    Some(String::from_utf8_lossy(&b[..n.max(0) as usize]).into_owned())
}

/// Current local time as text ("Fri Dec 18 10:53:02 +07 2026"), or None while the clock is not set.
pub fn time_text() -> Option<String> {
    let t = unsafe { time_now() };
    if t == 0 {
        return None;
    }
    let mut b = [0u8; 48];
    let n = unsafe { time_format(b.as_mut_ptr(), b.len(), t, false) };
    Some(String::from_utf8_lossy(&b[..n.max(0) as usize]).into_owned())
}

/// Restart or switch off the machine. Returns only if it was refused (needs root).
pub fn power(restart: bool) {
    unsafe { sys_power(restart as c_int) };
}

/// Restart or switch off because the person at the screen chose it: the open apps are asked first and may hold
/// it up until the person decides, as with the menus. Returns at once; the request may be cancelled.
pub fn power_request(restart: bool) {
    unsafe { sys_power_request(restart as c_int) };
}

/// The account calls below need an administrator's consent first: `sys::admin_request("user-add", name)`,
/// "user-delete" (with saved secrets: "user-delete-data"), "user-password", "user-promote" or "user-demote"
/// with the same name. Each consent is good for one call.
pub fn add_user(name: &str) -> bool {
    unsafe { sys_user_add(z(name).as_ptr() as *const c_char) >= 0 }
}

/// A complete account under one consent: `sys::admin_request("user-add", name)` first, or "user-add-admin".
pub fn create_user(name: &str, password: &str, admin: bool) -> bool {
    let mut p = sys::secret_z(password);
    let r = unsafe { user_create(z(name).as_ptr() as *const c_char, p.as_ptr() as *const c_char, admin) };
    sys::wipe(&mut p);
    r == 0
}

/// The person's name of an account. Another account's needs `sys::admin_request("user-name", name)` first.
pub fn set_full_name(name: &str, full: &str) -> bool {
    unsafe { user_set_full_name(z(name).as_ptr() as *const c_char, z(full).as_ptr() as *const c_char) == 0 }
}

/// Sign `name` in at boot without its password, or stop doing so; at most one account. Always needs
/// `sys::admin_request("user-autologin", name)` first.
pub fn set_autologin(name: &str, on: bool) -> bool {
    unsafe { user_set_autologin(z(name).as_ptr() as *const c_char, on) == 0 }
}

/// The built-in account pictures are 1 to this; 0 is the initial (include/avatar.h).
pub const AVATAR_COUNT: usize = 10;
/// The number of an account's own picture.
pub const AVATAR_OWN: usize = AVATAR_COUNT + 1;

/// The pixels of built-in picture `id` at `size` (48 or 16) a side, or None for any other id or size.
pub fn avatar(id: usize, size: usize) -> Option<Vec<u32>> {
    if size != 48 && size != 16 {
        return None;
    }
    let mut out = alloc::vec![0u32; size * size];
    unsafe { avatar_pixels(id as c_int, size as c_int, out.as_mut_ptr()) }.then_some(out)
}

/// An account's picture. Another account's needs `sys::admin_request("user-picture", name)` first.
pub fn set_picture(name: &str, id: usize) -> bool {
    unsafe { user_set_picture(z(name).as_ptr() as *const c_char, id as c_int) == 0 }
}

/// Make 48 x 48 pixels the account's own picture, under the same consent as `set_picture`.
pub fn set_picture_image(name: &str, pixels: &[u32]) -> bool {
    pixels.len() == 48 * 48 && unsafe { user_set_picture_image(z(name).as_ptr() as *const c_char, pixels.as_ptr()) == 0 }
}

/// Remove an account; the home folder is kept. `delete_secrets`: also what apps saved for the user.
#[allow(dead_code)]
pub fn delete_user(name: &str, delete_secrets: bool) -> bool {
    unsafe { sys_user_delete(z(name).as_ptr() as *const c_char, delete_secrets as c_int) == 0 }
}

/// Make an account an administrator, or an ordinary one again. It must have a password to become one.
#[allow(dead_code)]
pub fn set_admin(name: &str, on: bool) -> bool {
    unsafe { user_set_admin(z(name).as_ptr() as *const c_char, on) == 0 }
}

/// Set another account's password (after `sys::admin_request("user-password", user)`); one's own is
/// `sys::change_password()`. False also for a length outside `sys::USER_PASSWORD_MIN..=MAX`.
pub fn set_password(user: &str, password: &str) -> bool {
    let mut p = sys::secret_z(password);
    let r = unsafe { user_set_password(z(user).as_ptr() as *const c_char, p.as_ptr() as *const c_char) };
    sys::wipe(&mut p);
    r >= 0
}

/// The time zone table of the system (include/tz.h; read it with `crate::tz`). Every program may read it, no
/// permission is needed. `None` if it cannot be had (a restricted process is refused).
pub fn time_zone_table() -> Option<alloc::vec::Vec<u8>> {
    let len = unsafe { sys_tz_table(core::ptr::null_mut(), 0) };
    if len <= 0 {
        return None;
    }
    let mut data = alloc::vec![0u8; len as usize];
    (unsafe { sys_tz_table(data.as_mut_ptr(), len) } == len).then_some(data)
}

#[allow(dead_code)]
pub fn reload_time_zone() {
    unsafe { time_zone_reload() }
}

/// Accent color number `i` (0-6) in the current light or dark theme, as 0xRRGGBB.
pub fn accent_for(i: i32) -> u32 {
    unsafe { setting_accent_for(i) }
}
