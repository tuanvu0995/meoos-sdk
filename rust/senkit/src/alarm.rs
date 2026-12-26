//! Alarms: reminders the system delivers as notifications (kernel side: include/alarm.h, docs/alarms.md).
//!
//! ```ignore
//! use crate::alarm::{self, Alarm, Kind};
//! alarm::set(&Alarm::new("tea", Kind::Relative { seconds: 180 }, "Tea is ready"))?;
//! for a in alarm::list()? { /* a.alarm.key, a.next_utc, a.state */ }
//! alarm::cancel("tea")?;
//! ```
//! Entries belong to the calling app and the user it runs as. The app does not have to keep running: the
//! notification is posted by the system when the time comes.

use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int};

const KEY_MAX: usize = 32;
const TITLE_MAX: usize = 48;
const BODY_MAX: usize = 96;
const PER_APP: usize = 16;
const FLAG_ALERT: u8 = 1;

/// `struct alarm` of include/alarm.h: 192 bytes, no padding.
#[repr(C)]
#[derive(Clone, Copy)]
struct Raw {
    key: [u8; KEY_MAX],
    kind: u8,
    flags: u8,
    weekdays: u8,
    snooze_min: u8,
    minute_of_day: u16,
    state: u8,
    reserved: u8,
    when: u64,
    title: [u8; TITLE_MAX],
    body: [u8; BODY_MAX],
}

const _: () = assert!(core::mem::size_of::<Raw>() == 192);

extern "C" {
    fn alarm_app_set(a: *const Raw) -> c_int;
    fn alarm_app_cancel(key: *const c_char) -> c_int;
    fn alarm_app_list(out: *mut Raw, max: c_int) -> c_int;
    fn alarm_app_dismiss(key: *const c_char, snooze: c_int) -> c_int;
}

/// When an alarm fires.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Once, at this time (seconds since 1970, UTC). Waits if the clock is not set yet.
    Wall { utc: u64 },
    /// Once, this many seconds from now. Setting the clock does not move it.
    Relative { seconds: u64 },
    /// At `hour:minute` local time on the days in `weekdays` (bit 0 = Sunday ... bit 6 = Saturday);
    /// with `weekdays == 0`, once at the next such time.
    Repeat { weekdays: u8, hour: u8, minute: u8 },
}

/// One alarm of this app. `key` is the app's own name for it: 1 to 31 characters from `a-z`, `0-9`, `-`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Alarm {
    pub key: String,
    pub kind: Kind,
    /// Up to 47 bytes; longer text is cut at a character boundary.
    pub title: String,
    /// Up to 95 bytes.
    pub body: String,
    /// Stay on screen until the user answers (the notification has a Stop button, and a Snooze button when `snooze_min` is not 0).
    pub alert: bool,
    /// With `alert`: minutes that Snooze adds, 1 to 60; 0 = no Snooze.
    pub snooze_min: u8,
}

impl Alarm {
    /// A plain alarm: that key, time and title, an empty body, no alert.
    pub fn new(key: &str, kind: Kind, title: &str) -> Alarm {
        Alarm { key: key.into(), kind, title: title.into(), body: String::new(), alert: false, snooze_min: 0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// Waiting for its time.
    Armed,
    /// Waiting for the clock to be set.
    NoClock,
    /// Ringing now: waiting for Stop or Snooze.
    Ringing,
    /// Snoozed: it rings again at `next_utc`.
    Snoozed,
}

/// An entry as `list` reports it. For a `Relative` alarm, `alarm.kind` holds 0 seconds and `next_utc` the
/// time it fires.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Listed {
    pub alarm: Alarm,
    /// The next fire time (seconds since 1970, UTC), if it is known.
    pub next_utc: Option<u64>,
    pub state: State,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// A field is out of range (key characters, an empty title, a time in the past of 2025, ...).
    Invalid,
    /// No alarm with that key.
    NotFound,
    /// This app already has 16 alarms, or the user 64.
    Full,
    /// The alarm store could not be read or written; nothing was changed.
    Io,
    /// The caller has no app identity.
    NotPermitted,
}

fn check(r: c_int) -> Result<c_int, Error> {
    match r {
        r if r >= 0 => Ok(r),
        -2 => Err(Error::NotFound),
        -22 => Err(Error::Invalid),
        -28 => Err(Error::Full),
        -1 => Err(Error::NotPermitted),
        _ => Err(Error::Io),
    }
}

/// Copy text into a fixed field, cut at a character boundary, always 0-terminated.
fn put(field: &mut [u8], text: &str) {
    let mut n = text.len().min(field.len() - 1);
    while !text.is_char_boundary(n) {
        n -= 1;
    }
    field[..n].copy_from_slice(&text.as_bytes()[..n]);
}

fn get(field: &[u8]) -> String {
    let n = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..n]).into_owned()
}

fn key_field(key: &str) -> Result<[u8; KEY_MAX], Error> {
    if key.is_empty() || key.len() >= KEY_MAX {
        return Err(Error::Invalid);
    }
    let mut f = [0u8; KEY_MAX];
    f[..key.len()].copy_from_slice(key.as_bytes());
    Ok(f)
}

/// Add an alarm, or replace the one with the same key.
pub fn set(a: &Alarm) -> Result<(), Error> {
    let mut raw = Raw { key: key_field(&a.key)?, kind: 0, flags: if a.alert { FLAG_ALERT } else { 0 }, weekdays: 0,
                        snooze_min: a.snooze_min, minute_of_day: 0, state: 0, reserved: 0, when: 0,
                        title: [0; TITLE_MAX], body: [0; BODY_MAX] };
    match a.kind {
        Kind::Wall { utc } => { raw.kind = 1; raw.when = utc; }
        Kind::Relative { seconds } => { raw.kind = 2; raw.when = seconds; }
        Kind::Repeat { weekdays, hour, minute } => {
            if hour > 23 || minute > 59 {
                return Err(Error::Invalid);
            }
            raw.kind = 3;
            raw.weekdays = weekdays;
            raw.minute_of_day = hour as u16 * 60 + minute as u16;
        }
    }
    put(&mut raw.title, &a.title);
    put(&mut raw.body, &a.body);
    check(unsafe { alarm_app_set(&raw) }).map(|_| ())
}

/// Remove an alarm.
pub fn cancel(key: &str) -> Result<(), Error> {
    let k = key_field(key)?;
    check(unsafe { alarm_app_cancel(k.as_ptr() as *const c_char) }).map(|_| ())
}

/// This app's alarms, the earliest first.
pub fn list() -> Result<Vec<Listed>, Error> {
    let empty = Raw { key: [0; KEY_MAX], kind: 0, flags: 0, weekdays: 0, snooze_min: 0, minute_of_day: 0, state: 0,
                      reserved: 0, when: 0, title: [0; TITLE_MAX], body: [0; BODY_MAX] };
    let mut raw = alloc::vec![empty; PER_APP];
    let n = check(unsafe { alarm_app_list(raw.as_mut_ptr(), PER_APP as c_int) })? as usize;
    Ok(raw[..n.min(PER_APP)].iter().map(|r| Listed {
        alarm: Alarm {
            key: get(&r.key),
            kind: match r.kind {
                1 => Kind::Wall { utc: r.when },
                3 => Kind::Repeat { weekdays: r.weekdays, hour: (r.minute_of_day / 60) as u8, minute: (r.minute_of_day % 60) as u8 },
                _ => Kind::Relative { seconds: 0 },
            },
            title: get(&r.title),
            body: get(&r.body),
            alert: r.flags & FLAG_ALERT != 0,
            snooze_min: r.snooze_min,
        },
        next_utc: if r.when != 0 { Some(r.when) } else { None },
        state: match r.state { 2 => State::NoClock, 3 => State::Ringing, 4 => State::Snoozed, _ => State::Armed },
    }).collect())
}

/// Stop (`snooze == false`) or snooze a ringing alarm, for an app that shows it in its own window.
pub fn dismiss(key: &str, snooze: bool) -> Result<(), Error> {
    let k = key_field(key)?;
    check(unsafe { alarm_app_dismiss(k.as_ptr() as *const c_char, snooze as c_int) }).map(|_| ())
}
