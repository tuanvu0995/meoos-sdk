//! The colors of one line, from the line itself and the state the line before left.

use super::lang::Quote;
use super::Language;

/// Lines longer than this get no colors; comments and strings still open and close in them.
pub const LINE_MAX: usize = 10_000;

/// What a piece of text is. Text that is nothing of these is not reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Comment,
    String,
    Keyword,
    Type,
    Constant,
    Number,
    Function,
}

/// What is open at the end of a line: nothing, or a block comment with its depth, or a string with its number
/// of `#`. Four bytes, so that a large text can keep one for every line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct State(u32);

const COMMENT: u32 = 1;
const STRING: u32 = 2;
const COUNT_MAX: u32 = 0xFFFF;

impl State {
    fn of(what: u32, which: usize, count: u32) -> State {
        State(what | (which as u32) << 2 | count.min(COUNT_MAX) << 8)
    }
    fn what(self) -> u32 {
        self.0 & 3
    }
    fn which(self) -> usize {
        (self.0 >> 2 & 0x3F) as usize
    }
    fn count(self) -> u32 {
        self.0 >> 8
    }
}

/// The longest start of a comment or string at `at`.
enum Open {
    Line,
    Block(usize),
    /// A string, the bytes its start takes and its number of `#`.
    Quote(usize, usize, u32),
    /// A character literal, whole.
    Char,
}

/// The bytes of the character literal that `rest` begins with: the start, one character or escape, the end.
fn char_literal(q: &Quote, rest: &str) -> Option<usize> {
    let body = rest.strip_prefix(q.start.as_str())?;
    let mut chars = body.chars();
    let first = chars.next()?;
    if q.escape == Some(first) {
        match chars.next()? {
            'x' => (0..2).for_each(|_| take_if(&mut chars, |c| c.is_ascii_hexdigit())),
            'u' if chars.as_str().starts_with('{') => {
                chars.next();
                (0..6).for_each(|_| take_if(&mut chars, |c| c.is_ascii_hexdigit()));
                chars.next().filter(|&c| c == '}')?;
            }
            'u' => (0..4).for_each(|_| take_if(&mut chars, |c| c.is_ascii_hexdigit())),
            _ => {}
        }
    } else if body.starts_with(q.end.as_str()) {
        return None;
    }
    chars.as_str().starts_with(q.end.as_str()).then(|| rest.len() - chars.as_str().len() + q.end.len())
}

fn take_if(chars: &mut core::str::Chars, wanted: impl Fn(char) -> bool) {
    if chars.clone().next().is_some_and(wanted) {
        chars.next();
    }
}

fn opening(l: &Language, line: &str, at: usize) -> Option<(Open, usize)> {
    let rest = &line[at..];
    let mut best: Option<(Open, usize)> = None;
    let mut offer = |o: Open, len: usize| {
        if best.as_ref().map_or(true, |b| len > b.1) {
            best = Some((o, len));
        }
    };
    for c in &l.line_comments {
        let free = !c.spaced || line[..at].chars().next_back().map_or(true, char::is_whitespace);
        if free && rest.starts_with(c.sign.as_str()) {
            offer(Open::Line, c.sign.len());
        }
    }
    for (i, b) in l.block_comments.iter().enumerate() {
        if rest.starts_with(&b.start) {
            offer(Open::Block(i), b.start.len());
        }
    }
    for (i, q) in l.strings.iter().enumerate() {
        if q.one_char {
            if let Some(len) = char_literal(q, rest) {
                offer(Open::Char, len);
            }
        } else if q.raw_hash {
            let Some(last) = q.start.chars().next_back() else { continue };
            let head = &q.start[..q.start.len() - last.len_utf8()];
            let Some(after) = rest.strip_prefix(head) else { continue };
            let hashes = after.len() - after.trim_start_matches('#').len();
            if after[hashes..].starts_with(last) {
                let len = head.len() + hashes + last.len_utf8();
                offer(Open::Quote(i, len, hashes as u32), len);
            }
        } else if rest.starts_with(&q.start) {
            offer(Open::Quote(i, q.start.len(), 0), q.start.len());
        }
    }
    best
}

/// Where the open comment or string ends in `line`, from `at`: the byte after it and the state then, or the end
/// of the line with what is still open.
fn close(l: &Language, line: &str, mut at: usize, state: State) -> (usize, State) {
    let bytes = line.as_bytes();
    if state.what() == COMMENT {
        let Some(block) = l.block_comments.get(state.which()) else { return (at, State::default()) };
        let mut depth = state.count().max(1);
        while at < bytes.len() {
            if bytes[at..].starts_with(block.end.as_bytes()) {
                at += block.end.len();
                depth -= 1;
                if depth == 0 {
                    return (at, State::default());
                }
            } else if block.nested && bytes[at..].starts_with(block.start.as_bytes()) {
                at += block.start.len();
                depth += 1;
            } else {
                at += 1;
            }
        }
        return (bytes.len(), State::of(COMMENT, state.which(), depth));
    }
    let Some(q) = l.strings.get(state.which()) else { return (at, State::default()) };
    let hashes = state.count() as usize;
    let mut escaped_end = false;
    while at < bytes.len() {
        if let Some(e) = q.escape.filter(|_| !q.raw_hash) {
            let mut buf = [0u8; 4];
            let e = e.encode_utf8(&mut buf).as_bytes();
            if bytes[at..].starts_with(e) {
                let after = at + e.len();
                // a doubled quote as the escape ("" in SQL) is an escape only when doubled
                let doubled = q.end.as_bytes() == e;
                if !doubled || bytes[after..].starts_with(e) {
                    escaped_end = after >= bytes.len();
                    // the escaped character, whole
                    at = after + line.get(after..).and_then(|r| r.chars().next()).map_or(0, char::len_utf8);
                    continue;
                }
            }
        }
        if bytes[at..].starts_with(q.end.as_bytes()) {
            let after = at + q.end.len();
            if !q.raw_hash || bytes[after..].iter().take(hashes).filter(|&&b| b == b'#').count() == hashes {
                return (after + if q.raw_hash { hashes } else { 0 }, State::default());
            }
        }
        at += 1;
    }
    // a string goes on to the next line when it may, or when the line ends in its escape
    let goes_on = q.multiline || escaped_end;
    (bytes.len(), if goes_on { state } else { State::default() })
}

/// The key a line begins with, if the language has keys: a name or dotted name after white space or "- ",
/// followed by one of the signs.
fn line_key(l: &Language, line: &str, word_part: &impl Fn(char) -> bool) -> Option<(usize, usize)> {
    if l.line_keys.is_empty() {
        return None;
    }
    let mut rest = line.trim_start();
    while let Some(item) = rest.strip_prefix("- ") {
        rest = item.trim_start();
    }
    let from = line.len() - rest.len();
    let after = rest.trim_start_matches(|c: char| word_part(c) || c == '.');
    let end = line.len() - after.len();
    let after = after.trim_start();
    (end > from && l.line_keys.iter().any(|k| after.starts_with(k.as_str()))).then_some((from, end))
}

/// Color `line` (without its line break): `emit` gets each colored range in order. Returns the state for the
/// next line.
pub fn scan_line(l: &Language, mut state: State, line: &str, mut emit: impl FnMut(usize, usize, Kind)) -> State {
    let colored = line.len() <= LINE_MAX;
    let bytes = line.as_bytes();
    let word_start = |c: char| c.is_alphabetic() || c == '_' || l.word_chars.contains(&c);
    let word_part = |c: char| c.is_alphanumeric() || c == '_' || l.word_chars.contains(&c);
    let mut at = 0;
    if state.what() != 0 {
        let kind = if state.what() == COMMENT { Kind::Comment } else { Kind::String };
        let (end, next) = close(l, line, 0, state);
        if colored && end > 0 {
            emit(0, end, kind);
        }
        (at, state) = (end, next);
    } else if colored {
        // a sign like the # of C colors its word at the start of a line
        let start = line.len() - line.trim_start().len();
        if let Some(sign) = l.line_starts.iter().find(|s| line[start..].starts_with(s.as_str())) {
            let after = start + sign.len();
            let rest = line[after..].trim_start_matches([' ', '\t']);
            let from = line.len() - rest.len();
            let end = from + rest.len() - rest.trim_start_matches(word_part).len();
            emit(start, end, Kind::Keyword);
            at = end;
        } else if let Some((from, end)) = line_key(l, line, &word_part) {
            emit(from, end, Kind::Function);
            at = end;
        }
    }
    while at < bytes.len() {
        if l.opens[bytes[at] as usize / 64] >> (bytes[at] % 64) & 1 != 0 && line.is_char_boundary(at) {
            if let Some((open, len)) = opening(l, line, at) {
                match open {
                    Open::Line => {
                        if colored {
                            emit(at, bytes.len(), Kind::Comment);
                        }
                        return State::default();
                    }
                    Open::Block(i) => {
                        let (end, next) = close(l, line, at + len, State::of(COMMENT, i, 1));
                        if colored {
                            emit(at, end, Kind::Comment);
                        }
                        (at, state) = (end, next);
                    }
                    Open::Char => {
                        if colored {
                            emit(at, at + len, Kind::String);
                        }
                        at += len;
                    }
                    Open::Quote(i, len, hashes) => {
                        let (end, next) = close(l, line, at + len, State::of(STRING, i, hashes));
                        if colored {
                            emit(at, end, Kind::String);
                        }
                        (at, state) = (end, next);
                    }
                }
                continue;
            }
        }
        if !colored {
            at += 1; // only comments and strings matter
            continue;
        }
        let Some(c) = line.get(at..).and_then(|r| r.chars().next()) else {
            at += 1;
            continue;
        };
        if c == '<' && l.tag_names {
            let name = at + 1 + line[at + 1..].starts_with('/') as usize;
            let rest = &line[name..];
            if rest.starts_with(|c: char| c.is_ascii_alphabetic()) {
                let len = rest.len() - rest.trim_start_matches(word_part).len();
                emit(name, name + len, Kind::Keyword);
                at = name + len;
                continue;
            }
        }
        if c.is_ascii_digit() {
            let rest = &line[at..];
            let len = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_alphanumeric() || c == '.' || c == '_').len();
            if l.number {
                emit(at, at + len, Kind::Number);
            }
            at += len;
        } else if word_start(c) {
            let rest = &line[at..];
            let len = rest.len() - rest.trim_start_matches(word_part).len();
            let len = len.max(c.len_utf8());
            let (word, after) = rest.split_at(len);
            let macro_call = l.macro_call && ["!(", "![", "!{"].iter().any(|open| after.starts_with(open));
            let capital = l.capital_types && word.starts_with(char::is_uppercase) && word.contains(char::is_lowercase);
            let mut end = at + len;
            match l.word(word) {
                Some(kind) => emit(at, end, kind),
                None if macro_call => {
                    end += 1; // the mark belongs to the name
                    emit(at, end, Kind::Function);
                }
                None if capital => emit(at, end, Kind::Type),
                None if l.function_call && after.starts_with('(') => emit(at, end, Kind::Function),
                None => {}
            }
            at = end;
        } else {
            at += c.len_utf8();
        }
    }
    state
}
