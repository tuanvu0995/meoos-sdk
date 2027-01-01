//! The scroll area: a part of the window whose content is taller than it. It has the one scroll bar of the
//! toolkit (`Ui::sb_input`, `Ui::sb_draw`), takes the wheel, clips to its view and keeps the offset by call
//! order like any stateful widget. Two forms: `scroll_area` for widgets laid out as usual, `scroll_view`
//! for content the caller draws itself and only where it is visible (rows, an icon grid).

use super::{Rect, Ui, FILL};
use crate::scrollmodel;
use crate::theme::{ROW_H, SCROLL_W};
use core::ops::Range;

/// What a `scroll_view` closure draws into.
pub struct ScrollView {
    /// Widget id of the area: pass it to `Ui::focusable` to make the content a Tab stop.
    pub id: u32,
    /// The visible part of the window, without the scroll bar. Drawing and the pointer are limited to it.
    pub rect: Rect,
    /// How far the content is scrolled, in pixels.
    pub offset: i32,
    content_h: i32,
}

impl ScrollView {
    /// The window y of content y.
    pub fn screen_y(&self, y: i32) -> i32 {
        self.rect.y + y - self.offset
    }
    /// The content y of window y (the pointer, for hit tests).
    pub fn content_y(&self, y: i32) -> i32 {
        y - self.rect.y + self.offset
    }
    /// Is any part of the content from `y` for `h` pixels in view?
    pub fn is_visible(&self, y: i32, h: i32) -> bool {
        y + h > self.offset && y < self.offset + self.rect.h
    }
    /// The rows of height `row_h` to draw, of `count`.
    pub fn visible_rows(&self, row_h: i32, count: usize) -> Range<usize> {
        scrollmodel::visible_rows(self.offset, row_h, count, self.rect.h)
    }
    /// Set the offset, kept inside the content: a rubber band dragged past the edge scrolls with this.
    /// What was drawn before the call is out of date, so call `Ui::request_frame` too if anything was.
    pub fn scroll_to(&mut self, offset: i32) {
        self.offset = scrollmodel::clamp(offset, self.rect.h, self.content_h);
    }
    /// Scroll so that the content from `y` for `h` pixels is in view. Call it before drawing.
    pub fn reveal(&mut self, y: i32, h: i32) {
        self.offset = scrollmodel::reveal(self.offset, y, h, self.rect.h, self.content_h);
    }
}

/// The input and clip that a scroll area or a layout cell took away from its content, to give back afterwards.
pub(super) struct Saved {
    bounds: Option<Rect>,
    mouse: (i32, i32),
    pressed: bool,
    right_pressed: bool,
}

/// Pixels to scroll by: a trackpad says them itself, a wheel steps of `step` pixels.
pub(super) fn wheel_px(lines: i32, px: i32, step: i32) -> i32 {
    if px != 0 {
        px
    } else {
        lines * step
    }
}

impl Ui {
    /// Has the wheel or a trackpad moved?
    pub(super) fn wheeled(&self) -> bool {
        self.scroll != 0 || self.scroll_px != 0
    }

    /// The wheel movement in pixels, positive = up, for a widget that can scroll by `max_offset`, where a wheel
    /// step is `step` pixels: one that can takes it, so that an area around it does not scroll as well.
    pub(super) fn take_wheel(&mut self, max_offset: i32, step: i32) -> i32 {
        if max_offset > 0 {
            wheel_px(core::mem::take(&mut self.scroll), core::mem::take(&mut self.scroll_px), step)
        } else {
            0
        }
    }

    // For widgets that live in their own file (an icon grid in a `scroll_view`).

    /// Does widget `id` have the keyboard focus?
    #[allow(dead_code)] // for the icon grid, which lands separately
    pub(crate) fn is_focused(&self, id: u32) -> bool {
        self.focus == id
    }

    /// Give widget `id` the keyboard focus on a press, and the pointer until the button is released: a drag
    /// then keeps reporting the pointer outside the view.
    #[allow(dead_code)] // for the icon grid, which lands separately
    pub(crate) fn take_pointer(&mut self, id: u32) {
        self.focus = id;
        self.active = id;
        self.consumed = true;
    }

    /// A scrolling area `height` pixels tall (or `FILL`) around the widgets that `f` creates. Their total
    /// height is whatever they take; the bar appears when it is more than the area. Moving the focus with
    /// the keyboard scrolls the focused control into view. Dialogs and popup menus are called outside.
    pub fn scroll_area(&mut self, height: i32, f: impl FnOnce(&mut Ui)) {
        let id = self.id();
        let area = self.scroll_rect(height);
        // the content height of the last frame: it is only known once the content has been placed
        let last_h = self.state(id).content_h;
        let max = scrollmodel::max_offset(area.h, last_h);
        let mut offset = self.state(id).sy;
        offset = self.sb_input(id, &area, offset, max, last_h).0.clamp(0, max);
        let bar = if max > 0 { SCROLL_W } else { 0 };
        let view = Rect { x: area.x, y: area.y, w: area.w - bar, h: area.h };

        let layout = (self.cx, self.cy, self.x0, self.x1, self.reserve, self.row.take());
        self.cy = view.y - offset;
        self.x1 = self.cx + view.w;
        self.x0 = self.cx;
        // `height_available` and `FILL` inside give the room left in the view as if it were not scrolled, so a
        // widget that fills the view keeps its size while the content scrolls
        self.reserve = (self.h - self.pad_b - (view.y + view.h)).max(0) + offset;
        let saved = self.clip_enter(&view);
        let focus_before = self.focus_rect.take();
        f(self);
        let content_h = (self.cy - self.gap - (view.y - offset)).max(0);
        let focused = core::mem::replace(&mut self.focus_rect, focus_before);
        self.clip_leave(saved);
        (self.cx, self.cy, self.x0, self.x1, self.reserve, self.row) = layout;

        // the wheel, if nothing inside took it
        let max = scrollmodel::max_offset(area.h, content_h);
        let mut to = offset;
        if area.contains(self.mouse.0, self.mouse.1) {
            to -= self.take_wheel(max, ROW_H * 3);
        }
        if let Some(r) = focused.filter(|_| self.tab.keyboard && self.state(id).revealed != self.focus) {
            self.state(id).revealed = self.focus;
            to = scrollmodel::reveal(to, r.y - view.y + offset, r.h, view.h, content_h);
        }
        let to = scrollmodel::clamp(to, area.h, content_h);
        if to != offset || content_h != last_h {
            self.animate = true; // what was just drawn is already out of date
        }
        self.state(id).content_h = content_h;
        self.state(id).sy = to;
        self.sb_draw(id, &area, offset.min(max), max, content_h);
    }

    /// A scrolling area over `content_h` pixels of content that `f` draws itself, only where `ScrollView`
    /// says it is visible. `step` is the height of one wheel notch's three steps (a row or a cell).
    pub fn scroll_view(&mut self, height: i32, content_h: i32, step: i32, f: impl FnOnce(&mut Ui, &mut ScrollView)) {
        let id = self.id();
        let area = self.scroll_rect(height);
        let max = scrollmodel::max_offset(area.h, content_h);
        let mut offset = self.state(id).sy;
        offset = self.sb_input(id, &area, offset, max, content_h).0;
        if area.contains(self.mouse.0, self.mouse.1) {
            offset -= self.take_wheel(max, step * 3);
        }
        let bar = if max > 0 { SCROLL_W } else { 0 };
        let rect = Rect { x: area.x, y: area.y, w: area.w - bar, h: area.h };
        let mut view = ScrollView { id, rect, offset: offset.clamp(0, max), content_h };
        let saved = self.clip_enter(&rect);
        f(self, &mut view);
        self.clip_leave(saved);
        view.offset = view.offset.clamp(0, max); // `offset` is public: a closure may have written it
        self.state(id).sy = view.offset;
        self.sb_draw(id, &area, view.offset, max, content_h);
    }

    fn scroll_rect(&mut self, height: i32) -> Rect {
        let w = self.width_available();
        let h = if height == FILL { self.height_available().max(2 * ROW_H) } else { height };
        self.place(w, h)
    }

    /// Limit drawing to `view`, and keep the pointer from content that is scrolled out of it. A drag that
    /// started inside (text selection, a slider) keeps the pointer wherever it goes.
    pub(super) fn clip_enter(&mut self, view: &Rect) -> Saved {
        let saved = Saved { bounds: self.surf.bounds(), mouse: self.mouse, pressed: self.pressed, right_pressed: self.right_pressed };
        let outer = saved.bounds.unwrap_or(Rect { x: 0, y: 0, w: self.w, h: self.h });
        let x = view.x.max(outer.x);
        let y = view.y.max(outer.y);
        let w = ((view.x + view.w).min(outer.x + outer.w) - x).max(0);
        let h = ((view.y + view.h).min(outer.y + outer.h) - y).max(0);
        let inner = Rect { x, y, w, h };
        self.surf.set_bounds(Some(inner));
        if !inner.contains(self.mouse.0, self.mouse.1) && self.active == 0 && self.scroll_drag.is_none() {
            self.mouse = (-1, -1);
            self.pressed = false;
            self.right_pressed = false;
        }
        saved
    }

    pub(super) fn clip_leave(&mut self, saved: Saved) {
        self.surf.set_bounds(saved.bounds);
        self.mouse = saved.mouse;
        self.pressed = saved.pressed;
        self.right_pressed = saved.right_pressed;
    }
}
