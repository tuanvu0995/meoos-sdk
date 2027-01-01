//! What happens to a window while a question of `Ui::run_over` stands over it, and the queue of the
//! launches that reach an app (`Ui::open_requested`). No system calls: tools/test_owner.rs runs it on the
//! development computer.

use alloc::collections::VecDeque;

/// What the owner of a question does with one of its events (`WIN_EV_*`, include/win.h).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// Asked to close: kept for after the question; a question that gives way closes.
    Close,
    /// Another launch of the app, or something handed to it: kept for after the question.
    Keep,
    /// The window looks different now (size, interface scale, colors): applied, and it draws itself again.
    Redraw,
    /// Its state only (focus, pointer gone, a frame answered): applied.
    Apply,
    /// Input, and everything else: dropped.
    Drop,
}

pub fn route(kind: u8) -> Route {
    match kind {
        7 => Route::Close,           // close
        14 | 24 => Route::Keep,      // open, hand-off
        10 | 16 | 23 => Route::Redraw, // resize, theme, scale
        8 | 13 | 22 => Route::Apply, // focus, mouse leave, frame
        _ => Route::Drop,
    }
}

/// Launches that wait for the app, in the order they came. A frame sees one of them; the next frame sees
/// the next, so none replaces another.
pub struct OpenQueue<T> {
    now: Option<T>,
    waiting: VecDeque<T>,
}

impl<T> Default for OpenQueue<T> {
    fn default() -> Self {
        OpenQueue { now: None, waiting: VecDeque::new() }
    }
}

impl<T> OpenQueue<T> {
    pub fn push(&mut self, launch: T) {
        self.waiting.push_back(launch);
    }

    /// A frame begins: it sees the oldest launch.
    pub fn begin_frame(&mut self) {
        if self.now.is_none() {
            self.now = self.waiting.pop_front();
        }
    }

    /// The launch of this frame, once.
    pub fn take(&mut self) -> Option<T> {
        self.now.take()
    }

    /// The frame ends, whether or not it looked. True when another launch waits for a frame.
    pub fn end_frame(&mut self) -> bool {
        self.now = None;
        !self.waiting.is_empty()
    }
}
