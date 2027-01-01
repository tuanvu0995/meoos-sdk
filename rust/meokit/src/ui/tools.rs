//! Widgets of a viewer or editor: buttons with any of the design's icons, a button that opens a menu, a
//! slider over a range, a row of paint colors and the pointer over an area the app draws itself.

use super::*;

/// The height of `section_row` and the size of its chevron.
const SECTION_H: i32 = 24;
const ICON12: i32 = 12;

/// What the pointer does on an area of the app's own (`Ui::pointer_area`).
#[derive(Clone, Copy, Default)]
pub struct Pointer {
    /// Where it is, in the window.
    pub x: i32,
    pub y: i32,
    pub over: bool,
    /// The primary button went down on the area in this frame.
    pub pressed: bool,
    /// ... is still down (also when the pointer has left the area).
    pub held: bool,
    /// ... was let go in this frame.
    pub released: bool,
    /// The press was the second of a double click.
    pub double: bool,
    /// The secondary button went down on the area.
    pub menu: bool,
    /// Wheel lines over the area, positive = up.
    pub scroll: i32,
}

impl Ui {
    /// An icon button with the 10 px form of the named icon (include/icons.h). `on`: a mode that is on.
    pub fn glyph_button(&mut self, name: &str, enabled: bool, on: bool) -> bool {
        let id = self.id();
        let r = self.place(ICON_BTN_W, CTRL_H);
        let (hover, down, clicked) = self.click_area(id, &r, enabled);
        let (fill, ink) = match (enabled, on) {
            (true, true) => (accent(), on_accent()),
            (true, false) => (if down { line() } else if hover { hover_bg() } else { ctrl() }, fg()),
            (false, _) => (ctrl_disabled(), on_ctrl_disabled()),
        };
        self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, fill);
        if !on {
            self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, if enabled { line() } else { ctrl_disabled_line() });
        }
        self.surf.icon10(name, r.x + (r.w - ICON10) / 2, r.y + (r.h - ICON10) / 2, ink);
        self.ring(&r, on);
        clicked
    }

    /// The heading of a section that opens and closes: a row as wide as the room with a line on top (8 px short of
    /// both ends), a chevron and the name in bold. True when it was chosen.
    pub fn section_row(&mut self, name: &str, open: bool) -> bool {
        let id = self.id();
        let w = self.width_available();
        let r = self.place(w, SECTION_H);
        let (hover, _, clicked) = self.click_area(id, &r, true);
        if hover {
            self.surf.fill(r.x, r.y, r.w, r.h, hover_bg());
        }
        self.surf.fill(r.x + SP4, r.y, r.w - 2 * SP4, BORDER, line());
        self.surf.icon12(if open { "down" } else { "fwd" }, r.x + SP4, r.y + (r.h - ICON12) / 2, fg());
        self.surf.text(Font::Bold, r.x + SP4 + ICON12 + SP4, r.y + (r.h - font_height(Font::Bold)) / 2, name, fg());
        self.ring(&r, false);
        clicked
    }

    /// A button with a down mark after its label, for a menu that opens under it. `open` fills it with the
    /// accent. Returns (clicked, the button's rectangle: the menu goes under it).
    pub fn menu_button(&mut self, label: &str, open: bool) -> (bool, Rect) {
        let id = self.id();
        let tw = text_width(Font::Small, label);
        let r = self.place(tw + PART_GAP + ICON10 + 2 * (BTN_PAD + BORDER), CTRL_H);
        let (hover, down, clicked) = self.click_area(id, &r, true);
        let (fill, ink) = if open { (accent(), on_accent()) } else { (if down { line() } else if hover { hover_bg() } else { ctrl() }, fg()) };
        self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, fill);
        if !open {
            self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, line());
        }
        let x = r.x + BTN_PAD + BORDER;
        self.surf.text(Font::Small, x, r.y + (r.h - font_height(Font::Small)) / 2, label, ink);
        self.surf.icon10("down", x + tw + PART_GAP, r.y + (r.h - ICON10) / 2, ink);
        self.ring(&r, open);
        (clicked, r)
    }

    /// A boxed value that cannot be typed into (a zoom figure among buttons).
    pub fn value_box(&mut self, text: &str, w: i32) {
        let r = self.place(w, CTRL_H);
        self.surf.rrect(r.x, r.y, r.w, r.h, RADIUS, bg());
        self.surf.border(r.x, r.y, r.w, r.h, RADIUS, BORDER, line());
        self.surf.text(Font::Small, r.x + BORDER + CELL_PAD, r.y + (r.h - font_height(Font::Small)) / 2, text, fg());
    }

    /// A slider over `min..=max`, `track` wide, with `text` (the value as the app writes it) right-aligned in
    /// `text_w` after it. Returns true while the value changes. A Tab stop; Left and Right change it.
    #[allow(clippy::too_many_arguments)]
    pub fn range_slider(&mut self, value: &mut i32, min: i32, max: i32, track: i32, text: &str, text_w: i32) -> bool {
        let id = self.id();
        let r = self.place(track + LABEL_GAP + text_w, CTRL_H);
        let kr = SLIDER_KNOB / 2;
        let (tx0, tx1) = (r.x + kr, r.x + track - kr);
        let old = *value;
        if self.hovered(&r) && self.pressed && self.mouse.0 < r.x + track {
            self.active = id;
            self.focus = id;
            self.consumed = true;
        }
        let dragging = self.active == id && self.mouse_down;
        let (span, run) = ((max - min).max(1), (tx1 - tx0).max(1));
        if dragging {
            *value = min + ((self.mouse.0 - tx0).clamp(0, run) * span + run / 2) / run;
        }
        if self.focusable(id) {
            match self.widget_key() {
                Some(k) if k.plain() && k.code == key::LEFT => *value = (*value - 1).max(min),
                Some(k) if k.plain() && k.code == key::RIGHT => *value = (*value + 1).min(max),
                _ => {}
            }
            self.focus_ring(&Rect { x: r.x, y: r.y, w: track, h: r.h }, RADIUS, false);
        }
        let kx = tx0 + run * ((*value).clamp(min, max) - min) / span;
        let ty = r.y + (r.h - SLIDER_TRACK) / 2;
        self.surf.rrect(r.x, ty, track, SLIDER_TRACK, SLIDER_TRACK / 2, line());
        self.surf.rrect(r.x + BORDER, ty + BORDER, track - 2 * BORDER, SLIDER_TRACK - 2 * BORDER, SLIDER_TRACK / 2 - BORDER, bar_bg());
        self.surf.rrect(r.x, ty, kx - r.x, SLIDER_TRACK, SLIDER_TRACK / 2, accent());
        self.surf.circle(kx, r.y + r.h / 2, kr, if dragging { fg() } else { text2() });
        self.surf.circle(kx, r.y + r.h / 2, kr - BORDER, bg());
        let y = r.y + (r.h - font_height(Font::Small)) / 2;
        self.surf.text(Font::Small, r.x + r.w - text_width(Font::Small, text), y, text, text2());
        *value != old
    }

    /// A row of paint colors: squares with a border, the chosen one with a ring in the accent around it.
    /// Returns true when another one was chosen. One Tab stop; Left and Right change the choice.
    pub fn paint_swatches(&mut self, colors: &[Color], selected: &mut usize) -> bool {
        let step = SWATCH + SP3;
        let m = SP1 + BORDER;
        let r = self.place(colors.len() as i32 * step - SP3 + 2 * m, CTRL_H);
        let (focused, mut changed) = self.focus_choice(self.next_id, colors.len(), selected, key::LEFT, key::RIGHT);
        let y = r.y + (r.h - SWATCH) / 2;
        for (i, color) in colors.iter().enumerate() {
            let id = self.id();
            let cell = Rect { x: r.x + m + i as i32 * step, y, w: SWATCH, h: SWATCH };
            let (_, _, clicked) = self.press_area(id, &cell, true);
            if clicked && *selected != i {
                *selected = i;
                changed = true;
            }
            self.surf.rrect(cell.x, cell.y, SWATCH, SWATCH, RADIUS, *color);
            self.surf.border(cell.x, cell.y, SWATCH, SWATCH, RADIUS, BORDER, line());
            if *selected == i {
                // one border width of ground, then the ring
                let ring = SP1 + BORDER;
                self.surf.border(cell.x - ring, cell.y - ring, SWATCH + 2 * ring, SWATCH + 2 * ring, RADIUS + ring, SP1, accent());
                if focused {
                    self.focus_ring(&cell, RADIUS, false);
                }
            }
        }
        changed
    }

    /// The pointer on an area the app draws itself (a picture, a canvas). Like a widget it keeps the pointer
    /// from a press until the release; call it once a frame, in the same place among the widgets.
    pub fn pointer_area(&mut self, r: Rect) -> Pointer {
        let id = self.id();
        let over = self.hovered(&r);
        if over && self.pressed {
            self.active = id;
            self.consumed = true;
            self.focus = 0;
        }
        let mine = self.active == id;
        Pointer {
            x: self.mouse.0,
            y: self.mouse.1,
            over,
            pressed: mine && self.pressed,
            held: mine && self.mouse_down,
            released: mine && self.released,
            double: mine && self.pressed && self.double,
            menu: over && self.right_pressed,
            scroll: if over { self.scroll } else { 0 },
        }
    }
}
