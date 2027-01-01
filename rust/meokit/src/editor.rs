//! What the text widgets need on top of the editing model (`textmodel`): pixel positions, vertical
//! movement, the system clipboard, and `Editor`, the multi-line buffer behind `Ui::text_area`.

use core::sync::atomic::{AtomicUsize, Ordering};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;
use crate::gfx::{char_width, Color, Font};
use crate::highlight::{Cache, Language};
use crate::sys;
use crate::theme::RADIUS_NONE;
pub use crate::textmodel::*;
pub use crate::textmodel::multi::{self, LineCommand};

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
    /// Use the small face (a field of a form).
    pub small: bool,
    /// SDK: hidden
    ///
    /// The text can be read, selected and copied, and nothing changes it: for a file shown with replacements
    /// for bytes it cannot hold.
    pub read_only: bool,
    /// SDK: hidden
    ///
    /// Words to mark wherever they occur, without regard to case (what was searched for).
    pub mark: Option<String>,
    /// SDK: hidden
    ///
    /// `mark` marks the word only as it is written.
    pub mark_case: bool,
    /// SDK: hidden
    ///
    /// `mark` marks whole words only.
    pub mark_whole: bool,
    /// SDK: hidden
    ///
    /// `mark` lies behind the text in the line color, as a code editor marks matches, instead of on yellow.
    pub mark_quiet: bool,
    /// SDK: hidden
    ///
    /// Whether the line of the caret is lit, whatever is selected or focused; `None` lights it while the
    /// text has the focus and nothing is selected.
    pub lit_line: Option<bool>,
    pub(crate) scroll_y: i32,
    pub(crate) scroll_x: i32,
    pub(crate) want_x: i32,
    pub(crate) reveal: bool,
    pub(crate) hist: History,
    /// A secret editor that draws asterisks (`set_masked`).
    masked: bool,
    /// The carets besides `cursor`, in the order they were added.
    pub(crate) extra: Vec<Cursor>,
    pub(crate) columns: multi::Columns,
    /// May the user make more than one caret, and use the commands and mouse moves that go with it?
    multi: bool,
    /// A command asked for more carets than a text takes.
    full: bool,
    /// The language the text is colored and indented by, and what is known of its lines.
    pub(crate) syntax: Option<(Rc<Language>, Cache)>,
    /// Draw the language's colors (indentation, brackets and comments work without).
    pub colors: bool,
    /// The rows of a wrapped text, the width they were made for and the length of the text then; kept up to
    /// date by `follow_changes`.
    wrapped: Option<(usize, usize, Rc<Vec<(usize, usize)>>)>,
}

impl Editor {
    /// An empty editor.
    ///
    /// SDK: stable
    pub fn new() -> Editor {
        Editor { text: String::new(), cursor: Cursor::at(0), dirty: false, line_numbers: true, wrap: false, paper: None, pad: None, bold_first: false, small: false, read_only: false, mark: None, mark_case: false, mark_whole: false, mark_quiet: false, lit_line: None, radius: RADIUS_NONE, scroll_y: 0, scroll_x: 0, want_x: 0, reveal: false, hist: History::default(), masked: false, extra: Vec::new(), multi: false, full: false, columns: multi::Columns::default(), syntax: None, colors: true, wrapped: None }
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
        self.extra.clear();
        self.scroll_y = 0;
        self.scroll_x = 0;
        self.dirty = false;
        self.hist.clear();
        self.forget_states();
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
        self.extra.clear();
        self.scroll_y = 0;
        self.scroll_x = 0;
        self.dirty = false;
        self.hist.clear();
        self.forget_states();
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
    /// What an Edit menu can do here (`textmodel::edit_state`); `clipboard`: there is text to paste.
    pub(crate) fn edit_state(&self, clipboard: bool) -> EditState {
        let facts = EditFacts {
            selection: self.has_selection() || self.extra.iter().any(|c| c.selection().is_some()),
            empty: self.text.is_empty(),
            read_only: self.read_only,
            clipboard,
        };
        edit_state(facts, &self.hist, self.opts())
    }
    /// Carry out a command of an Edit menu, with every caret. True when undo or redo changed the text; cut
    /// and paste set `dirty`.
    pub(crate) fn edit(&mut self, command: EditCommand) -> bool {
        match command {
            EditCommand::Undo => return self.undo(),
            EditCommand::Redo => return self.redo(),
            EditCommand::Cut => self.cut(),
            EditCommand::Copy => {
                self.copy();
            }
            EditCommand::Paste => self.paste(),
            EditCommand::SelectAll => self.select_all(),
        }
        false
    }
    /// Copy the selection. False if there is none or the clipboard refused it (too large, or this app
    /// may not use the clipboard).
    pub fn copy(&self) -> bool {
        if !self.extra.is_empty() {
            return multi::copy_all(&self.text, &self.cursor, &self.extra, &mut SystemClipboard);
        }
        copy_selection(&self.text, &self.cursor, &self.hist, self.opts(), &mut SystemClipboard)
    }
    /// Select the bytes `a..b` (both on character boundaries) and bring them into view.
    pub fn select(&mut self, a: usize, b: usize) {
        self.hist.seal();
        self.extra.clear();
        self.cursor = Cursor { pos: b, anchor: Some(a) };
        self.cursor.clamp(&self.text);
        self.reveal = true;
    }
    /// Replace the bytes `a..b` (both on character boundaries) with `with`, as one step of undo. Without the
    /// memory for it the text stays (`take_short_of_memory`); true when it changed.
    pub fn replace_between(&mut self, a: usize, b: usize, with: &str) -> bool {
        if self.read_only {
            return false;
        }
        self.select(a, b);
        let before = self.cursor;
        insert(&mut self.text, &mut self.cursor, &mut self.hist, with);
        self.hist.seal();
        let changed = self.cursor != before;
        self.touched(changed)
    }
    /// The selected bytes, or the caret twice.
    pub fn selection(&self) -> (usize, usize) {
        self.cursor.selection().unwrap_or((self.cursor.pos, self.cursor.pos))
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
        self.extra.clear();
        self.cursor = Cursor::at(pos);
        self.reveal = true;
    }
    pub fn cut(&mut self) {
        if self.read_only {
            return;
        }
        let o = self.opts();
        let c = match self.extra.is_empty() {
            true => cut(&mut self.text, &mut self.cursor, &mut self.hist, o, &mut SystemClipboard),
            false => multi::cut_all(&mut self.text, &mut self.cursor, &mut self.extra, &mut self.hist, &mut SystemClipboard),
        };
        self.touched(c);
    }
    pub fn paste(&mut self) {
        if self.read_only {
            return;
        }
        let o = self.opts();
        let c = match self.extra.is_empty() {
            true => paste(&mut self.text, &mut self.cursor, &mut self.hist, o, &mut SystemClipboard),
            false => multi::paste_all(&mut self.text, &mut self.cursor, &mut self.extra, &mut self.hist, &mut SystemClipboard),
        };
        self.touched(c);
    }
    pub fn undo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let c = undo(&mut self.text, &mut self.cursor, &mut self.hist);
        self.restore_carets(c);
        self.touched(c)
    }
    pub fn redo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let c = redo(&mut self.text, &mut self.cursor, &mut self.hist);
        self.restore_carets(c);
        self.touched(c)
    }
    pub fn can_undo(&self) -> bool {
        self.hist.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.hist.can_redo()
    }
    pub fn select_all(&mut self) {
        self.extra.clear();
        select_all(&self.text, &mut self.cursor);
    }
}

/// Several carets and the commands on whole lines. For an editor that asks for them (`allow_carets`); a secret
/// takes none.
impl Editor {
    /// Let the user make several carets (Alt+click, Ctrl+D), drag text, and use the line commands.
    pub fn allow_carets(&mut self) {
        self.multi = true;
    }
    pub(crate) fn carets_allowed(&self) -> bool {
        self.multi && !self.is_secret()
    }
    /// The number of carets.
    pub fn caret_count(&self) -> usize {
        self.extra.len() + 1
    }
    /// Has a command met the limit of carets (`multi::MAX_CARETS`) since the last call?
    pub fn take_carets_full(&mut self) -> bool {
        core::mem::take(&mut self.full)
    }
    /// Back to the primary caret. True when there were more.
    pub fn single_caret(&mut self) -> bool {
        let had = !self.extra.is_empty();
        self.extra.clear();
        had
    }
    /// After a step of undo or redo: the carets that the step remembers, or one.
    pub(crate) fn restore_carets(&mut self, changed: bool) {
        match self.hist.take_carets() {
            Some(mut v) if !v.is_empty() => {
                self.cursor = v.remove(0);
                self.extra = v;
            }
            _ if changed => self.extra.clear(),
            _ => {}
        }
    }
    fn carets_changed(&mut self) {
        self.columns.forget();
        self.hist.seal();
        self.reveal = true;
    }
    /// Select the word, then the next place with the same text too.
    pub fn add_next_match(&mut self) {
        if !self.carets_allowed() {
            return;
        }
        if !multi::add_next_match(&self.text, &mut self.cursor, &mut self.extra) && self.caret_count() >= multi::MAX_CARETS {
            self.full = true;
        }
        self.carets_changed();
    }
    pub fn select_all_matches(&mut self) {
        if !self.carets_allowed() {
            return;
        }
        self.full |= multi::select_all_matches(&self.text, &mut self.cursor, &mut self.extra).is_err();
        self.carets_changed();
    }
    /// A caret on the line above the highest one, or below the lowest.
    pub fn add_caret_vertical(&mut self, down: bool) {
        if !self.carets_allowed() {
            return;
        }
        if !multi::add_vertical(&self.text, &mut self.cursor, &mut self.extra, down) && self.caret_count() >= multi::MAX_CARETS {
            self.full = true;
        }
        self.carets_changed();
    }
    /// Take back the caret added last.
    pub fn undo_caret(&mut self) {
        if multi::drop_last(&mut self.cursor, &mut self.extra) {
            self.carets_changed();
        }
    }
    /// Run a command on the lines of every caret. True when the text changed.
    pub fn line_command(&mut self, command: LineCommand) -> bool {
        if !self.carets_allowed() || self.read_only {
            return false;
        }
        let c = multi::line_command(&mut self.text, &mut self.cursor, &mut self.extra, &mut self.hist, command);
        self.hist.seal();
        self.touched(c)
    }
}

impl Editor {
    /// The rows of the text in a view `cols` characters wide, kept until the text or the width changes: a large
    /// text is not wrapped again for every frame.
    pub(crate) fn wrapped_rows(&mut self, cols: usize) -> Rc<Vec<(usize, usize)>> {
        self.follow_changes();
        if let Some((width, len, rows)) = &self.wrapped {
            // a secret's changes are not recorded: its small text is wrapped each time
            if (*width, *len) == (cols, self.text.len()) && !self.hist.is_secret() {
                return rows.clone();
            }
        }
        let rows = Rc::new(layout_rows(&self.text, cols));
        self.wrapped = Some((cols, self.text.len(), rows.clone()));
        rows
    }
}

/// The language of a text.
impl Editor {
    /// Color and indent by `language`; `None` for plain text. A secret takes none.
    pub fn set_language(&mut self, language: Option<Rc<Language>>) {
        let language = language.filter(|_| !self.is_secret());
        self.hist.set_indent(language.as_deref().map(|l| {
            Rc::new(Indent { unit: l.indent.clone(), after: l.indent_after.clone(), closers: l.brackets.iter().map(|b| b.1).collect() })
        }));
        self.syntax = language.map(|l| (l, Cache::default()));
    }
    pub fn language(&self) -> Option<&Language> {
        self.syntax.as_ref().map(|s| &*s.0)
    }
    fn forget_states(&mut self) {
        self.wrapped = None;
        if let Some((_, cache)) = &mut self.syntax {
            cache.reset();
        }
    }
    /// Tell the wrapped rows and the states of the lines what has changed. Call with the line index up to date.
    pub(crate) fn follow_changes(&mut self) {
        let Some((from, to)) = self.hist.take_changed() else { return };
        if let Some((width, len, rows)) = &mut self.wrapped {
            rewrap(Rc::make_mut(rows), &self.text, *width, from, to, *len);
            *len = self.text.len();
        }
        let lines = self.hist.lines();
        if let (Some((_, cache)), true) = (&mut self.syntax, lines.describes(&self.text)) {
            let len = self.text.len();
            cache.edit(lines.line_of(from.min(len)), lines.line_of(to.min(len)), lines.count());
        }
    }
    /// Comment out the lines of every caret, or take the comments off.
    pub fn toggle_comment(&mut self) -> bool {
        let Some(language) = self.syntax.as_ref().map(|s| s.0.clone()).filter(|_| !self.read_only) else { return false };
        let signs = multi::Comment {
            line: language.line_comments.first().map(|c| c.sign.as_str()),
            block: language.block_comments.first().map(|b| (b.start.as_str(), b.end.as_str())),
        };
        let c = multi::toggle_comment(&mut self.text, &mut self.cursor, &mut self.extra, &mut self.hist, &signs);
        self.hist.seal();
        self.touched(c)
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
