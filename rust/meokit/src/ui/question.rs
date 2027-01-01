//! A question of its own window over this one (`Ui::run_over`), and what the window under it does meanwhile:
//! it takes no input, but it still follows its size, the colors and the interface size. The question's loop
//! runs inside a frame of the window under it, so that window cannot run the app's closure again. It shows
//! the picture it had when the question opened, or, with `run_over_behind`, what the app's own `behind` draws.

use super::*;
use crate::owner::{route, Route};

/// What the window under a question heard since it was last asked.
#[derive(Default)]
struct Heard {
    /// It was asked to close.
    close: bool,
    /// Its size, the colors or the interface size changed.
    changed: bool,
}

/// The pixels a window showed when the question opened.
struct Picture {
    px: buffer::Buffer,
    w: i32,
    h: i32,
    /// The interface size it was drawn at.
    percent: i32,
}

impl Ui {
    /// Open a second window over this one (a question) and run it until it closes. This window takes no input
    /// meanwhile: what was clicked or typed into it is dropped. It keeps the picture it had when the question
    /// opened; `run_over_behind` draws it anew when it is resized or the colors or the interface size change.
    pub fn run_over(&mut self, title: &str, w: i32, h: i32, mut f: impl FnMut(&mut Ui)) {
        if let Some(window) = Window::create(title, w, h, Some(self.win), true) {
            self.host_question(window, false, None, &mut f);
        }
        self.drop_input();
    }

    /// `run_over` for a question that needs a place or flags of its own (`win::Opts`). The window keeps its
    /// size: its third title bar button is grey.
    pub fn run_over_with(&mut self, opts: &crate::win::Opts, mut f: impl FnMut(&mut Ui)) {
        if let Some(window) = self.question_window(opts) {
            self.host_question(window, false, None, &mut f);
        }
        self.drop_input();
    }

    /// `run_over_with` for a question that gives way: when this window is asked to close (by its button or
    /// because the user signs out or the system shuts down or restarts), the question closes and the app gets
    /// `close_requested` in its next frame.
    pub fn run_over_yielding(&mut self, opts: &crate::win::Opts, mut f: impl FnMut(&mut Ui)) {
        if let Some(window) = self.question_window(opts) {
            self.host_question(window, true, None, &mut f);
        }
        self.drop_input();
    }

    /// `run_over_with` with the drawing of this window: `behind` draws what this window shows under the
    /// question. It runs when the question opens and again whenever this window is resized or the theme or
    /// the interface size changes, with no input. It opens no dialog and changes nothing of the app. The
    /// scroll positions and fields of this window are those it has.
    pub fn run_over_behind(&mut self, opts: &crate::win::Opts, mut behind: impl FnMut(&mut Ui), mut f: impl FnMut(&mut Ui)) {
        if let Some(window) = self.question_window(opts) {
            self.host_question(window, false, Some(&mut behind), &mut f);
        }
        self.drop_input();
    }

    fn question_window(&self, opts: &crate::win::Opts) -> Option<Window> {
        let Some(win) = crate::win::create(opts) else {
            sys::print("cannot open a question window\n");
            return None;
        };
        unsafe { win_set_over(win, self.win) };
        Window::open(win, true, false)
    }

    /// Run the question's window until it is closed, keeping this window in shape.
    fn host_question(&mut self, mut window: Window, yielding: bool, mut behind: Option<&mut dyn FnMut(&mut Ui)>, f: &mut impl FnMut(&mut Ui)) {
        window.ui.hosted = true;
        // a window that has shown nothing yet (the question opens in its first frame) shows what is drawn so far
        let unshown = self.published == 0;
        if unshown && self.drawing {
            self.publish();
        }
        let mut picture = if behind.is_none() { self.picture() } else { None };
        // the surface that shows what belongs under the question
        let mut painted = self.front.address();
        let mut seen = crate::settings::version();
        let mut stale = false;
        let mut heard = self.hear_as_owner();
        if unshown && behind.is_some() {
            heard.changed = true;
        }
        loop {
            let version = crate::settings::version();
            if heard.changed || version != seen {
                seen = version;
                match behind.as_mut() {
                    Some(draw) => {
                        self.draw_behind(*draw);
                        stale = true;
                    }
                    // without the app's drawing only a new surface needs anything: it is empty
                    None if painted != self.front.address() => {
                        self.paint_picture(picture.as_mut());
                        stale = true;
                    }
                    None => {}
                }
                painted = self.front.address();
            }
            // the loop looks at this window between the question's own events
            if !window.step(OWNER_LOOK_MS, f) {
                break;
            }
            heard = self.hear_as_owner();
            if yielding && heard.close {
                break;
            }
        }
        window.close();
        if stale {
            // what is on screen is not what this window drew last: draw a whole frame
            self.back.release();
            self.surf = Surface::detached(self.surf.w, self.surf.h, self.surf.percent());
            self.redraw = true;
            self.request_frame();
        }
    }

    /// A copy of what the window shows: of the back buffer while there is one, else of its own pixels. `None`
    /// when there is neither (a new surface that nothing was drawn into) or no memory.
    fn picture(&mut self) -> Option<Picture> {
        let (w, h) = self.window_size();
        let mut px = buffer::Buffer::new();
        if w <= 0 || h <= 0 || !px.ensure((w * h) as usize) {
            return None;
        }
        if !self.back.is_empty() && self.back.pixels().len() == (w * h) as usize {
            px.pixels().copy_from_slice(self.back.pixels());
        } else {
            let front = Surface::of_window(self.win)?;
            if front.address() != self.front.address() {
                return None;
            }
            self.front.copy_to(&mut Surface::over(px.pixels(), w, h));
        }
        Some(Picture { px, w, h, percent: self.surf.percent() })
    }

    /// Fill a new surface: the background, and on it the old picture from the top left, stretched when the
    /// interface size is another one by now.
    fn paint_picture(&mut self, picture: Option<&mut Picture>) {
        let Some(mut front) = Surface::of_window(self.win) else { return };
        theme::refresh();
        front.clear(bg());
        if let Some(p) = picture {
            // real pixels: each takes the nearest one of the old picture
            let (now, then) = (front.percent() as i64, p.percent as i64);
            let (w, src) = (p.w as usize, p.px.pixels());
            for y in 0..front.real_size().1 {
                let sy = (y as i64 * then / now) as usize;
                if sy >= p.h as usize {
                    break;
                }
                for (x, to) in front.row_mut(y).iter_mut().enumerate() {
                    let sx = (x as i64 * then / now) as usize;
                    if sx >= w {
                        break;
                    }
                    *to = src[sy * w + sx];
                }
            }
        }
        crate::win::present(self.win)
    }

    /// Draw this window with the app's `draw`, without input: a second `Ui` on the same window draws it, so
    /// that the frame which opened the question is not disturbed. What the widgets remember goes along.
    fn draw_behind(&mut self, draw: &mut dyn FnMut(&mut Ui)) {
        let Some(mut shadow) = Window::open(self.win, false, false) else { return };
        let ui = &mut shadow.ui;
        core::mem::swap(&mut ui.states, &mut self.states);
        ui.list_scroll = self.list_scroll;
        ui.focus = self.focus;
        ui.app_name = self.app_name.clone();
        ui.menu_spec = self.menu_spec.clone();
        ui.capture_off = self.capture_off;
        ui.text_mode_sent = self.text_mode_sent;
        ui.shape_sent = self.shape_sent;
        ui.cycle(true, &mut |ui| draw(ui));
        core::mem::swap(&mut ui.states, &mut self.states);
        self.menu_spec = core::mem::take(&mut ui.menu_spec);
        self.capture_off = ui.capture_off;
        self.text_mode_sent = ui.text_mode_sent;
        self.shape_sent = ui.shape_sent;
        self.published = self.published.wrapping_add(1);
    }

    /// Take the events of a window that has a question over it (`owner::route`).
    fn hear_as_owner(&mut self) -> Heard {
        let mut ev = RawEvent::default();
        let mut heard = Heard::default();
        while unsafe { win_wait(self.win, &mut ev, 0) } == 1 {
            match route(ev.kind) {
                Route::Close => {
                    heard.close = true;
                    self.later.push(ev);
                }
                Route::Keep => self.later.push(ev),
                Route::Redraw => {
                    heard.changed = true;
                    self.apply(&ev);
                }
                Route::Apply => self.apply(&ev),
                Route::Drop => {}
            }
            ev = RawEvent::default();
        }
        heard
    }

    /// Forget what was clicked or typed into this window while a question was open over it.
    fn drop_input(&mut self) {
        // a button that was down when the question opened was let go while it was up: that release is
        // dropped here, so this window must not wait for it or swallow the next one in its place
        self.mouse_down = false;
        self.swallow_up = false;
        self.active = 0;
        self.hear_as_owner();
    }
}
