//! Pieces of a settings window that `ui.rs` does not have yet, built from theme tokens: the sidebar with glyphs on its tiles, a panel placed as the design places it, right-aligned controls,
//! the status, meter, slider and switch-table rows, the list of choices and the footer buttons. The slider row and the
//! list share their input handling with `ui.rs`.
use crate::gfx::{font_height, text_width, Color, Font};
use crate::ui::{fit_text, key, theme, Icon, Rect, Ui};
use alloc::string::String;
use alloc::vec::Vec;

/// From the layout position to a panel's top border, what its title takes of it aside.
const SECTION_LEAD: i32 = 10;

/// The size of the icons in `choice_rows`.
const ICON12: i32 = 12;

/// Width of the label of a `meter_row` and of its value: the columns the design draws.
const METER_LABEL_W: i32 = 56;
const METER_VALUE_W: i32 = 104;

/// How the keys of a `shortcut_row` stand.
#[derive(Clone, Copy, PartialEq)]
pub enum KeyCell {
    /// Only shown.
    Fixed,
    /// A button that asks for other keys.
    Change,
    /// Waiting for the keys.
    Waiting,
}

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
        let rows: Vec<(&str, Option<Color>, Icon, &str)> = items.iter().map(|i| (i.0, Some(i.1), Icon::None, i.2)).collect();
        self.sidebar_rows(&rows, selected)
    }

    /// A titled panel of a settings page, `h` high, with the space the design leaves above it: from the page's
    /// padding for the first one, from the panel before it for the others.
    pub fn section(&mut self, title: &str, h: i32, f: impl FnOnce(&mut Ui)) {
        self.spacer(SECTION_LEAD - font_height(Font::Small) / 2);
        self.group(title, h, f);
    }

    /// A label and slider row with fixed columns, so that the sliders of a panel line up: a track of `track_w`
    /// pixels, then the value's text (`text` gets the value, 0 to 100) right-aligned in `value_w` pixels against
    /// the right edge. Returns true while the value changes. A Tab stop; Left and Right change the value.
    pub fn slider_row(&mut self, label: &str, value: &mut i32, track_w: i32, value_w: i32, text: impl Fn(i32) -> String) -> bool {
        let id = self.id();
        let w = self.width_available();
        let r = self.place(w, theme::ROW_H);
        self.canvas().text(Font::Body, r.x, r.y + (r.h - font_height(Font::Body)) / 2, label, theme::fg());
        let tx1 = r.x + r.w - value_w - theme::LABEL_GAP;
        let (tx0, kr) = (tx1 - track_w, theme::SLIDER_KNOB / 2);
        // only the slider and its value take the pointer and the focus, not the label
        let area = Rect { x: tx0 - kr, y: r.y, w: r.x + r.w - (tx0 - kr), h: r.h };
        self.slider_at(id, &area, (tx0, tx1), value, text)
    }

    /// A plain list of choices in a panel, one row each as (12 px icon, name, detail): the detail stands at the
    /// right, the chosen row is filled with the accent and the fill reaches `SP2` past the text on both sides.
    /// Returns true when another row was chosen. One Tab stop; Up and Down change the choice.
    pub fn choice_rows(&mut self, rows: &[(&str, &str, &str)], selected: &mut Option<usize>) -> bool {
        let mut chosen = selected.unwrap_or(0);
        let (focused, mut changed) = self.focus_choice(self.next_id, rows.len(), &mut chosen, key::UP, key::DOWN);
        if changed {
            *selected = Some(chosen);
        }
        for (i, (icon, name, detail)) in rows.iter().enumerate() {
            let id = self.id();
            let w = self.width_available();
            let r = self.place(w, theme::ROW_H);
            let fill = Rect { x: r.x - theme::SP2, y: r.y, w: r.w + 2 * theme::SP2, h: r.h };
            let (hover, _, clicked) = self.press_area(id, &fill, true);
            if clicked && *selected != Some(i) {
                *selected = Some(i);
                changed = true;
            }
            let on = *selected == Some(i);
            let (main, dim) = if on { (theme::on_accent(), theme::on_accent()) } else { (theme::fg(), theme::text2()) };
            if on || hover {
                let color = if on { theme::accent() } else { theme::hover_bg() };
                self.canvas().fill(fill.x, fill.y, fill.w, fill.h, color);
            }
            let name_x = r.x + theme::ICON_TILE + theme::LABEL_GAP;
            let detail_x = r.x + r.w - text_width(Font::Small, detail);
            let name = fit_text(Font::Body, name, detail_x - theme::LABEL_GAP - name_x);
            let s = self.canvas();
            s.icon12(icon, r.x + (theme::ICON_TILE - ICON12) / 2, r.y + (r.h - ICON12) / 2, main);
            s.text(Font::Body, name_x, r.y + (r.h - font_height(Font::Body)) / 2, &name, main);
            s.text(Font::Small, detail_x, r.y + (r.h - font_height(Font::Small)) / 2, detail, dim);
            if on && focused {
                self.focus_ring(&fill, theme::RADIUS_NONE, true);
            }
        }
        changed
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

    /// A row of a list of categories: filled with the accent when `on`. True when it was chosen.
    pub fn category_row(&mut self, label: &str, on: bool) -> bool {
        let id = self.id();
        let w = self.width_available();
        let r = self.place(w, theme::ROW_H);
        let (hover, _, clicked) = self.click_area(id, &r, true);
        if on || hover {
            let color = if on { theme::accent() } else { theme::hover_bg() };
            self.canvas().fill(r.x, r.y, r.w, r.h, color);
        }
        let ink = if on { theme::on_accent() } else { theme::fg() };
        self.canvas().text(Font::Body, r.x + theme::SP4, r.y + (r.h - font_height(Font::Body)) / 2, label, ink);
        self.ring_square(&r, on);
        clicked
    }

    /// An action at the left and its keys at the right; `paw`: they start with the Leader key's icon. True when
    /// the keys of a `Change` or `Waiting` row were chosen.
    pub fn shortcut_row(&mut self, action: &str, paw: bool, keys: &str, cell: KeyCell) -> bool {
        const GAP: i32 = 2;
        let id = self.id();
        let w = self.width_available();
        let r = self.place(w, theme::HEAD_H);
        let text = if cell == KeyCell::Waiting { "Press keys" } else { keys };
        let paw = paw && cell != KeyCell::Waiting && text != "None";
        let lead = if paw { ICON12 + GAP } else { 0 };
        let inner = lead + text_width(Font::Small, text);
        let pad = theme::SP4;
        let key = Rect { x: r.x + r.w - inner - 2 * pad, y: r.y + theme::BORDER, w: inner + 2 * pad, h: r.h - 2 * theme::BORDER };
        let y = r.y + (r.h - font_height(Font::Body)) / 2;
        self.canvas().text(Font::Body, r.x + theme::SP4, y, action, theme::fg());
        let mut clicked = false;
        if cell != KeyCell::Fixed {
            let (hover, _, hit) = self.click_area(id, &key, true);
            clicked = hit;
            let edge = if cell == KeyCell::Waiting { theme::accent() } else { theme::line() };
            let s = self.canvas();
            s.rrect(key.x, key.y, key.w, key.h, theme::RADIUS, if hover { theme::hover_bg() } else { theme::ctrl() });
            s.border(key.x, key.y, key.w, key.h, theme::RADIUS, theme::BORDER, edge);
            self.ring_square(&key, false);
        }
        let ink = if cell == KeyCell::Waiting || text == "None" { theme::text2() } else { theme::fg() };
        let s = self.canvas();
        if paw {
            s.icon12("leader", key.x + pad, r.y + (r.h - ICON12) / 2, ink);
        }
        s.text(Font::Small, key.x + pad + lead, r.y + (r.h - font_height(Font::Small)) / 2, text, ink);
        clicked
    }

    /// While this is called every frame, the next keys pressed in the window are told as `key::CODE` + evdev
    /// code with the modifiers held, and the system's shortcuts do not act (`WIN_TEXT_SHORTCUT`, include/win.h).
    pub fn capture_shortcut(&mut self) {
        self.set_text_mode(3);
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
        // at the bottom, or right under the content where it does not leave room (in a scroll area)
        self.spacer((self.height_available() - theme::CTRL_H).max(0));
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
