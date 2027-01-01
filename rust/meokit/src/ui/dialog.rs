//! A dialog as a small window of its own, over the window that asks (the design's dialog boards): a title bar
//! with the app's name, one bold question, at most a consequence line or two, and the buttons at the right.
//!
//! An app asks with `Ui::dialog`, `dialog_danger` or `prompt` in every frame while the question stands, as it
//! always did. The loop of the asking window opens the dialog window, runs it beside its own and hands the
//! answer to the frame that asks the same question; a question that is not asked any more closes. A window
//! whose loop the app runs itself, and one for which no second window can be had, show the sheet instead.

use super::*;
use crate::layoutmodel::wrap;

/// Outer width of a dialog window, its frame included.
const WIDTH: i32 = 360;
const PAD: i32 = 8;
/// The row of the question and of each line under it.
const ROW: i32 = 20;
/// Between the question and what stands under it.
const UNDER_TITLE: i32 = 4;
/// Above the buttons.
const ABOVE_BUTTONS: i32 = 13;
/// Below them, the frame's line included.
const BOTTOM: i32 = 9;
/// Characters of the body face on one line.
const COLS: usize = 42;
/// A dialog takes no press and no key this long after it opened: what was meant for the window under it (the
/// second click of a double click) must not answer it.
const DEAF_MS: u32 = 300;

/// What is asked.
pub(super) struct Question {
    pub key: u32,
    pub title: String,
    pub message: String,
    pub buttons: Vec<String>,
    pub danger: bool,
    /// The text of the field, for a prompt.
    pub input: Option<String>,
}

impl Drop for Question {
    fn drop(&mut self) {
        if let Some(text) = &mut self.input {
            textmodel::wipe_password(text);
        }
    }
}

/// The open dialog window of a window.
pub(super) struct Dialog {
    window: Window,
    question: Question,
    opened: u32,
    answer: Option<usize>,
}

/// The same question has the same key; any difference in what would be shown gives another.
pub(super) fn key_of(title: &str, message: &str, buttons: &[&str], danger: bool, prompt: bool) -> u32 {
    let mut h = 0x811c_9dc5u32;
    let mut add = |bytes: &[u8]| {
        for &b in bytes.iter().chain(&[0xff]) {
            h = (h ^ u32::from(b)).wrapping_mul(0x0100_0193);
        }
    };
    add(title.as_bytes());
    add(message.as_bytes());
    buttons.iter().for_each(|b| add(b.as_bytes()));
    add(&[u8::from(danger), u8::from(prompt)]);
    h
}

/// The height of the window's content.
fn height(q: &Question) -> i32 {
    let lines = wrap(&q.message, COLS).len() as i32;
    let under = if lines > 0 { UNDER_TITLE + lines * ROW } else { 0 };
    let field = if q.input.is_some() { UNDER_TITLE + CTRL_H } else { 0 };
    PAD + ROW + under + field + ABOVE_BUTTONS + CTRL_H + BOTTOM
}

impl Dialog {
    /// Open the window for `question` over `owner`. `None`: no window could be had.
    fn open(question: Question, app: &str, owner: i32) -> Option<Dialog> {
        let window = Window::create(app, WIDTH, height(&question), Some(owner), false)?;
        Some(Dialog { window, question, opened: sys::now_ms(), answer: None })
    }

    /// Draw the dialog and take its input. The answer, once it is given.
    fn turn(&mut self) -> Option<usize> {
        let Dialog { window, question, opened, answer } = self;
        let deaf = sys::now_ms().wrapping_sub(*opened) < DEAF_MS;
        if !window.turn(&mut |ui| draw(ui, question, answer, deaf)) {
            // closed with its button in the title bar: as Cancel
            answer.get_or_insert(0);
        }
        *answer
    }

    fn close(self) {
        self.window.close();
    }
}

fn draw(ui: &mut Ui, q: &mut Question, answer: &mut Option<usize>, deaf: bool) {
    ui.hosted = false; // a dialog asks nothing itself
    ui.edge_to_edge();
    if deaf {
        (ui.pressed, ui.released, ui.double, ui.right_pressed, ui.ch, ui.key) = (false, false, false, false, None, None);
        ui.middle_click = None;
        ui.active = 0;
    }
    ui.modal_begin(q.key);
    let inner = ui.w - 2 * PAD;
    let small = |font: Font| (ROW - font_height(font)) / 2;
    let mut y = PAD;
    ui.surf.text(Font::Bold, PAD, y + small(Font::Bold), &fit_text(Font::Bold, &q.title, inner), fg());
    y += ROW;
    let lines = wrap(&q.message, COLS);
    if !lines.is_empty() {
        y += UNDER_TITLE;
        for line in lines {
            ui.surf.text(Font::Body, PAD, y + small(Font::Body), &fit_text(Font::Body, line, inner), text2());
            y += ROW;
        }
    }
    ui.focus_trap(q.danger || q.input.is_some());
    let mut pressed = None;
    if ui.tab.cancels(ui.key) {
        pressed = Some(0);
    }
    if let Some(text) = q.input.as_mut() {
        y += UNDER_TITLE;
        if ui.modal_fresh {
            ui.autofocus = true;
        }
        let (_, enter) = ui.text_input_at(Rect { x: PAD, y, w: inner, h: CTRL_H }, text, true, false);
        if enter {
            pressed = Some(q.buttons.len().saturating_sub(1));
        }
        y += CTRL_H;
    }
    y += ABOVE_BUTTONS;
    let labels: Vec<&str> = q.buttons.iter().map(String::as_str).collect();
    if let Some(i) = ui.dialog_buttons(Rect { x: PAD, y, w: inner, h: CTRL_H }, &labels, q.danger) {
        pressed = Some(i);
    }
    ui.consumed = true;
    if !deaf {
        if let Some(i) = pressed {
            answer.get_or_insert(i);
        }
    }
}

impl Window {
    /// After the frame: open, keep or close the dialog window the frame asked for, and draw it.
    pub(super) fn serve_dialog(&mut self) {
        let asked = self.ui.asked.take();
        match (asked, self.dialog.as_ref().map(|d| d.question.key)) {
            (None, _) => {
                if let Some(d) = self.dialog.take() {
                    d.close();
                }
                self.ui.answer = None;
            }
            (Some(q), Some(open)) if q.key == open => {}
            (Some(q), _) => {
                if let Some(d) = self.dialog.take() {
                    d.close();
                }
                self.ui.answer = None; // an answer belongs to the question it was given to
                let app = self.ui.app_name.clone();
                match Dialog::open(q, &app, self.ui.win) {
                    Some(d) => self.dialog = Some(Box::new(d)),
                    None => {
                        self.ui.hosted = false; // the sheet, from the next frame on
                        self.ui.sheet_deaf_until = Some(sys::now_ms().wrapping_add(DEAF_MS));
                        self.ui.animate = true;
                    }
                }
            }
        }
        self.turn_dialog();
    }

    /// Draw the dialog window if there is one; an answer goes to the owner, which then wants a frame.
    fn turn_dialog(&mut self) {
        let Some(d) = self.dialog.as_mut() else { return };
        if self.ui.answer.is_some() {
            return;
        }
        if let Some(i) = d.turn() {
            let text = d.question.input.clone();
            self.ui.answer = Some((d.question.key, i, text));
            self.ui.animate = true;
        } else if let Some(text) = &d.question.input {
            self.ui.typed = Some((d.question.key, text.clone()));
        }
    }

    /// Take what has happened to the dialog window, without waiting. True when the owner has to run again.
    pub(super) fn poll_dialog(&mut self) -> bool {
        let Some(d) = self.dialog.as_mut() else { return false };
        if d.window.poll() && !d.window.handle() {
            d.answer.get_or_insert(0);
        }
        self.turn_dialog();
        self.ui.answer.is_some()
    }

    /// Wait for the owner and its dialog window together, at most `longest` ms.
    pub(super) fn wait_with_dialog(&mut self, longest: u32) {
        let started = sys::now_ms();
        while !self.has_pending() && self.woke.0 == 0 {
            let Some(d) = self.dialog.as_ref() else { return };
            let left = longest.saturating_sub(sys::now_ms().wrapping_sub(started));
            let ids = [self.ui.win, d.window.ui.win];
            let wait = self.wait_ms().min(d.window.wait_ms()).min(left);
            crate::win::wait_any(&ids, wait);
            if self.poll_dialog() {
                return;
            }
            if self.poll() || sys::now_ms().wrapping_sub(started) >= longest {
                return;
            }
        }
    }

    pub(super) fn close_dialog(&mut self) {
        if let Some(d) = self.dialog.take() {
            d.close();
        }
    }
}
