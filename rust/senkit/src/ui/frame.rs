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

use super::{win_present, win_present_rect, Rect, Ui};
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

/// The caret of the frame on screen.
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

    /// The text caret of the focused field, under the current clip. It is part of the frame's commands
    /// whichever half of its blink it is in. A window without the keyboard focus shows none, and so has
    /// nothing that blinks.
    pub(super) fn draw_caret(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        if !self.focused {
            return;
        }
        let (cx0, cy0, cx1, cy1) = self.surf.clip_edges();
        let (x0, y0) = (x.max(cx0), y.max(cy0));
        let rect = Rect { x: x0, y: y0, w: (x + w).min(cx1) - x0, h: (y + h).min(cy1) - y0 };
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
        self.caret = Some(caret);
    }

    /// How long from now until the back buffer is to be given back; `None` when there is none.
    pub(super) fn release_due_in(&self) -> Option<u32> {
        (!self.back.is_empty()).then(|| KEEP_MS.saturating_sub(self.now.wrapping_sub(self.drawn_at)))
    }

    /// Give the back buffer to the system when nothing has been drawn for a while.
    pub(super) fn release_if_idle(&mut self) {
        if !self.back.is_empty() && self.now.wrapping_sub(self.drawn_at) >= KEEP_MS {
            self.back.release();
            self.surf = Surface::detached(self.surf.w, self.surf.h);
        }
    }

    /// A back buffer to draw the next frame into. False when there is no memory for one.
    fn attach(&mut self) -> bool {
        let (w, h) = self.window_size();
        if self.back.is_empty() || self.back.pixels().len() != (w * h) as usize {
            if !self.back.ensure((w * h) as usize) {
                return false;
            }
            self.surf = Surface::inside(self.back.pixels(), w, h, self.edge);
        }
        true
    }

    /// Put the caret on screen into the half of its blink that the time asks for. It is written straight
    /// into the window's pixels: there may be no back buffer.
    pub(super) fn blink(&mut self) {
        let on = self.blink_on();
        let Some(f) = Surface::of_window(self.win) else { return };
        if f.address() != self.front.address() {
            return; // a new surface: a whole frame is on its way
        }
        let Some(c) = self.caret.as_mut().filter(|c| c.on != on) else { return };
        c.on = on;
        let (r, edge) = (c.rect, self.edge);
        c.paint(&mut self.front, edge, on);
        // the strip beside the content repeats its outermost pixels (`fill_edge`)
        let (left, right, bottom) = (r.x == 0, r.x + r.w == self.surf.w, r.y + r.h == self.surf.h);
        let e = edge as usize;
        for y in r.y..r.y + r.h {
            let row = self.front.pixels(y);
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
            for x in 0..self.front.w as usize {
                let Some(v) = self.front.pixels(r.y + r.h - 1).get(x).copied() else { break };
                for y in r.y + r.h..self.front.h {
                    if let Some(p) = self.front.pixels(y).get_mut(x) {
                        *p = v;
                    }
                }
            }
        }
        let x0 = if left { 0 } else { r.x + edge };
        let x1 = r.x + r.w + edge + if right { edge } else { 0 };
        let y1 = r.y + r.h + if bottom { edge } else { 0 };
        unsafe { win_present_rect(self.win, x0, r.y, x1 - x0, y1 - r.y) }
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
    pub(super) fn publish(&mut self) {
        if self.back.is_empty() {
            return; // resized while the frame was drawn (`Ui::run_over`): the next wake draws it
        }
        // a dialog, menu or list drawn over the caret's place hides it
        if let Some(c) = &self.caret {
            if !c.uncovered(&mut self.surf) {
                self.caret = None;
            }
        }
        self.fill_edge();
        let (w, h) = self.window_size();
        let Some(f) = Surface::of_window(self.win) else { return };
        let whole = self.redraw || self.full_redraw || f.address() != self.front.address() || f.w != w || f.h != h;
        self.front = f;
        let mut back = Surface::over(self.back.pixels(), w, h);
        if whole {
            back.copy_to(&mut self.front);
            unsafe { win_present(self.win) }
        } else {
            let mut damage = None;
            let (top, bottom) = self.limit.map_or((0, h), |d| (d.y0.max(0), d.y1.min(h)));
            for y in top..bottom {
                let new = back.pixels(y);
                let old = self.front.pixels(y);
                if let Some((a, b)) = changed_span(new, old) {
                    old[a..b].copy_from_slice(&new[a..b]);
                    damage = Some(Damage::add_row(damage, y, a as i32, b as i32));
                }
            }
            if let Some(d) = damage {
                unsafe { win_present_rect(self.win, d.x0, d.y0, d.x1 - d.x0, d.y1 - d.y0) }
            }
        }
        self.drawn_at = self.now;
        self.shown = self.surf.frame_hash();
        self.published = self.published.wrapping_add(1);
        self.redraw = false;
    }

    /// Run the closure once: with `draw`, to the screen; without, only for its input and the hash.
    fn pass(&mut self, draw: bool, f: &mut impl FnMut(&mut Ui)) {
        // without memory for a buffer the frame stays undrawn, and the next wake tries again
        self.drawing = draw && self.attach();
        self.begin();
        self.custom_menu = false;
        f(self);
        if !self.custom_menu && self.menu_item("File/Close") {
            self.request_close();
        }
        self.end();
    }

    /// Everything one wake does. `settle`: something happened that may show only in a second run of the
    /// closure (a widget drawn before the one that reacted), so draw even if the first run looks the same.
    pub(super) fn cycle(&mut self, settle: bool, f: &mut impl FnMut(&mut Ui)) {
        self.pass(false, f);
        let changed = settle || self.redraw || self.full_redraw || self.focus_moved || self.surf.frame_hash() != self.shown;
        if self.quit || !changed {
            return;
        }
        self.focus_moved = false;
        self.draw_frame(f);
        // a dialog that opened or closed moved the focus at the end of that frame: once more, never twice
        if !self.quit && core::mem::take(&mut self.focus_moved) {
            self.draw_frame(f);
        }
    }
}
