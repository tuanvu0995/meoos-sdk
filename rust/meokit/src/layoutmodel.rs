//! The arithmetic of the flex and grid layouts (`ui/layout.rs`): how a length is divided into tracks. Pure
//! logic in pixels, tested on the host by `tools/test-input.sh`.

use alloc::vec::Vec;

/// The size of one track: a column of a row or grid, or a row of a column.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Size {
    /// So many pixels.
    Px(i32),
    /// A share of what the fixed tracks and the gaps leave free, by weight.
    Fr(u16),
}

/// Divide `len` pixels into `sizes` with `gap` between them: (offset, length) of every track. The shares use
/// up the free space to the pixel; when there is none they are empty, and fixed tracks keep their size.
pub fn tracks(len: i32, gap: i32, sizes: &[Size]) -> Vec<(i32, i32)> {
    let gaps = gap * (sizes.len() as i32 - 1).max(0);
    let fixed: i32 = sizes.iter().map(|s| if let Size::Px(p) = s { (*p).max(0) } else { 0 }).sum();
    let free = (len - fixed - gaps).max(0) as i64;
    let weights: i64 = sizes.iter().map(|s| if let Size::Fr(w) = s { *w as i64 } else { 0 }).sum();
    let mut out = Vec::with_capacity(sizes.len());
    let (mut at, mut seen) = (0, 0i64);
    for s in sizes {
        let l = match *s {
            Size::Px(p) => p.max(0),
            Size::Fr(w) if weights > 0 => {
                // by the running total, so that rounding never loses a pixel
                let before = free * seen / weights;
                seen += w as i64;
                (free * seen / weights - before) as i32
            }
            Size::Fr(_) => 0,
        };
        out.push((at, l));
        at += l + gap;
    }
    out
}

/// The width of each of `flex` stretching widgets (text inputs) of a row `len` pixels long, whose other widgets
/// take `fixed` pixels, a gap after each included. `None` while the row has not been laid out once.
pub fn flex_share(len: i32, gap: i32, flex: i32, fixed: i32) -> Option<i32> {
    (flex > 0).then(|| (len - fixed - (flex - 1) * gap) / flex)
}

/// What a one-line text field `w` wide shows of its text: the width it draws in, between `pad` pixels at each
/// side with `end_inset` more kept free at the right, and the scroll that keeps the caret in it. `text_w` is the
/// width of the whole text, `caret` of the text left of the caret, `scroll` the one of the frame before.
pub fn field_view(w: i32, pad: i32, end_inset: i32, text_w: i32, caret: i32, scroll: i32) -> (i32, i32) {
    let inner = (w - 2 * pad - end_inset).max(0);
    let scroll = if text_w <= inner { 0 } else { scroll.max(caret - inner + 2).min(caret) };
    (inner, scroll)
}

/// Break `text` into lines of at most `cols` characters: at spaces, and inside a word only when the word
/// alone is longer than a line. A line break in the text is kept. An empty text has no line.
pub fn wrap(text: &str, cols: usize) -> Vec<&str> {
    let cols = cols.max(1);
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut rest = paragraph;
        loop {
            // the end of what fits: the byte after `cols` characters
            let Some((cut, next)) = rest.char_indices().nth(cols).map(|(i, c)| (i, c)) else {
                lines.push(rest);
                break;
            };
            let at = if next == ' ' { cut } else { rest[..cut].rfind(' ').filter(|&i| i > 0).unwrap_or(cut) };
            lines.push(rest[..at].trim_end());
            rest = rest[at..].trim_start();
            if rest.is_empty() {
                break;
            }
        }
    }
    lines
}

/// How many columns at least `min` pixels wide fit into `len` with `gap` between them (at least one).
pub fn columns_of(len: i32, min: i32, gap: i32) -> usize {
    ((len + gap) / (min + gap).max(1)).max(1) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use Size::{Fr, Px};

    #[test]
    fn an_end_inset_keeps_the_caret_of_a_long_text_left_of_it() {
        let (w, pad, inset) = (200, 9, 18);
        let (inner, scroll) = field_view(w, pad, inset, 500, 500, 0);
        assert!(pad + 500 - scroll < w - pad - inset);
        assert_eq!(inner, w - 2 * pad - inset);
        // Home shows the start again, and a text that fits is never scrolled
        assert_eq!(field_view(w, pad, inset, 500, 0, scroll).1, 0);
        assert_eq!(field_view(w, pad, inset, 100, 100, scroll).1, 0);
        // without an inset the text has the whole width between the paddings
        assert_eq!(field_view(w, pad, 0, 500, 500, 0), (182, 320));
    }

    #[test]
    fn shares_split_what_is_left() {
        assert_eq!(tracks(100, 10, &[Px(20), Fr(1), Fr(1)]), [(0, 20), (30, 30), (70, 30)]);
        assert_eq!(tracks(90, 0, &[Fr(1), Fr(2)]), [(0, 30), (30, 60)]);
    }

    #[test]
    fn rounding_loses_no_pixel() {
        for len in 0..200 {
            let t = tracks(len, 0, &[Fr(1), Fr(1), Fr(1)]);
            assert_eq!(t.iter().map(|x| x.1).sum::<i32>(), len);
        }
    }

    #[test]
    fn no_room_empties_the_shares_only() {
        assert_eq!(tracks(10, 4, &[Px(30), Fr(1)]), [(0, 30), (34, 0)]);
        assert_eq!(tracks(10, 4, &[]), []);
        assert_eq!(tracks(10, 0, &[Fr(0)]), [(0, 0)]);
    }

    #[test]
    fn auto_columns() {
        assert_eq!(columns_of(100, 30, 5), 3);
        assert_eq!(columns_of(10, 30, 5), 1);
    }
}
