//! Bindings to the C library for apps (user/lib) that `senkit` does not wrap yet. Everything `unsafe` in
//! this crate is in this file.

use crate::__alloc::string::String;
use core::ffi::{c_char, c_int, CStr};

extern "C" {
    fn getenv(name: *const c_char) -> *const c_char;
    fn time_now() -> u32;
    fn time_format(buf: *mut u8, n: usize, t: u32, utc: bool) -> c_int;
}

/// Value of an environment variable. `name` must end with a NUL byte.
pub(crate) fn env(name: &CStr) -> Option<String> {
    // SAFETY: `name` is NUL-terminated; getenv returns NULL or a NUL-terminated string that lives as long as
    // the process (it points into the start-up stack).
    let p = unsafe { getenv(name.as_ptr()) };
    if p.is_null() {
        return None;
    }
    // SAFETY: see above.
    Some(String::from(unsafe { CStr::from_ptr(p) }.to_str().ok()?))
}

pub(crate) fn unix_time() -> u32 {
    // SAFETY: no arguments; reads the shared system page.
    unsafe { time_now() }
}

pub(crate) fn format_time(t: u32, utc: bool) -> Option<String> {
    let mut b = [0u8; 40];
    // SAFETY: the kernel writes at most `b.len()` bytes, NUL included.
    let n = unsafe { time_format(b.as_mut_ptr(), b.len(), t, utc) };
    if n <= 0 || n as usize > b.len() {
        return None;
    }
    Some(String::from(core::str::from_utf8(&b[..n as usize]).ok()?.trim_end_matches('\0')))
}
