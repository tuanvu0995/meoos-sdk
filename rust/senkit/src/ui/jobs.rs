//! The pieces of a window that reports work going on: a row per job with its bar and a button to cancel it,
//! and the bottom line of a question with a check box and buttons.

use super::*;

const PAD: i32 = 8;
/// Above the X button of a job (measured on the drawn window).
const ROW_TOP: i32 = 6;
const NAME_H: i32 = 20;
const BAR_H: i32 = 8;
/// Height of a row with a bar: with more rows below it, and alone or last (more room under its texts).
const BAR_ROW_H: i32 = 60;
const BAR_ROW_END_H: i32 = 62;
const PLAIN_ROW_H: i32 = 53;

/// The height of a job's row. A row that is not the `first` has a line above it, which is added.
pub fn job_row_height(bar: bool, first: bool, last: bool) -> i32 {
    let body = match (bar, last) {
        (true, false) => BAR_ROW_H,
        (true, true) => BAR_ROW_END_H,
        (false, _) => PLAIN_ROW_H,
    };
    body + if first { 0 } else { BORDER }
}
/// Height of `choice_footer`, its padding included.
pub const FOOTER_H: i32 = CTRL_H + 2 * PAD;

/// What the last button of `choice_footer` is.
#[derive(Clone, Copy, PartialEq)]
pub enum Last {
    Plain,
    /// The answer Enter gives.
    Default,
    Danger,
}

impl Ui {
    /// One job: its name, an X button, the progress bar when there is a `percent`, and two texts under it
    /// (`failed` draws them in red). True when X was pressed. `at` is (first, last) of the rows: the first has
    /// no line above.
    pub fn job_row(&mut self, name: &str, percent: Option<i32>, left: &str, right: &str, failed: bool, at: (bool, bool)) -> bool {
        let (first, last) = at;
        let w = self.width_available();
        let h = job_row_height(percent.is_some(), first, last);
        let r = self.place(w, h);
        if !first {
            self.surf.fill(r.x, r.y, r.w, BORDER, line());
        }
        let x = r.x + PAD;
        let inner = r.w - 2 * PAD;
        let mut y = r.y + ROW_TOP + if first { 0 } else { BORDER };
        let shown = fit_text(Font::Body, name, inner - ICON_BTN_W - PAD);
        self.surf.text(Font::Body, x, y + (NAME_H - font_height(Font::Body)) / 2, &shown, fg());
        let saved = (self.cx, self.cy);
        self.cx = r.x + r.w - PAD - ICON_BTN_W;
        self.cy = y;
        let cancel = self.icon_button(Icon::Close, true);
        (self.cx, self.cy) = saved;
        y += NAME_H + 2;
        if let Some(p) = percent {
            let bar = Rect { x, y, w: inner, h: BAR_H };
            self.bar(&bar, p, teal());
            y += BAR_H;
        }
        let small = font_height(Font::Small);
        let rw = text_width(Font::Small, right);
        let ink = if failed { text_red() } else { text2() };
        self.surf.text(Font::Small, x, y + (NAME_LINE_H - small) / 2, &fit_text(Font::Small, left, inner - rw - PAD), ink);
        self.surf.text(Font::Small, r.x + r.w - PAD - rw, y + (NAME_LINE_H - small) / 2, right, ink);
        cancel
    }

    /// A check box at the left and buttons at the right; `last` says what the last one is. Returns the button
    /// that was pressed.
    pub fn choice_footer(&mut self, check: &str, checked: &mut bool, buttons: &[&str], last: Last) -> Option<usize> {
        let mut pressed = None;
        let widths: i32 = buttons.iter().map(|b| text_width(Font::Small, b) + 2 * (BTN_PAD + BORDER) + ROW_GAP).sum();
        self.row(|ui| {
            if !check.is_empty() {
                ui.checkbox(check, checked);
            }
            ui.push_right(widths - ROW_GAP);
            for (i, b) in buttons.iter().enumerate() {
                let hit = match last {
                    Last::Danger if i + 1 == buttons.len() => ui.danger_button(b),
                    Last::Default if i + 1 == buttons.len() => ui.primary_button(b),
                    _ => ui.button(b),
                };
                if hit {
                    pressed = Some(i);
                }
            }
        });
        pressed
    }
}

const NAME_LINE_H: i32 = 18;
