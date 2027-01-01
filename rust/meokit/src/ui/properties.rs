//! The pieces of a window that describes one thing: a header (tile, name, kind) and groups of rows with a
//! label and a value or a drop-down. The heights are public so that a window can be sized before it opens.

use super::*;

/// Space around the content of the header and of a group.
const PAD_X: i32 = 8;
pub const GROUP_PAD_Y: i32 = 6;
const HEADER_PAD: i32 = 8;
const TILE: i32 = 48;
const GLYPH: i32 = 28;
pub const HEADER_H: i32 = TILE + 2 * HEADER_PAD;
pub const VALUE_ROW_H: i32 = 20;
pub const CHOICE_ROW_H: i32 = 24;
/// Width of the label column of a value, and of a drop-down.
const LABEL_W: i32 = 80;
const CHOICE_W: i32 = 168;

impl Ui {
    /// A 48 px tile with the glyph of `icon` (`Icon::GridView` in teal stands for several items), the name in
    /// bold and the kind under it.
    pub fn property_header(&mut self, icon: Icon, name: &str, kind: &str) {
        self.property_header_with(icon, name, kind, |_, _, _| false);
    }

    /// `property_header` for a thing with a picture of its own: `picture` draws it in the 48 px square, over
    /// the given color. While it returns false, the tile of `icon` is shown.
    pub fn property_header_with(&mut self, icon: Icon, name: &str, kind: &str, picture: impl FnOnce(&mut Surface, Rect, Color) -> bool) {
        let w = self.width_available();
        let r = self.place(w, HEADER_H);
        let (x, y) = (r.x + HEADER_PAD, r.y + HEADER_PAD);
        if !picture(&mut self.surf, Rect { x, y, w: TILE, h: TILE }, bg()) {
            if let Some(name) = art_name(icon) {
                crate::appicon::draw_system(&mut self.surf, x, y, TILE, name);
            } else {
                let color = if icon == Icon::GridView { teal() } else { tile_color(icon).unwrap_or_else(blue) };
                self.surf.rrect(x, y, TILE, TILE, RADIUS, color);
                let inset = (TILE - GLYPH) / 2;
                self.surf.icon(GLYPH, icon_name(icon), x + inset, y + inset, on_accent());
            }
        }
        let tx = x + TILE + HEADER_PAD;
        let room = r.x + r.w - HEADER_PAD - tx;
        let (bold, small) = (font_height(Font::Bold), font_height(Font::Body));
        let top = y + (TILE - bold - small) / 2;
        self.surf.text(Font::Bold, tx, top, &fit_text(Font::Bold, name, room), fg());
        self.surf.text(Font::Body, tx, top + bold, &fit_text(Font::Body, kind, room), text2());
    }

    /// The line and the padding that start a group of rows.
    pub fn property_group(&mut self) {
        let w = self.width_available();
        let r = self.place(w, BORDER + GROUP_PAD_Y);
        self.surf.fill(r.x, r.y, r.w, BORDER, line());
    }

    /// The padding that ends a group.
    pub fn property_group_end(&mut self) {
        let w = self.width_available();
        self.place(w, GROUP_PAD_Y);
    }

    fn property_label(&mut self, r: &Rect, label: &str) {
        let y = r.y + (r.h - font_height(Font::Body)) / 2;
        self.surf.text(Font::Body, r.x + PAD_X, y, &fit_text(Font::Body, label, LABEL_W), text2());
    }

    /// A label and its value, cut with "..." when it is too long.
    pub fn property_row(&mut self, label: &str, value: &str) {
        let w = self.width_available();
        let r = self.place(w, VALUE_ROW_H);
        self.property_label(&r, label);
        let x = r.x + PAD_X + LABEL_W + PAD_X;
        let y = r.y + (r.h - font_height(Font::Body)) / 2;
        self.surf.text(Font::Body, x, y, &fit_text(Font::Body, value, r.x + r.w - PAD_X - x), fg());
    }

    /// A label and a drop-down at the right. True when another option was chosen.
    pub fn property_choice(&mut self, label: &str, options: &[&str], selected: &mut usize) -> bool {
        let w = self.width_available();
        let r = self.place(w, CHOICE_ROW_H);
        let y = r.y + (r.h - font_height(Font::Body)) / 2;
        self.surf.text(Font::Body, r.x + PAD_X, y, label, text2());
        // the drop-down takes the width it is given: hand it its place, then carry on below the row
        let saved = (self.cx, self.cy, self.x1);
        self.cx = r.x + r.w - PAD_X - CHOICE_W;
        self.cy = r.y + (r.h - CTRL_H) / 2;
        self.x1 = r.x + r.w - PAD_X;
        let changed = self.dropdown(options, selected);
        (self.cx, self.cy, self.x1) = saved;
        changed
    }
}
