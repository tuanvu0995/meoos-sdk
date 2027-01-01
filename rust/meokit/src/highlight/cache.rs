//! The state at the start of every line, worked out a slice at a time, and the bracket that matches the one at
//! the caret.
//!
//! After an edit the lines from the first changed one are scanned again, only until the state of an unchanged
//! line is what it was: what follows is then right already.

use super::{scan_line, Kind, Language, State};
use alloc::vec::Vec;

#[derive(Default)]
pub struct Cache {
    /// `at[i]`: the state line `i` starts in. Right below `done`; from `sync` to `old` what it was before the
    /// edits, a chain that holds again once it is met.
    at: Vec<State>,
    done: usize,
    sync: usize,
    old: usize,
}

impl Cache {
    /// Forget everything: the text or the language is another one.
    pub fn reset(&mut self) {
        self.at.clear();
        (self.done, self.sync, self.old) = (0, 0, 0);
    }

    /// The text now has `count` lines, and those from `first` to `last` (counted as they are now) are new or
    /// changed.
    pub fn edit(&mut self, first: usize, last: usize, count: usize) {
        let had = self.at.len();
        if had == 0 {
            return;
        }
        // the old line that stands after the changed ones
        let after = (last + 1 + had).checked_sub(count).filter(|&a| a > first && a <= had);
        let Some(after) = after else { return self.reset() };
        let new = last + 1 - (first + 1).min(last + 1);
        let gone = after.saturating_sub(first + 1);
        if count > had && self.at.try_reserve(count - had).is_err() {
            return self.reset();
        }
        self.at.splice(first + 1..first + 1 + gone, core::iter::repeat(State::default()).take(new));
        // where an old line number stands now
        let now = |line: usize| if line >= after { line - after + last + 1 } else { line.min(first + 1) };
        let old = now(self.old.max(self.done));
        self.sync = if self.done < self.old { now(self.sync).max(last + 1) } else { last + 1 };
        self.old = old;
        self.done = self.done.min(first + 1);
    }

    /// Is the state of line `i` known?
    pub fn knows(&self, i: usize) -> bool {
        i < self.done
    }

    /// The state line `i` starts in, if `knows(i)`.
    pub fn state(&self, i: usize) -> State {
        self.at.get(i).copied().unwrap_or_default()
    }

    /// Work on towards line `upto` of `count`, through at most about `budget` bytes. True when line `upto` is
    /// known.
    pub fn advance<'a>(&mut self, l: &Language, count: usize, upto: usize, mut budget: usize, line: impl Fn(usize) -> &'a str) -> bool {
        if self.at.len() != count {
            self.reset();
            if self.at.try_reserve_exact(count).is_err() {
                return false;
            }
            self.at.resize(count, State::default());
        }
        let upto = upto.min(count.saturating_sub(1));
        if self.done == 0 && count > 0 {
            (self.done, self.at[0]) = (1, State::default());
        }
        while self.done <= upto {
            if budget == 0 {
                return false;
            }
            let text = line(self.done - 1);
            budget = budget.saturating_sub(text.len() + 16);
            let next = scan_line(l, self.at[self.done - 1], text, |_, _, _| {});
            if self.done >= self.sync && self.done < self.old && self.at[self.done] == next {
                self.done = self.old; // what follows is as it was
                self.old = 0;
                continue;
            }
            self.at[self.done] = next;
            self.done += 1;
        }
        true
    }
}

/// How far a matching bracket is looked for, in bytes.
const SEARCH_MAX: usize = 100_000;

/// The brackets of a line that stand outside strings and comments, with their byte offsets.
fn brackets(l: &Language, state: State, line: &str) -> Vec<(usize, char)> {
    let mut skip: Vec<(usize, usize)> = Vec::new();
    scan_line(l, state, line, |a, b, kind| {
        if matches!(kind, Kind::Comment | Kind::String) {
            skip.push((a, b));
        }
    });
    line.char_indices()
        .filter(|&(_, c)| l.brackets.iter().any(|p| p.0 == c || p.1 == c))
        .filter(|&(i, _)| !skip.iter().any(|s| s.0 <= i && i < s.1))
        .collect()
}

/// The bracket at byte `column` of line `at`, or before it, and the one that matches, each as (line, byte
/// offset). Lines whose state is not known yet, and those too long to have colors, are not looked into.
pub fn matching_bracket<'a>(l: &Language, cache: &Cache, count: usize, at: usize, column: usize, line: impl Fn(usize) -> &'a str) -> Option<((usize, usize), (usize, usize))> {
    let usable = |i: usize| cache.knows(i) && line(i).len() <= super::LINE_MAX;
    if !usable(at) {
        return None;
    }
    let here = brackets(l, cache.state(at), line(at));
    // the bracket before the caret first: it is the one just typed
    let found = here.iter().position(|&(i, c)| i + c.len_utf8() == column).or_else(|| here.iter().position(|&(i, _)| i == column))?;
    let (start, c) = here[found];
    let &(open, close) = l.brackets.iter().find(|p| p.0 == c || p.1 == c)?;
    let forward = c == open;
    let mut depth = 0usize;
    let mut read = 0;
    let mut i = at;
    loop {
        let list = if i == at { here.clone() } else { brackets(l, cache.state(i), line(i)) };
        let mut step = |&(j, d): &(usize, char)| -> bool {
            if d == if forward { open } else { close } {
                depth += 1;
            } else if d == if forward { close } else { open } {
                depth -= 1;
            }
            depth == 0 && j != start
        };
        let hit = match (forward, i == at) {
            (true, true) => list[found..].iter().find(|b| step(b)),
            (true, false) => list.iter().find(|b| step(b)),
            (false, true) => list[..=found].iter().rev().find(|b| step(b)),
            (false, false) => list.iter().rev().find(|b| step(b)),
        };
        if let Some(&(j, _)) = hit {
            return Some(((at, start), (i, j)));
        }
        read += line(i).len() + 1;
        i = if forward { i + 1 } else { i.checked_sub(1)? };
        if read > SEARCH_MAX || i >= count || !usable(i) {
            return None;
        }
    }
}
