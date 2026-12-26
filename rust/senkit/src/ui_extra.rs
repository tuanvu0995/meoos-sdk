//! Pieces of a settings window that `ui.rs` does not have yet, built from theme tokens and public layout calls
//! only: the sidebar with glyphs on its tiles, a panel placed as the design places it, right-aligned controls,
//! the status, meter and switch-table rows, and the footer buttons.
use crate::gfx::{font_height, text_width, Color, Font};
use crate::ui::{theme, Rect, Ui};
use alloc::vec::Vec;

/// From the layout position to a panel's top border, what its title takes of it aside.
const SECTION_LEAD: i32 = 10;

/// Width of the label of a `meter_row` and of its value: the columns the design draws.
const METER_LABEL_W: i32 = 56;
const METER_VALUE_W: i32 = 104;

/// The kinds of a footer button.
#[derive(Clone, Copy, PartialEq)]
pub enum ButtonKind {
    Normal,
    Primary,
    Danger,
}

impl Ui {
    /// `sidebar` with a 10 px line icon on every tile. Items are (label, tile color, icon name); "-" is a
    /// separator. Call it where the layout has no gap between widgets (after `edge_to_edge`).
    pub fn sidebar_glyphs(&mut self, items: &[(&str, Color, &str)], selected: &mut usize) -> bool {
        let at = self.place(0, 0);
        let plain: Vec<(&str, Color)> = items.iter().map(|i| (i.0, i.1)).collect();
        let changed = self.sidebar(&plain, selected);
        let inset = (theme::ICON_TILE - theme::ICON_GLYPH) / 2;
        let mut y = at.y;
        for (label, _, glyph) in items {
            if *label == "-" {
                y += 2 * theme::SP2 + theme::BORDER;
                continue;
            }
            let top = y + (theme::ROW_H - theme::ICON_TILE) / 2;
            self.canvas().icon10(glyph, at.x + theme::CELL_PAD + inset, top + inset, theme::on_accent());
            y += theme::ROW_H;
        }
        changed
    }

    /// A titled panel of a settings page, `h` high, with the space the design leaves above it: from the page's
    /// padding for the first one, from the panel before it for the others.
    pub fn section(&mut self, title: &str, h: i32, f: impl FnOnce(&mut Ui)) {
        self.spacer(SECTION_LEAD - font_height(Font::Small) / 2);
        self.group(title, h, f);
    }

    /// A label and segmented control row, the control against the right edge.
    pub fn segmented_row(&mut self, label: &str, names: &[&str], selected: &mut usize) -> bool {
        let w = crate::ui::segmented_width(names);
        let mut changed = false;
        self.label_row(label, |ui| {
            // to the right edge, also when the control is wider than the usual field
            let room = ui.width_available() - w;
            ui.spacer(room);
            changed = ui.segmented(names, selected);
        });
        changed
    }

    /// A label and color swatches row, the swatches against the right edge.
    pub fn swatches_row(&mut self, label: &str, colors: &[Color], selected: &mut usize) -> bool {
        // `swatches` keeps room for the outline of the chosen one on each side of the row of squares
        let margin = theme::SP1 + theme::BORDER;
        let w = colors.len() as i32 * (theme::SWATCH + theme::ROW_GAP) - theme::ROW_GAP + margin;
        let mut changed = false;
        self.label_row(label, |ui| {
            ui.push_right(w);
            changed = ui.swatches(colors, selected);
        });
        changed
    }

    /// A label at the left, a status dot and its text at the right.
    pub fn status_row(&mut self, label: &str, dot: Color, text: &str) {
        let r = self.full_row();
        let y = r.y + (r.h - font_height(Font::Body)) / 2;
        let tx = r.x + r.w - text_width(Font::Body, text);
        let radius = theme::SP2;
        let s = self.canvas();
        s.text(Font::Body, r.x, y, label, theme::fg());
        s.circle(tx - theme::PART_GAP - radius - theme::SP1, r.y + r.h / 2, radius, dot);
        s.text(Font::Body, tx, y, text, theme::fg());
    }

    /// A meter with the design's fixed columns: the label, the bar in `color`, the value at the right.
    pub fn meter_row(&mut self, label: &str, percent: i32, value: &str, color: Color) {
        // the design's meter row is as high as a control, not as a row of a panel
        self.meter_columns(METER_LABEL_W, theme::CTRL_H, label, percent, value, color);
    }

    /// `meter_row` with a label column of `label_w` pixels in a row `row_h` high (a narrow or dense panel).
    pub fn meter_columns(&mut self, label_w: i32, row_h: i32, label: &str, percent: i32, value: &str, color: Color) {
        let w = self.width_available();
        let r = self.place(w, row_h);
        let y = r.y + (r.h - font_height(Font::Body)) / 2;
        let bar_x = r.x + label_w + theme::LABEL_GAP;
        let bar_w = (r.w - label_w - METER_VALUE_W - 2 * theme::LABEL_GAP).max(0);
        let bar_y = r.y + (r.h - theme::METER_H) / 2;
        let s = self.canvas();
        s.text(Font::Body, r.x, y, label, theme::fg());
        s.fill(bar_x, bar_y, bar_w, theme::METER_H, theme::bar_bg());
        // to the nearest pixel, as the design's pictures have it
        s.fill(bar_x, bar_y, (bar_w * percent.clamp(0, 100) + 50) / 100, theme::METER_H, color);
        s.text(Font::Body, r.x + r.w - text_width(Font::Body, value), y, value, theme::text2());
    }

    /// A row of a table inside a panel whose last column, `column_w` wide, holds a switch. Returns the row, for
    /// the caller to draw its other cells into, and whether the switch was used.
    pub fn switch_row(&mut self, column_w: i32, value: &mut bool) -> (Rect, bool) {
        let mut r = self.place(0, 0);
        r.w = self.width_available();
        r.h = theme::ROW_H;
        // `toggle` puts its switch at the right edge of what it is given: give it up to the end of the switch
        let upto = r.w - column_w + theme::SWITCH_W;
        let mut changed = false;
        self.columns(upto, |ui| changed = ui.toggle("", value), |_| {});
        (r, changed)
    }

    /// The buttons of a page, right-aligned against the bottom of the window, and at their left what went
    /// wrong (`error`, empty if nothing did). Returns the button pressed. A disabled button is drawn but cannot
    /// be pressed; a danger button is always enabled.
    pub fn footer_row(&mut self, error: &str, buttons: &[(&str, ButtonKind, bool)]) -> Option<usize> {
        let widths: i32 = buttons.iter().map(|b| text_width(Font::Small, b.0) + 2 * (theme::BTN_PAD + theme::BORDER)).sum();
        let total = widths + theme::ROW_GAP * (buttons.len() as i32 - 1).max(0);
        let room = self.height_available() - theme::CTRL_H;
        self.spacer(room);
        let mut pressed = None;
        self.row(|ui| {
            if !error.is_empty() {
                // at the left, on the buttons' line; a place of no size gives the row's middle
                let at = ui.place(0, 0);
                ui.canvas().text(Font::Small, at.x, at.y - font_height(Font::Small) / 2, error, theme::text_red());
            }
            ui.push_right(total);
            for (i, (label, kind, enabled)) in buttons.iter().enumerate() {
                let hit = match kind {
                    ButtonKind::Normal => ui.button_enabled(label, *enabled),
                    ButtonKind::Primary => ui.primary_button_enabled(label, *enabled),
                    ButtonKind::Danger => ui.danger_button(label),
                };
                if hit {
                    pressed = Some(i);
                }
            }
        });
        pressed
    }

    fn full_row(&mut self) -> Rect {
        let w = self.width_available();
        self.place(w, theme::ROW_H)
    }
}
