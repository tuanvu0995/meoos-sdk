//! A dialog to pick one of many by typing: a search field, a list of three columns and the buttons. The
//! caller owns the rows: it filters them when the text changes and says which one is chosen. First user:
//! the time zone (System Settings); made so that Clock's "Add city" can be the same dialog.

use super::*;

/// The size of the box (design board "Time zone").
pub const PICKER_W: i32 = 360;
pub const PICKER_H: i32 = 291;
/// Rows of the list on screen.
const ROWS: i32 = 8;
const NAME_W: i32 = 144;
const VALUE_W: i32 = 64;
const PAD: i32 = DIALOG_PAD;

/// One row: a name, a dim detail and a dim value at the right edge.
pub struct PickRow<'a> {
    pub name: &'a str,
    pub detail: &'a str,
    pub value: &'a str,
}

/// What the words of a picker say.
pub struct PickTexts<'a> {
    pub title: &'a str,
    pub placeholder: &'a str,
    /// Shown in the middle of the list when there is no row.
    pub none: &'a str,
    pub confirm: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickEvent {
    None,
    /// The text of the search field changed: filter the rows again and choose one.
    Typed,
    Cancel,
    /// The chosen row was confirmed: by the button, Enter or a double click.
    Confirm,
}

impl Ui {
    /// A row that shows a chosen value and opens the choice: the label on the left, the button at the right
    /// edge of the row (where the fields above end) and the value, dim and right-aligned, a gap before it.
    /// True when the button was pressed.
    pub fn value_button_row(&mut self, label: &str, value: &str, button: &str, enabled: bool) -> bool {
        self.value_button_row_gap(label, value, button, enabled, PAD)
    }

    /// [`Ui::value_button_row`] with `gap` pixels between the value and the button, for a board that draws
    /// them closer.
    pub fn value_button_row_gap(&mut self, label: &str, value: &str, button: &str, enabled: bool, gap: i32) -> bool {
        let w = self.width_available();
        let r = self.place(w, ROW_H);
        let ty = r.y + (r.h - font_height(Font::Body)) / 2;
        self.surf.text(Font::Body, r.x, ty, label, fg());
        let bw = text_width(Font::Small, button) + 2 * (BTN_PAD + BORDER);
        let right = r.x + r.w - bw - gap;
        let room = right - r.x - text_width(Font::Body, label) - LABEL_GAP;
        let shown = fit_text(Font::Body, value, room);
        self.surf.text(Font::Body, right - text_width(Font::Body, &shown), ty, &shown, text2());
        let saved = (self.cx, self.cy, self.x0, self.x1, self.row.take());
        self.cx = r.x + r.w - bw;
        self.cy = r.y + (r.h - CTRL_H) / 2;
        self.x1 = r.x + r.w;
        let mut pressed = false;
        self.row_h(CTRL_H, |ui| pressed = ui.button_styled(button, Style::Normal, enabled));
        (self.cx, self.cy, self.x0, self.x1, self.row) = saved;
        pressed
    }

    /// Draw the dialog. Call it last in the frame, only while it should show. Typing goes to the search
    /// field whatever was clicked; Up and Down move the choice, Enter confirms it, Esc cancels.
    pub fn picker_dialog(&mut self, words: &PickTexts, query: &mut String, rows: &[PickRow], selected: &mut Option<usize>) -> PickEvent {
        self.modal_begin(modal_key(words.title));
        self.surf.fill(0, 0, self.w, self.h, scrim());
        let (w, h) = (PICKER_W.min(self.w), PICKER_H.min(self.h));
        let (x, y) = ((self.w - w) / 2, (self.h - h) / 2);
        self.surf.rrect(x, y, w, h, WIN_RADIUS, bg());
        self.surf.border(x, y, w, h, WIN_RADIUS, BORDER, accent_line());
        let inner = w - 2 * PAD;
        self.surf.text(Font::Bold, x + PAD, y + PAD, &fit_text(Font::Bold, words.title, inner), fg());
        let search = Rect { x: x + PAD, y: y + 2 * PAD + font_height(Font::Bold), w: inner, h: CTRL_H };
        let buttons_y = y + h - PAD - CTRL_H;
        let list_y = search.y + search.h + PAD;
        // Whole rows, fewer when the window is too small for all. The design's box leaves the list one pixel
        // less than 8 rows and two gaps under the title font, so the gap under the list is that much smaller.
        let visible = ((buttons_y - (PAD - 1) - list_y) / ROW_H).clamp(1, ROWS);
        let list = Rect { x: x + PAD, y: list_y, w: inner, h: visible * ROW_H };
        let n = rows.len() as i32;
        let max_scroll = (n - visible).max(0) * ROW_H;
        let mut event = PickEvent::None;

        self.focus_trap(true);
        if self.tab.cancels(self.key) {
            event = PickEvent::Cancel;
        }
        // the keys that move the choice are the list's, not the text field's
        let moved = match self.widget_key() {
            Some(k) if n > 0 && matches!(k.code, key::UP | key::DOWN | key::PGUP | key::PGDN) => {
                let at = selected.map(|s| s as i32);
                let step = match k.code {
                    key::UP => -1,
                    key::DOWN => 1,
                    key::PGUP => -visible,
                    _ => visible,
                };
                *selected = Some(at.map_or(0, |a| (a + step).clamp(0, n - 1)) as usize);
                self.key = None;
                true
            }
            _ => false,
        };

        if self.modal_fresh {
            self.autofocus = true;
        }
        let (typed, entered) = self.text_input_at(search, query, false, false);
        if query.is_empty() {
            let ty = search.y + (search.h - font_height(Font::Small)) / 2;
            self.surf.text(Font::Small, search.x + BORDER + CELL_PAD, ty, words.placeholder, text2());
        }
        if typed {
            event = PickEvent::Typed;
            self.request_frame();
        }

        let id = self.id();
        let mut sy = self.state(id).sy;
        let (scrolled, on_bar) = self.sb_input(id, &list, sy, max_scroll, n * ROW_H);
        sy = scrolled;
        let hover = self.hovered(&list);
        if hover && self.scroll != 0 {
            sy -= self.take_wheel(max_scroll) * ROW_H * 3;
        }
        if hover && self.pressed && !on_bar {
            self.consumed = true; // the keyboard focus stays in the search field
            let at = (self.mouse.1 - list.y + sy) / ROW_H;
            if at >= 0 && at < n {
                *selected = Some(at as usize);
                if self.double {
                    event = PickEvent::Confirm;
                }
            }
        }
        // bring the chosen row into view when the dialog opens, the keys move it or the rows change
        if typed {
            sy = 0;
        } else if self.modal_fresh || moved {
            if let Some(s) = *selected {
                let top = s as i32 * ROW_H;
                if self.modal_fresh {
                    sy = top - (visible / 2) * ROW_H;
                } else if top < sy {
                    sy = top;
                } else if top + ROW_H > sy + list.h {
                    sy = top + ROW_H - list.h;
                }
            }
        }
        sy = sy.clamp(0, max_scroll);
        self.state(id).sy = sy;

        self.surf.fill(list.x, list.y, list.w, list.h, surface());
        if rows.is_empty() {
            let tx = list.x + (list.w - text_width(Font::Body, words.none)) / 2;
            self.surf.text(Font::Body, tx, list.y + (list.h - font_height(Font::Body)) / 2, words.none, text2());
        }
        let right = list.x + list.w - SCROLL_W - CELL_PAD;
        for (i, row) in rows.iter().enumerate().skip((sy / ROW_H) as usize) {
            let top = list.y + i as i32 * ROW_H - sy;
            if top >= list.y + list.h {
                break;
            }
            let y0 = top.max(list.y);
            let y1 = (top + ROW_H).min(list.y + list.h);
            let chosen = *selected == Some(i);
            self.surf.clip(list.x, y0, list.w, y1 - y0);
            if chosen {
                self.surf.fill(list.x, top, list.w, ROW_H, accent());
            } else if hover && !on_bar && self.mouse.1 >= top && self.mouse.1 < top + ROW_H {
                self.surf.fill(list.x, top, list.w, ROW_H, hover_bg());
            }
            let (main, dim) = if chosen { (on_accent(), on_accent()) } else { (fg(), text2()) };
            let big = top + (ROW_H - font_height(Font::Body)) / 2;
            let small = top + (ROW_H - font_height(Font::Small)) / 2;
            let detail_x = list.x + CELL_PAD + NAME_W;
            self.surf.text(Font::Body, list.x + CELL_PAD, big, &fit_text(Font::Body, row.name, NAME_W - CELL_PAD), main);
            self.surf.text(Font::Small, detail_x, small, &fit_text(Font::Small, row.detail, right - VALUE_W - detail_x), dim);
            self.surf.text(Font::Small, right - text_width(Font::Small, row.value), small, row.value, dim);
        }
        self.surf.clip_reset();
        self.sb_draw(id, &list, sy, max_scroll, n * ROW_H);
        self.surf.border(list.x, list.y, list.w, list.h, RADIUS_NONE, BORDER, line());

        let labels = ["Cancel", words.confirm];
        let bw: i32 = labels.iter().map(|b| text_width(Font::Small, b) + 2 * (BTN_PAD + BORDER) + ROW_GAP).sum::<i32>() - ROW_GAP;
        let saved = (self.cx, self.cy, self.x0, self.x1, self.row.take());
        self.cx = x + w - PAD - bw;
        self.cy = buttons_y;
        self.x1 = x + w;
        let can = selected.is_some_and(|s| s < rows.len());
        self.row_h(CTRL_H, |ui| {
            if ui.button_styled(labels[0], Style::Normal, true) {
                event = PickEvent::Cancel;
            }
            if ui.button_styled(labels[1], Style::Primary, can) {
                event = PickEvent::Confirm;
            }
        });
        (self.cx, self.cy, self.x0, self.x1, self.row) = saved;
        if entered && can {
            event = PickEvent::Confirm;
        }
        self.consumed = true;
        event
    }
}
