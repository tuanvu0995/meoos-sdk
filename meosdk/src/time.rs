//! Time. None of these make a system call except `sleep_ms` and `format`.

use crate::__alloc::string::String;
use crate::sys;

/// Milliseconds since the system started (wraps after 49 days). Use it to measure durations.
pub fn now_ms() -> u32 {
    meokit::sys::now_ms()
}

/// Lets the app sleep. Not inside the closure of `ui::run`: return from the closure instead, the toolkit waits
/// for events.
pub fn sleep_ms(ms: u32) {
    meokit::sys::sleep_ms(ms)
}

/// Seconds since 1970-01-01 UTC, or `None` while the system clock is not set.
pub fn unix_time() -> Option<u32> {
    match sys::unix_time() {
        0 => None,
        t => Some(t),
    }
}

/// A time as text in the system's format, in local time or (`utc`) in UTC.
pub fn format(unix_time: u32, utc: bool) -> Option<String> {
    sys::format_time(unix_time, utc)
}
