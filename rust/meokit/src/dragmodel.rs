//! The arithmetic of drag and drop (`ui/dragdrop.rs`): when a press becomes a drag, what a release does to the
//! selection, which descriptor belongs to which dropped name, the text of the plate, edge scrolling and the time the pointer stays on one target. No system
//! calls, so that it is tested on the development computer (`tools/test_dragmodel.rs`).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// How far the pointer goes with the button held before a press becomes a drag, in pixels.
pub const THRESHOLD: i32 = 4;
/// The band at the top and bottom of a list in which a drag scrolls it.
pub const EDGE: i32 = 16;
/// The longest name on the plate, in characters.
pub const NAME_CHARS: usize = 20;
/// `WIN_DRAG_LABEL_MAX` without the NUL.
const LABEL_BYTES: usize = 47;

/// A press on an item of a drag source that may still become a drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arm {
    /// The widget the press was on.
    pub widget: u32,
    pub index: usize,
    pub x: i32,
    pub y: i32,
    /// The press was on one of several selected items: a release without a drag selects only this one.
    pub collapse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Still a press.
    Wait,
    /// The pointer went far enough: the drag of this item starts.
    Start(usize),
    /// Let go without a drag; `Some`: the selection becomes this item alone.
    Release(Option<usize>),
}

impl Arm {
    pub fn step(&self, x: i32, y: i32, down: bool) -> Step {
        if !down {
            return Step::Release(self.collapse.then_some(self.index));
        }
        if (x - self.x).abs() >= THRESHOLD || (y - self.y).abs() >= THRESHOLD {
            Step::Start(self.index)
        } else {
            Step::Wait
        }
    }
}

/// What a press without Ctrl or Shift on item `index` does to a drag source: true when the selection stays as
/// it is until the release, because several items are marked and this is one of them.
pub fn keeps_selection(marked: bool, count: usize) -> bool {
    marked && count > 1
}

/// Pair the NUL-ended entries of a drop's data with what was opened for them. `opened[i]` belongs to entry `i`
/// of the data, counted with the entries that are left out: one that is empty or not UTF-8 goes, and what was
/// opened for it is dropped with it.
pub fn pair<T>(data: &[u8], opened: Vec<Option<T>>) -> Vec<(&str, Option<T>)> {
    let data = data.strip_suffix(&[0]).unwrap_or(data);
    let mut opened = opened.into_iter();
    data.split(|&b| b == 0)
        .filter_map(|entry| {
            let file = opened.next().flatten();
            let name = core::str::from_utf8(entry).ok().filter(|s| !s.is_empty())?;
            Some((name, file))
        })
        .collect()
}

/// The text of the plate: the name of one item (the last part of its path), else the number of items.
pub fn label(first: &str, count: usize) -> String {
    if count != 1 {
        return format!("{} items", count);
    }
    let name = first.trim_end_matches('/').rsplit('/').next().unwrap_or(first);
    let name = if name.is_empty() { first } else { name };
    if name.chars().count() <= NAME_CHARS && name.len() <= LABEL_BYTES {
        return String::from(name);
    }
    let mut out = String::new();
    for c in name.chars().take(NAME_CHARS - 1) {
        if out.len() + c.len_utf8() + '\u{2026}'.len_utf8() > LABEL_BYTES {
            break;
        }
        out.push(c);
    }
    out.push('\u{2026}');
    out
}

/// How far a drag at height `y` scrolls a view from `top` for `height` pixels, by `step` at a time.
pub fn edge_scroll(y: i32, top: i32, height: i32, step: i32) -> i32 {
    let edge = EDGE.min(height / 3);
    if y < top || y >= top + height {
        0
    } else if y < top + edge {
        -step
    } else if y >= top + height - edge {
        step
    } else {
        0
    }
}

/// How long the pointer has stayed on one target, for folders that open under it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dwell {
    target: Option<(u32, usize)>,
    since: u32,
    told: bool,
    /// Where the pointer was when a stay was told last: the next one counts only once it has left there.
    rest: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Not on a target, or this stay has been told already.
    No,
    /// Ask again in this many milliseconds.
    In(u32),
    Now,
}

impl Dwell {
    /// The target under the pointer (zone, item), or none.
    pub fn on(&mut self, target: Option<(u32, usize)>, now: u32) {
        if target != self.target {
            *self = Dwell { target, since: now, told: false, rest: self.rest };
        }
    }

    /// Has the pointer, now at `at`, stayed `ms` on the target? `Now` once for each stay. After that, the next
    /// stay starts only when the pointer has moved `THRESHOLD`: a folder that opens puts another one under a
    /// resting pointer, which must not open by itself.
    pub fn held(&mut self, ms: u32, now: u32, at: (i32, i32)) -> Held {
        if let Some((x, y)) = self.rest {
            if (at.0 - x).abs() < THRESHOLD && (at.1 - y).abs() < THRESHOLD {
                return Held::No;
            }
            self.rest = None;
            self.since = now;
        }
        if self.target.is_none() || self.told {
            return Held::No;
        }
        let stayed = now.wrapping_sub(self.since);
        if stayed < ms {
            return Held::In(ms - stayed);
        }
        self.told = true;
        self.rest = Some(at);
        Held::Now
    }
}
