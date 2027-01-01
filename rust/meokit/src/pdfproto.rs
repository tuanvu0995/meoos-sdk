//! What an app and the PDF render helper (rust/pdfrender) say to each other over the helper's standard input and
//! output. Both sides compile this file; it has no dependency (host test of both: tools/pdfrender-test.py).
//!
//! Every message is `[kind: u8][length of the rest: u32][rest]`, numbers little endian.
//!
//! The app opens one document and then asks for rectangles of its pages, one at a time or several in a row; the
//! helper answers each request in order. A rectangle is given in the pixels of the page at the asked scale, so
//! the helper never holds more than what is shown.

/// Bytes in front of every message.
pub const HEADER: usize = 5;

/// App to helper: `[password length: u16][password][the whole file]`. Once, first.
pub const OPEN: u8 = b'O';
/// App to helper: [`Tile`], 24 bytes.
pub const RENDER: u8 = b'R';
/// Helper to app: `[pages: u32]` then `[width: u32][height: u32]` per page, in hundredths of a point.
pub const OPENED: u8 = b'D';
/// Helper to app: [`Tile`] and then `w * h` pixels, 0x00RRGGBB, row by row.
pub const PIXELS: u8 = b'P';
/// Helper to app: `[reason: u8]`, one of the `FAIL_*`. The helper ends after it.
pub const FAILED: u8 = b'E';

pub const FAIL_DAMAGED: u8 = 1;
pub const FAIL_PASSWORD: u8 = 2;
pub const FAIL_TOO_BIG: u8 = 3;

/// The largest file the helper takes, in bytes.
pub const MAX_FILE: usize = 64 << 20;
/// The most pages of one document.
pub const MAX_PAGES: usize = 4096;
/// The longest side of one asked rectangle, in pixels.
pub const MAX_SIDE: u32 = 2048;

/// A rectangle of a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tile {
    /// From 0.
    pub page: u32,
    /// Pixels per point, in thousandths.
    pub scale: u32,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Tile {
    pub const SIZE: usize = 24;

    pub fn encode(&self) -> [u8; Self::SIZE] {
        let mut out = [0; Self::SIZE];
        for (to, v) in out.chunks_exact_mut(4).zip([self.page, self.scale, self.x, self.y, self.w, self.h]) {
            to.copy_from_slice(&v.to_le_bytes());
        }
        out
    }

    /// `None` when the bytes are short or the rectangle is empty or too large.
    pub fn decode(b: &[u8]) -> Option<Tile> {
        let at = |i: usize| number(b, i * 4);
        let t = Tile { page: at(0)?, scale: at(1)?, x: at(2)?, y: at(3)?, w: at(4)?, h: at(5)? };
        let side = 1..=MAX_SIDE;
        (side.contains(&t.w) && side.contains(&t.h) && t.scale > 0).then_some(t)
    }
}

/// The 32-bit number at `at`.
pub fn number(b: &[u8], at: usize) -> Option<u32> {
    let bytes = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// The header of a message of `len` bytes.
pub fn header(kind: u8, len: usize) -> [u8; HEADER] {
    let n = (len as u32).to_le_bytes();
    [kind, n[0], n[1], n[2], n[3]]
}
