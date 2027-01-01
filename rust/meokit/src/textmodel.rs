//! The text editing model shared by every text field: a caret with an optional selection over a UTF-8
//! `String`, movement by character, word and line, undo/redo, and one function (`handle_key`) that maps
//! key presses to edits. No drawing and no system calls, so it is tested on the host
//! (`tools/test-input.sh`). Positions are byte offsets that always sit on char boundaries.

use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

#[path = "textmodel/multi.rs"]
pub mod multi; // several carets, and the commands on whole lines

/// The Shift bit of `Key::mods`.
///
/// SDK: stable (window)
pub const MOD_SHIFT: u8 = 1;
/// The Control bit of `Key::mods`.
///
/// SDK: stable (window)
pub const MOD_CTRL: u8 = 2;
/// The Alt bit of `Key::mods`.
///
/// SDK: stable (window)
pub const MOD_ALT: u8 = 4;
/// The Leader key, the system's own modifier. With a printable key `MOD_CTRL` is set too, so a `MOD_CTRL`
/// shortcut answers to Leader without asking for this bit.
///
/// SDK: stable (window)
pub const MOD_LEADER: u8 = 8;
/// The bits of an event's `mods` byte that are modifier keys. The higher bits are reserved for flags
/// about the event (they are not modifiers): code that asks "no modifier held?" must mask with this and
/// never compare the whole byte. Mirrors the window system's modifier mask.
pub const MOD_MASK: u8 = 0x0F;

/// Special keys (values above 0xFF; a printable key is the ASCII code of its unshifted character).
///
/// SDK: stable (window)
pub mod key {
    /// What `Ui::capture_shortcut` asks for: `CODE` + the evdev code of the key.
    pub const CODE: u32 = 0x200;
    pub const BACKSPACE: u32 = 0x100;
    pub const TAB: u32 = 0x101;
    pub const ENTER: u32 = 0x102;
    pub const ESC: u32 = 0x103;
    pub const DELETE: u32 = 0x104;
    pub const LEFT: u32 = 0x105;
    pub const RIGHT: u32 = 0x106;
    pub const UP: u32 = 0x107;
    pub const DOWN: u32 = 0x108;
    pub const HOME: u32 = 0x109;
    pub const END: u32 = 0x10A;
    pub const PGUP: u32 = 0x10B;
    pub const PGDN: u32 = 0x10C;
    pub const INSERT: u32 = 0x10D;
    /// Sent by the system, not by a key: paste the clipboard here.
    pub const PASTE: u32 = 0x130;
    /// F1; F2..F12 follow (`F1 + 1` ..).
    pub const F1: u32 = 0x120;
}

/// A key press, as `Ui::key_pressed` returns it (`ui::Key`).
///
/// SDK: stable (window)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Key {
    pub code: u32,
    pub mods: u8,
}

impl Key {
    pub fn ctrl(&self) -> bool {
        self.mods & MOD_CTRL != 0
    }
    pub fn shift(&self) -> bool {
        self.mods & MOD_SHIFT != 0
    }
    pub fn alt(&self) -> bool {
        self.mods & MOD_ALT != 0
    }
    /// No modifier key is held (flag bits above `MOD_MASK` do not count).
    pub fn plain(&self) -> bool {
        self.mods & MOD_MASK == 0
    }
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Cursor {
    pub pos: usize,
    pub anchor: Option<usize>,
}

impl Cursor {
    pub fn at(pos: usize) -> Cursor {
        Cursor { pos, anchor: None }
    }
    /// The selected byte range, if any.
    pub fn selection(&self) -> Option<(usize, usize)> {
        match self.anchor {
            Some(a) if a != self.pos => Some((a.min(self.pos), a.max(self.pos))),
            _ => None,
        }
    }
    /// Move the caret; with `select` the selection grows from where it started.
    pub fn go(&mut self, pos: usize, select: bool) {
        if select {
            if self.anchor.is_none() {
                self.anchor = Some(self.pos);
            }
        } else {
            self.anchor = None;
        }
        self.pos = pos;
    }
    /// Keep the caret and the anchor inside `s` and on char boundaries (the app may have changed the text).
    pub fn clamp(&mut self, s: &str) {
        self.pos = floor_boundary(s, self.pos);
        self.anchor = self.anchor.map(|a| floor_boundary(s, a));
    }
}

fn floor_boundary(s: &str, pos: usize) -> usize {
    let mut p = pos.min(s.len());
    while !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

// ---------------------------------------------------------------------------------------- positions

pub fn prev_char(s: &str, pos: usize) -> usize {
    let mut p = pos.saturating_sub(1);
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

pub fn next_char(s: &str, pos: usize) -> usize {
    let mut p = (pos + 1).min(s.len());
    while p < s.len() && !s.is_char_boundary(p) {
        p += 1;
    }
    p
}

pub fn line_start(s: &str, pos: usize) -> usize {
    s[..pos].rfind('\n').map(|i| i + 1).unwrap_or(0)
}

pub fn line_end(s: &str, pos: usize) -> usize {
    s[pos..].find('\n').map(|i| pos + i).unwrap_or(s.len())
}

pub(crate) fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Start of the word before `pos` (Ctrl+Left).
pub fn prev_word(s: &str, pos: usize) -> usize {
    let mut p = pos;
    let mut it = s[..pos].chars().rev().peekable();
    while let Some(c) = it.peek() {
        if is_word(*c) {
            break;
        }
        p -= c.len_utf8();
        it.next();
    }
    while let Some(c) = it.peek() {
        if !is_word(*c) {
            break;
        }
        p -= c.len_utf8();
        it.next();
    }
    p
}

/// Start of the word after `pos` (Ctrl+Right).
pub fn next_word(s: &str, pos: usize) -> usize {
    let mut p = pos;
    let mut it = s[pos..].chars().peekable();
    while let Some(c) = it.peek() {
        if !is_word(*c) {
            break;
        }
        p += c.len_utf8();
        it.next();
    }
    while let Some(c) = it.peek() {
        if is_word(*c) {
            break;
        }
        p += c.len_utf8();
        it.next();
    }
    p
}

/// The word (or run of spaces, or single symbol) at `pos`, for double-click.
pub fn word_at(s: &str, pos: usize) -> (usize, usize) {
    let pos = floor_boundary(s, pos);
    let here = s[pos..].chars().next().or_else(|| s[..pos].chars().next_back());
    let class = |c: char| if is_word(c) { 0 } else if c == ' ' || c == '\t' { 1 } else { 2 };
    let k = match here {
        Some(c) => class(c),
        None => return (pos, pos),
    };
    let anchor = if pos < s.len() { pos } else { prev_char(s, pos) };
    if k == 2 {
        return (anchor, next_char(s, anchor));
    }
    let mut a = anchor;
    for c in s[..anchor].chars().rev() {
        if class(c) != k {
            break;
        }
        a -= c.len_utf8();
    }
    let mut b = anchor;
    for c in s[anchor..].chars() {
        if class(c) != k {
            break;
        }
        b += c.len_utf8();
    }
    (a, b)
}

// ---------------------------------------------------------------------------------------- passwords
//
// A password field keeps the secret in exactly one place, the app's `String`, and leaves no other copy:
// no undo history, no scratch strings, and no old allocation, because the string gets its full room once
// and never grows after that. Bytes that are no longer part of the text are overwritten with zeros.
// A secret editor (`Editor::secret`) works the same way with a limit chosen by the app and several lines.

/// The longest password a password field takes, in bytes. The field's `String` is given this capacity
/// on first use and input that would not fit is refused, so the string is never reallocated.
pub const PASSWORD_MAX: usize = 256;

/// Overwrite `n` bytes at `p` with zeros. Volatile writes: the compiler may not drop them as dead stores.
fn wipe_bytes(p: *mut u8, n: usize) {
    for i in 0..n {
        unsafe { core::ptr::write_volatile(p.add(i), 0) };
    }
}

/// Zero bytes `from..to` of the string's buffer (`to` may lie beyond the text, up to the capacity).
fn wipe_range(s: &mut String, from: usize, to: usize) {
    let v = unsafe { s.as_mut_vec() };
    wipe_bytes(unsafe { v.as_mut_ptr().add(from) }, to - from);
}

/// Zero the part of the string's buffer that is not text (what deleted characters left behind).
fn wipe_spare(s: &mut String) {
    let (len, cap) = (s.len(), s.capacity());
    wipe_range(s, len, cap);
}

/// Erase a password: the whole buffer is overwritten with zeros and the string is empty afterwards. The
/// buffer itself is kept, so the next password typed into the field needs no new allocation. Call it as
/// soon as the password has been used (after an unlock attempt) and before the string is dropped.
pub fn wipe_password(s: &mut String) {
    let cap = s.capacity();
    let v = unsafe { s.as_mut_vec() };
    wipe_bytes(v.as_mut_ptr(), cap);
    unsafe { v.set_len(0) };
}

/// Get a string ready to hold a secret of up to `max_bytes`: room for all of it (if the string has to
/// move for that, the old buffer is wiped), and nothing but zeros after the text.
pub fn secret_prepare(s: &mut String, max_bytes: usize) {
    if s.capacity() < max_bytes {
        let mut roomy = String::with_capacity(max_bytes.max(s.len()));
        roomy.push_str(s);
        wipe_password(s);
        *s = roomy;
    }
    wipe_spare(s);
}

/// `secret_prepare` for a password field (`PASSWORD_MAX` bytes). The field does this every frame, which
/// also cleans up after an app that emptied the string with `clear()`.
pub fn password_prepare(s: &mut String) {
    secret_prepare(s, PASSWORD_MAX);
}

/// Give a field a new text. A secret field keeps its buffer: the old text is wiped and the new one is
/// copied in; a text longer than the field's limit is refused and the field is left empty.
pub fn assign(s: &mut String, h: &History, text: &str) {
    if !h.secret {
        *s = String::from(text);
        return;
    }
    wipe_password(s);
    secret_prepare(s, h.cap);
    if text.len() <= h.cap {
        s.push_str(text);
    }
}

/// A password that erases itself when it goes out of scope: keep one in the app's state and pass
/// `&mut secret.text` to the password field.
#[derive(Default)]
pub struct SecretText {
    pub text: String,
}

impl Drop for SecretText {
    fn drop(&mut self) {
        wipe_password(&mut self.text);
    }
}

/// The edit of a secret field: in place, inside the room the string already has. Refused whole (false)
/// if the result would be longer than `max_bytes`. Bytes the text no longer covers are zeroed.
fn replace_secret(s: &mut String, c: &mut Cursor, a: usize, b: usize, with: &str, max_bytes: usize) -> bool {
    if s.capacity() < max_bytes {
        secret_prepare(s, max_bytes);
    }
    if s.len() - (b - a) + with.len() > max_bytes {
        return false;
    }
    let old_len = s.len();
    s.drain(a..b);
    s.insert_str(a, with);
    if s.len() < old_len {
        let len = s.len();
        wipe_range(s, len, old_len);
    }
    *c = Cursor::at(a + with.len());
    true
}

// ------------------------------------------------------------------------------------------ history

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Type,
    Erase,
    Other,
}

struct Edit {
    at: usize,
    removed: String,
    inserted: String,
    before: Cursor,
    after: Cursor,
    /// A step of several pieces at once (`multi`); the fields above are then empty.
    batch: Option<Box<multi::Batch>>,
}

impl Edit {
    fn of_batch(batch: multi::Batch) -> Edit {
        Edit { at: 0, removed: String::new(), inserted: String::new(), before: Cursor::default(), after: Cursor::default(), batch: Some(Box::new(batch)) }
    }
    /// The bytes of text it holds.
    fn size(&self) -> usize {
        self.removed.len() + self.inserted.len() + self.batch.as_ref().map_or(0, |b| b.bytes())
    }
}

/// Where the lines of a text start, kept up to date by the editing functions, so that drawing does not have
/// to scan the whole text every frame. Four bytes per line: texts are far below 4 GB.
#[derive(Default)]
pub struct Lines {
    /// The byte offset of every line's first character; empty while the index is not built.
    starts: Vec<u32>,
    /// The text it describes: its length and where it is, to notice a text that was swapped from outside.
    len: usize,
    addr: usize,
}

impl Lines {
    /// Does the index describe `s`?
    pub fn describes(&self, s: &str) -> bool {
        !self.starts.is_empty() && self.len == s.len() && self.addr == s.as_ptr() as usize
    }
    /// False when there is no memory for it: the text then counts as one line, which draws but is of no use.
    fn build(&mut self, s: &str) -> bool {
        let n = s.bytes().filter(|&b| b == b'\n').count() + 1;
        self.starts.clear();
        self.starts.shrink_to(n + n / 8 + 64);
        let fits = self.starts.try_reserve(n).is_ok();
        self.starts.push(0);
        if fits {
            self.starts.extend(s.bytes().enumerate().filter(|&(_, b)| b == b'\n').map(|(i, _)| i as u32 + 1));
        }
        (self.len, self.addr) = (s.len(), s.as_ptr() as usize);
        fits
    }
    /// `removed` bytes at `at` became `inserted`; `s` is the text afterwards.
    fn edit(&mut self, at: usize, removed: usize, inserted: &str, s: &str) {
        let first = self.starts.partition_point(|&p| p as usize <= at);
        let end = self.starts.partition_point(|&p| p as usize <= at + removed);
        let new = inserted.bytes().enumerate().filter(|&(_, b)| b == b'\n').map(|(i, _)| (at + i) as u32 + 1);
        let count = self.starts.len();
        let added = inserted.bytes().filter(|&b| b == b'\n').count();
        if self.starts.try_reserve(added.saturating_sub(end - first)).is_err() {
            self.starts.clear(); // built again when it is next wanted
            return;
        }
        self.starts.splice(first..end, new);
        // what follows the edit moves with it
        let after = self.starts.len() - (count - end);
        let delta = (inserted.len() as u32).wrapping_sub(removed as u32);
        if delta != 0 {
            self.starts[after..].iter_mut().for_each(|p| *p = p.wrapping_add(delta));
        }
        (self.len, self.addr) = (s.len(), s.as_ptr() as usize);
    }
    /// The number of lines (at least one once the index is built).
    pub fn count(&self) -> usize {
        self.starts.len()
    }
    /// (start, end) of line `i`, counting from 0, without its line break.
    pub fn line(&self, i: usize) -> (usize, usize) {
        let end = self.starts.get(i + 1).map_or(self.len, |&next| next as usize - 1);
        (self.starts[i] as usize, end)
    }
    /// The line that byte `pos` is on.
    pub fn line_of(&self, pos: usize) -> usize {
        self.starts.partition_point(|&p| p as usize <= pos).saturating_sub(1)
    }
}

/// Undo and redo for one text. Consecutive typing (a word and the spaces after it) and consecutive
/// Backspace presses are one step each. A field whose text was changed from outside (the app assigned
/// a new string) starts a fresh history.
pub struct History {
    undo: Vec<Edit>,
    redo: Vec<Edit>,
    lines: Lines,
    short: bool,
    open: Option<Kind>,
    len: usize,
    bytes: usize,
    secret: bool,      // a password field or secret editor: nothing is ever recorded
    cap: usize,        // secret: the most bytes the text may have
    copy_ttl_ms: u32,  // secret editor: how long a copied selection stays on the clipboard (0 = no copying)
    refused: bool,     // secret: the last paste did not fit and was not taken
    restored: Option<Vec<Cursor>>, // the carets an undo or redo of several pieces brought back
    changed: Option<(usize, usize)>, // the bytes changed since `take_changed`, as they stand now
    indent: Option<Rc<Indent>>,
}

/// How a language indents (`language.conf`).
#[derive(Default)]
pub struct Indent {
    /// One step: spaces or a tab.
    pub unit: String,
    /// A line that ends in one of these indents the next one.
    pub after: Vec<String>,
    /// The closing brackets: typed on a line of indentation alone, one takes a step back.
    pub closers: Vec<char>,
}

impl Indent {
    /// What follows the line break after `before` (the text of the line up to there): its indentation, and one
    /// step more after an opening.
    fn next_line(rule: Option<&Indent>, before: &str) -> String {
        let mut ins = String::from("\n");
        ins.extend(before.chars().take_while(|c| *c == ' ' || *c == '\t'));
        if let Some(rule) = rule {
            let end = before.trim_end();
            if rule.after.iter().any(|a| end.ends_with(a.as_str())) {
                ins.push_str(&rule.unit);
            }
        }
        ins
    }

    /// Where the text replaced by typing `ch` at `pos` starts: one step before `pos` for a closing bracket on a
    /// line of indentation alone, else `pos`.
    fn outdented(rule: Option<&Indent>, s: &str, pos: usize, ch: char) -> usize {
        let Some(rule) = rule.filter(|r| r.closers.contains(&ch)) else { return pos };
        let before = &s[line_start(s, pos)..pos];
        let blank = !before.is_empty() && before.bytes().all(|b| b == b' ' || b == b'\t');
        if blank && before.ends_with(rule.unit.as_str()) { pos - rule.unit.len() } else { pos }
    }
}

const HISTORY_STEPS: usize = 200;
const HISTORY_BYTES: usize = 512 * 1024;

impl Default for History {
    fn default() -> Self {
        History { undo: Vec::new(), redo: Vec::new(), lines: Lines::default(), short: false, open: None, len: usize::MAX, bytes: 0, secret: false, cap: PASSWORD_MAX, copy_ttl_ms: 0, refused: false, restored: None, changed: None, indent: None }
    }
}

impl History {
    /// Forget everything about the text: it was replaced as a whole.
    pub fn clear(&mut self) {
        self.lines = Lines::default();
        self.changed = None;
        self.forget_steps();
    }
    fn forget_steps(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.open = None;
        self.len = usize::MAX;
        self.bytes = 0;
    }
    /// The field holds a password: erase what was recorded and record nothing from now on, so undo and
    /// redo do nothing and no copy of the typed text exists outside the field's own string.
    pub fn forbid(&mut self) {
        self.forbid_with_cap(PASSWORD_MAX);
    }
    /// The same for a secret of up to `max_bytes` (a secret editor). The first call decides the limit.
    pub fn forbid_with_cap(&mut self, max_bytes: usize) {
        if !self.secret {
            for e in self.undo.iter_mut().chain(self.redo.iter_mut()) {
                wipe_password(&mut e.removed);
                wipe_password(&mut e.inserted);
            }
            self.clear();
            self.secret = true;
            self.cap = max_bytes;
        }
    }
    /// Did a paste into the secret not fit since the last call?
    pub fn take_paste_refused(&mut self) -> bool {
        core::mem::take(&mut self.refused)
    }
    /// Does the field hold a secret (no history, fixed buffer)?
    pub fn is_secret(&self) -> bool {
        self.secret
    }
    /// A secret editor may copy and cut, but only as a clipboard secret that the system removes after
    /// `ttl_ms` milliseconds. 0 (the default) refuses copy and cut.
    pub fn set_copy_ttl(&mut self, ttl_ms: u32) {
        self.copy_ttl_ms = ttl_ms;
    }
    /// Indent by the rules of a language; `None` for none.
    pub fn set_indent(&mut self, rule: Option<Rc<Indent>>) {
        self.indent = rule;
    }
    fn unit(&self) -> &str {
        self.indent.as_deref().map_or("    ", |r| r.unit.as_str())
    }
    /// `removed` bytes at `at` became `added`: widen what is marked as changed.
    fn touch(&mut self, at: usize, removed: usize, added: usize) {
        if self.secret {
            return;
        }
        let new = (at, at + added);
        self.changed = Some(match self.changed {
            None => new,
            Some((lo, hi)) => {
                let hi = if hi > at + removed { hi - removed + added } else { new.1 };
                (lo.min(at), hi.max(new.1))
            }
        });
    }
    /// The bytes changed since the last call, as `(from, to)` in the text of now.
    pub fn take_changed(&mut self) -> Option<(usize, usize)> {
        self.changed.take()
    }
    /// The carets that the last undo or redo brought back (the primary one first), once.
    pub fn take_carets(&mut self) -> Option<Vec<Cursor>> {
        self.restored.take()
    }
    /// End the current typing run: the next key starts a new undo step.
    pub fn seal(&mut self) {
        self.open = None;
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    fn check(&mut self, s: &str) {
        if self.len != s.len() {
            self.forget_steps();
        }
    }
    /// Bring the line index to `s`; call it before `lines`. Built once, then kept by the editing functions.
    /// A secret's index is built anew each time: its texts are small and nothing of them is kept.
    pub fn sync_lines(&mut self, s: &str) -> bool {
        if self.secret || !self.lines.describes(s) {
            // swapped from outside: anything may have changed
            self.touch(0, s.len(), s.len());
            return self.lines.build(s);
        }
        true
    }
    /// Has an edit been refused for lack of memory since the last call? The text is as it was.
    pub fn take_short_of_memory(&mut self) -> bool {
        core::mem::take(&mut self.short)
    }
    pub fn lines(&self) -> &Lines {
        &self.lines
    }
    /// `room` for `more` bytes in `s`; the index follows the text to its new place.
    fn make_room(&mut self, s: &mut String, more: usize) -> bool {
        let indexed = self.lines.describes(s);
        let fits = room(s, more);
        if indexed {
            self.lines.addr = s.as_ptr() as usize;
        }
        fits
    }
    /// `removed` bytes at `at` of `s` are about to become `with`: change the text and the index together.
    fn splice(&mut self, s: &mut String, at: usize, removed: usize, with: &str) {
        let indexed = self.lines.describes(s);
        s.replace_range(at..at + removed, with);
        self.touch(at, removed, with.len());
        if indexed {
            self.lines.edit(at, removed, with, s);
        }
    }
    fn trim(&mut self) {
        while self.undo.len() > HISTORY_STEPS || (self.bytes > HISTORY_BYTES && self.undo.len() > 1) {
            let e = self.undo.remove(0);
            self.bytes -= e.size();
        }
    }
}

/// Room for `more` bytes in `s`, asked for so that the edit is refused instead of the program ending when
/// there is no memory. It grows by a sixteenth, not by half or double: a large text stays near its size.
fn room(s: &mut String, more: usize) -> bool {
    s.capacity() - s.len() >= more || s.try_reserve_exact(more + s.len() / 16 + 64).is_ok()
}

/// A copy of `s`, or `None` without the memory for it.
fn try_copy(s: &str) -> Option<String> {
    let mut copy = String::new();
    copy.try_reserve_exact(s.len()).ok()?;
    copy.push_str(s);
    Some(copy)
}

/// Replace `a..b` with `with`: the only way the functions below change the text.
fn replace(s: &mut String, c: &mut Cursor, h: &mut History, a: usize, b: usize, with: &str, kind: Kind) {
    if h.secret {
        replace_secret(s, c, a, b, with, h.cap);
        return;
    }
    h.check(s);
    // everything that needs memory first: a refused edit leaves the text and the history as they are
    let (removed, inserted) = match (try_copy(&s[a..b]), try_copy(with)) {
        (Some(r), Some(i)) if h.make_room(s, with.len().saturating_sub(b - a)) => (r, i),
        _ => {
            h.short = true;
            return;
        }
    };
    let before = *c;
    h.bytes -= h.redo.iter().map(Edit::size).sum::<usize>();
    h.redo.clear();
    let mut merged = false;
    if h.open == Some(kind) && (a == b || with.is_empty()) {
        if let Some(last) = h.undo.last_mut().filter(|e| e.batch.is_none()) {
            if kind == Kind::Type && last.removed.is_empty() && last.at + last.inserted.len() == a {
                let ws = |t: &str| t.chars().next_back().map(|ch| ch.is_whitespace()).unwrap_or(false);
                // a new word after spaces starts a new step; a line break always does
                if !(ws(&last.inserted) && !ws(with)) && !with.contains('\n') && !last.inserted.contains('\n') {
                    last.inserted.push_str(with);
                    merged = true;
                }
            } else if kind == Kind::Erase && last.inserted.is_empty() && b == last.at {
                last.removed.insert_str(0, &s[a..b]);
                last.at = a;
                merged = true;
            }
            if merged {
                h.bytes += (b - a) + with.len();
            }
        }
    }
    if !merged {
        h.bytes += (b - a) + with.len();
        h.undo.push(Edit { at: a, removed, inserted, before, after: before, batch: None });
    }
    h.splice(s, a, b - a, with);
    *c = Cursor::at(a + with.len());
    if let Some(last) = h.undo.last_mut() {
        last.after = *c;
    }
    h.open = Some(kind);
    h.len = s.len();
    h.trim();
}

pub fn undo(s: &mut String, c: &mut Cursor, h: &mut History) -> bool {
    h.check(s);
    h.open = None;
    if h.undo.last().is_some_and(|e| e.batch.is_some()) {
        let Some(e) = h.undo.pop() else { return false };
        let done = e.batch.as_ref().is_some_and(|batch| multi::replay(s, h, batch, true));
        if !done {
            h.undo.push(e);
            return false;
        }
        if let Some(first) = h.restored.as_ref().and_then(|v| v.first()) {
            *c = *first;
        }
        h.len = s.len();
        h.redo.push(e);
        return true;
    }
    h.restored = None;
    if let Some(more) = h.undo.last().map(|e| e.removed.len().saturating_sub(e.inserted.len())) {
        if !h.make_room(s, more) {
            h.short = true;
            return false;
        }
    }
    match h.undo.pop() {
        Some(e) => {
            h.splice(s, e.at, e.inserted.len(), &e.removed);
            *c = e.before;
            h.len = s.len();
            h.redo.push(e);
            true
        }
        None => false,
    }
}

pub fn redo(s: &mut String, c: &mut Cursor, h: &mut History) -> bool {
    h.check(s);
    h.open = None;
    if h.redo.last().is_some_and(|e| e.batch.is_some()) {
        let Some(e) = h.redo.pop() else { return false };
        let done = e.batch.as_ref().is_some_and(|batch| multi::replay(s, h, batch, false));
        if !done {
            h.redo.push(e);
            return false;
        }
        if let Some(first) = h.restored.as_ref().and_then(|v| v.first()) {
            *c = *first;
        }
        h.len = s.len();
        h.undo.push(e);
        return true;
    }
    h.restored = None;
    if let Some(more) = h.redo.last().map(|e| e.inserted.len().saturating_sub(e.removed.len())) {
        if !h.make_room(s, more) {
            h.short = true;
            return false;
        }
    }
    match h.redo.pop() {
        Some(e) => {
            h.splice(s, e.at, e.removed.len(), &e.inserted);
            *c = e.after;
            h.len = s.len();
            h.undo.push(e);
            true
        }
        None => false,
    }
}

// -------------------------------------------------------------------------------------------- edits

/// Insert `text` at the caret, replacing the selection.
pub fn insert(s: &mut String, c: &mut Cursor, h: &mut History, text: &str) {
    let (a, b) = c.selection().unwrap_or((c.pos, c.pos));
    replace(s, c, h, a, b, text, Kind::Other);
}

fn type_text(s: &mut String, c: &mut Cursor, h: &mut History, text: &str) {
    let (mut a, b) = c.selection().unwrap_or((c.pos, c.pos));
    if let (true, Some(ch)) = (a == b, text.chars().next()) {
        a = Indent::outdented(h.indent.as_deref(), s, a, ch);
    }
    replace(s, c, h, a, b, text, if a == b { Kind::Type } else { Kind::Other });
}

pub fn delete_selection(s: &mut String, c: &mut Cursor, h: &mut History) -> bool {
    match c.selection() {
        Some((a, b)) => {
            replace(s, c, h, a, b, "", Kind::Other);
            true
        }
        None => {
            c.anchor = None;
            false
        }
    }
}

fn delete_range(s: &mut String, c: &mut Cursor, h: &mut History, a: usize, b: usize, kind: Kind) -> bool {
    if delete_selection(s, c, h) {
        return true;
    }
    if a == b {
        return false;
    }
    replace(s, c, h, a, b, "", kind);
    true
}

pub fn backspace(s: &mut String, c: &mut Cursor, h: &mut History) -> bool {
    let p = prev_char(s, c.pos);
    delete_range(s, c, h, p, c.pos, Kind::Erase)
}

pub fn delete_forward(s: &mut String, c: &mut Cursor, h: &mut History) -> bool {
    let n = next_char(s, c.pos);
    delete_range(s, c, h, c.pos, n, Kind::Other)
}

pub fn select_all(s: &str, c: &mut Cursor) {
    c.anchor = Some(0);
    c.pos = s.len();
}

pub fn selected_text<'a>(s: &'a str, c: &Cursor) -> Option<&'a str> {
    c.selection().map(|(a, b)| &s[a..b])
}

// --------------------------------------------------------------------------------------------- keys

/// Where copied text goes and pasted text comes from (the system clipboard; a fake in tests).
pub trait Clipboard {
    fn get(&mut self) -> Option<String>;
    /// Store `text`. False when the clipboard did not take it: what is there stays as it was.
    fn set(&mut self, text: &str) -> bool;
    /// Store `text` as a secret that is removed after `ttl_ms` milliseconds. False if that is not
    /// possible; a clipboard that cannot do it must refuse rather than store the text for good.
    fn set_secret(&mut self, _text: &str, _ttl_ms: u32) -> bool {
        false
    }
}

/// A command of an Edit menu, for the text field that has the keyboard.
///
/// SDK: hidden
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditCommand {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// Which of the commands are possible now. All false: no text field has the keyboard.
///
/// SDK: hidden
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct EditState {
    pub undo: bool,
    pub redo: bool,
    pub cut: bool,
    pub copy: bool,
    pub paste: bool,
    pub select_all: bool,
}

impl EditState {
    pub fn allows(self, command: EditCommand) -> bool {
        match command {
            EditCommand::Undo => self.undo,
            EditCommand::Redo => self.redo,
            EditCommand::Cut => self.cut,
            EditCommand::Copy => self.copy,
            EditCommand::Paste => self.paste,
            EditCommand::SelectAll => self.select_all,
        }
    }
}

/// What a text field is like, as far as the Edit commands care.
#[derive(Clone, Copy)]
pub struct EditFacts {
    /// Some text is selected.
    pub selection: bool,
    /// The field holds no text.
    pub empty: bool,
    pub read_only: bool,
    /// The clipboard has text.
    pub clipboard: bool,
}

/// The one rule for what is possible, for the menu bar and the right-click menu alike. A password field
/// never copies, cuts or undoes; a secret editor copies only with a time to live.
pub fn edit_state(facts: EditFacts, h: &History, o: Opts) -> EditState {
    let write = !facts.read_only;
    let copy = facts.selection && !o.password && (!h.secret || h.copy_ttl_ms != 0);
    EditState {
        undo: write && !o.password && h.can_undo(),
        redo: write && !o.password && h.can_redo(),
        cut: write && copy,
        copy,
        paste: write && facts.clipboard,
        select_all: !facts.empty,
    }
}

/// Carry out a command on a field with one caret: what its shortcut and its menus do. True when the text
/// changed.
pub fn apply_edit(command: EditCommand, s: &mut String, c: &mut Cursor, h: &mut History, o: Opts, clip: &mut dyn Clipboard) -> bool {
    if o.password {
        h.forbid();
    }
    c.clamp(s);
    let changed = match command {
        EditCommand::Undo => undo(s, c, h),
        EditCommand::Redo => redo(s, c, h),
        EditCommand::Cut => cut(s, c, h, o, clip),
        EditCommand::Copy => {
            copy_selection(s, c, h, o, clip);
            false
        }
        EditCommand::Paste => paste(s, c, h, o, clip),
        EditCommand::SelectAll => {
            select_all(s, c);
            false
        }
    };
    if !changed {
        h.seal();
    }
    changed
}

#[derive(Clone, Copy, Default)]
pub struct Opts {
    /// Enter and Tab insert text and pasted line breaks are kept.
    pub multiline: bool,
    /// Nothing can be copied or cut out of the field and word movement does not reveal word boundaries.
    pub password: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome {
    /// Not an editing key: the caller may use it (Up/Down, app shortcuts, Esc ...).
    Ignored,
    /// The caret or the selection moved, or text was copied.
    Moved,
    /// The text changed.
    Changed,
    /// Enter in a single-line field.
    Submit,
}

/// A typed character (never a control character).
pub fn type_char(s: &mut String, c: &mut Cursor, h: &mut History, ch: char, o: Opts) -> Outcome {
    if ch.is_control() && !(o.multiline && ch == '\n') {
        return Outcome::Ignored;
    }
    if o.password {
        h.forbid();
    }
    let mut b = [0u8; 4];
    type_text(s, c, h, ch.encode_utf8(&mut b));
    if h.secret {
        wipe_bytes(b.as_mut_ptr(), b.len());
    }
    Outcome::Changed
}

/// Copy the selection. Never from a password field. From a secret editor only as a clipboard secret with
/// the editor's time to live, never as ordinary clipboard text. True if something was copied.
pub fn copy_selection(s: &str, c: &Cursor, h: &History, o: Opts, clip: &mut dyn Clipboard) -> bool {
    match selected_text(s, c) {
        Some(_) if o.password => false,
        Some(t) if h.secret => h.copy_ttl_ms != 0 && clip.set_secret(t, h.copy_ttl_ms),
        Some(t) => clip.set(t),
        None => false,
    }
}

pub fn cut(s: &mut String, c: &mut Cursor, h: &mut History, o: Opts, clip: &mut dyn Clipboard) -> bool {
    copy_selection(s, c, h, o, clip) && delete_selection(s, c, h)
}

pub fn paste(s: &mut String, c: &mut Cursor, h: &mut History, o: Opts, clip: &mut dyn Clipboard) -> bool {
    let mut t = match clip.get() {
        Some(t) if !t.is_empty() => t,
        _ => return false,
    };
    // Room for all of it at once: a string that grew while it was collected would leave parts of a secret
    // behind in the buffers it outgrew
    let mut clean = String::with_capacity(t.len());
    clean.extend(t.chars().filter(|ch| !(*ch == '\r' || (*ch == '\n' && !o.multiline) || (ch.is_control() && *ch != '\n' && *ch != '\t'))));
    if clean.is_empty() {
        return false;
    }
    if !o.password && !h.secret {
        insert(s, c, h, &clean);
        return true;
    }
    // a secret: all of it or nothing, and no copy of it stays behind in the strings used on the way
    let max = if h.secret { h.cap } else { PASSWORD_MAX };
    let (a, b) = c.selection().unwrap_or((c.pos, c.pos));
    let done = replace_secret(s, c, a, b, &clean, max);
    h.refused = !done;
    wipe_password(&mut clean);
    wipe_password(&mut t);
    done
}

/// Where a word step goes in a masked field: words must not show, so to the end of the text, or in a field
/// of several lines to the end of the line (to the neighbouring line when already there).
fn password_step(s: &str, pos: usize, left: bool, multiline: bool) -> usize {
    match (multiline, left) {
        (false, true) => 0,
        (false, false) => s.len(),
        (true, true) if line_start(s, pos) == pos => prev_char(s, pos),
        (true, true) => line_start(s, pos),
        (true, false) if line_end(s, pos) == pos => next_char(s, pos),
        (true, false) => line_end(s, pos),
    }
}

// ---------------------------------------------------------------------------------- masked text
// What a masked text area needs to work without ever handing the text to the drawing code: positions are
// counted in characters, and what is drawn is made from the count alone.

/// `n` asterisks: what is drawn for `n` characters.
pub fn mask_of(n: usize) -> String {
    "*".repeat(n)
}

/// The byte offset of character `n` of a line; its end when it is shorter.
pub fn byte_of_char(line: &str, n: usize) -> usize {
    line.char_indices().nth(n).map_or(line.len(), |(i, _)| i)
}

/// Move up or down by `lines`, keeping the column `col` (in characters).
pub fn vertical_by_chars(s: &str, c: &mut Cursor, lines: i32, col: usize, select: bool) {
    let mut start = line_start(s, c.pos);
    let mut n = lines;
    while n < 0 && start > 0 {
        start = line_start(s, start - 1);
        n += 1;
    }
    while n > 0 && line_end(s, start) < s.len() {
        start = line_end(s, start) + 1;
        n -= 1;
    }
    let line = &s[start..line_end(s, start)];
    c.go(start + byte_of_char(line, col), select);
}

/// Apply a key press to the field. Up, Down, Page Up and Page Down are left to the caller, which knows
/// the pixel layout; so is every key that is not an editing key.
pub fn handle_key(s: &mut String, c: &mut Cursor, h: &mut History, k: Key, o: Opts, clip: &mut dyn Clipboard) -> Outcome {
    use Outcome::*;
    if o.password {
        h.forbid();
    }
    c.clamp(s);
    if k.alt() {
        return Ignored;
    }
    let (ctrl, shift) = (k.ctrl(), k.shift());
    let changed = |b: bool| if b { Changed } else { Moved };
    let out = match k.code {
        key::LEFT | key::RIGHT => {
            let left = k.code == key::LEFT;
            let to = match (c.selection(), ctrl, shift) {
                (Some((a, b)), false, false) => if left { a } else { b },   // collapse to that end of the selection
                (_, true, _) if o.password => password_step(s, c.pos, left, o.multiline),
                (_, true, _) => if left { prev_word(s, c.pos) } else { next_word(s, c.pos) },
                _ => if left { prev_char(s, c.pos) } else { next_char(s, c.pos) },
            };
            c.go(to, shift);
            Moved
        }
        key::HOME => {
            c.go(if ctrl { 0 } else { line_start(s, c.pos) }, shift);
            Moved
        }
        key::END => {
            c.go(if ctrl { s.len() } else { line_end(s, c.pos) }, shift);
            Moved
        }
        key::BACKSPACE => {
            let a = if !ctrl { prev_char(s, c.pos) } else if o.password { password_step(s, c.pos, true, o.multiline) } else { prev_word(s, c.pos) };
            changed(delete_range(s, c, h, a, c.pos, if ctrl { Kind::Other } else { Kind::Erase }))
        }
        key::DELETE if shift && !ctrl => changed(cut(s, c, h, o, clip)),
        key::DELETE => {
            let b = if !ctrl { next_char(s, c.pos) } else if o.password { password_step(s, c.pos, false, o.multiline) } else { next_word(s, c.pos) };
            changed(delete_range(s, c, h, c.pos, b, Kind::Other))
        }
        key::INSERT if ctrl => {
            copy_selection(s, c, h, o, clip);
            Moved
        }
        key::INSERT if shift => changed(paste(s, c, h, o, clip)),
        key::PASTE => changed(paste(s, c, h, o, clip)),
        key::ENTER if ctrl => Ignored,
        key::ENTER if o.multiline => {
            // keep the indentation of the current line
            let ls = line_start(s, c.selection().map(|(a, _)| a).unwrap_or(c.pos));
            let at = c.selection().map(|(a, _)| a).unwrap_or(c.pos);
            let mut ins = Indent::next_line(h.indent.as_deref(), &s[ls..at]);
            insert(s, c, h, &ins);
            if h.secret {
                wipe_password(&mut ins);
            }
            Changed
        }
        key::ENTER => Submit,
        key::TAB if o.multiline && !ctrl => {
            let unit = String::from(h.unit());
            insert(s, c, h, &unit);
            Changed
        }
        code if ctrl => {
            let command = match (char::from_u32(code).unwrap_or('\0'), shift) {
                ('a', false) => EditCommand::SelectAll,
                ('c', false) => EditCommand::Copy,
                ('x', false) => EditCommand::Cut,
                ('v', false) => EditCommand::Paste,
                ('z', false) => EditCommand::Undo,
                ('y', false) | ('z', true) => EditCommand::Redo,
                _ => return Ignored,
            };
            changed(apply_edit(command, s, c, h, o, clip))
        }
        _ => return Ignored,
    };
    if out != Changed {
        h.seal();
    }
    out
}

// -------------------------------------------------------------------------------------------- tests

// ---------------------------------------------------------------------- soft wrap

/// The rows of `text` in a view `cols` characters wide (the faces are fixed-width): `(start, end)` byte
/// offsets of each row, without the line break. A line breaks after the last space that fits, a word longer
/// than a row is cut, and one space just past the edge stays on its row, where nobody sees it. A row that
/// was wrapped ends where the next one starts. `cols` 0 means no wrapping: one row per line.
pub fn layout_rows(text: &str, cols: usize) -> Vec<(usize, usize)> {
    let mut rows = Vec::new();
    let mut start = 0;
    for line in text.split('\n') {
        let end = start + line.len();
        let mut a = start;
        while cols > 0 {
            // the byte just past `cols` characters; none: the rest fits
            let Some((n, c)) = text[a..end].char_indices().nth(cols) else { break };
            let lim = a + n;
            let cut = if c == ' ' { lim + 1 } else { text[a..lim].rfind(' ').map_or(lim, |i| a + i + 1) };
            if cut >= end {
                break;
            }
            rows.push((a, cut));
            a = cut;
        }
        rows.push((a, end));
        start = end + 1;
    }
    rows
}

/// Bring `rows`, made from a text of `old_len` bytes, to `text`, in which only the bytes `from..to` are new:
/// the lines they touch are wrapped again and the rows after them move with the text.
pub fn rewrap(rows: &mut Vec<(usize, usize)>, text: &str, cols: usize, from: usize, to: usize, old_len: usize) {
    let (from, to) = (floor_boundary(text, from), floor_boundary(text, to.max(from)));
    let start = line_start(text, from);
    let end = line_end(text, to);
    // where the same place was: what follows the changed bytes is the old text, moved
    let Some(old_end) = (end + old_len).checked_sub(text.len()) else {
        *rows = layout_rows(text, cols);
        return;
    };
    let first = rows.partition_point(|r| r.0 < start);
    let after = rows.partition_point(|r| r.0 <= old_end);
    let delta = text.len().wrapping_sub(old_len);
    rows[after..].iter_mut().for_each(|r| *r = (r.0.wrapping_add(delta), r.1.wrapping_add(delta)));
    rows.splice(first..after, layout_rows(&text[start..end], cols).into_iter().map(|r| (r.0 + start, r.1 + start)));
}

/// The row that holds byte offset `pos`: the last one that starts at or before it.
pub fn row_of(rows: &[(usize, usize)], pos: usize) -> usize {
    rows.partition_point(|r| r.0 <= pos).saturating_sub(1)
}

/// The offset in row `row` that is `col` characters from its start, or the last one that belongs to the row
/// when it is shorter. (The end of a wrapped row is the start of the next one, so it does not belong.)
pub fn pos_in_row(text: &str, rows: &[(usize, usize)], row: usize, col: usize) -> usize {
    let (a, e) = rows[row];
    let p = text[a..e].char_indices().nth(col).map_or(e, |(i, _)| a + i);
    let wrapped = rows.get(row + 1).is_some_and(|next| next.0 == e);
    if wrapped && p == e && e > a {
        prev_char(text, e)
    } else {
        p
    }
}

/// Move the caret up or down by `n` rows, to column `col` of the target row.
pub fn move_rows(text: &str, rows: &[(usize, usize)], c: &mut Cursor, n: i32, col: usize, select: bool) {
    let row = (row_of(rows, c.pos) as i64 + n as i64).clamp(0, rows.len() as i64 - 1) as usize;
    c.go(pos_in_row(text, rows, row, col), select);
}

// ---------------------------------------------------------------------- marking what was searched for

/// The byte ranges of `text` where `needle` occurs, without regard to case, in order and without overlap.
/// Characters are compared one to one after lower-casing, so a range can differ from `needle` in length.
pub fn find_all_ignore_case(text: &str, needle: &str) -> Vec<(usize, usize)> {
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let want: Vec<char> = needle.chars().map(low).collect();
    let mut found = Vec::new();
    if want.is_empty() {
        return found;
    }
    let mut at = 0;
    while at < text.len() {
        let mut chars = text[at..].chars();
        let mut end = at;
        let matched = want.iter().all(|&w| chars.next().is_some_and(|c| {
            end += c.len_utf8();
            low(c) == w
        }));
        if matched {
            found.push((at, end));
            at = end;
        } else {
            at = next_char(text, at);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrapping_the_touched_lines_gives_what_wrapping_the_whole_text_gives() {
        let mut text = String::from("one two three four five\n\nsix seven eight nine ten eleven twelve\né é é é é é é é é\nlast");
        let mut rows = layout_rows(&text, 8);
        let pieces = ["x", " word ", "\n", "é", "a much longer run of words\nand more", "", "  "];
        let mut seed = 5usize;
        for _ in 0..3000 {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            let a = floor_boundary(&text, (seed >> 8) % (text.len() + 1));
            let b = floor_boundary(&text, a + (seed >> 4) % 12).max(a);
            let with = if text.len() > 600 { "" } else { pieces[seed % pieces.len()] };
            let old_len = text.len();
            text.replace_range(a..b, with);
            rewrap(&mut rows, &text, 8, a, a + with.len(), old_len);
            assert_eq!(rows, layout_rows(&text, 8), "{a}..{b} to {with:?} in {text:?}");
        }
    }

    fn shown(text: &str, cols: usize) -> Vec<&str> {
        layout_rows(text, cols).iter().map(|&(a, e)| &text[a..e]).collect()
    }

    #[test]
    fn rows_without_wrapping_are_the_lines() {
        assert_eq!(shown("", 0), [""]);
        assert_eq!(shown("one two three", 0), ["one two three"]);
        assert_eq!(shown("a\n\nb\n", 0), ["a", "", "b", ""]);
    }

    #[test]
    fn rows_break_after_a_space_and_cut_long_words() {
        assert_eq!(shown("one two three", 8), ["one two ", "three"]);
        assert_eq!(shown("one two three", 7), ["one two ", "three"]);
        assert_eq!(shown("one two three", 6), ["one ", "two ", "three"]);
        assert_eq!(shown("abcdefgh ij", 3), ["abc", "def", "gh ", "ij"]);
        assert_eq!(shown("abc", 3), ["abc"]);
        assert_eq!(shown("abc ", 3), ["abc "]);
        assert_eq!(shown("abcd", 1), ["a", "b", "c", "d"]);
        assert_eq!(shown("ab\ncd ef", 3), ["ab", "cd ", "ef"]);
    }

    #[test]
    fn rows_cover_every_character_and_split_only_between_characters() {
        let text = "Tiếng Việt có dấu và một_từ_rất_dài_không_có_khoảng_trắng nào\n\nhết ";
        for cols in 1..30 {
            let rows = layout_rows(text, cols);
            let mut at = 0;
            for &(a, e) in &rows {
                assert!(a == at || (a == at + 1 && &text[at..a] == "\n"), "cols {cols}");
                assert!(text[a..e].chars().count() <= cols + 1, "cols {cols}");
                at = e;
            }
            assert_eq!(at, text.len());
        }
    }

    #[test]
    fn moving_by_rows_stays_in_the_row() {
        let text = "one two three\nx";
        let rows = layout_rows(text, 6); // "one ", "two ", "three", "x"
        assert_eq!(pos_in_row(text, &rows, 0, 9), 3); // the end of a wrapped row belongs to the next one
        assert_eq!(pos_in_row(text, &rows, 2, 9), 13);
        let mut c = Cursor::at(2);
        move_rows(text, &rows, &mut c, 1, 2, false);
        assert_eq!(c.pos, 6);
        move_rows(text, &rows, &mut c, 10, 2, false);
        assert_eq!(c.pos, text.len());
        move_rows(text, &rows, &mut c, -10, 0, true);
        assert_eq!((c.pos, c.selection()), (0, Some((0, text.len()))));
    }

    #[test]
    fn matches_are_found_without_regard_to_case() {
        assert_eq!(find_all_ignore_case("Milk and MILK, milkmilk", "milk"), [(0, 4), (9, 13), (15, 19), (19, 23)]);
        assert_eq!(find_all_ignore_case("Đi ĐI đi", "đi"), [(0, 3), (4, 7), (8, 11)]);
        assert_eq!(find_all_ignore_case("aaaa", "aa"), [(0, 2), (2, 4)]);
        assert!(find_all_ignore_case("abc", "").is_empty() && find_all_ignore_case("", "a").is_empty());
        assert!(find_all_ignore_case("ab", "abc").is_empty());
    }

    struct Clip(Option<String>, Option<(String, u32)>);    // ordinary text; secret text with its time to live
    impl Clipboard for Clip {
        fn get(&mut self) -> Option<String> {
            self.0.clone()
        }
        fn set(&mut self, t: &str) -> bool {
            // as the system's clipboard: more than it holds is refused
            if t.len() > 1024 {
                return false;
            }
            self.0 = Some(String::from(t));
            true
        }
        fn set_secret(&mut self, t: &str, ttl_ms: u32) -> bool {
            self.1 = Some((String::from(t), ttl_ms));
            true
        }
    }

    struct Field {
        s: String,
        c: Cursor,
        h: History,
        o: Opts,
        clip: Clip,
    }

    const CTRL: u8 = MOD_CTRL;
    const SHIFT: u8 = MOD_SHIFT;

    #[test]
    fn the_line_index_follows_every_edit() {
        let mut f = Field::new("one\ntwo\n\nthree");
        f.h.sync_lines(&f.s);
        let pieces = ["", "a", "\n", "xy\nz", "\n\n\n", "é€", "a long stretch without a break, repeated for good measure "];
        let mut seed = 0x9e3779b9u32;
        let mut random = move |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % below.max(1)
        };
        let boundary = |s: &str, mut i: usize| {
            while !s.is_char_boundary(i) {
                i -= 1;
            }
            i
        };
        for step in 0..20_000 {
            match random(10) {
                0 | 1 => {
                    undo(&mut f.s, &mut f.c, &mut f.h);
                }
                2 => {
                    redo(&mut f.s, &mut f.c, &mut f.h);
                }
                3 => {
                    backspace(&mut f.s, &mut f.c, &mut f.h);
                }
                4 => {
                    let a = boundary(&f.s, random(f.s.len() + 1));
                    let b = boundary(&f.s, (a + random(40)).min(f.s.len()));
                    f.c = Cursor { pos: b, anchor: Some(a) };
                    delete_selection(&mut f.s, &mut f.c, &mut f.h);
                }
                _ => {
                    f.c = Cursor::at(boundary(&f.s, random(f.s.len() + 1)));
                    insert(&mut f.s, &mut f.c, &mut f.h, pieces[random(pieces.len())]);
                }
            }
            assert!(f.h.lines().describes(&f.s) || { f.h.sync_lines(&f.s); false }, "step {}: the index was dropped", step);
            let mut fresh = Lines::default();
            fresh.build(&f.s);
            assert_eq!(f.h.lines().starts, fresh.starts, "step {}", step);
        }
        let n = f.h.lines().count();
        assert_eq!(f.h.lines().line(n - 1).1, f.s.len());
        assert_eq!(f.h.lines().line_of(f.s.len()), n - 1);
    }

    #[test]
    fn a_secret_is_indexed_anew_and_keeps_no_history() {
        let mut f = Field::new("");
        f.h.forbid_with_cap(64);
        secret_prepare(&mut f.s, 64);
        f.o.multiline = true;
        for piece in ["ab\n", "cd\n", "e"] {
            f.h.sync_lines(&f.s);
            insert(&mut f.s, &mut f.c, &mut f.h, piece);
        }
        f.h.sync_lines(&f.s);
        assert_eq!((f.h.lines().count(), f.h.lines().line(2)), (3, (6, 7)));
        assert!(!f.h.can_undo() && !undo(&mut f.s, &mut f.c, &mut f.h));
    }

    #[test]
    fn an_edit_grows_a_large_text_by_little() {
        let mut f = Field::new(&"x".repeat(1 << 20));
        f.c = Cursor::at(0);
        insert(&mut f.s, &mut f.c, &mut f.h, "y");
        assert!(f.s.capacity() <= f.s.len() + f.s.len() / 16 + 128, "{}", f.s.capacity());
        assert!(!f.h.take_short_of_memory());
    }

    #[test]
    fn a_text_swapped_from_outside_is_indexed_again() {
        let mut h = History::default();
        let (a, b) = (String::from("a\nb"), String::from("abc"));
        h.sync_lines(&a);
        assert!(!h.lines().describes(&b), "the same length, another text");
        h.sync_lines(&b);
        assert_eq!(h.lines().count(), 1);
    }

    #[test]
    fn a_cut_the_clipboard_refuses_keeps_the_text() {
        let long = "x".repeat(2000);
        let mut f = Field::new(&long);
        f.c = Cursor { pos: long.len(), anchor: Some(0) };
        f.clip.0 = Some(String::from("before"));
        assert!(!cut(&mut f.s, &mut f.c, &mut f.h, f.o, &mut f.clip));
        assert_eq!((f.s.as_str(), f.c.selection()), (long.as_str(), Some((0, 2000))));
        assert_eq!(f.clip.0.as_deref(), Some("before"));
        assert!(!f.h.can_undo(), "nothing was changed");
    }

    impl Field {
        fn new(text: &str) -> Field {
            Field { s: String::from(text), c: Cursor::at(text.len()), h: History::default(), o: Opts::default(), clip: Clip(None, None) }
        }
        fn multi(text: &str) -> Field {
            let mut f = Field::new(text);
            f.o.multiline = true;
            f
        }
        fn key(&mut self, code: u32, mods: u8) -> Outcome {
            handle_key(&mut self.s, &mut self.c, &mut self.h, Key { code, mods }, self.o, &mut self.clip)
        }
        fn ctrl(&mut self, ch: char) -> Outcome {
            self.key(ch as u32, CTRL)
        }
        fn typ(&mut self, text: &str) {
            for ch in text.chars() {
                type_char(&mut self.s, &mut self.c, &mut self.h, ch, self.o);
            }
        }
        fn sel(&self) -> &str {
            selected_text(&self.s, &self.c).unwrap_or("")
        }
    }

    #[test]
    fn typing_and_backspace() {
        let mut f = Field::new("");
        f.typ("hello");
        assert_eq!(f.s, "hello");
        assert_eq!(f.key(key::BACKSPACE, 0), Outcome::Changed);
        assert_eq!((f.s.as_str(), f.c.pos), ("hell", 4));
        f.c = Cursor::at(0);
        assert_eq!(f.key(key::BACKSPACE, 0), Outcome::Moved);
        assert_eq!(f.key(key::DELETE, 0), Outcome::Changed);
        assert_eq!(f.s, "ell");
    }

    #[test]
    fn utf8_is_never_split() {
        let mut f = Field::new("tiếng Việt");
        f.key(key::BACKSPACE, 0);
        f.key(key::BACKSPACE, 0);
        assert_eq!(f.s, "tiếng Vi");
        f.key(key::HOME, 0);
        f.key(key::RIGHT, 0);
        f.key(key::RIGHT, 0);
        f.key(key::RIGHT, 0);
        assert_eq!(f.c.pos, "tiế".len());
        f.key(key::LEFT, SHIFT);
        assert_eq!(f.sel(), "ế");
        f.key(key::DELETE, 0);
        assert_eq!(f.s, "ting Vi");
        f.typ("ế");
        assert_eq!(f.s, "tiếng Vi");
        f.c = Cursor { pos: 3, anchor: Some(4) };       // inside the 3-byte character: clamped, not a panic
        f.key(key::RIGHT, SHIFT);
        assert!(f.s.is_char_boundary(f.c.pos));
    }

    #[test]
    fn movement() {
        let mut f = Field::multi("one two\nthree  four_5 !\nend");
        f.key(key::HOME, CTRL);
        assert_eq!(f.c.pos, 0);
        f.key(key::END, 0);
        assert_eq!(f.c.pos, 7);
        f.key(key::RIGHT, 0);
        f.key(key::END, 0);
        assert_eq!(&f.s[..f.c.pos], "one two\nthree  four_5 !");
        f.key(key::HOME, 0);
        assert_eq!(f.c.pos, 8);
        f.key(key::RIGHT, CTRL);
        assert_eq!(&f.s[f.c.pos..f.c.pos + 4], "four");
        f.key(key::RIGHT, CTRL);
        assert_eq!(&f.s[f.c.pos..], "end");                  // '_' is part of a word; symbols and line breaks are skipped
        f.key(key::LEFT, CTRL);
        assert_eq!(&f.s[f.c.pos..f.c.pos + 6], "four_5");
        f.key(key::LEFT, CTRL);
        assert_eq!(&f.s[f.c.pos..f.c.pos + 5], "three");
        f.key(key::END, CTRL);
        assert_eq!(f.c.pos, f.s.len());
        assert_eq!(f.key(key::UP, 0), Outcome::Ignored);     // vertical movement belongs to the widget
    }

    #[test]
    fn selection() {
        let mut f = Field::new("alpha beta gamma");
        f.key(key::LEFT, CTRL | SHIFT);
        assert_eq!(f.sel(), "gamma");
        f.key(key::LEFT, CTRL | SHIFT);
        assert_eq!(f.sel(), "beta gamma");
        f.key(key::RIGHT, SHIFT);
        assert_eq!(f.sel(), "eta gamma");
        f.key(key::LEFT, 0);                                 // collapses to the left end
        assert_eq!((f.c.pos, f.c.anchor), (7, None));
        f.key(key::HOME, SHIFT);
        assert_eq!(f.sel(), "alpha b");
        f.typ("X");                                          // typing replaces the selection
        assert_eq!(f.s, "Xeta gamma");
        f.ctrl('a');
        assert_eq!(f.sel(), "Xeta gamma");
        f.key(key::BACKSPACE, 0);
        assert_eq!(f.s, "");
        f.typ("abc");
        f.key(key::END, 0);
        f.key(key::HOME, SHIFT);
        f.key(key::DELETE, 0);
        assert_eq!(f.s, "");
    }

    #[test]
    fn words() {
        assert_eq!(word_at("one two", 1), (0, 3));
        assert_eq!(word_at("one two", 3), (3, 4));           // the space
        assert_eq!(word_at("one two", 7), (4, 7));           // at the end: the last word
        assert_eq!(word_at("a+b", 1), (1, 2));
        assert_eq!(word_at("xin chào", 5), (4, "xin chào".len()));
        assert_eq!(word_at("", 0), (0, 0));
        let mut f = Field::new("one two  three");
        f.key(key::BACKSPACE, CTRL);
        assert_eq!(f.s, "one two  ");
        f.key(key::BACKSPACE, CTRL);
        assert_eq!(f.s, "one ");
        f.key(key::HOME, 0);
        f.key(key::DELETE, CTRL);
        assert_eq!(f.s, "");
    }

    #[test]
    fn undo_redo() {
        let mut f = Field::new("");
        f.typ("hello world");
        f.ctrl('z');
        assert_eq!(f.s, "hello ");                           // one step per word (with the spaces after it)
        f.ctrl('z');
        assert_eq!((f.s.as_str(), f.c.pos), ("", 0));
        assert_eq!(f.ctrl('z'), Outcome::Moved);             // nothing left
        f.ctrl('y');
        f.key('z' as u32, CTRL | SHIFT);
        assert_eq!((f.s.as_str(), f.c.pos), ("hello world", 11));
        f.key(key::BACKSPACE, 0);
        f.key(key::BACKSPACE, 0);
        f.key(key::BACKSPACE, 0);
        assert_eq!(f.s, "hello wo");
        f.ctrl('z');                                         // a run of Backspace is one step
        assert_eq!((f.s.as_str(), f.c.pos), ("hello world", 11));
        f.ctrl('a');
        f.typ("x");
        assert_eq!(f.s, "x");
        f.ctrl('z');
        assert_eq!(f.sel(), "hello world");                  // the selection comes back too
        f.typ("y");
        assert_eq!(f.ctrl('y'), Outcome::Moved);             // a new edit drops the redo steps
        assert_eq!(f.s, "y");
    }

    #[test]
    fn undo_survives_outside_changes() {
        let mut f = Field::new("");
        f.typ("abc");
        f.s = String::from("something else");               // the app replaced the text
        f.c = Cursor::at(3);
        assert_eq!(f.ctrl('z'), Outcome::Moved);
        assert_eq!(f.s, "something else");
        f.typ("!");
        f.ctrl('z');
        assert_eq!(f.s, "something else");
    }

    #[test]
    fn caret_moves_split_undo_steps() {
        let mut f = Field::new("");
        f.typ("ab");
        f.key(key::LEFT, 0);
        f.typ("cd");
        assert_eq!(f.s, "acdb");
        f.ctrl('z');
        assert_eq!(f.s, "ab");
        f.ctrl('z');
        assert_eq!(f.s, "");
    }

    #[test]
    fn clipboard() {
        let mut f = Field::new("copy me please");
        f.c = Cursor { pos: 7, anchor: Some(5) };
        assert_eq!(f.ctrl('c'), Outcome::Moved);
        assert_eq!(f.clip.0.as_deref(), Some("me"));
        assert_eq!(f.s, "copy me please");
        f.key(key::END, 0);
        f.ctrl('v');
        assert_eq!(f.s, "copy me pleaseme");
        f.c = Cursor { pos: 4, anchor: Some(0) };
        assert_eq!(f.ctrl('x'), Outcome::Changed);
        assert_eq!((f.s.as_str(), f.clip.0.as_deref()), (" me pleaseme", Some("copy")));
        f.ctrl('a');
        f.ctrl('v');                                         // paste replaces the selection
        assert_eq!(f.s, "copy");
        f.ctrl('z');
        assert_eq!(f.s, " me pleaseme");
        f.c = Cursor::at(0);
        assert_eq!(f.ctrl('c'), Outcome::Moved);             // nothing selected: the clipboard is kept
        assert_eq!(f.clip.0.as_deref(), Some("copy"));
        f.clip.0 = None;
        assert_eq!(f.ctrl('v'), Outcome::Moved);             // empty clipboard
    }

    #[test]
    fn paste_line_breaks() {
        let mut f = Field::new("");
        f.clip.0 = Some(String::from("a\r\nb\tc\u{7}"));
        f.ctrl('v');
        assert_eq!(f.s, "ab\tc");
        let mut m = Field::multi("");
        m.clip.0 = Some(String::from("a\r\nb"));
        m.ctrl('v');
        assert_eq!(m.s, "a\nb");
    }

    #[test]
    fn the_systems_paste_event() {
        let mut f = Field::new("ab");
        f.clip.0 = Some(String::from("cd\nef"));
        assert_eq!(f.key(key::PASTE, 0), Outcome::Changed);   // as Ctrl+V: one line, at the caret
        assert_eq!(f.s, "abcdef");
    }

    #[test]
    fn enter_and_tab() {
        let mut f = Field::new("x");
        assert_eq!(f.key(key::ENTER, 0), Outcome::Submit);
        assert_eq!(f.key(key::TAB, 0), Outcome::Ignored);
        let mut m = Field::multi("    indented");
        m.key(key::ENTER, 0);
        m.typ("y");
        m.key(key::TAB, 0);
        assert_eq!(m.s, "    indented\n    y    ");
    }

    #[test]
    fn password_mode() {
        let mut f = Field::new("s3cret word");
        f.o.password = true;
        f.ctrl('a');
        f.ctrl('c');
        assert_eq!(f.clip.0, None);
        assert_eq!(f.ctrl('x'), Outcome::Moved);
        assert_eq!(f.s, "s3cret word");
        f.key(key::END, 0);
        f.key(key::LEFT, CTRL);
        assert_eq!(f.c.pos, 0);                              // no word boundaries
        f.clip.0 = Some(String::from("pw"));
        f.ctrl('a');
        f.ctrl('v');                                         // pasting into it is allowed
        assert_eq!(f.s, "pw");
    }

    /// The whole buffer of a string, text and spare room.
    fn buffer(s: &String) -> &[u8] {
        unsafe { core::slice::from_raw_parts(s.as_ptr(), s.capacity()) }
    }

    fn password(text: &str) -> Field {
        let mut f = Field::new("");
        f.o.password = true;
        f.typ(text);
        f
    }

    #[test]
    fn password_has_no_undo_history() {
        let mut f = password("hunter2");
        assert!(!f.h.can_undo() && !f.h.can_redo());
        f.ctrl('z');
        assert_eq!(f.s, "hunter2");                          // Ctrl+Z does nothing
        f.ctrl('y');
        f.key('z' as u32, CTRL | SHIFT);
        assert_eq!(f.s, "hunter2");
        f.key(key::BACKSPACE, 0);
        f.ctrl('a');
        f.key(key::DELETE, 0);
        f.ctrl('z');
        assert_eq!(f.s, "");                                 // deleted text cannot be brought back either
        assert!(!f.h.can_undo() && !f.h.can_redo());

        // a field that becomes a password field forgets what it recorded
        let mut g = Field::new("");
        g.typ("visible");
        assert!(g.h.can_undo());
        g.o.password = true;
        g.typ("!");
        assert!(!g.h.can_undo());
        g.ctrl('z');
        assert_eq!(g.s, "visible!");
    }

    #[test]
    fn password_buffer_never_moves_or_grows() {
        let mut f = password("a");
        let (ptr, cap) = (f.s.as_ptr(), f.s.capacity());
        assert!(cap >= PASSWORD_MAX);
        for i in 1..PASSWORD_MAX {
            f.typ(if i % 7 == 0 { "9" } else { "x" });
            assert_eq!((f.s.as_ptr(), f.s.capacity()), (ptr, cap));
        }
        assert_eq!(f.s.len(), PASSWORD_MAX);
        f.typ("y");                                          // full: refused, nothing changes
        assert_eq!(f.s.len(), PASSWORD_MAX);
        f.clip.0 = Some(String::from("zz"));
        f.ctrl('v');
        assert_eq!(f.s.len(), PASSWORD_MAX);
        f.key(key::HOME, 0);
        f.key(key::DELETE, 0);
        f.typ("\u{e9}");                                     // two bytes do not fit into one free byte
        assert_eq!(f.s.len(), PASSWORD_MAX - 1);
        f.typ("q");
        assert_eq!(f.s.len(), PASSWORD_MAX);
        f.ctrl('a');
        f.clip.0 = Some(String::from("replaced"));
        f.ctrl('v');                                         // replacing the selection fits
        assert_eq!(f.s, "replaced");
        assert_eq!((f.s.as_ptr(), f.s.capacity()), (ptr, cap));

        // a string that already has text and too little room is moved once, with its text
        let mut s = String::from("short");
        password_prepare(&mut s);
        assert!(s == "short" && s.capacity() >= PASSWORD_MAX);
        let p = s.as_ptr();
        password_prepare(&mut s);
        assert_eq!(s.as_ptr(), p);
    }

    #[test]
    fn password_bytes_are_wiped() {
        let mut f = password("correct horse");
        f.key(key::BACKSPACE, 0);
        f.key(key::BACKSPACE, 0);
        assert_eq!(f.s, "correct hor");
        assert!(buffer(&f.s)[f.s.len()..].iter().all(|b| *b == 0));     // nothing of "se" is left behind
        f.ctrl('a');
        f.typ("x");                                          // typing over the selection
        assert!(f.s == "x" && buffer(&f.s)[1..].iter().all(|b| *b == 0));

        f.typ("yz");
        let (ptr, cap) = (f.s.as_ptr(), f.s.capacity());
        wipe_password(&mut f.s);                             // the explicit wipe: empty, all zeros, same buffer
        assert!(f.s.is_empty() && (f.s.as_ptr(), f.s.capacity()) == (ptr, cap));
        assert!(buffer(&f.s).iter().all(|b| *b == 0));

        f.c = Cursor::at(0);
        f.typ("again");
        f.s.clear();                                         // the app emptied the string itself ...
        assert!(buffer(&f.s).iter().any(|b| *b != 0));
        password_prepare(&mut f.s);                          // ... the field cleans up on its next frame
        assert!(buffer(&f.s).iter().all(|b| *b == 0));

        let mut secret = SecretText::default();
        secret.text.push_str("dropped");
        drop(secret);                                        // wipes in Drop (not observable here: it must only not crash)
    }

    #[test]
    fn password_never_reaches_the_clipboard() {
        let mut f = password("s3cret");
        f.ctrl('a');
        f.ctrl('c');
        f.ctrl('x');
        f.key(key::INSERT, CTRL);
        f.key(key::DELETE, SHIFT);
        assert_eq!(f.clip.0, None);
        f.clip.0 = Some(String::from("other"));
        f.ctrl('c');
        assert_eq!(f.clip.0.as_deref(), Some("other"));      // and what is on the clipboard is not replaced
    }

    /// A secret editor's field: several lines, at most `max` bytes.
    fn secret(max: usize) -> Field {
        let mut f = Field::multi("");
        f.h.forbid_with_cap(max);
        secret_prepare(&mut f.s, max);
        f
    }

    #[test]
    fn secret_editor_records_no_history() {
        let mut f = secret(64);
        f.typ("api key");
        f.key(key::ENTER, 0);
        f.typ("line two");
        f.key(key::BACKSPACE, CTRL);
        assert!(f.h.is_secret() && !f.h.can_undo() && !f.h.can_redo());
        f.ctrl('z');
        f.ctrl('y');
        assert_eq!(f.s, "api key\nline ");
        f.o.password = true;                                 // a later forbid() does not change the limit
        f.typ("x");
        f.o.password = false;
        f.typ("0123456789012345678901234567890123456789012345678901234567890123456789");
        assert_eq!(f.s.len(), 64);                           // still 64, not the password limit: the rest is refused
    }

    #[test]
    fn secret_editor_buffer_never_moves_or_grows() {
        let mut f = secret(64);
        let (ptr, cap) = (f.s.as_ptr(), f.s.capacity());
        assert!(cap >= 64);
        for _ in 0..64 {
            f.typ("k");
            assert_eq!((f.s.as_ptr(), f.s.capacity()), (ptr, cap));
        }
        f.typ("k");
        f.key(key::ENTER, 0);
        assert_eq!(f.s.len(), 64);                           // full: typing and Enter are refused
        f.clip.0 = Some(String::from("0123456789"));
        f.key(key::HOME, CTRL);
        for _ in 0..9 {
            f.key(key::DELETE, 0);
        }
        f.ctrl('v');
        assert_eq!(f.s.len(), 55);                           // 10 bytes into 9 free: the paste is refused whole
        f.clip.0 = Some(String::from("two\nlines"));
        f.ctrl('v');
        assert!(f.s.len() == 64 && f.s.starts_with("two\nlines"));   // 9 bytes fit, line break kept
        assert_eq!((f.s.as_ptr(), f.s.capacity()), (ptr, cap));
        f.ctrl('a');
        f.typ("z");
        assert!(f.s == "z" && buffer(&f.s)[1..].iter().all(|b| *b == 0));
        assert_eq!((f.s.as_ptr(), f.s.capacity()), (ptr, cap));
    }

    #[test]
    fn secret_editor_wipes_on_new_text() {
        let mut f = secret(32);
        f.typ("first secret, quite long");
        let (ptr, cap) = (f.s.as_ptr(), f.s.capacity());
        assign(&mut f.s, &f.h, "new");                       // what Editor::set_text does
        assert!(f.s == "new" && (f.s.as_ptr(), f.s.capacity()) == (ptr, cap));
        assert!(buffer(&f.s)[3..].iter().all(|b| *b == 0));  // nothing of the first text is left
        assign(&mut f.s, &f.h, "this text is longer than thirty-two bytes");
        assert!(f.s.is_empty() && buffer(&f.s).iter().all(|b| *b == 0));     // too long: refused, field empty
        assign(&mut f.s, &f.h, "");
        assert!(f.s.is_empty() && (f.s.as_ptr(), f.s.capacity()) == (ptr, cap));

        let mut plain = Field::new("abc");                   // an ordinary field just gets the new string
        assign(&mut plain.s, &plain.h, "replaced");
        assert_eq!(plain.s, "replaced");
    }

    #[test]
    fn secret_editor_copies_only_as_a_clipboard_secret() {
        let mut f = secret(64);
        f.typ("token-123");
        f.ctrl('a');
        assert_eq!(f.ctrl('c'), Outcome::Moved);
        f.key(key::INSERT, CTRL);
        f.ctrl('x');
        f.key(key::DELETE, SHIFT);
        assert!(f.clip.0.is_none() && f.clip.1.is_none());   // no time to live set: nothing is copied ...
        assert_eq!(f.s, "token-123");                        // ... and cut removes nothing
        f.h.set_copy_ttl(30000);
        f.ctrl('c');
        assert_eq!(f.clip.1, Some((String::from("token-123"), 30000)));
        assert!(f.clip.0.is_none());                         // never the ordinary clipboard
        f.clip.1 = None;
        f.ctrl('x');
        assert_eq!(f.clip.1, Some((String::from("token-123"), 30000)));
        assert!(f.clip.0.is_none() && f.s.is_empty() && buffer(&f.s).iter().all(|b| *b == 0));

        let mut plain = Field::new("abc");                   // an ordinary field still uses the ordinary clipboard
        plain.ctrl('a');
        plain.ctrl('c');
        assert!(plain.clip.0.as_deref() == Some("abc") && plain.clip.1.is_none());
    }

    #[test]
    fn flag_bits_in_mods_do_not_change_what_a_key_does() {
        const FLAG: u8 = 0x80;                               // a reserved bit above MOD_MASK
        let mut f = Field::new("one two");
        f.key('a' as u32, CTRL | FLAG);
        assert_eq!(f.sel(), "one two");                      // Ctrl+A
        f.key('c' as u32, CTRL | FLAG);
        assert_eq!(f.clip.0.as_deref(), Some("one two"));    // Ctrl+C
        f.key(key::END, FLAG);
        f.key(key::LEFT, CTRL | SHIFT | FLAG);
        assert_eq!(f.sel(), "two");                          // Ctrl+Shift+Left
        f.key(key::BACKSPACE, FLAG);
        assert_eq!(f.s, "one ");
        f.key('z' as u32, CTRL | FLAG);
        assert_eq!(f.s, "one two");                          // Ctrl+Z
        assert!(Key { code: key::ESC, mods: FLAG }.plain() && !Key { code: key::ESC, mods: SHIFT | FLAG }.plain());
        assert_eq!(f.key(key::ENTER, FLAG), Outcome::Submit);
    }

    #[test]
    fn other_keys_are_left_to_the_app() {
        let mut f = Field::new("abc");
        assert_eq!(f.ctrl('s'), Outcome::Ignored);
        assert_eq!(f.key('c' as u32, MOD_ALT), Outcome::Ignored);
        assert_eq!(f.key(key::ESC, 0), Outcome::Ignored);
        assert_eq!(f.key(key::F1, 0), Outcome::Ignored);
        assert_eq!(f.key('c' as u32, CTRL | SHIFT), Outcome::Ignored);
        assert_eq!(type_char(&mut f.s, &mut f.c, &mut f.h, '\u{8}', f.o), Outcome::Ignored);
        assert_eq!(f.s, "abc");
    }

    // ---- masked secret editor: the options a text area uses while it is masked

    fn masked_secret(text: &str) -> Field {
        let mut f = Field::multi("");
        f.h.forbid_with_cap(64);
        secret_prepare(&mut f.s, 64); // as Editor::secret: a bare reserve() leaves the buffer uninitialised
        f.o.password = true;
        f.typ(text);
        f
    }

    #[test]
    fn masked_positions_count_characters_not_bytes() {
        let line = "mật khẩu";
        assert_eq!(mask_of(line.chars().count()), "********");
        assert_eq!(&line[byte_of_char(line, 4)..], "khẩu");
        assert_eq!(byte_of_char(line, 99), line.len());
        let s = "ngắn\nmột dòng dài hơn\nx";
        let mut c = Cursor::at(byte_of_char(s, 3)); // line 1, column 3
        vertical_by_chars(s, &mut c, 1, 3, false);
        assert_eq!(s[..c.pos].chars().count(), 8);
        vertical_by_chars(s, &mut c, 1, 3, true); // a shorter line: its end, selecting
        assert_eq!((c.pos, c.selection().is_some()), (s.len(), true));
        vertical_by_chars(s, &mut c, -9, 1, false);
        assert_eq!(c.pos, 1);
    }

    #[test]
    fn nothing_masked_reaches_the_clipboard() {
        let mut f = masked_secret("hé\nsecret");
        f.h.set_copy_ttl(30_000);
        f.ctrl('a');
        f.ctrl('c');
        f.ctrl('x');
        f.key(key::INSERT, CTRL);
        f.key(key::DELETE, SHIFT);
        assert_eq!((f.clip.0.clone(), f.clip.1.clone()), (None, None));
        assert_eq!(f.s, "hé\nsecret");
        // shown again, it copies as a secret editor does
        f.o.password = false;
        f.ctrl('a');
        f.ctrl('c');
        assert_eq!(f.clip.0, None);
        assert_eq!(f.clip.1, Some((String::from("hé\nsecret"), 30_000)));
    }

    #[test]
    fn masked_word_steps_show_no_words_and_stay_on_their_line() {
        let mut f = masked_secret("one two\nthree four");
        f.key(key::LEFT, CTRL);
        assert_eq!(f.c.pos, 8); // the start of the line, not of the word
        f.key(key::BACKSPACE, CTRL);
        assert_eq!(f.s, "one twothree four"); // at the start of a line only the break goes
        f.key(key::DELETE, CTRL);
        assert_eq!(f.s, "one two");
    }

    #[test]
    fn a_paste_that_does_not_fit_is_reported_once() {
        let mut f = masked_secret("abc");
        f.clip.0 = Some("x".repeat(62));
        f.ctrl('v');
        assert_eq!(f.s, "abc");
        assert!(f.h.take_paste_refused());
        assert!(!f.h.take_paste_refused());
        f.clip.0 = Some(String::from("de"));
        f.ctrl('v');
        assert_eq!((f.s.as_str(), f.h.take_paste_refused()), ("abcde", false));
    }

    #[test]
    fn what_a_masked_editor_no_longer_holds_is_zeroed() {
        let mut f = masked_secret("abcdef");
        f.key(key::BACKSPACE, 0);
        f.ctrl('a');
        f.key(key::BACKSPACE, 0);
        let spare = unsafe { core::slice::from_raw_parts(f.s.as_ptr(), f.s.capacity()) };
        assert!(spare.iter().all(|&b| b == 0));
    }

    const COMMANDS: [EditCommand; 6] =
        [EditCommand::Undo, EditCommand::Redo, EditCommand::Cut, EditCommand::Copy, EditCommand::Paste, EditCommand::SelectAll];

    fn allowed(state: EditState) -> Vec<EditCommand> {
        COMMANDS.into_iter().filter(|&c| state.allows(c)).collect()
    }

    const FACTS: EditFacts = EditFacts { selection: true, empty: false, read_only: false, clipboard: true };

    #[test]
    fn edit_commands_follow_the_field() {
        let mut s = String::new();
        let mut c = Cursor::at(0);
        let mut h = History::default();
        let o = Opts::default();
        let mut clip = Clip(None, None);
        let nothing = EditFacts { selection: false, empty: true, read_only: false, clipboard: false };
        assert!(allowed(edit_state(nothing, &h, o)).is_empty());

        type_char(&mut s, &mut c, &mut h, 'a', o);
        assert!(edit_state(FACTS, &h, o).undo && !edit_state(FACTS, &h, o).redo);
        assert!(!apply_edit(EditCommand::SelectAll, &mut s, &mut c, &mut h, o, &mut clip));
        assert!(apply_edit(EditCommand::Cut, &mut s, &mut c, &mut h, o, &mut clip));
        assert_eq!((s.as_str(), clip.0.as_deref()), ("", Some("a")));
        assert!(apply_edit(EditCommand::Paste, &mut s, &mut c, &mut h, o, &mut clip));
        assert!(apply_edit(EditCommand::Undo, &mut s, &mut c, &mut h, o, &mut clip));
        assert_eq!(s, "");
        assert!(edit_state(FACTS, &h, o).redo);
        assert!(apply_edit(EditCommand::Redo, &mut s, &mut c, &mut h, o, &mut clip));
        assert_eq!(s, "a");

        let fixed = EditFacts { read_only: true, ..FACTS };
        assert_eq!(allowed(edit_state(fixed, &h, o)), [EditCommand::Copy, EditCommand::SelectAll]);
    }

    #[test]
    fn a_password_field_never_copies_cuts_or_undoes() {
        let mut s = String::new();
        password_prepare(&mut s);
        let mut c = Cursor::at(0);
        let mut h = History::default();
        let o = Opts { multiline: false, password: true };
        let mut clip = Clip(Some(String::from("pw")), None);
        assert!(apply_edit(EditCommand::Paste, &mut s, &mut c, &mut h, o, &mut clip));
        assert_eq!(allowed(edit_state(FACTS, &h, o)), [EditCommand::Paste, EditCommand::SelectAll]);
        assert!(!h.can_undo());
        apply_edit(EditCommand::SelectAll, &mut s, &mut c, &mut h, o, &mut clip);
        for command in [EditCommand::Copy, EditCommand::Cut, EditCommand::Undo] {
            assert!(!apply_edit(command, &mut s, &mut c, &mut h, o, &mut clip));
        }
        assert_eq!((s.as_str(), clip.0.as_deref()), ("pw", Some("pw")));
    }
}
