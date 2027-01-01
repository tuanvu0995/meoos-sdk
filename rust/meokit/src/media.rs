//! What plays (include/media.h, docs/media-controls.md): a player publishes its song, and Quick controls, the lock
//! screen and the media keys send play/pause, previous and next back. Only system apps may publish.
//!
//! ```ignore
//! let mut entry = media::Entry::new();
//! entry.publish("Lantern Street", "The Lanterns", true, None);    // again when the song or the state changes
//! while let Some(button) = entry.wait(0) { /* act */ }            // every frame; a window is woken for it
//! ```

use alloc::boxed::Box;
use core::ffi::c_int;

/// What a kernel without these calls answers.
const ENOSYS: c_int = 38;
/// Longest title and artist, in bytes, the terminating 0 included.
const TEXT_MAX: usize = 96;
/// The cover is a square of this many pixels.
pub const COVER: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
}

/// `struct media_info` of include/media.h.
#[repr(C)]
struct Info {
    size: u32,
    state: u8,
    buttons: u8,
    has_cover: u8,
    reserved: u8,
    title: [u8; TEXT_MAX],
    artist: [u8; TEXT_MAX],
    cover: [u32; COVER * COVER],
}

extern "C" {
    fn media_publish(info: *const Info) -> c_int;
    fn media_wait(button: *mut u32, timeout_ms: u32) -> c_int;
}

/// This program's entry. It goes when the program ends.
pub struct Entry {
    info: Box<Info>,
    there: bool,
    /// The kernel has no "what plays" (an app updated on its own can be newer than the kernel).
    missing: bool,
}

/// As much of `text` as fits, cut between characters.
fn put(field: &mut [u8; TEXT_MAX], text: &str) {
    let mut n = text.len().min(TEXT_MAX - 1);
    while !text.is_char_boundary(n) {
        n -= 1;
    }
    field.fill(0);
    field[..n].copy_from_slice(&text.as_bytes()[..n]);
}

impl Entry {
    pub fn new() -> Entry {
        let info = Info {
            size: core::mem::size_of::<Info>() as u32,
            state: 0,
            buttons: 7,
            has_cover: 0,
            reserved: 0,
            title: [0; TEXT_MAX],
            artist: [0; TEXT_MAX],
            cover: [0; COVER * COVER],
        };
        Entry { info: Box::new(info), there: false, missing: false }
    }

    /// False once the kernel has said that it has no "what plays": there is nothing to publish to.
    pub fn is_supported(&self) -> bool {
        !self.missing
    }

    /// `cover`: `COVER` x `COVER` pixels (0x00RRGGBB). False when the system did not take it.
    pub fn publish(&mut self, title: &str, artist: &str, playing: bool, cover: Option<&[u32]>) -> bool {
        // asked once only: the kernel writes a line into its log for each unknown call
        if self.missing {
            return false;
        }
        put(&mut self.info.title, title);
        put(&mut self.info.artist, artist);
        self.info.state = if playing { 1 } else { 2 };
        let cover = cover.filter(|c| c.len() == COVER * COVER);
        self.info.has_cover = u8::from(cover.is_some());
        match cover {
            Some(c) => self.info.cover.copy_from_slice(c),
            None => self.info.cover.fill(0),
        }
        // SAFETY: the structure is the one the kernel reads, and lives for the call
        let result = unsafe { media_publish(&*self.info) };
        self.missing = result == -ENOSYS;
        let ok = result == 0;
        self.there |= ok;
        ok
    }

    pub fn remove(&mut self) {
        if core::mem::take(&mut self.there) {
            self.info.state = 0;
            // SAFETY: as above
            unsafe { media_publish(&*self.info) };
        }
    }

    pub fn is_published(&self) -> bool {
        self.there
    }

    /// The next command; waits at most `timeout_ms` for one (0 only looks). Without an entry it returns at once.
    pub fn wait(&mut self, timeout_ms: u32) -> Option<Button> {
        if !self.there {
            return None;
        }
        let mut button = 0u32;
        // SAFETY: the kernel writes one u32
        if unsafe { media_wait(&mut button, timeout_ms) } != 1 {
            return None;
        }
        match button {
            1 => Some(Button::Previous),
            2 => Some(Button::PlayPause),
            4 => Some(Button::Next),
            _ => None,
        }
    }
}

impl Default for Entry {
    fn default() -> Entry {
        Entry::new()
    }
}
