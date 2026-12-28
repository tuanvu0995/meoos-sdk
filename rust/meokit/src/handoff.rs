//! Hand a piece of data or a file to another app (include/handoff.h, docs/handoff.md).
//!
//! ```ignore
//! // the sender, on a click:
//! handoff::send(Verb::Add, "text/calendar", None, Payload::Data(&ics))?;
//! // the receiver, at start and on `win::EV_HANDOFF`:
//! while let Ok(item) = handoff::take() { /* item.verb, item.mime, item.source, item.content */ }
//! ```

use crate::fs::File;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};

pub const DATA_MAX: usize = 1 << 20;
const TYPE_MAX: usize = 64;
const APP_MAX: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Verb {
    /// Show it: the receiver opens or previews it.
    Open = 1,
    /// Take it in: the receiver offers to add it to its own data.
    Add = 2,
}

/// What is sent.
pub enum Payload<'a> {
    /// 1 to `DATA_MAX` bytes.
    Data(&'a [u8]),
    /// A regular file open for reading only.
    File(&'a File),
}

/// What arrived.
pub enum Content {
    Data(Vec<u8>),
    /// Open for reading only, at its start. The receiver learns no path.
    File(File),
}

pub struct Item {
    pub verb: Verb,
    /// The MIME type the sender named.
    pub mime: String,
    /// App id of the sender, as the kernel knows it.
    pub source: String,
    pub content: Content,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// Not right now: no real click or key press in a focused window of this app, a locked screen, or a
    /// restricted process.
    Refused,
    /// A bad type, id or descriptor.
    Invalid,
    /// More than `DATA_MAX` bytes.
    TooLarge,
    /// `send`: no app takes this verb and type. `take`: nothing waits.
    Nothing,
    /// An item already waits for that app, or a question is on the screen.
    Busy,
    /// Another error number of the system.
    Other(i32),
}

#[repr(C)]
struct Desc {
    size: u32,
    verb: u32,
    mime: *const c_char,
    target: *const c_char,
    data: *const c_void,
    bytes: u32,
    fd: i32,
}

#[repr(C)]
struct RawItem {
    size: u32,
    verb: u32,
    mime: [u8; TYPE_MAX],
    source: [u8; APP_MAX],
    bytes: u32,
    fd: i32,
}

extern "C" {
    fn handoff_send(h: *const Desc) -> c_int;
    fn handoff_take(out: *mut RawItem, data: *mut c_void, max: u32) -> c_int;
}

fn error(code: c_int) -> Error {
    match -code {
        1 | 13 => Error::Refused,
        9 | 22 => Error::Invalid,
        7 => Error::TooLarge,
        2 => Error::Nothing,
        16 => Error::Busy,
        other => Error::Other(other),
    }
}

fn z(s: &str) -> Result<Vec<u8>, Error> {
    if s.bytes().any(|b| b == 0) {
        return Err(Error::Invalid);
    }
    let mut v = Vec::from(s.as_bytes());
    v.push(0);
    Ok(v)
}

fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// Send to the app that takes `mime` for `verb`, or to `target` (an app id). Call it from the handling of a
/// click or key press. `Ok`: the system has taken the item over; the user may still cancel.
pub fn send(verb: Verb, mime: &str, target: Option<&str>, payload: Payload) -> Result<(), Error> {
    let mime = z(mime)?;
    let target = match target {
        Some(t) => Some(z(t)?),
        None => None,
    };
    let (data, bytes, fd) = match payload {
        Payload::Data(d) if d.len() > DATA_MAX => return Err(Error::TooLarge),
        Payload::Data(d) => (d.as_ptr() as *const c_void, d.len() as u32, -1),
        Payload::File(f) => (core::ptr::null(), 0, f.raw()),
    };
    let desc = Desc {
        size: core::mem::size_of::<Desc>() as u32,
        verb: verb as u32,
        mime: mime.as_ptr() as *const c_char,
        target: target.as_ref().map_or(core::ptr::null(), |t| t.as_ptr() as *const c_char),
        data,
        bytes,
        fd,
    };
    match unsafe { handoff_send(&desc) } {
        0 => Ok(()),
        code => Err(error(code)),
    }
}

/// The item that waits for this app, once. `Err(Error::Nothing)` when there is none.
pub fn take() -> Result<Item, Error> {
    let mut raw = RawItem {
        size: core::mem::size_of::<RawItem>() as u32,
        verb: 0,
        mime: [0; TYPE_MAX],
        source: [0; APP_MAX],
        bytes: 0,
        fd: -1,
    };
    // First without room: a descriptor needs none, and data says how much it needs.
    let mut data: Vec<u8> = Vec::new();
    let mut code = unsafe { handoff_take(&mut raw, data.as_mut_ptr() as *mut c_void, 0) };
    if code == -34 && raw.bytes as usize <= DATA_MAX {
        data = alloc::vec![0; raw.bytes as usize];
        code = unsafe { handoff_take(&mut raw, data.as_mut_ptr() as *mut c_void, raw.bytes) };
    }
    if code != 0 {
        return Err(error(code));
    }
    let content = match File::from_fd(raw.fd) {
        Some(f) => Content::File(f),
        None => {
            data.truncate(raw.bytes as usize);
            Content::Data(data)
        }
    };
    let verb = if raw.verb == Verb::Add as u32 { Verb::Add } else { Verb::Open };
    Ok(Item { verb, mime: text(&raw.mime), source: text(&raw.source), content })
}
