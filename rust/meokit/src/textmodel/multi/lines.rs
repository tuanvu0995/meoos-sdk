//! The commands that act on the whole lines of every caret: move, duplicate, delete, indent. Each is one step.

use super::*;
use alloc::string::String;
use alloc::vec::Vec;

/// The blocks of whole lines that the carets touch, in order, neighbours joined: `(start, end)` without the last
/// line break. A selection that ends at the start of a line does not touch that line.
fn blocks(s: &str, v: &[Cursor]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for i in order(v) {
        let (a, mut b) = span(&v[i]);
        if b > a && line_start(s, b) == b {
            b -= 1;
        }
        let (from, to) = (line_start(s, a), line_end(s, b));
        match out.last_mut() {
            Some(last) if from <= last.1 + 1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

/// What a command on whole lines does.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LineCommand {
    MoveUp,
    MoveDown,
    Duplicate,
    Delete,
    Indent,
    Unindent,
}

/// Run a command on the lines of every caret, as one step. True when the text changed.
pub fn line_command(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, command: LineCommand) -> bool {
    use LineCommand::*;
    if h.secret {
        return false;
    }
    let v = all(c, extra);
    let mut parts: Vec<Part> = Vec::new();
    // how the positions of a caret move: (from, to, by) on the old text, for positions in `from..=to`
    let mut moves: Vec<(usize, usize, isize)> = Vec::new();
    let mut after = v.clone();
    let replace = |at: usize, end: usize, with: String| Part { at, removed: String::from(&s[at..end]), inserted: with };
    match command {
        MoveUp | MoveDown => {
            for (from, to) in blocks(s, &v) {
                if command == MoveUp {
                    if from == 0 {
                        continue;
                    }
                    let other = line_start(s, from - 1);
                    let with = [&s[from..to], "\n", &s[other..from - 1]].concat();
                    parts.push(replace(other, to, with));
                    moves.push((from, to, -((from - other) as isize)));
                } else {
                    if to >= s.len() {
                        continue;
                    }
                    let other = line_end(s, to + 1);
                    let with = [&s[to + 1..other], "\n", &s[from..to]].concat();
                    parts.push(replace(from, other, with));
                    moves.push((from, to, (other - to) as isize));
                }
            }
        }
        Duplicate => {
            let mut before = 0;
            for (from, to) in blocks(s, &v) {
                let copy = ["\n", &s[from..to]].concat();
                before += copy.len();
                moves.push((from, to, before as isize));
                parts.push(Part { at: to, removed: String::new(), inserted: copy });
            }
        }
        Delete => {
            let mut gone = 0;
            let mut ranges = Vec::new();
            for (from, to) in blocks(s, &v) {
                // with its own line break; the last line takes the one before it
                let (a, b) = if to < s.len() { (from, to + 1) } else { (from.saturating_sub(1), to) };
                ranges.push((from, to, a, b, gone));
                gone += b - a;
                parts.push(replace(a, b, String::new()));
            }
            let Some(new) = rebuilt(s, parts.iter().map(|p| (p.at, p.removed.len(), ""))) else {
                h.short = true;
                return false;
            };
            for (cur, out) in v.iter().zip(&mut after) {
                let i = ranges.partition_point(|r| r.0 <= cur.pos).saturating_sub(1);
                let (from, _, a, _, gone) = ranges[i];
                // the same column of the line that took its place
                let start = line_start(&new, (a - gone).min(new.len()).max(0));
                let start = if from > a { line_start(&new, a - gone) } else { start };
                let line = &new[start..line_end(&new, start)];
                *out = Cursor::at(start + byte_of_char(line, column(s, cur.pos.max(from))));
            }
            return apply(s, c, extra, h, parts, after, Kind::Other);
        }
        Indent | Unindent => {
            let unit = String::from(h.unit());
            for (from, to) in blocks(s, &v) {
                let mut at = from;
                loop {
                    let end = line_end(s, at);
                    if command == Indent {
                        if end > at {
                            parts.push(Part { at, removed: String::new(), inserted: unit.clone() });
                        }
                    } else {
                        let line = &s[at..end];
                        let n = if line.starts_with('\t') { 1 } else { line.bytes().take(unit.len().max(1)).take_while(|&b| b == b' ').count() };
                        if n > 0 {
                            parts.push(replace(at, at + n, String::new()));
                        }
                    }
                    if end >= to {
                        break;
                    }
                    at = end + 1;
                }
            }
            follow(&parts, &v, &mut after);
            return apply(s, c, extra, h, parts, after, Kind::Other);
        }
    }
    // the carets of a moved or copied block go with it
    for out in &mut after {
        let shifted = |p: usize, start: usize| -> usize {
            let n = moves.partition_point(|m| m.0 <= start);
            match n.checked_sub(1).map(|i| moves[i]) {
                Some((_, to, by)) if start <= to => (p as isize + by) as usize,
                // a caret of a block that did not move: after the copies before it
                Some((_, _, by)) if command == Duplicate => (p as isize + by) as usize,
                _ => p,
            }
        };
        let start = span(out).0;
        out.pos = shifted(out.pos, start);
        out.anchor = out.anchor.map(|a| shifted(a, start));
    }
    apply(s, c, extra, h, parts, after, Kind::Other)
}

/// Move the carets `v` with the pieces put in and taken out of their lines, into `after`. The start of a
/// selection stays in front of what is put in there.
fn follow(parts: &[Part], v: &[Cursor], after: &mut [Cursor]) {
    let mut shifts = Vec::with_capacity(parts.len());
    let mut total = 0isize;
    for p in parts {
        shifts.push(total);
        total += p.inserted.len() as isize - p.removed.len() as isize;
    }
    let map = |p: usize, stays: bool| -> usize {
        let n = parts.partition_point(|part| part.at < p);
        if let Some(part) = parts.get(n).filter(|part| part.at == p && !stays && part.removed.is_empty()) {
            return (p as isize + shifts[n]) as usize + part.inserted.len();
        }
        let Some(part) = n.checked_sub(1).map(|i| &parts[i]) else { return p };
        let inside = (p - part.at).min(part.removed.len());
        let past = p - part.at - inside;
        (part.at as isize + shifts[n - 1]) as usize + part.inserted.len() + past
    };
    for (cur, out) in v.iter().zip(after) {
        let start = cur.selection().map(|r| r.0);
        out.pos = map(cur.pos, start == Some(cur.pos));
        out.anchor = cur.anchor.map(|a| map(a, start == Some(a)));
    }
}

/// The comment signs of a language: the one that runs to the end of a line, else the pair around a piece.
pub struct Comment<'a> {
    pub line: Option<&'a str>,
    pub block: Option<(&'a str, &'a str)>,
}

/// Comment out the lines of every caret, or take the comments off when all of them have one. One step.
pub fn toggle_comment(s: &mut String, c: &mut Cursor, extra: &mut Vec<Cursor>, h: &mut History, signs: &Comment) -> bool {
    if h.secret {
        return false;
    }
    let v = all(c, extra);
    let mut parts: Vec<Part> = Vec::new();
    let put = |at: usize, inserted: String| Part { at, removed: String::new(), inserted };
    let take = |at: usize, len: usize| Part { at, removed: String::from(&s[at..at + len]), inserted: String::new() };
    let indent = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    if let Some(sign) = signs.line {
        let mut lines = Vec::new();
        for (from, to) in blocks(s, &v) {
            let mut at = from;
            loop {
                let end = line_end(s, at);
                if !s[at..end].trim().is_empty() {
                    lines.push((at, end));
                }
                if end >= to {
                    break;
                }
                at = end + 1;
            }
        }
        let commented = lines.iter().all(|&(a, e)| s[a..e].trim_start().starts_with(sign));
        // the signs stand in one column, at the least indentation of the lines
        let column = lines.iter().map(|&(a, e)| indent(&s[a..e])).min().unwrap_or(0);
        for (a, e) in lines {
            if commented {
                let at = a + indent(&s[a..e]);
                let space = s[at + sign.len()..e].starts_with(' ') as usize;
                parts.push(take(at, sign.len() + space));
            } else {
                parts.push(put(a + column, [sign, " "].concat()));
            }
        }
    } else if let Some((open, close)) = signs.block {
        for (from, to) in blocks(s, &v) {
            let block = &s[from..to];
            let (start, end) = (from + indent(block), from + block.trim_end().len());
            if start >= end {
                continue;
            }
            let inner = &s[start..end];
            if inner.len() >= open.len() + close.len() && inner.starts_with(open) && inner.ends_with(close) {
                let after = inner[open.len()..].starts_with(' ') as usize;
                let before = (inner[..inner.len() - close.len()].ends_with(' ') && inner.len() > open.len() + close.len() + after) as usize;
                parts.push(take(start, open.len() + after));
                parts.push(take(end - close.len() - before, close.len() + before));
            } else {
                parts.push(put(start, [open, " "].concat()));
                parts.push(put(end, [" ", close].concat()));
            }
        }
    }
    let mut after = v.clone();
    follow(&parts, &v, &mut after);
    apply(s, c, extra, h, parts, after, Kind::Other)
}
