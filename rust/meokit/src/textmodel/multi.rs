//! Several carets in one text: the edits, the movement, the commands that add carets and the commands that act
//! on whole lines. A child of `textmodel`, which it extends without changing what one caret does: a text with no
//! extra caret never comes here for its keys.
//!
//! The carets are one primary `Cursor` (the newest, the one the view follows) and the extra ones in the order
//! they were added. An edit of all of them builds the new text once, from the pieces between the carets, and is
//! one step of undo that brings every caret back. Secrets and one-line fields take no extra caret.

use super::*;
use alloc::string::String;
use alloc::vec::Vec;

#[path = "multi/lines.rs"]
mod lines;
pub use lines::{line_command, toggle_comment, Comment, LineCommand};

/// The most carets a text takes, the primary one included.
pub const MAX_CARETS: usize = 10_000;

/// One replaced piece of a step: `at` is where it was in the text before the step.
pub(super) struct Part {
    pub(super) at: usize,
    pub(super) removed: String,
    pub(super) inserted: String,
}

/// A step that changed several pieces at once, with the carets on both sides of it (the primary one first).
pub(super) struct Batch {
    pub(super) parts: Vec<Part>,
    before: Vec<Cursor>,
    after: Vec<Cursor>,
}

impl Batch {
    pub(super) fn bytes(&self) -> usize {
        self.parts.iter().map(|p| p.removed.len() + p.inserted.len()).sum()
    }
}

/// The range a caret covers: its selection, or nothing where it stands.
fn span(c: &Cursor) -> (usize, usize) {
    c.selection().unwrap_or((c.pos, c.pos))
}

/// The primary caret first, then the extra ones.
fn all(c: &Cursor, extra: &[Cursor]) -> Vec<Cursor> {
    let mut v = Vec::with_capacity(extra.len() + 1);
    v.push(*c);
    v.extend_from_slice(extra);
    v
}

fn put(c: &mut Cursor, extra: &mut Vec<Cursor>, v: Vec<Cursor>) {
    let mut it = v.into_iter();
    if let Some(first) = it.next() {
        *c = first;
    }
    extra.clear();
    extra.extend(it);
}

/// Indices of `v` in the order of the text.
fn order(v: &[Cursor]) -> Vec<usize> {
    let mut at: Vec<usize> = (0..v.len()).collect();
    at.sort_unstable_by_key(|&i| (span(&v[i]), i));
    at
}

/// Join carets that stand on each other: selections that overlap, a caret at the edge of or inside a selection,
/// two carets at one place. The one that was added earliest keeps its place in the list, so the primary stays.
pub fn merge(c: &mut Cursor, extra: &mut Vec<Cursor>) {
    if extra.is_empty() {
        return;
    }
    let v = all(c, extra);
    let mut keep: Vec<Option<Cursor>> = v.iter().copied().map(Some).collect();
    let mut last: Option<usize> = None;
    for i in order(&v) {
        let Some(j) = last else {
            last = Some(i);
            continue;
        };
        let (Some(a), Some(b)) = (keep[j], keep[i]) else { continue };
        let ((a0, a1), (b0, b1)) = (span(&a), span(&b));
        let touching = b0 < a1 || b0 == a0 || (b0 == b1 && b0 == a1) || (a0 == a1 && a0 == b0);
        if !touching {
            last = Some(i);
            continue;
        }
        let (from, to) = (a0.min(b0), a1.max(b1));
        let (first, second) = if i < j { (i, j) } else { (j, i) };
        // the direction is that of the one that stays
        let forward = keep[first].is_some_and(|k| k.anchor.map_or(true, |x| x <= k.pos));
        let joined = match from == to {
            true => Cursor::at(from),
            false if forward => Cursor { pos: to, anchor: Some(from) },
            false => Cursor { pos: from, anchor: Some(to) },
        };
        keep[first] = Some(joined);
        keep[second] = None;
        last = Some(first);
    }
    put(c, extra, keep.into_iter().flatten().collect());
}

// ------------------------------------------------------------------------------------------ one pass

/// `s` with the pieces `(at, length, with)` replaced, which are in order and do not overlap. `None` without
/// the memory for it.
fn rebuilt<'a>(s: &str, pieces: impl Iterator<Item = (usize, usize, &'a str)> + Clone) -> Option<String> {
    let (gone, come) = pieces.clone().fold((0, 0), |(g, n), (_, len, with)| (g + len, n + with.len()));
    let mut out = String::new();
    let size = s.len() - gone + come;
    out.try_reserve_exact(size + size / 16 + 64).ok()?;
    let mut from = 0;
    for (at, len, with) in pieces {
        out.push_str(&s[from..at]);
        out.push_str(with);
        from = at + len;
    }
    out.push_str(&s[from..]);
    Some(out)
}

/// Make `parts` one step: change the text, record it with the carets before and after, and move the carets.
/// False, with everything as it was, without the memory for it or when there is nothing to change.
fn apply(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, mut parts: Vec<Part>, mut after: Vec<Cursor>, kind: Kind) -> bool {
    parts.retain(|p| !(p.removed.is_empty() && p.inserted.is_empty()));
    if parts.is_empty() || h.secret {
        return false;
    }
    h.check(s);
    let Some(new) = rebuilt(s, parts.iter().map(|p| (p.at, p.removed.len(), p.inserted.as_str()))) else {
        h.short = true;
        return false;
    };
    let before = all(c, extra);
    let indexed = h.lines.describes(s);
    let (first, last) = (&parts[0], &parts[parts.len() - 1]);
    let grown = parts.iter().map(|p| p.inserted.len() as isize - p.removed.len() as isize).sum::<isize>();
    let (from, old_end) = (first.at, last.at + last.removed.len());
    h.touch(from, old_end - from, (old_end as isize + grown) as usize - from);
    h.bytes -= h.redo.iter().map(Edit::size).sum::<usize>();
    h.redo.clear();
    *s = new;
    if indexed {
        h.lines.build(s);
    }
    // a selection that reached past a line that is now the last one ends with the text
    after.iter_mut().for_each(|x| x.clamp(s));
    let merged = h.open == Some(kind) && kind == Kind::Type && join_typing(h, &parts, &before, &after);
    if !merged {
        let batch = Batch { parts, before, after: after.clone() };
        h.bytes += batch.bytes();
        h.undo.push(Edit::of_batch(batch));
    }
    put(c, extra, after);
    merge(c, extra);
    h.open = Some(kind);
    h.len = s.len();
    h.trim();
    true
}

/// Typed characters go into the step before when every caret goes on where it was: a word and the spaces after
/// it are one step, as with one caret.
fn join_typing(h: &mut History, parts: &[Part], before: &[Cursor], after: &[Cursor]) -> bool {
    let Some(batch) = h.undo.last_mut().and_then(|e| e.batch.as_deref_mut()) else { return false };
    let space = |t: &str| t.chars().next_back().is_some_and(char::is_whitespace);
    let goes_on = batch.after == before
        && batch.parts.len() == parts.len()
        && batch.parts.iter().zip(parts).all(|(old, new)| {
            old.removed.is_empty() && new.removed.is_empty() && !(space(&old.inserted) && !space(&new.inserted)) && !new.inserted.contains('\n')
        });
    if !goes_on {
        return false;
    }
    for (old, new) in batch.parts.iter_mut().zip(parts) {
        old.inserted.push_str(&new.inserted);
        h.bytes += new.inserted.len();
    }
    batch.after = after.to_vec();
    true
}

/// Undo (`back`) or redo a batch. The carets it gives back are left in the history for the caller.
pub(super) fn replay(s: &mut String, h: &mut History, batch: &Batch, back: bool) -> bool {
    let new = if back {
        // where each inserted piece stands now: moved by all that changed before it
        let mut shift = 0isize;
        let now: Vec<(usize, usize, &str)> = batch
            .parts
            .iter()
            .map(|p| {
                let at = (p.at as isize + shift) as usize;
                shift += p.inserted.len() as isize - p.removed.len() as isize;
                (at, p.inserted.len(), p.removed.as_str())
            })
            .collect();
        rebuilt(s, now.iter().copied())
    } else {
        rebuilt(s, batch.parts.iter().map(|p| (p.at, p.removed.len(), p.inserted.as_str())))
    };
    let Some(new) = new else {
        h.short = true;
        return false;
    };
    let indexed = h.lines.describes(s);
    let (from, len) = (batch.parts.first().map_or(0, |p| p.at), s.len());
    *s = new;
    h.touch(from, len - from, s.len() - from);
    if indexed {
        h.lines.build(s);
    }
    h.restored = Some(if back { batch.before.clone() } else { batch.after.clone() });
    true
}

/// Replace at every caret: `change` says for the caret number `i` (in the order of the text) which range goes and
/// what comes instead. Ranges that overlap become one. Each caret ends up after what it put there.
fn edit(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, kind: Kind, mut change: impl FnMut(&str, usize, &Cursor) -> (usize, usize, String)) -> bool {
    let v = all(c, extra);
    let mut parts: Vec<Part> = Vec::with_capacity(v.len());
    // for each caret: which part is its own
    let mut part_of = alloc::vec![0usize; v.len()];
    let mut end = 0;
    for (n, i) in order(&v).into_iter().enumerate() {
        let (a, b, with) = change(s, n, &v[i]);
        match parts.last_mut() {
            Some(last) if a < end || (a == b && a == last.at && last.removed.is_empty()) => {
                if b > end {
                    last.removed.push_str(&s[end..b]);
                    end = b;
                }
            }
            _ => {
                parts.push(Part { at: a, removed: String::from(&s[a..b]), inserted: with });
                end = b;
            }
        }
        part_of[i] = parts.len() - 1;
    }
    let mut shift = 0isize;
    let ends: Vec<usize> = parts
        .iter()
        .map(|p| {
            let at = (p.at as isize + shift) as usize + p.inserted.len();
            shift += p.inserted.len() as isize - p.removed.len() as isize;
            at
        })
        .collect();
    let after = part_of.iter().map(|&p| Cursor::at(ends[p])).collect();
    apply(s, c, extra, h, parts, after, kind)
}

/// Put `text` at every caret, over its selection.
pub fn type_all(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, text: &str) -> bool {
    let selected = c.selection().is_some() || extra.iter().any(|e| e.selection().is_some());
    let kind = if selected { Kind::Other } else { Kind::Type };
    let rule = h.indent.clone();
    edit(s, c, extra, h, kind, |s, _, cur| {
        let (mut a, b) = span(cur);
        if let (true, Some(ch)) = (a == b, text.chars().next()) {
            a = Indent::outdented(rule.as_deref(), s, a, ch);
        }
        (a, b, String::from(text))
    })
}

/// A new line at every caret, each with the indentation of its own line.
pub fn enter_all(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History) -> bool {
    let rule = h.indent.clone();
    edit(s, c, extra, h, Kind::Other, |s, _, cur| {
        let (a, b) = span(cur);
        (a, b, Indent::next_line(rule.as_deref(), &s[line_start(s, a)..a]))
    })
}

/// Backspace (`back`) or Delete at every caret, by a character or a word.
pub fn erase_all(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, back: bool, word: bool) -> bool {
    edit(s, c, extra, h, Kind::Other, |s, _, cur| {
        let (a, b) = match cur.selection() {
            Some(range) => range,
            None if back => (if word { prev_word(s, cur.pos) } else { prev_char(s, cur.pos) }, cur.pos),
            None => (cur.pos, if word { next_word(s, cur.pos) } else { next_char(s, cur.pos) }),
        };
        (a, b, String::new())
    })
}

/// What Copy takes: the selections in the order of the text, one to a line. `None` when nothing is selected.
pub fn selected_all(s: &str, c: &Cursor, extra: &[Cursor]) -> Option<String> {
    let v = all(c, extra);
    let mut out = String::new();
    let mut any = false;
    for i in order(&v) {
        if let Some((a, b)) = v[i].selection() {
            if any {
                out.push('\n');
            }
            out.push_str(&s[a..b]);
            any = true;
        }
    }
    any.then_some(out)
}

pub fn copy_all(s: &str, c: &Cursor, extra: &[Cursor], clip: &mut dyn Clipboard) -> bool {
    selected_all(s, c, extra).is_some_and(|t| clip.set(&t))
}

pub fn cut_all(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, clip: &mut dyn Clipboard) -> bool {
    copy_all(s, c, extra, clip)
        && edit(s, c, extra, h, Kind::Other, |_, _, cur| {
            let (a, b) = span(cur);
            (a, b, String::new())
        })
}

/// Paste: as many lines as there are carets give one line to each, anything else goes whole to each.
pub fn paste_all(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, clip: &mut dyn Clipboard) -> bool {
    let Some(mut t) = clip.get() else { return false };
    t.retain(|ch| ch == '\n' || ch == '\t' || !ch.is_control());
    if t.is_empty() {
        return false;
    }
    let lines: Vec<&str> = t.strip_suffix('\n').unwrap_or(&t).split('\n').collect();
    let each = lines.len() == extra.len() + 1;
    // the whole text to every caret must fit in memory before the first copy is made
    if !each && String::new().try_reserve(t.len().saturating_mul(extra.len() + 1)).is_err() {
        h.short = true;
        return false;
    }
    edit(s, c, extra, h, Kind::Other, |_, n, cur| {
        let (a, b) = span(cur);
        (a, b, String::from(if each { lines[n] } else { t.as_str() }))
    })
}

/// A key press for a text with extra carets. `Ignored` leaves it to the caller, as `handle_key` does (Up, Down,
/// the page keys, Escape, shortcuts of the app).
pub fn handle_key_all(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, k: Key, o: Opts, clip: &mut dyn Clipboard) -> Outcome {
    use Outcome::*;
    if k.alt() {
        return Ignored;
    }
    let changed = |b: bool| if b { Changed } else { Moved };
    let (ctrl, shift) = (k.ctrl(), k.shift());
    let out = match k.code {
        key::LEFT | key::RIGHT | key::HOME | key::END => {
            let mut v = all(c, extra);
            for cur in &mut v {
                handle_key(s, cur, h, k, o, clip);
            }
            put(c, extra, v);
            merge(c, extra);
            Moved
        }
        key::BACKSPACE => changed(erase_all(s, c, extra, h, true, ctrl)),
        key::DELETE if shift && !ctrl => changed(cut_all(s, c, extra, h, clip)),
        key::DELETE => changed(erase_all(s, c, extra, h, false, ctrl)),
        key::INSERT if ctrl => {
            copy_all(s, c, extra, clip);
            Moved
        }
        key::INSERT if shift => changed(paste_all(s, c, extra, h, clip)),
        key::ENTER if !ctrl => changed(enter_all(s, c, extra, h)),
        key::TAB if !ctrl && !shift => {
            let unit = String::from(h.unit());
            changed(type_all(s, c, extra, h, &unit))
        }
        code if ctrl => match (char::from_u32(code).unwrap_or('\0'), shift) {
            ('c', false) => {
                copy_all(s, c, extra, clip);
                Moved
            }
            ('x', false) => changed(cut_all(s, c, extra, h, clip)),
            ('v', false) => changed(paste_all(s, c, extra, h, clip)),
            // one caret's business: undo and redo bring their own carets, Select All leaves one
            ('a', false) | ('z', _) | ('y', false) => {
                extra.clear();
                return handle_key(s, c, h, k, o, clip);
            }
            _ => return Ignored,
        },
        _ => return Ignored,
    };
    if out != Changed {
        h.seal();
    }
    out
}

// -------------------------------------------------------------------------------------- adding carets

/// Make `new` the primary caret and keep the others. False when there are as many as a text takes.
pub fn add(c: &mut Cursor, extra: &mut Vec<Cursor>, new: Cursor) -> bool {
    if extra.len() + 1 >= MAX_CARETS {
        return false;
    }
    extra.push(*c);
    *c = new;
    merge(c, extra);
    true
}

/// Take back the caret added last.
pub fn drop_last(c: &mut Cursor, extra: &mut Vec<Cursor>) -> bool {
    match extra.pop() {
        Some(previous) => {
            *c = previous;
            true
        }
        None => false,
    }
}

/// Is the range free of every selection?
fn free(taken: &[(usize, usize)], a: usize, b: usize) -> bool {
    let next = taken.partition_point(|t| t.0 < b);
    next == 0 || taken[next - 1].1 <= a
}

fn taken(c: &Cursor, extra: &[Cursor]) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = all(c, extra).iter().filter_map(Cursor::selection).collect();
    v.sort_unstable();
    v
}

/// What the commands that add matches look for: the primary selection, or else the word at the primary caret,
/// which is then selected (that is all the first Ctrl+D does).
fn wanted(s: &str, c: &mut Cursor) -> Option<(usize, usize, bool)> {
    if let Some((a, b)) = c.selection() {
        return Some((a, b, false));
    }
    let word = |i: usize| s[i..].chars().next().is_some_and(is_word);
    let at = if word(c.pos) { c.pos } else if c.pos > 0 && word(prev_char(s, c.pos)) { prev_char(s, c.pos) } else { return None };
    let (a, b) = word_at(s, at);
    *c = Cursor { pos: b, anchor: Some(a) };
    Some((a, b, true))
}

/// Ctrl+D: select the word, then with each call add the next place with the same text, going round at the end.
/// False when there is no further place or no room for another caret.
pub fn add_next_match(s: &str, c: &mut Cursor, extra: &mut Vec<Cursor>) -> bool {
    let Some((a, b, first)) = wanted(s, c) else { return false };
    if first {
        return true;
    }
    let (needle, taken) = (&s[a..b], taken(c, extra));
    for (from, to) in [(b, s.len()), (0, b)] {
        let mut at = from;
        while let Some(found) = s.get(at..to).and_then(|t| t.find(needle)).map(|i| at + i) {
            if free(&taken, found, found + needle.len()) {
                return add(c, extra, Cursor { pos: found + needle.len(), anchor: Some(found) });
            }
            at = next_char(s, found);
        }
    }
    false
}

/// Ctrl+Shift+L: a selection at every place with the same text. The number of carets afterwards; `Err` when
/// there were more places than a text takes carets.
pub fn select_all_matches(s: &str, c: &mut Cursor, extra: &mut Vec<Cursor>) -> Result<usize, usize> {
    let Some((a, b, _)) = wanted(s, c) else { return Ok(extra.len() + 1) };
    let needle = &s[a..b];
    let mut full = false;
    let own = *c;
    extra.clear();
    // those that overlap the primary selection are left to it
    for (at, _) in s.match_indices(needle) {
        if at < b && at + needle.len() > a {
            continue;
        }
        if extra.len() + 1 >= MAX_CARETS {
            full = true;
            break;
        }
        extra.push(Cursor { pos: at + needle.len(), anchor: Some(at) });
    }
    *c = own;
    let n = extra.len() + 1;
    if full { Err(n) } else { Ok(n) }
}

/// The character column of `pos` in its line.
fn column(s: &str, pos: usize) -> usize {
    s[line_start(s, pos)..pos].chars().count()
}

/// Ctrl+Alt+Up or Down: a caret one line above the highest (or below the lowest), in the column of that caret.
pub fn add_vertical(s: &str, c: &mut Cursor, extra: &mut Vec<Cursor>, down: bool) -> bool {
    let v = all(c, extra);
    let edge = if down { v.iter().map(|x| x.pos).max() } else { v.iter().map(|x| x.pos).min() }.unwrap_or(c.pos);
    let ls = line_start(s, edge);
    let target = if down {
        let le = line_end(s, edge);
        if le >= s.len() {
            return false;
        }
        le + 1
    } else {
        if ls == 0 {
            return false;
        }
        line_start(s, ls - 1)
    };
    // the column of the primary caret: a short line in between does not pull the next carets to the left
    let line = &s[target..line_end(s, target)];
    add(c, extra, Cursor::at(target + byte_of_char(line, column(s, c.pos))))
}

// ------------------------------------------------------------------------------------- up and down

/// The column each extra caret wants to be in while it moves up and down, kept across shorter lines: what the
/// last such move left, by the position it left the caret at. Any other key or a press forgets it.
#[derive(Default)]
pub struct Columns(Vec<(usize, i32)>);

impl Columns {
    pub fn forget(&mut self) {
        self.0.clear();
    }

    /// Move every caret of `extra` with `go`, each to its own column: the remembered one, or else `column_of`
    /// the place it is at.
    pub fn vertical(&mut self, extra: &mut [Cursor], column_of: impl Fn(usize) -> i32, mut go: impl FnMut(&mut Cursor, i32)) {
        let mut next = Vec::with_capacity(extra.len());
        for c in extra {
            let want = match self.0.binary_search_by_key(&c.pos, |m| m.0) {
                Ok(i) => self.0[i].1,
                Err(_) => column_of(c.pos),
            };
            go(c, want);
            next.push((c.pos, want));
        }
        next.sort_unstable_by_key(|m| m.0);
        self.0 = next;
    }
}

// --------------------------------------------------------------------------------------------- mouse

/// Alt+click at `pos`: take away the caret or selection that is there (never the last one), else add a caret.
/// True when one was added, so that a drag goes on to select from it.
pub fn toggle_at(c: &mut Cursor, extra: &mut Vec<Cursor>, pos: usize) -> bool {
    let hit = |x: &Cursor| {
        let (a, b) = span(x);
        a <= pos && pos <= b
    };
    if hit(c) {
        if let Some(other) = extra.pop() {
            *c = other;
        }
        return false;
    }
    if let Some(i) = extra.iter().position(hit) {
        extra.remove(i);
        return false;
    }
    add(c, extra, Cursor::at(pos))
}

/// A column selection between two corners, each as (row, column in characters). `row(i)` is the range of row `i`.
/// A row shorter than the left edge of the column has no caret; where one ends inside the column its selection
/// ends there. The primary caret is that of the row of the second corner, else the nearest to it.
pub fn column_select(s: &str, row: impl Fn(usize) -> (usize, usize), from: (usize, usize), to: (usize, usize), c: &mut Cursor, extra: &mut Vec<Cursor>) {
    let (left, right) = (from.1.min(to.1), from.1.max(to.1));
    let backwards = to.1 < from.1;
    let mut v = Vec::new();
    let rows = from.0.abs_diff(to.0) + 1;
    for n in 0..rows {
        // from the pointer's row towards the other corner, so that the first is the primary one
        let i = if to.0 >= from.0 { to.0 - n } else { to.0 + n };
        let (a, e) = row(i);
        let line = &s[a..e];
        if line.chars().count() < left {
            continue;
        }
        let (x, y) = (a + byte_of_char(line, left), a + byte_of_char(line, right));
        v.push(match x == y {
            true => Cursor::at(x),
            false if backwards => Cursor { pos: x, anchor: Some(y) },
            false => Cursor { pos: y, anchor: Some(x) },
        });
        if v.len() == MAX_CARETS {
            break;
        }
    }
    put(c, extra, v);
}

/// Drop the dragged text `a..b` at `to`, moving it or copying it, as one step. The dropped text is selected.
/// Nothing happens inside the dragged text itself.
pub fn drop_text(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, (a, b): (usize, usize), to: usize, copy: bool) -> bool {
    if h.secret || a >= b || (to > a && to < b) || (!copy && (to == a || to == b)) {
        return false;
    }
    let moved = String::from(&s[a..b]);
    let len = moved.len();
    let insert = Part { at: to, removed: String::new(), inserted: moved.clone() };
    let cut = Part { at: a, removed: moved, inserted: String::new() };
    let (parts, at) = match copy {
        true => (alloc::vec![insert], to),
        false if to < a => (alloc::vec![insert, cut], to),
        false => (alloc::vec![cut, insert], to - len),
    };
    extra.clear();
    apply(s, c, extra, h, parts, alloc::vec![Cursor { pos: at + len, anchor: Some(at) }], Kind::Other)
}

#[cfg(test)]
#[path = "multi/tests.rs"]
mod tests;
