//! For an app that lays a window out to a design of its own: rectangles at fixed places that hold widgets, take
//! the pointer, or are a slider without a number beside it.

use crate::gfx::Color;
use super::{Rect, Ui};
use crate::theme::{self, BORDER};

/// What the pointer does on a rectangle (`Ui::area`).
#[derive(Clone, Copy, Default)]
pub struct Area {
    pub hover: bool,
    /// The primary button is held, was pressed on it and the pointer is still on it.
    pub pressed: bool,
    /// Pressed and released on it in this frame.
    pub clicked: bool,
    /// That click was the second of a double click.
    pub double: bool,
    /// The secondary button was pressed on it.
    pub menu: bool,
}

/// What happens to a `track` in this frame.
#[derive(Clone, Copy, Default)]
pub struct Track {
    /// The pointer holds the knob: `value` follows it.
    pub dragging: bool,
    /// The pointer let go: take the value.
    pub released: bool,
}

/// The knob and track of `Ui::slider`.
const KNOB: i32 = theme::SLIDER_KNOB;
const LINE_H: i32 = theme::SLIDER_TRACK;

/// The widget id of a rectangle: from its place, not from the order of the calls, so that a list with more or
/// fewer rows does not move the ids of the widgets that keep state (scroll areas, text fields).
fn place_id(r: &Rect) -> u32 {
    0x8000_0000 | ((r.x as u32 & 0x7FFF) << 16) | (r.y as u32 & 0xFFFF)
}

impl Ui {
    /// Run `f` with its widgets laid out inside `r`; what does not fit is cut off.
    pub fn region(&mut self, r: Rect, f: impl FnOnce(&mut Ui)) {
        self.cell(r, f);
    }

    /// Mouse input on a rectangle that the app draws itself. Two rectangles of a frame must not share their top
    /// left corner.
    pub fn area(&mut self, r: Rect) -> Area {
        let id = place_id(&r);
        let (hover, down, clicked) = self.press_area(id, &r, true);
        Area { hover, pressed: down && self.mouse_down, clicked, double: clicked && self.click_count() == 2, menu: hover && self.clicked_right() }
    }

    /// A horizontal slider that fills `r`, without a number: the knob's centre runs from end to end of `r`.
    /// `value` is 0..=`max`.
    pub fn track(&mut self, r: Rect, value: &mut u32, max: u32) -> Track {
        let id = place_id(&r);
        let kr = KNOB / 2;
        let grab = Rect { x: r.x - kr, y: r.y, w: r.w + KNOB, h: r.h };
        if self.hovered(&grab) && self.pressed {
            self.active = id;
            self.consumed = true;
        }
        let dragging = self.active == id && self.mouse_down;
        let released = self.active == id && self.released;
        if dragging || released {
            let at = (self.mouse.0 - r.x).clamp(0, r.w);
            *value = (i64::from(at) * i64::from(max) / i64::from(r.w.max(1))) as u32;
        }
        self.draw_track(r, *value, max, theme::accent(), if dragging { theme::fg() } else { theme::text2() });
        Track { dragging, released }
    }

    /// `track` while it cannot be used: the value stays on show in the line color, and no pointer or key
    /// reaches it.
    ///
    /// SDK: hidden
    pub fn track_off(&mut self, r: Rect, value: u32, max: u32) {
        self.draw_track(r, value, max, theme::line(), theme::line());
    }

    fn draw_track(&mut self, r: Rect, value: u32, max: u32, fill: Color, ink: Color) {
        let kr = KNOB / 2;
        let ty = r.y + (r.h - LINE_H) / 2;
        let filled = (i64::from(value.min(max)) * i64::from(r.w) / i64::from(max.max(1))) as i32;
        let (line, bar, bg) = (theme::line(), theme::bar_bg(), theme::bg());
        let s = &mut self.surf;
        s.rrect(r.x, ty, r.w, LINE_H, LINE_H / 2, line);
        s.rrect(r.x + BORDER, ty + BORDER, r.w - 2 * BORDER, LINE_H - 2 * BORDER, LINE_H / 2 - BORDER, bar);
        if filled > 0 {
            s.rrect(r.x, ty, filled, LINE_H, LINE_H / 2, fill);
        }
        s.circle(r.x + filled, r.y + r.h / 2, kr, ink);
        s.circle(r.x + filled, r.y + r.h / 2, kr - BORDER, bg);
    }
}
