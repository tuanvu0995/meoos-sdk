//! A dialog with widgets of the caller's own as a small window over the window that asks: a system title bar,
//! one bold question, the body, and the buttons at the right. The window behind it is inactive, not veiled.
//!
//! The body is a closure of the asking frame, so the form window is drawn from inside that frame; the loop of
//! the asking window waits for both windows and runs a frame when either has something to do. A window whose
//! loop the app runs itself, and one for which no second window can be had, show `form_dialog` instead.

use super::*;

/// As for a question (ui/dialog.rs): no press and no key is taken this long after the window opened.
const DEAF_MS: u32 = 300;

/// The open form window of a window.
pub(super) struct FormWindow {
    window: Window,
    key: u32,
    height: i32,
    opened: u32,
}

/// The height of the window's content around a body of `body_h` pixels.
fn height(body_h: i32) -> i32 {
    DIALOG_PAD + ROW_H + body_h + FORM_FOOT + CTRL_H + DIALOG_PAD + BORDER
}

impl Ui {
    /// `form_dialog` in a window of its own, `width` pixels wide and named `window`. Call it in every frame in
    /// which it is open; returns the button pressed, and Esc and the close button press the first. With no
    /// buttons the window cannot be closed: it goes when it is no longer asked for. `body` may run more than
    /// once in a frame.
    pub fn form_window(&mut self, window: &str, title: &str, width: i32, body_h: i32, buttons: &[&str], danger: bool, mut body: impl FnMut(&mut Ui)) -> Option<usize> {
        let (key, h) = (modal_key(title), height(body_h));
        if self.form.as_ref().is_some_and(|f| f.key != key) {
            self.close_form();
        }
        if self.hosted && self.form.is_none() {
            self.form = Window::create(window, width, h, Some(self.win), false)
                .map(|window| Box::new(FormWindow { window, key, height: h, opened: sys::now_ms() }));
        }
        let Some(mut form) = self.form.take() else {
            return self.form_dialog(window, title, width, body_h, buttons, danger, body);
        };
        // the widgets under it get no input, and nothing is drawn over them
        self.modal_now = true;
        self.modal_key_now = key;
        self.form_asked = true;
        self.ignore_input();
        self.consumed = true;
        if form.height != h {
            form.height = h;
            crate::win::resize(form.window.id(), width, h);
        }
        let deaf = sys::now_ms().wrapping_sub(form.opened) < DEAF_MS;
        let mut pressed = None;
        let open = form.window.handle()
            && form.window.turn(&mut |ui| {
                ui.edge_to_edge();
                ui.intercept_close(buttons.is_empty());
                if deaf {
                    ui.ignore_input();
                }
                ui.modal_begin(key);
                let inner = ui.w - 2 * DIALOG_PAD;
                let ty = DIALOG_PAD + (CTRL_H - font_height(Font::Bold)) / 2;
                ui.surf.text(Font::Bold, DIALOG_PAD, ty, &fit_text(Font::Bold, title, inner), fg());
                ui.focus_trap(true);
                if ui.tab.cancels(ui.key) && !buttons.is_empty() {
                    pressed = Some(0);
                }
                (ui.cx, ui.x0, ui.x1) = (DIALOG_PAD, DIALOG_PAD, DIALOG_PAD + inner);
                (ui.cy, ui.gap) = (DIALOG_PAD + ROW_H, SP2);
                body(ui);
                ui.row = None;
                let y = ui.h - DIALOG_PAD - CTRL_H; // the surface ends inside the frame line
                if let Some(note) = ui.form_note.take() {
                    // as in `form_dialog`: on the buttons' line, from the left edge of the content
                    let bw: i32 = buttons.iter().map(|b| ui.button_width(b) + ROW_GAP).sum();
                    let ny = y + (CTRL_H - font_height(Font::Small)) / 2;
                    ui.surf.text(Font::Small, DIALOG_PAD, ny, &fit_text(Font::Small, &note, inner - bw), text_red());
                }
                if let Some(i) = ui.dialog_buttons(Rect { x: DIALOG_PAD, y, w: inner, h: CTRL_H }, buttons, danger) {
                    pressed = Some(i);
                }
                ui.consumed = true;
            });
        self.form = Some(form);
        if !open {
            pressed = Some(0);
        }
        if pressed.is_some() {
            self.request_frame(); // what the answer changes, the window's closing included, shows at once
        }
        pressed
    }

    pub(super) fn close_form(&mut self) {
        if let Some(f) = self.form.take() {
            f.window.close();
        }
    }
}

impl Window {
    /// Take what has happened to the form window, without waiting. True when the owner has to run a frame.
    pub(super) fn poll_form(&mut self) -> bool {
        self.ui.form.as_mut().is_some_and(|f| f.window.poll())
    }

    /// Wait for the owner and its form window together, at most `longest` ms.
    pub(super) fn wait_with_form(&mut self, longest: u32) {
        let started = sys::now_ms();
        while !self.has_pending() && self.woke.0 == 0 {
            let Some(f) = self.ui.form.as_ref() else { return };
            let left = longest.saturating_sub(sys::now_ms().wrapping_sub(started));
            let ids = [self.ui.win, f.window.ui.win];
            let wait = self.wait_ms().min(f.window.wait_ms()).min(left);
            crate::win::wait_any(&ids, wait);
            // both are looked at: a form that has something at every wake must not keep the owner from its events
            let form = self.poll_form();
            if self.poll() || form || sys::now_ms().wrapping_sub(started) >= longest {
                return;
            }
        }
    }
}
