//! What the mouse and the extra keys do in a multi-line editor that allows several carets
//! (`Editor::allow_carets`): Alt+click, column and word-wise drags, dragging the selected text, and the
//! commands that add carets or act on whole lines. Other text areas only get the triple click from here.
//! The editing itself is in `textmodel::multi`.

use super::*;
use crate::editor::{multi, LineCommand};

/// A press that moves less than this far is a click, not a drag.
const DRAG_SLOP: i32 = 4;
/// A second press this long after a double click, or less, makes a triple click (`mouse.double_click_ms`).
const TRIPLE_MS_DEF: i32 = 450;
/// How far from the double click the third press may be.
const TRIPLE_SLOP: i32 = 6;
/// The view scrolls by a line this often while a drag is held above or below it.
const SCROLL_EVERY_MS: u32 = 40;

/// Did a press at `from` become a drag, with the pointer now at `to`?
pub(super) fn is_drag(from: (i32, i32), to: (i32, i32)) -> bool {
    (to.0 - from.0).abs() >= DRAG_SLOP || (to.1 - from.1).abs() >= DRAG_SLOP
}

/// What a drag in a text area does.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    /// Select by characters.
    Chars,
    /// Select by words, or by lines, from the unit that was pressed.
    Words(usize, usize),
    Lines(usize, usize),
    /// A column, from this (row, column).
    Column(usize, usize),
    /// The selected text `a..b` is on its way elsewhere.
    Text(usize, usize),
}

pub(super) struct TextDrag {
    id: u32,
    kind: Drag,
    from: (i32, i32),
    /// The pointer has left the place of the press.
    moved: bool,
    scrolled_at: u32,
}

/// Where the pointer is in the text.
pub(super) struct Spot {
    /// The nearest byte offset.
    pub pos: usize,
    /// The row under the pointer and the column in characters, which may lie past the row's end.
    pub row: usize,
    pub col: usize,
    /// Over the line numbers.
    pub gutter: bool,
}

/// Does this key leave the text as it is: moving, selecting, adding carets and copying?
fn only_looks(k: Key) -> bool {
    let (ctrl, shift, alt) = (k.ctrl(), k.shift(), k.alt());
    match k.code {
        key::LEFT | key::RIGHT | key::UP | key::DOWN | key::HOME | key::END | key::PGUP | key::PGDN => ctrl || !alt,
        key::ESC => true,
        // Ctrl+Shift+D duplicates a line
        code => ctrl && !alt && matches!((char::from_u32(code), shift), (Some('a' | 'c' | 'l'), _) | (Some('d'), false)),
    }
}

/// A line with its line break, from any position in it.
fn whole_line(text: &str, pos: usize) -> (usize, usize) {
    let end = editor::line_end(text, pos);
    (editor::line_start(text, pos), (end + 1).min(text.len()))
}

/// The selection from the unit `origin` to the unit `now`, whichever way round they are.
fn span_units(origin: (usize, usize), now: (usize, usize)) -> Cursor {
    if now.0 < origin.0 {
        Cursor { pos: now.0, anchor: Some(origin.1) }
    } else {
        Cursor { pos: now.1.max(origin.1), anchor: Some(origin.0) }
    }
}

impl Ui {
    /// A primary button went down (`double`: the second press of a double click). Is this the third?
    pub(super) fn note_click(&mut self, double: bool) {
        let now = sys::now_ms();
        let near = |a: i32, b: i32| (a - b).abs() < TRIPLE_SLOP;
        self.triple = !double
            && self.double_at.take().is_some_and(|(x, y, at)| {
                let limit = crate::settings::get_int("mouse.double_click_ms", TRIPLE_MS_DEF).max(0) as u32;
                near(x, self.mouse.0) && near(y, self.mouse.1) && now.wrapping_sub(at) <= limit
            });
        if double {
            self.double_at = Some((self.mouse.0, self.mouse.1, now));
        }
    }

    /// A press in an editor that allows carets.
    pub(super) fn text_press(&mut self, id: u32, ed: &mut Editor, at: &Spot) {
        let (shift, alt) = (self.press_mods & MOD_SHIFT != 0, self.press_mods & MOD_ALT != 0);
        ed.hist.seal();
        let p = at.pos;
        let kind = if at.gutter {
            let line = whole_line(&ed.text, p);
            ed.single_caret();
            let from = match (shift, ed.cursor.anchor) {
                (true, Some(anchor)) => whole_line(&ed.text, anchor),
                _ => line,
            };
            ed.cursor = span_units(from, line);
            Some(Drag::Lines(from.0, from.1))
        } else if shift && alt {
            ed.single_caret();
            ed.cursor = Cursor::at(p);
            Some(Drag::Column(at.row, at.col))
        } else if alt {
            multi::toggle_at(&mut ed.cursor, &mut ed.extra, p).then(|| {
                ed.cursor.anchor = Some(p);
                Drag::Chars
            })
        } else if self.triple {
            let line = whole_line(&ed.text, p);
            ed.single_caret();
            ed.cursor = span_units(line, line);
            Some(Drag::Lines(line.0, line.1))
        } else if self.double {
            let (a, b) = editor::word_at(&ed.text, p);
            ed.single_caret();
            ed.cursor = Cursor { pos: b, anchor: Some(a) };
            Some(Drag::Words(a, b))
        } else if shift {
            ed.single_caret();
            ed.cursor.go(p, true);
            Some(Drag::Chars)
        } else {
            ed.single_caret();
            match ed.cursor.selection() {
                Some((a, b)) if p >= a && p < b && !ed.read_only => Some(Drag::Text(a, b)),
                _ => {
                    ed.cursor = Cursor { pos: p, anchor: Some(p) };
                    Some(Drag::Chars)
                }
            }
        };
        self.text_drag = kind.map(|kind| TextDrag { id, kind, from: self.mouse, moved: false, scrolled_at: sys::now_ms() });
    }

    /// The drag goes on or ends. True when dropped text changed the document.
    pub(super) fn text_dragging(&mut self, id: u32, ed: &mut Editor, at: &Spot, view: &Rect, line_h: i32, rows: impl Fn(&Editor, usize) -> (usize, usize)) -> bool {
        let Some(mut drag) = self.text_drag.take() else { return false };
        if drag.id != id {
            self.text_drag = Some(drag);
            return false;
        }
        if self.widget_key().is_some_and(|k| k.code == key::ESC) {
            return false; // given up: nothing is moved
        }
        let (mx, my) = self.mouse;
        drag.moved |= is_drag(drag.from, (mx, my));
        if !self.mouse_down {
            // without a release (the window lost the focus) the drag is dropped where it began
            let mut changed = false;
            if let Drag::Text(a, b) = drag.kind {
                if self.released && !drag.moved {
                    ed.cursor = Cursor::at(at.pos);
                } else if self.released && view.contains(mx, my) {
                    let copy = self.release_mods & MOD_CTRL != 0;
                    changed = multi::drop_text(&mut ed.text, &mut ed.cursor, &mut ed.extra, &mut ed.hist, (a, b), at.pos, copy);
                    ed.reveal = true;
                }
            }
            multi::merge(&mut ed.cursor, &mut ed.extra);
            return changed;
        }
        // held above or below the view, the text scrolls under the pointer
        if drag.moved && (my < view.y || my >= view.y + view.h) {
            let now = sys::now_ms();
            if now.wrapping_sub(drag.scrolled_at) >= SCROLL_EVERY_MS {
                drag.scrolled_at = now;
                ed.scroll_y = (ed.scroll_y + if my < view.y { -line_h } else { line_h }).max(0);
            }
            self.request_frame_in(SCROLL_EVERY_MS);
        }
        match drag.kind {
            Drag::Chars if drag.moved => ed.cursor.pos = at.pos,
            Drag::Words(a, b) if drag.moved => ed.cursor = span_units((a, b), editor::word_at(&ed.text, at.pos)),
            Drag::Lines(a, b) if drag.moved => ed.cursor = span_units((a, b), whole_line(&ed.text, at.pos)),
            Drag::Column(row, col) if drag.moved => {
                let (mut c, mut extra) = (ed.cursor, core::mem::take(&mut ed.extra));
                multi::column_select(&ed.text, |i| rows(ed, i), (row, col), (at.row, at.col), &mut c, &mut extra);
                (ed.cursor, ed.extra) = (c, extra);
            }
            _ => {}
        }
        self.text_drag = Some(drag);
        false
    }

    /// Is selected text being dragged in this widget? Then a caret shows where it would land.
    pub(super) fn dragging_text(&self, id: u32) -> bool {
        self.text_drag.as_ref().is_some_and(|d| d.id == id && d.moved && matches!(d.kind, Drag::Text(..)))
    }

    /// A key in a multi-line editor: the commands for carets and lines, then the editing keys for one caret or
    /// for all of them.
    pub(super) fn area_key(&mut self, ed: &mut Editor, k: Key, opts: Opts) -> Outcome {
        if ed.read_only && !only_looks(k) {
            return Outcome::Ignored;
        }
        if !ed.carets_allowed() {
            return editor::handle_key(&mut ed.text, &mut ed.cursor, &mut ed.hist, k, opts, &mut SystemClipboard);
        }
        let (ctrl, shift, alt) = (k.ctrl(), k.shift(), k.alt());
        let letter = char::from_u32(k.code).unwrap_or('\0');
        let selected = ed.has_selection() || ed.extra.iter().any(|c| c.selection().is_some());
        let line = |ed: &mut Editor, command| match ed.line_command(command) {
            true => Outcome::Changed,
            false => Outcome::Moved,
        };
        match k.code {
            key::ESC if ed.single_caret() => Outcome::Moved,
            key::UP | key::DOWN if ctrl && alt => {
                ed.add_caret_vertical(k.code == key::DOWN);
                Outcome::Moved
            }
            key::UP if alt && !ctrl && !shift => line(ed, LineCommand::MoveUp),
            key::DOWN if alt && !ctrl && !shift => line(ed, LineCommand::MoveDown),
            key::TAB if !ctrl && !alt && selected => line(ed, if shift { LineCommand::Unindent } else { LineCommand::Indent }),
            _ if ctrl && !alt && letter == 'd' && !shift => {
                ed.add_next_match();
                Outcome::Moved
            }
            _ if ctrl && !alt && letter == 'd' => line(ed, LineCommand::Duplicate),
            _ if ctrl && !alt && letter == 'k' && shift => line(ed, LineCommand::Delete),
            _ if ctrl && !alt && letter == 'l' && shift => {
                ed.select_all_matches();
                Outcome::Moved
            }
            _ if ctrl && !alt && letter == '/' => match ed.toggle_comment() {
                true => Outcome::Changed,
                false => Outcome::Moved,
            },
            _ if ctrl && !alt && letter == 'u' && !shift => {
                ed.undo_caret();
                Outcome::Moved
            }
            _ if ed.extra.is_empty() => {
                let out = editor::handle_key(&mut ed.text, &mut ed.cursor, &mut ed.hist, k, opts, &mut SystemClipboard);
                // an undo may have brought several carets back
                ed.restore_carets(false);
                out
            }
            _ => {
                let out = multi::handle_key_all(&mut ed.text, &mut ed.cursor, &mut ed.extra, &mut ed.hist, k, opts, &mut SystemClipboard);
                ed.restore_carets(false);
                out
            }
        }
    }
}
