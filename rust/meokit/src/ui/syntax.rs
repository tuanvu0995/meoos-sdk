//! How a text area draws a text that has a language: the colors of a line, the states that are worked out a
//! slice at a time, and the bracket that matches the one at the caret.

use super::*;
use crate::highlight::{matching_bracket, scan_line, Kind, LINE_MAX};

/// Bytes scanned in a frame to reach the lines in view, and beyond them.
const VIEW_BUDGET: usize = 512 << 10;
const IDLE_BUDGET: usize = 256 << 10;
/// The next slice comes this soon after a frame.
const SLICE_MS: u32 = 10;

fn color(kind: Kind) -> Color {
    match kind {
        Kind::Keyword => theme::text_pink(),
        Kind::Function => theme::text_blue(),
        Kind::Type => theme::text_teal(),
        Kind::String => theme::text_green(),
        Kind::Number | Kind::Constant => theme::text_yellow(),
        Kind::Comment => text2(),
    }
}

impl Ui {
    /// Bring the states of the lines up to the byte `shown_to`, and go on with the rest. With `brackets`, the
    /// two brackets to mark: that at the caret and its partner, as byte offsets.
    pub(super) fn follow_syntax(&mut self, ed: &mut Editor, shown_to: usize, brackets: bool) -> Option<[usize; 2]> {
        ed.follow_changes();
        let (language, cache) = ed.syntax.as_mut()?;
        let lines = ed.hist.lines();
        if !lines.describes(&ed.text) {
            return None;
        }
        let text = &ed.text;
        let line = |i: usize| {
            let (a, e) = lines.line(i);
            &text[a..e]
        };
        let count = lines.count();
        let seen = lines.line_of(shown_to.min(text.len()));
        let there = cache.advance(language, count, seen, VIEW_BUDGET, line);
        if !there || !cache.advance(language, count, count, IDLE_BUDGET, line) {
            self.request_frame_in(SLICE_MS);
        }
        if !brackets || ed.cursor.selection().is_some() {
            return None;
        }
        let at = lines.line_of(ed.cursor.pos);
        let pair = matching_bracket(language, cache, count, at, ed.cursor.pos - lines.line(at).0, line)?;
        let offset = |(l, column): (usize, usize)| lines.line(l).0 + column;
        Some([offset(pair.0), offset(pair.1)])
    }

    /// Draw `part`, the piece of a line that starts at byte `from`, in the colors of its language. False when
    /// there is nothing to color it by (yet): the caller draws it plain.
    pub(super) fn draw_colored(&mut self, ed: &Editor, (from, part): (usize, &str), x: i32, y: i32, ink: Color) -> bool {
        let Some((language, cache)) = ed.syntax.as_ref().filter(|_| ed.colors) else { return false };
        let lines = ed.hist.lines();
        if !lines.describes(&ed.text) {
            return false;
        }
        let i = lines.line_of(from);
        let (a, e) = lines.line(i);
        if !cache.knows(i) || e - a > LINE_MAX {
            return false;
        }
        // in the line: what is drawn is `start..end` of it
        let (start, end) = (from - a, from - a + part.len());
        let adv = char_width(Font::Body);
        let (mut done, mut px) = (start, x);
        let surf = &mut self.surf;
        let mut piece = |to: usize, c: Color| {
            if to > done {
                let text = &part[done - start..to - start];
                surf.text(Font::Body, px, y, text, c);
                px += text.chars().count() as i32 * adv;
                done = to;
            }
        };
        scan_line(language, cache.state(i), &ed.text[a..e], |from, to, kind| {
            piece(from.clamp(start, end), ink);
            piece(to.clamp(start, end), color(kind));
        });
        piece(end, ink);
        true
    }
}
