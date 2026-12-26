//! Waiting for several things at once: pipes of a child, an event counter, the windows of this program, any
//! other descriptor (ppoll, docs/apps.md "Waiting for several things").
//!
//! ```ignore
//! let windows = WindowEvents::new()?;
//! let mut poll = Poll::new();
//! let win = poll.add(&windows, IN);
//! let pipe = poll.add(child.stdout.as_ref().unwrap(), IN);
//! loop {
//!     poll.wait(None)?;                    // sleeps until one of them has something
//!     if poll.ready(win) != 0 { /* take window events with a timeout of 0 until there is none */ }
//!     if poll.ready(pipe) != 0 { /* read once; 0 bytes: the child closed its end */ }
//! }
//! ```

use alloc::vec::Vec;
use core::ffi::{c_int, c_uint, c_void};

use crate::process::{Error, Result};

pub const IN: u16 = 1;
pub const OUT: u16 = 4;
/// Reported without being asked for, as is `HUP`.
pub const ERR: u16 = 8;
/// The other end is gone.
pub const HUP: u16 = 16;

const NONBLOCK: c_int = 0o4000;
const EAGAIN: i32 = 11;

/// struct c3_pollfd (user/include/c3os.h)
#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

extern "C" {
    fn c3_poll(fds: *mut PollFd, n: c_uint, timeout_ms: c_int) -> c_int;
    fn c3_eventfd(initial: c_uint, flags: c_int) -> c_int;
    fn win_event_fd() -> c_int;
    fn win_events_buffered() -> c_int;
    fn vfs_read(fd: c_int, buf: *mut c_void, n: u32) -> c_int;
    fn vfs_write(fd: c_int, buf: *const c_void, n: u32) -> c_int;
    fn vfs_close(fd: c_int) -> c_int;
}

/// Anything a `Poll` can wait for.
pub trait Pollable {
    fn poll_fd(&self) -> c_int;
    /// True when there is something already that the descriptor does not show (window events held by the library).
    fn holds_data(&self) -> bool {
        false
    }
}

struct Entry<'a> {
    source: &'a dyn Pollable,
}

/// A set of things to wait for. At most 32 (one program's descriptors).
#[derive(Default)]
pub struct Poll<'a> {
    fds: Vec<PollFd>,
    sources: Vec<Entry<'a>>,
}

impl<'a> Poll<'a> {
    pub fn new() -> Poll<'a> {
        Poll { fds: Vec::new(), sources: Vec::new() }
    }

    /// Wait for `events` (`IN`, `OUT`) of this one; the number to give to `ready`.
    pub fn add(&mut self, source: &'a dyn Pollable, events: u16) -> usize {
        self.fds.push(PollFd { fd: source.poll_fd(), events: events as i16, revents: 0 });
        self.sources.push(Entry { source });
        self.fds.len() - 1
    }

    /// Sleep until something is ready, or for `timeout_ms` (None: no limit). How many entries are ready; 0: the
    /// time is up.
    pub fn wait(&mut self, timeout_ms: Option<u32>) -> Result<usize> {
        let held = self.sources.iter().any(|e| e.source.holds_data());
        let timeout = if held { 0 } else { timeout_ms.map_or(-1, |ms| ms.min(i32::MAX as u32) as c_int) };
        let r = unsafe { c3_poll(self.fds.as_mut_ptr(), self.fds.len() as c_uint, timeout) };
        if r < 0 {
            return Err(Error::from_errno(-r));
        }
        let mut n = r as usize;
        for (f, e) in self.fds.iter_mut().zip(&self.sources) {
            if e.source.holds_data() {
                n += usize::from(f.revents == 0);
                f.revents |= IN as i16;
            }
        }
        Ok(n)
    }

    /// What entry `i` was ready for at the last `wait`: 0 or `IN`, `OUT`, `ERR`, `HUP` together.
    pub fn ready(&self, i: usize) -> u16 {
        self.fds.get(i).map_or(0, |f| f.revents as u16)
    }
}

/// Readable while a window of this program has an event. Then take the events with a timeout of 0 until there
/// is none.
pub struct WindowEvents(c_int);

impl WindowEvents {
    pub fn new() -> Result<WindowEvents> {
        let fd = unsafe { win_event_fd() };
        if fd < 0 {
            return Err(Error::from_errno(24)); // EMFILE: the only way it fails
        }
        Ok(WindowEvents(fd))
    }
}

impl Pollable for WindowEvents {
    fn poll_fd(&self) -> c_int {
        self.0
    }
    fn holds_data(&self) -> bool {
        unsafe { win_events_buffered() != 0 }
    }
}

impl Drop for WindowEvents {
    fn drop(&mut self) {
        unsafe { vfs_close(self.0) };
    }
}

/// A counter to wake a `Poll` with (eventfd).
pub struct Event(c_int);

impl Event {
    pub fn new() -> Result<Event> {
        let fd = unsafe { c3_eventfd(0, NONBLOCK) };
        if fd < 0 {
            return Err(Error::from_errno(-fd));
        }
        Ok(Event(fd))
    }

    /// Add `n` to the counter: a `Poll` waiting for `IN` wakes.
    pub fn signal(&self, n: u64) -> Result<()> {
        let r = unsafe { vfs_write(self.0, &n as *const u64 as *const c_void, 8) };
        if r < 0 {
            return Err(Error::from_errno(-r));
        }
        Ok(())
    }

    /// The count since the last call, which starts again from 0.
    pub fn take(&self) -> Result<u64> {
        let mut n = 0u64;
        match unsafe { vfs_read(self.0, &mut n as *mut u64 as *mut c_void, 8) } {
            8 => Ok(n),
            r if r == -EAGAIN => Ok(0),
            r => Err(Error::from_errno(-r)),
        }
    }
}

impl Pollable for Event {
    fn poll_fd(&self) -> c_int {
        self.0
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe { vfs_close(self.0) };
    }
}
