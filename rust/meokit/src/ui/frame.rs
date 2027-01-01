//! From a frame to the screen (`docs/ui-guide.md`, "What is drawn"). Every wake of `ui::run` first runs the
//! closure with drawing off, which handles the input and hashes the drawing commands. Only when that hash
//! differs from the frame on screen is the closure run again to draw, and of the drawn frame only the
//! rectangle that differs from the window's pixels is copied and presented. The text caret blinks by
//! patching its own pixels, without running the app.
//!
//! The back buffer exists only while frames are drawn: the pixels on screen are in the window's surface, so
//! an app that rests keeps one copy of its window, not two. A drawn frame clears and draws everything,
//! so nothing is lost with it.
//!
//! Two coordinate systems: the app draws into `Ui::surf`, the content, which starts `Ui::edge` pixels into
//! the back buffer (the display server draws its frame line over that strip). What is compared, copied and
//! presented is the whole back buffer, in window coordinates.

use super::{win_back, win_buffer_add, win_buffer_drop, win_flip, win_present_rect, win_request_frame, Rect, Ui};
use crate::gfx::{Color, Surface};
use crate::repaint::{changed_area, changed_span, Command, Damage};
use alloc::vec::Vec;

/// How often a waiting app looks at the settings (theme and accent may be changed elsewhere), and the
/// period of the caret.
pub(super) const POLL_MS: u32 = 500;

/// The command code of the caret in a frame's hash (`Surface::record`; gfx.rs uses 1 to 11 and 13).
const CARET_OP: u32 = 12;

/// How long after its last drawn frame the back buffer is kept, so that typing, scrolling and progress
/// do not map it again for every frame. Shorter than the second a monitor or a clock waits between frames.
const KEEP_MS: u32 = 250;

/// What the buffer calls answer when a swap or an answer is waiting (include/win.h, `WIN_BUF_BUSY`).
const BUSY: i32 = -3;

/// How often a frame that waits for the other buffer asks again. The server takes a swap within its next turn,
/// and nothing wakes the app when it has.
pub(super) const SWAP_MS: u32 = 4;

/// The window's second buffer, when the app asked for one.
#[derive(Default)]
pub(super) struct Second {
    pub(super) wanted: bool,
    /// There was no buffer to have (no memory, or the process may not): one buffer until the next resize or the
    /// next `double_buffer`.
    pub(super) refused: bool,
    /// A frame is waiting to be drawn until the server has taken the last swap.
    pub(super) owed: bool,
    generation: i32,
    /// The pixels to draw into (null: none is in use) and how many.
    canvas: usize,
    len: usize,
    /// What the last swap changed: the buffer to draw into does not have it yet.
    last: Option<(i32, i32, i32, i32)>,
}

impl Second {
    pub(super) fn is_off(&self) -> bool {
        self.canvas == 0
    }
    pub(super) fn pixels<'a>(&self) -> Option<&'a mut [u32]> {
        // mapped, `len` pixels long, and the app's from `win_back` to its swap
        (self.canvas != 0).then(|| unsafe { core::slice::from_raw_parts_mut(self.canvas as *mut u32, self.len) })
    }
    /// The server has dropped the buffer, or it is given up.
    pub(super) fn forget(&mut self) {
        *self = Second { wanted: self.wanted, refused: self.refused, ..Second::default() };
    }
}

/// A caret of the frame on screen.
pub(super) struct Caret {
    /// What of it is visible.
    rect: Rect,
    color: Color,
    /// The pixels of `rect` without the caret, row by row.
    under: Vec<u32>,
    on: bool,
}

impl Caret {
    fn pixel(&self, i: usize, on: bool) -> u32 {
        if on {
            self.color & 0x00FF_FFFF
        } else {
            self.under[i]
        }
    }
    /// Write the caret, or what is under it, into `s`, `dx0` columns to the right of its place.
    fn paint(&self, s: &mut Surface, dx0: i32, on: bool) {
        let w = self.rect.w as usize;
        for dy in 0..self.rect.h {
            let row = s.pixels(self.rect.y + dy);
            for dx in 0..w {
                if let Some(p) = row.get_mut((self.rect.x + dx0) as usize + dx) {
                    *p = self.pixel(dy as usize * w + dx, on);
                }
            }
        }
    }
    /// Are its pixels in `s` still as it left them (nothing was drawn over it)?
    fn uncovered(&self, s: &mut Surface) -> bool {
        let w = self.rect.w as usize;
        (0..self.rect.h).all(|dy| {
            let row = s.pixels(self.rect.y + dy);
            (0..w).all(|dx| row.get(self.rect.x as usize + dx) == Some(&self.pixel(dy as usize * w + dx, self.on)))
        })
    }
}

impl Ui {
    pub(super) fn blink_on(&self) -> bool {
        self.now.wrapping_sub(self.last_input) < 600 || (self.now / POLL_MS) % 2 == 0
    }

    /// A text caret of the focused field (an editor may have several), under the current clip. It is part of the frame's commands
    /// whichever half of its blink it is in. A window without the keyboard focus shows none, and so has
    /// nothing that blinks.
    pub(super) fn draw_caret(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        if !self.focused {
            return;
        }
        // the caret is patched into pixels: its rectangle is kept in real ones
        let (cx0, cy0, cx1, cy1) = self.surf.clip_edges();
        let s = &self.surf;
        let (x0, y0) = (s.to_real(x.max(cx0)), s.to_real(y.max(cy0)));
        let (x1, y1) = (s.to_real((x + w).min(cx1)), s.to_real((y + h).min(cy1)));
        let (pw, ph) = s.real_size();
        let rect = Rect { x: x0, y: y0, w: x1.min(pw) - x0, h: y1.min(ph) - y0 };
        if !self.surf.record(CARET_OP, &[x, y, w, h, color as i32]) || rect.w <= 0 || rect.h <= 0 {
            return;
        }
        let mut under = Vec::with_capacity((rect.w * rect.h) as usize);
        for dy in 0..rect.h {
            let row = self.surf.pixels(rect.y + dy);
            under.extend_from_slice(&row[rect.x as usize..(rect.x + rect.w) as usize]);
        }
        let caret = Caret { rect, color, under, on: self.blink_on() };
        caret.paint(&mut self.surf, 0, caret.on);
        self.carets.push(caret);
    }

    /// How long from now until the back buffer is to be given back; `None` when there is none.
    pub(super) fn release_due_in(&self) -> Option<u32> {
        // the second buffer cannot go before the answer to its swap, which wakes the loop
        let second = !self.second.is_off() && !self.frame_unconfirmed();
        (!self.back.is_empty() || second).then(|| KEEP_MS.saturating_sub(self.now.wrapping_sub(self.drawn_at)))
    }

    /// Give the back buffer to the system when nothing has been drawn for a while.
    pub(super) fn release_if_idle(&mut self) {
        if !self.second.is_off() && !self.frame_unconfirmed() && self.now.wrapping_sub(self.drawn_at) >= KEEP_MS {
            // refused while a swap is waiting: kept, and asked again
            if unsafe { win_buffer_drop(self.win) } == 0 {
                self.second.forget();
                self.surf = Surface::detached(self.surf.w, self.surf.h, self.surf.percent());
            }
        }
        if !self.back.is_empty() && self.now.wrapping_sub(self.drawn_at) >= KEEP_MS {
            self.back.release();
            self.surf = Surface::detached(self.surf.w, self.surf.h, self.surf.percent());
        }
    }

    /// A back buffer to draw the next frame into. False when there is no memory for one.
    fn attach(&mut self) -> bool {
        if self.second.wanted && !self.second.refused {
            if let Some(ready) = self.attach_second() {
                return ready;
            }
        }
        if !self.second.is_off() {
            self.second.forget();
            self.surf = Surface::detached(self.surf.w, self.surf.h, self.surf.percent());
        }
        let (w, h) = self.window_size();
        if self.back.is_empty() || self.back.pixels().len() != (w * h) as usize {
            if !self.back.ensure((w * h) as usize) {
                return false;
            }
            let logical = (self.surf.w + 2 * self.edge, self.surf.h + self.edge);
            let percent = self.surf.percent();
            self.surf = Surface::inside(self.back.pixels(), (w, h), logical, self.edge, percent);
            (self.surf.w, self.surf.h) = (self.w, self.h);
        }
        true
    }

    /// Take the window's other buffer and bring it up to what is on the screen. `Some(false)`: not yet, a swap
    /// is waiting. `None`: there is none to have, draw with one buffer.
    fn attach_second(&mut self) -> Option<bool> {
        let (w, h) = self.window_size();
        let mut s = Surface::detached(0, 0, 100);
        let new = self.second.generation == 0;
        let generation = unsafe { if new { win_buffer_add(self.win, &mut s) } else { win_back(self.win, &mut s) } };
        if generation == BUSY {
            return Some(false);
        }
        if generation <= 0 || s.real_size() != (w, h) {
            self.second.refused = true;
            if !self.second.is_off() {
                unsafe { win_buffer_drop(self.win) };
                self.second.forget();
                self.surf = Surface::detached(self.surf.w, self.surf.h, self.surf.percent());
            }
            return None;
        }
        // a buffer just added is a copy of the front; else it lacks what the last swap changed
        if !new {
            let mut front = Surface::of_window(self.win)?;
            let stale = if generation == self.second.generation { self.second.last } else { Some((0, 0, w, h)) };
            if let Some((x, y, cw, ch)) = stale {
                let (a, b) = (x as usize, (x + cw) as usize);
                // what a swap changed is kept in real pixels
                for row in y..y + ch {
                    let from = front.pixels(row);
                    if let (Some(to), Some(from)) = (s.pixels(row).get_mut(a..b), from.get(a..b)) {
                        to.copy_from_slice(from);
                    }
                }
            }
        }
        self.second.last = None;
        self.second.generation = generation;
        let attached = !self.second.is_off() && self.second.len == (w * h) as usize;
        self.second.canvas = s.address();
        self.second.len = (w * h) as usize;
        if attached {
            let edge = self.surf.to_real(self.edge);
            self.surf.retarget(unsafe { (s.address() as *mut u32).add(edge as usize) });
        } else {
            self.back.release();
            let pixels = self.second.pixels()?;
            let logical = (self.surf.w + 2 * self.edge, self.surf.h + self.edge);
            let percent = self.surf.percent();
            self.surf = Surface::inside(pixels, (w, h), logical, self.edge, percent);
            (self.surf.w, self.surf.h) = (self.w, self.h);
        }
        Some(true)
    }

    /// Swap the second buffer in, `area` of it (real pixels) being new. False: the server would not take it.
    fn flip(&mut self, area: (i32, i32, i32, i32)) -> bool {
        let (x0, y0, x1, y1) = self.front.cover(area.0, area.1, area.0 + area.2, area.1 + area.3);
        let (x, y, w, h) = (x0, y0, x1 - x0, y1 - y0);
        if self.frame_unconfirmed() {
            // one request at a time: this frame swaps without one (the buffer is in hand since `attach`)
            unsafe { win_present_rect(self.win, x, y, w, h) };
        } else {
            let serial = unsafe { win_flip(self.win, self.second.generation, x, y, w, h) };
            if serial <= 0 {
                return false;
            }
            self.awaited = serial as u32;
            self.asked_at = self.now;
        }
        self.second.last = Some(area);
        let (ww, wh) = self.window_size();
        if let Some(pixels) = self.second.pixels() {
            let mut front = Surface::over(pixels, ww, wh);
            front.set_scale(self.front.percent());
            (front.w, front.h) = (self.front.w, self.front.h);
            self.front = front;
        }
        true
    }

    /// Put the carets on screen into the half of their blink that the time asks for, all together. They are
    /// written straight into the window's pixels: there may be no back buffer. Only carets that were drawn,
    /// so those in view, are touched, and one rectangle around them is presented.
    pub(super) fn blink(&mut self) {
        let on = self.blink_on();
        if !self.carets.iter().any(|c| c.on != on) {
            return;
        }
        let double = self.second.wanted && !self.second.refused;
        if double {
            // through a swap, like a frame; while one is waiting the carets keep their half
            if self.frame_unconfirmed() || self.attach_second() != Some(true) {
                return;
            }
        } else {
            let Some(f) = Surface::of_window(self.win) else { return };
            if f.address() != self.front.address() {
                return; // a new surface: a whole frame is on its way
            }
        }
        let (ww, wh) = self.window_size();
        // the pixels the carets are written into: the window's, or the buffer that is about to become them
        let mut target = match self.second.pixels() {
            Some(pixels) => Surface::over(pixels, ww, wh),
            None => Surface::of_window(self.win).unwrap_or_else(|| Surface::detached(0, 0, 100)),
        };
        // carets are kept in real pixels
        let edge = self.front.to_real(self.edge);
        let (inner_w, inner_h) = self.surf.real_size();
        let mut changed: Option<(i32, i32, i32, i32)> = None;
        for c in self.carets.iter_mut().filter(|c| c.on != on) {
            c.on = on;
            let r = c.rect;
            c.paint(&mut target, edge, on);
            // the strip beside the content repeats its outermost pixels (`fill_edge`)
            let (left, right, bottom) = (r.x == 0, r.x + r.w == inner_w, r.y + r.h == inner_h);
            let e = edge as usize;
            for y in r.y..r.y + r.h {
                let row = target.pixels(y);
                let n = row.len();
                if n <= 2 * e {
                    continue;
                }
                if left {
                    let v = row[e];
                    row[..e].fill(v);
                }
                if right {
                    let v = row[n - e - 1];
                    row[n - e..].fill(v);
                }
            }
            if bottom {
                let (target_w, target_h) = target.real_size();
                for x in 0..target_w as usize {
                    let Some(v) = target.pixels(r.y + r.h - 1).get(x).copied() else { break };
                    for y in r.y + r.h..target_h {
                        if let Some(p) = target.pixels(y).get_mut(x) {
                            *p = v;
                        }
                    }
                }
            }
            let x0 = if left { 0 } else { r.x + edge };
            let x1 = r.x + r.w + edge + if right { edge } else { 0 };
            let y1 = r.y + r.h + if bottom { edge } else { 0 };
            let now = (x0, r.y, x1, y1);
            changed = Some(changed.map_or(now, |a| (a.0.min(now.0), a.1.min(now.1), a.2.max(now.2), a.3.max(now.3))));
        }
        if let Some((x0, y0, x1, y1)) = changed {
            if double {
                self.flip((x0, y0, x1 - x0, y1 - y0));
            } else {
                let (x0, y0, x1, y1) = self.front.cover(x0, y0, x1, y1);
                unsafe { win_present_rect(self.win, x0, y0, x1 - x0, y1 - y0) }
            }
        }
    }

    /// From now on draw and compare only the area whose drawing commands changed. For a large window that
    /// changes in small places. The app must paint its whole background in every frame (the old pixels
    /// outside the area are kept), and pays for it with one more run of its closure per drawn frame.
    pub fn redraw_changed_only(&mut self) {
        self.shown_list.get_or_insert_with(Vec::new);
    }

    /// The commands the closure draws now, sorted for `changed_area`.
    fn list_commands(&mut self, f: &mut impl FnMut(&mut Ui)) -> Vec<Command> {
        let mut list = Vec::new();
        self.surf.set_log(&mut list);
        self.pass(false, f);
        self.surf.set_log(core::ptr::null_mut());
        list.sort_unstable_by_key(|c| c.0);
        list
    }

    /// Draw and publish a frame, only where it differs from the one on screen when the app asked for that.
    fn draw_frame(&mut self, f: &mut impl FnMut(&mut Ui)) {
        // With a second buffer a frame waits only until the server has taken the last swap, not until that is on
        // the screen: one frame on its way and one queued. A wait for the screen loses a frame whenever the
        // display takes longer than the time between two of them.
        self.second.owed = !self.second.is_off() && !self.attach();
        if self.second.owed {
            return;
        }
        if self.shown_list.is_none() || self.edge != 0 {
            return self.pass(true, f);
        }
        let list = self.list_commands(f);
        // the clip of a dry run is part of the hash: this is the one the next wake compares with
        let hash = self.surf.frame_hash();
        let whole = self.redraw || self.full_redraw || Surface::of_window(self.win).map_or(true, |s| s.address() != self.front.address());
        if !whole {
            let Some(area) = changed_area(self.shown_list.as_deref().unwrap_or_default(), &list) else {
                self.shown = hash;
                return;
            };
            self.surf.set_limit(Some(area));
            self.limit = Some(area);
        }
        self.pass(true, f);
        self.surf.set_limit(None);
        self.limit = None;
        self.shown = hash;
        self.shown_list = Some(list);
    }

    /// Publish the drawn frame: the rows that differ from the window's pixels are copied, and the rectangle
    /// around them is presented (the display server keeps one rectangle per window and frame). Nothing that
    /// is copied is ever half drawn. A first frame, a new surface and `ui.full_redraw` go out whole.
    ///
    /// True when the window now shows this frame, or is about to: false, and what it showed before stays.
    pub(super) fn publish(&mut self) -> bool {
        if self.back.is_empty() && self.second.is_off() {
            return false; // resized while the frame was drawn (`Ui::run_over`): the next wake draws it
        }
        // a dialog, menu or list drawn over the caret's place hides it
        let surf = &mut self.surf;
        self.carets.retain(|c| c.uncovered(surf));
        self.fill_edge();
        let (w, h) = self.window_size();
        let Some(f) = Surface::of_window(self.win) else { return false };
        // a window of another size by now: what is copied does not cover it
        let fits = f.real_size() == (w, h);
        let whole = self.redraw || self.full_redraw || f.address() != self.front.address() || !fits;
        if !self.second.is_off() {
            if !self.publish_second(f, self.redraw || self.full_redraw) {
                return false;
            }
        } else if whole {
            self.front = f;
            let back = Surface::over(self.back.pixels(), w, h);
            back.copy_to(&mut self.front);
            self.present(0, 0, w, h);
        } else {
            self.front = f;
            let mut back = Surface::over(self.back.pixels(), w, h);
            let mut damage = None;
            // the limit is logical, the rows compared are real ones
            let real = |v| self.front.to_real(v);
            let (top, bottom) = self.limit.map_or((0, h), |d| (real(d.y0).max(0), real(d.y1).min(h)));
            for y in top..bottom {
                let new = back.pixels(y);
                let old = self.front.pixels(y);
                if let Some((a, b)) = changed_span(new, old) {
                    old[a..b].copy_from_slice(&new[a..b]);
                    damage = Some(Damage::add_row(damage, y, a as i32, b as i32));
                }
            }
            if let Some(d) = damage {
                self.present(d.x0, d.y0, d.x1 - d.x0, d.y1 - d.y0);
            }
        }
        self.drawn_at = self.now;
        self.shown = self.surf.frame_hash();
        self.published = self.published.wrapping_add(1);
        self.redraw = false;
        fits
    }

    /// `publish` with the second buffer: swap it in where it differs from the screen. False: the frame is lost
    /// and owed.
    fn publish_second(&mut self, mut front: Surface, whole: bool) -> bool {
        let (w, h) = self.window_size();
        if front.real_size() != (w, h) {
            return false; // resized while the frame was drawn
        }
        let area = if whole {
            Some((0, 0, w, h))
        } else {
            let Some(pixels) = self.second.pixels() else { return false };
            let mut back = Surface::over(pixels, w, h);
            let mut damage = None;
            let real = |v| self.front.to_real(v);
            let (top, bottom) = self.limit.map_or((0, h), |d| (real(d.y0).max(0), real(d.y1).min(h)));
            for y in top..bottom {
                if let Some((a, b)) = changed_span(back.pixels(y), front.pixels(y)) {
                    damage = Some(Damage::add_row(damage, y, a as i32, b as i32));
                }
            }
            damage.map(|d| (d.x0, d.y0, d.x1 - d.x0, d.y1 - d.y0))
        };
        match area {
            Some(area) if !self.flip(area) => {
                // the buffer is gone or a request of another kind is out: draw all of it again
                self.second.forget();
                self.surf = Surface::detached(self.surf.w, self.surf.h, self.surf.percent());
                self.redraw = true;
                self.second.owed = true;
                false
            }
            _ => true,
        }
    }

    /// Present part of the window (real pixels), and ask when it is on the screen if the app wants to know.
    fn present(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let (x0, y0, x1, y1) = self.front.cover(x, y, x + w, y + h);
        let (x, y, w, h) = (x0, y0, x1 - x0, y1 - y0);
        if self.confirm && !self.frame_unconfirmed() {
            let serial = unsafe { win_request_frame(self.win, x, y, w, h) };
            if serial > 0 {
                self.awaited = serial as u32;
                self.asked_at = self.now;
                return;
            }
        }
        unsafe { win_present_rect(self.win, x, y, w, h) }
    }

    /// Run the closure once: with `draw`, to the screen; without, only for its input and the hash.
    fn pass(&mut self, draw: bool, f: &mut impl FnMut(&mut Ui)) {
        // without memory for a buffer the frame stays undrawn, and the next wake tries again
        self.drawing = draw && self.attach();
        self.begin();
        f(self);
        self.end();
    }

    /// Everything one wake does. `settle`: something happened that may show only in a second run of the
    /// closure (a widget drawn before the one that reacted), so draw even if the first run looks the same.
    pub(super) fn cycle(&mut self, settle: bool, f: &mut impl FnMut(&mut Ui)) {
        // The first frame of a window is drawn at once: a question that this very call opens (`run_over`)
        // then has a picture to stand over.
        if self.published != 0 {
            self.pass(false, f);
            let changed = settle || self.second.owed || self.redraw || self.full_redraw || self.focus_moved || self.surf.frame_hash() != self.shown;
            if self.quit || !changed {
                return;
            }
        }
        self.focus_moved = false;
        self.draw_frame(f);
        // a dialog that opened or closed moved the focus at the end of that frame: once more, never twice
        if !self.quit && core::mem::take(&mut self.focus_moved) {
            self.draw_frame(f);
        }
    }
}
