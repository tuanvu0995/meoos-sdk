//! What the text widgets need on top of the editing model (`textmodel`): pixel positions, vertical
//! movement, the system clipboard, and `Editor`, the multi-line buffer behind `Ui::text_area`.

use core::sync::atomic::{AtomicUsize, Ordering};
use alloc::string::String;
use crate::gfx::{char_width, Color, Font};
use crate::sys;
use crate::theme::RADIUS_NONE;
pub use crate::textmodel::*;

/// The length of the last text the system clipboard refused, 0 when it was read or none was.
static REFUSED: AtomicUsize = AtomicUsize::new(0);

/// The length of a text that Copy or Cut could not put on the clipboard since the last call (nothing was
/// removed): for an app to say so.
pub fn take_copy_refused() -> Option<usize> {
    Some(REFUSED.swap(0, Ordering::Relaxed)).filter(|&n| n > 0)
}

/// The system clipboard, for `textmodel::handle_key`.
pub struct SystemClipboard;

impl Clipboard for SystemClipboard {
    fn get(&mut self) -> Option<String> {
        sys::clipboard_text()
    }
    fn set(&mut self, text: &str) -> bool {
        let taken = sys::clipboard_set(text);
        if !taken {
            REFUSED.store(text.len(), Ordering::Relaxed);
        }
        taken
    }
    fn set_secret(&mut self, text: &str, ttl_ms: u32) -> bool {
        sys::clipboard_set_secret(text, ttl_ms).is_ok()
    }
}

/// Byte offset in `line` whose left edge is closest to pixel column `x` (the font is fixed-width).
pub fn index_at_x(line: &str, font: Font, x: i32) -> usize {
    if x <= 0 {
        return 0;
    }
    let adv = char_width(font);
    let n = ((x - adv / 2 + adv - 1) / adv) as usize;
    line.char_indices().nth(n).map(|(i, _)| i).unwrap_or(line.len())
}

/// Move up or down by `lines`, keeping the pixel column `want_x`.
pub fn vertical(s: &str, c: &mut Cursor, lines: i32, want_x: i32, font: Font, select: bool) {
    let mut ls = line_start(s, c.pos);
    let mut n = lines;
    while n < 0 && ls > 0 {
        ls = line_start(s, ls - 1);
        n += 1;
    }
    while n > 0 {
        let le = line_end(s, ls);
        if le >= s.len() {
            break;
        }
        ls = le + 1;
        n -= 1;
    }
    let le = line_end(s, ls);
    let p = ls + index_at_x(&s[ls..le], font, want_x);
    c.go(p, select);
}

/// The text and editing state of `Ui::text_area`. `dirty` is set when the user changes the text; clear it yourself
/// after saving.
///
/// SDK: stable
pub struct Editor {
    pub text: String,
    /// SDK: hidden
    pub cursor: Cursor,
    pub dirty: bool,
    /// SDK: hidden
    ///
    /// Show the line number gutter.
    pub line_numbers: bool,
    /// SDK: hidden
    ///
    /// Corner radius of the text area (`theme::RADIUS`). Other than `theme::RADIUS_NONE` it also gives the
    /// area its own frame in a window without margins.
    pub radius: i32,
    /// SDK: hidden
    ///
    /// Break long lines at the edge of the view instead of scrolling sideways. The gutter is not shown then.
    pub wrap: bool,
    /// SDK: hidden
    ///
    /// Colors of the paper and of the text on it, for a view that is not the theme's (a sticky note).
    pub paper: Option<(Color, Color)>,
    /// SDK: hidden
    ///
    /// Room left of the text and above its first line, for a view a design places by itself; `None` for the
    /// toolkit's own.
    pub pad: Option<(i32, i32)>,
    /// SDK: hidden
    ///
    /// Draw the first line in the bold face (a note's title).
    pub bold_first: bool,
    /// SDK: hidden
    ///
    /// Words to mark wherever they occur, without regard to case (what was searched for).
    pub mark: Option<String>,
    pub(crate) scroll_y: i32,
    pub(crate) scroll_x: i32,
    pub(crate) want_x: i32,
    pub(crate) reveal: bool,
    pub(crate) hist: History,
    /// A secret editor that draws asterisks (`set_masked`).
    masked: bool,
}

impl Editor {
    /// An empty editor.
    ///
    /// SDK: stable
    pub fn new() -> Editor {
        Editor { text: String::new(), cursor: Cursor::at(0), dirty: false, line_numbers: true, wrap: false, paper: None, pad: None, bold_first: false, mark: None, radius: RADIUS_NONE, scroll_y: 0, scroll_x: 0, want_x: 0, reveal: false, hist: History::default(), masked: false }
    }
    /// An editor that starts with this text.
    ///
    /// SDK: stable
    pub fn with_text(t: &str) -> Editor {
        let mut e = Editor::new();
        e.text = String::from(t);
        e
    }
    /// Replaces the text.
    ///
    /// SDK: stable
    pub fn set_text(&mut self, t: &str) {
        assign(&mut self.text, &self.hist, t); // a secret editor wipes the old text and keeps its buffer
        self.cursor = Cursor::at(0);
        self.scroll_y = 0;
        self.scroll_x = 0;
        self.dirty = false;
        self.hist.clear();
    }
    /// `set_text` for a text the caller owns.
    /// The text itself is taken, not copied (but a secret editor keeps its own buffer).
    pub fn set_string(&mut self, t: String) {
        if self.hist.is_secret() {
            let mut t = t;
            self.set_text(&t);
            return wipe_password(&mut t); // no copy stays behind
        }
        self.text = t;
        self.cursor = Cursor::at(0);
        self.scroll_y = 0;
        self.scroll_x = 0;
        self.dirty = false;
        self.hist.clear();
    }
    /// Index the lines now; false when there is no memory for the index.
    pub fn index_lines(&mut self) -> bool {
        self.hist.sync_lines(&self.text)
    }
    /// Has an edit been refused for lack of memory since the last call? The text is as it was.
    pub fn take_short_of_memory(&mut self) -> bool {
        self.hist.take_short_of_memory()
    }
    /// (line, column) of the cursor, counting from 1.
    ///
    /// SDK: stable
    pub fn line_col(&self) -> (usize, usize) {
        let before = &self.text[..self.cursor.pos];
        let lines = self.hist.lines();
        let (line, start) = if lines.describes(&self.text) {
            let i = lines.line_of(self.cursor.pos);
            (i, lines.line(i).0)
        } else {
            (before.matches('\n').count(), line_start(before, before.len()))
        };
        (line + 1, before[start..].chars().count() + 1)
    }
    /// The number of lines.
    ///
    /// SDK: stable
    pub fn line_count(&self) -> usize {
        match self.hist.lines() {
            l if l.describes(&self.text) => l.count(),
            _ => self.text.matches('\n').count() + 1,
        }
    }
}

impl Editor {
    /// While masked the editor behaves as a password field: no copy, no cut, no word steps.
    pub(crate) fn opts(&self) -> Opts {
        Opts { multiline: true, password: self.masked }
    }

    fn touched(&mut self, changed: bool) -> bool {
        if changed {
            self.dirty = true;
            self.reveal = true;
        }
        changed
    }
    /// Copy the selection. False if there is none or the clipboard refused it (too large, or this app
    /// may not use the clipboard).
    pub fn copy(&self) -> bool {
        copy_selection(&self.text, &self.cursor, &self.hist, self.opts(), &mut SystemClipboard)
    }
    /// Select the bytes `a..b` (both on character boundaries) and bring them into view.
    pub fn select(&mut self, a: usize, b: usize) {
        self.hist.seal();
        self.cursor = Cursor { pos: b, anchor: Some(a) };
        self.cursor.clamp(&self.text);
        self.reveal = true;
    }
    pub fn has_selection(&self) -> bool {
        self.cursor.selection().is_some()
    }
    /// Put the caret at the start of line `line` (counting from 1; past the end means the last line).
    pub fn goto_line(&mut self, line: usize) {
        let mut pos = 0;
        for _ in 1..line.max(1) {
            match self.text[pos..].find('\n') {
                Some(i) => pos += i + 1,
                None => break,
            }
        }
        self.hist.seal();
        self.cursor = Cursor::at(pos);
        self.reveal = true;
    }
    pub fn cut(&mut self) {
        let o = self.opts();
        let c = cut(&mut self.text, &mut self.cursor, &mut self.hist, o, &mut SystemClipboard);
        self.touched(c);
    }
    pub fn paste(&mut self) {
        let o = self.opts();
        let c = paste(&mut self.text, &mut self.cursor, &mut self.hist, o, &mut SystemClipboard);
        self.touched(c);
    }
    pub fn undo(&mut self) -> bool {
        let c = undo(&mut self.text, &mut self.cursor, &mut self.hist);
        self.touched(c)
    }
    pub fn redo(&mut self) -> bool {
        let c = redo(&mut self.text, &mut self.cursor, &mut self.hist);
        self.touched(c)
    }
    pub fn can_undo(&self) -> bool {
        self.hist.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.hist.can_redo()
    }
    pub fn select_all(&mut self) {
        select_all(&self.text, &mut self.cursor);
    }
}

/// Secrets: keys, tokens, secure notes (docs/text-input.md, "Which fields are safe for secrets").
impl Editor {
    /// An editor for a secret of up to `max_bytes` bytes of UTF-8, several lines allowed. The secret
    /// exists in one place only, the editor's buffer: there is no undo history, the buffer is reserved
    /// here once and never reallocated (input that would not fit is refused whole), bytes that are no
    /// longer text are zeroed, and the buffer is wiped by `set_text`, `wipe` and when the editor is
    /// dropped. Copy and cut are refused until `set_copy_ttl` is called. The text is drawn as it is
    /// (not masked). Do not assign or grow `text` directly: use `set_text`.
    pub fn secret(max_bytes: usize) -> Editor {
        let mut e = Editor::new();
        e.hist.forbid_with_cap(max_bytes);
        secret_prepare(&mut e.text, max_bytes);
        e
    }
    pub fn is_secret(&self) -> bool {
        self.hist.is_secret()
    }
    /// Let a secret editor copy and cut: the selection goes to the clipboard as a secret that the system
    /// removes after `ttl_ms` milliseconds (`sys::clipboard_set_secret`), never as ordinary clipboard
    /// text. 0 refuses copy and cut again. No effect on an ordinary editor.
    pub fn set_copy_ttl(&mut self, ttl_ms: u32) {
        self.hist.set_copy_ttl(ttl_ms);
    }
    /// Draw one `*` per character (line breaks stay), or the text again. Only a secret editor can be
    /// masked; off by default. While masked nothing can be copied or cut, and the drawing code is given
    /// asterisks only. The number of characters and lines can be seen: that is what a mask shows.
    pub fn set_masked(&mut self, masked: bool) {
        self.masked = masked && self.is_secret();
        self.want_x = 0;
        self.reveal = true;
    }
    pub fn is_masked(&self) -> bool {
        self.masked
    }
    /// Did a paste into this secret editor not fit (it was refused whole) since the last call? Ask after
    /// `text_area`, to tell the user.
    pub fn take_paste_refused(&mut self) -> bool {
        self.hist.take_paste_refused()
    }
    /// Erase the text (every byte of a secret editor's buffer is zeroed).
    pub fn wipe(&mut self) {
        self.set_text("");
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        if self.hist.is_secret() {
            wipe_password(&mut self.text);
        }
    }
}
