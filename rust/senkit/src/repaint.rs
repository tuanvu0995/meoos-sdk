//! What has to be redrawn: the hash of a frame's drawing commands (is this frame the same as the one on
//! screen?) and the part of a drawn frame that differs from the window's pixels. Pure logic, tested on the
//! host by `tools/test-input.sh`.

/// The hash of a frame with no commands.
pub const EMPTY: u64 = 0xcbf2_9ce4_8422_2325;

/// Fold a value into a frame's hash. The order of the commands counts.
#[inline]
pub fn fold(hash: u64, value: u64) -> u64 {
    (hash ^ value).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23)
}

/// Fold bytes (a text) and their length.
pub fn fold_bytes(mut hash: u64, bytes: &[u8]) -> u64 {
    let mut chunks = bytes.chunks_exact(8);
    for c in &mut chunks {
        hash = fold(hash, u64::from_le_bytes([c[0], c[1], c[2], c[3], c[4], c[5], c[6], c[7]]));
    }
    let tail = chunks.remainder().iter().fold(0u64, |t, b| (t << 8) | *b as u64);
    fold(fold(hash, tail), bytes.len() as u64)
}

/// Two pixels as one number. Not a slice comparison: that is compiled into a call of `memcmp`, which the
/// C library does byte by byte, for every pair of pixels of every frame.
#[inline]
fn pair(row: &[u32], at: usize) -> u64 {
    row[at] as u64 | (row[at + 1] as u64) << 32
}

/// The pixels of a row that differ: `[first, last)`, or `None` when the rows are equal. Both rows have the
/// same length. Two pixels are compared at a time.
pub fn changed_span(new: &[u32], old: &[u32]) -> Option<(usize, usize)> {
    let n = new.len().min(old.len());
    let (new, old) = (&new[..n], &old[..n]);
    let mut first = 0;
    while first + 2 <= n && pair(new, first) == pair(old, first) {
        first += 2;
    }
    while first < n && new[first] == old[first] {
        first += 1;
    }
    if first == n {
        return None;
    }
    let mut last = n;
    while last >= first + 2 && pair(new, last - 2) == pair(old, last - 2) {
        last -= 2;
    }
    while new[last - 1] == old[last - 1] {
        last -= 1;
    }
    Some((first, last))
}

/// A rectangle of changed pixels, `[x0, x1) x [y0, y1)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Damage {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Damage {
    /// The rectangle around `d` and the span `[x0, x1)` of row `y`. The display server keeps one rectangle
    /// per window and frame, so there is no use in keeping more here.
    pub fn add_row(d: Option<Damage>, y: i32, x0: i32, x1: i32) -> Damage {
        match d {
            None => Damage { x0, y0: y, x1, y1: y + 1 },
            Some(d) => Damage { x0: d.x0.min(x0), y0: d.y0.min(y), x1: d.x1.max(x1), y1: d.y1.max(y + 1) },
        }
    }
}

/// One drawing command of a frame: its hash and the rectangle it can touch.
pub type Command = (u64, Damage);

impl Damage {
    pub fn union(d: Option<Damage>, o: Damage) -> Option<Damage> {
        Some(d.map_or(o, |d| Damage { x0: d.x0.min(o.x0), y0: d.y0.min(o.y0), x1: d.x1.max(o.x1), y1: d.y1.max(o.y1) }))
    }
}

/// The rectangle around every command that is in one of the two frames and not in the other: outside it both
/// frames draw the same, provided each paints its whole background first and keeps the order of what
/// overlaps. Both lists must be sorted by hash.
pub fn changed_area(old: &[Command], new: &[Command]) -> Option<Damage> {
    let (mut i, mut j, mut area) = (0, 0, None);
    while i < old.len() || j < new.len() {
        match (old.get(i), new.get(j)) {
            (Some(a), Some(b)) if a.0 == b.0 => (i, j) = (i + 1, j + 1),
            (Some(a), Some(b)) if a.0 < b.0 => (i, area) = (i + 1, Damage::union(area, a.1)),
            (Some(a), None) => (i, area) = (i + 1, Damage::union(area, a.1)),
            (_, Some(b)) => (j, area) = (j + 1, Damage::union(area, b.1)),
            (None, None) => break,
        }
    }
    area
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changed_area_covers_what_left_and_what_came() {
        let r = |x0| Damage { x0, y0: 0, x1: x0 + 10, y1: 10 };
        let old = [(1, r(0)), (2, r(20)), (5, r(100))];
        assert_eq!(changed_area(&old, &old), None);
        assert_eq!(changed_area(&old, &[(1, r(0)), (3, r(40)), (5, r(100))]), Some(Damage { x0: 20, y0: 0, x1: 50, y1: 10 }));
        assert_eq!(changed_area(&old, &old[..2]), Some(r(100)));
        // the same command twice counts twice
        assert_eq!(changed_area(&[(1, r(0))], &[(1, r(0)), (1, r(0))]), Some(r(0)));
    }

    #[test]
    fn equal_rows_have_no_span() {
        assert_eq!(changed_span(&[1, 2, 3, 4, 5], &[1, 2, 3, 4, 5]), None);
        assert_eq!(changed_span(&[], &[]), None);
    }

    #[test]
    fn span_is_exact_for_every_pair_of_changed_pixels() {
        for n in 1..9 {
            for a in 0..n {
                for b in a..n {
                    let old = [0u32; 9];
                    let mut new = old;
                    new[a] = 1;
                    new[b] = 1;
                    assert_eq!(changed_span(&new[..n], &old[..n]), Some((a, b + 1)), "n={n} a={a} b={b}");
                }
            }
        }
    }

    #[test]
    fn rows_join_into_one_rectangle() {
        let d = Damage::add_row(None, 4, 10, 20);
        let d = Damage::add_row(Some(d), 9, 2, 5);
        assert_eq!(d, Damage { x0: 2, y0: 4, x1: 20, y1: 10 });
    }

    #[test]
    fn hash_depends_on_order_and_on_text_length() {
        assert_ne!(fold(fold(EMPTY, 1), 2), fold(fold(EMPTY, 2), 1));
        assert_ne!(fold_bytes(EMPTY, b""), fold_bytes(EMPTY, b"\0"));
        assert_ne!(fold_bytes(EMPTY, b"12345678a"), fold_bytes(EMPTY, b"12345678b"));
    }
}
