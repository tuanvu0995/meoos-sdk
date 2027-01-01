//! Tabs in the title bar: the toolkit's side of `crate::titletabs` (docs/gui.md, "Tabs in the title bar").
//! A window that has them is opened with `run_with_title_tabs` and draws them with `Ui::title_tabs`.

use super::*;
use crate::titletabs::{sound_icon, Input, Paint, Strip, ARROW_W, BAR_H};
pub use crate::titletabs::{Area as TabArea, Colors as TabColors, Event as TabsEvent, Look as TabLook, Picture as TabPicture, Sound as TabSound, Tab, MAX_TABS};

extern "C" {
    fn win_set_tabs_width(id: i32, width: i32) -> i32;
}

/// What a window's strip of tabs keeps between frames: one per window, in the app's own state.
///
/// SDK: experimental
#[derive(Default)]
pub struct TitleTabs {
    strip: Strip,
    /// The width the system was last told.
    told: i32,
}

/// The list behind the arrow: its width, the column of the tick and the gap after each column.
const LIST_W: i32 = 216;
const TICK_X: i32 = BORDER + 8;
const LIST_PICTURE: i32 = 12;
const PICTURE_X: i32 = TICK_X + LIST_PICTURE + 8;
const TITLE_X: i32 = PICTURE_X + LIST_PICTURE + 8;
const END_X: i32 = BORDER + 8;

/// What a row of the list shows, copied from the app's tab: the list is drawn at the end of the frame.
struct Row {
    title: String,
    icon: String,
    pixels: Vec<u32>,
    sound: TabSound,
}

/// The open list of all tabs. Like a dropdown's list it lies over everything, is drawn at the end of the
/// frame and takes the frame's input.
pub(super) struct TabList {
    /// The strip it belongs to.
    id: u32,
    /// Its right edge, in line with the arrow button.
    right: i32,
    rows: Vec<Row>,
    active: usize,
    /// The highlighted row: none until the pointer or an arrow key picks one.
    hot: Option<usize>,
    /// Scrolled this far, in pixels.
    sy: i32,
    /// Opened in this frame: the click that opened it is not for the list.
    fresh: bool,
    /// Its strip was drawn in this frame (a list whose strip is gone closes).
    seen: bool,
    pick: Option<usize>,
}

fn rows_of(tabs: &[Tab]) -> Vec<Row> {
    tabs.iter()
        .map(|t| {
            let (mut icon, mut pixels) = (String::new(), Vec::new());
            match t.picture {
                _ if t.loading => icon = String::from("clock"),
                TabPicture::Icon(name) => icon = String::from(name),
                TabPicture::Pixels(p) => pixels = p.to_vec(),
                TabPicture::None => {}
            }
            Row { title: String::from(t.title), icon, pixels, sound: t.sound }
        })
        .collect()
}

/// `run` for a window with tabs in its title bar; `h` is the height below the bar.
///
/// SDK: experimental
pub fn run_with_title_tabs(title: &str, w: i32, h: i32, f: impl FnMut(&mut Ui)) -> bool {
    Window::create_tabbed(title, w, h).is_some_and(|window| drive(window, f))
}

/// The strip's way to the pixels: window coordinates to those of the toolkit's surface, which lies inside the
/// frame line.
struct OnSurface<'a> {
    surf: &'a mut Surface,
    edge: i32,
}

fn face(bold: bool) -> Font {
    if bold { theme::FONT_BAR } else { Font::Small }
}

impl Paint for OnSurface<'_> {
    fn fill(&mut self, a: TabArea, color: u32) {
        self.surf.fill(a.x - self.edge, a.y, a.w, a.h, color);
    }
    fn text(&mut self, x: i32, middle: i32, text: &str, bold: bool, color: u32) {
        self.surf.text(face(bold), x - self.edge, middle - font_height(face(bold)) / 2, text, color);
    }
    fn text_width(&self, text: &str, bold: bool) -> i32 {
        text_width(face(bold), text)
    }
    fn icon(&mut self, name: &str, x: i32, y: i32, color: u32) {
        self.surf.icon12(name, x - self.edge, y, color);
    }
    fn small_icon(&mut self, name: &str, x: i32, y: i32, color: u32) {
        self.surf.icon10(name, x - self.edge, y, color);
    }
    fn pixels(&mut self, x: i32, y: i32, side: i32, pixels: &[u32]) {
        if pixels.len() < (side * side) as usize {
            return;
        }
        let version = pixels.iter().fold(0u32, |h, &p| (h ^ p).wrapping_mul(16_777_619));
        self.surf.paint(x - self.edge, y, side, side, version, |row, from, out| {
            for (i, under) in out.iter_mut().enumerate() {
                let p = pixels[(row * side + from) as usize + i];
                let a = p >> 24;
                let mix = |shift: u32| (((p >> shift & 255) * a + (*under >> shift & 255) * (255 - a)) / 255) << shift;
                *under = 0xFF00_0000 | mix(16) | mix(8) | mix(0);
            }
        });
    }
}

impl Ui {
    /// The tabs of a window opened with `run_with_title_tabs`, in its title bar. Call it in every frame, first;
    /// after `drop_rows` it is a drag target whose items are the tabs.
    /// what follows starts below the bar. The app keeps the list and `active`, and does what the event says
    /// (the list behind the arrow comes back as `Select`). In full screen there is no bar: nothing is drawn.
    ///
    /// SDK: experimental
    pub fn title_tabs(&mut self, state: &mut TitleTabs, tabs: &[Tab], active: usize) -> TabsEvent {
        self.title_tabs_drawn(state, tabs, active, None)
    }

    /// `title_tabs` for an app whose tabs have a shape of their own: `draw` paints one tab into the surface
    /// instead of the usual drawing, from a `TabLook` (its rectangle in the surface's coordinates, its state,
    /// title, picture and the theme's colors). Sizes, moving, closing, the list, events and the hit areas stay
    /// the widget's. No system app uses it.
    ///
    /// SDK: experimental
    pub fn title_tabs_with(&mut self, state: &mut TitleTabs, tabs: &[Tab], active: usize, draw: &mut dyn FnMut(&mut Surface, &TabLook)) -> TabsEvent {
        self.title_tabs_drawn(state, tabs, active, Some(draw))
    }

    /// For a window that can have tabs in its title bar (`TwoWindows::title_tabs`) and has none to show now:
    /// the system draws the title, and what follows starts below the bar.
    ///
    /// SDK: experimental
    pub fn no_title_tabs(&mut self, state: &mut TitleTabs) {
        if self.is_fullscreen() {
            return;
        }
        if state.told != 0 {
            state.told = 0;
            state.strip = Strip::default();
            unsafe { win_set_tabs_width(self.win, 0) };
        }
        self.cy = self.cy.max(BAR_H);
    }

    fn title_tabs_drawn(&mut self, state: &mut TitleTabs, tabs: &[Tab], active: usize, draw: Option<&mut dyn FnMut(&mut Surface, &TabLook)>) -> TabsEvent {
        let id = self.id();
        if self.is_fullscreen() {
            return TabsEvent::None;
        }
        let tabs = &tabs[..tabs.len().min(MAX_TABS)];
        let input = Input {
            x: self.mouse.0 + self.edge,
            y: self.mouse.1,
            down: self.mouse_down,
            pressed: self.pressed,
            released: self.released,
            right_pressed: self.right_pressed,
        };
        let mut event = state.strip.update(input, tabs, active, self.w + 2 * self.edge);
        if (0..BAR_H).contains(&input.y) && input.pressed {
            self.consumed = true;
        }
        if state.told != state.strip.strip_width() {
            state.told = state.strip.strip_width();
            unsafe { win_set_tabs_width(self.win, state.told) };
        }
        if let Some(list) = self.tab_list.as_mut().filter(|l| l.id == id) {
            if let Some(i) = list.pick {
                self.tab_list = None;
                if i < tabs.len() {
                    event = TabsEvent::Select(i);
                }
            }
        }
        if let TabsEvent::Menu { tab, x, y } = event {
            event = TabsEvent::Menu { tab, x: x - self.edge, y };       // for `popup_menu`
        }
        if let TabsEvent::List { x, .. } = event {
            // opened with the active tab in view
            let sy = (active as i32 - DROP_ROWS / 2).max(0) * MENU_ROW_H;
            let right = x + ARROW_W - self.edge;
            self.tab_list = Some(TabList { id, right, rows: Vec::new(), active, hot: None, sy, fresh: true, seen: true, pick: None });
            event = TabsEvent::None;
        }
        let mut open = false;
        if let Some(list) = self.tab_list.as_mut().filter(|l| l.id == id) {
            // the arrow moves when the window changes its size, and the tabs may change under the list
            if let Some(x) = state.strip.layout().arrow {
                list.right = x + ARROW_W - self.edge;
            }
            list.rows = rows_of(tabs);
            list.active = active;
            list.hot = list.hot.map(|i| i.min(tabs.len().saturating_sub(1)));
            list.seen = true;
            open = true;
            self.modal_now = true; // while the list is open the other widgets get no input
        }
        // the strip is a drag target when `drop_rows` was called before it: its tabs are the rows
        let edge = self.edge;
        let strip = Rect { x: crate::titletabs::STRIP_X - edge, y: 0, w: state.strip.strip_width(), h: BAR_H };
        let zone = self.dnd.role().zone;
        let lit = self.dnd.zone(zone, strip, |x, _| {
            let cell = state.strip.layout().cells.iter().find(|c| (c.x..c.x + c.w).contains(&(x + edge)))?;
            Some((cell.tab, Rect { x: cell.x - edge, y: 0, w: cell.w, h: BAR_H }))
        });
        state.strip.set_lit(lit);
        state.strip.set_list_open(open);
        state.strip.set_framed(self.edge != 0);
        let colors = TabColors {
            bar: bar_bg(),
            window: bg(),
            hover: hover_bg(),
            line: line(),
            text: fg(),
            dim: text2(),
            accent: accent_line(),
            accent_fill: accent(),
            on_accent: on_accent(),
        };
        let mut p = OnSurface { surf: &mut self.surf, edge: self.edge };
        match draw {
            Some(draw) => {
                let mut own = |p: &mut OnSurface, look: &TabLook| {
                    let mut look = *look;
                    look.area.x -= p.edge;
                    draw(p.surf, &look);
                };
                state.strip.draw(&mut p, tabs, active, self.focused, colors, Some(&mut own));
            }
            None => state.strip.draw(&mut p, tabs, active, self.focused, colors, None),
        }
        self.cy = self.cy.max(BAR_H);
        event
    }
    /// Draw the open list of tabs and let it take this frame's input (called at the end of the frame). A click
    /// or Enter chooses, a click elsewhere or Esc closes, Up, Down and the wheel move; so does a scroll bar
    /// when the window has no room for all rows.
    pub(super) fn tab_list_frame(&mut self) {
        let Some(mut list) = self.tab_list.take() else { return };
        if !list.seen || list.rows.is_empty() || self.modal_key_now != 0 {
            return; // its strip is gone, or a dialog came: closed
        }
        list.seen = false;
        // the input `begin` kept away from the widgets belongs to the list
        let held = self.held.take();
        if let Some(h) = &held {
            self.mouse = h.mouse;
        }
        let (pressed, key) = match (&held, list.fresh) {
            (Some(h), false) => (h.pressed || h.right_pressed, h.key),
            _ => (false, None),
        };
        let n = list.rows.len() as i32;
        // no top line of its own: the list starts on the line under the bar, as a menu of the top bar does
        let edges = BORDER + 2 * MENU_PAD_Y;
        let shown = n.min(((self.h - BAR_H - edges) / MENU_ROW_H).max(1));
        let w = LIST_W.min(self.w);
        let area = Rect { x: (list.right - w).max(0), y: BAR_H, w, h: edges + shown * MENU_ROW_H };
        let body = Rect { x: area.x + BORDER, y: area.y + MENU_PAD_Y, w: w - 2 * BORDER, h: shown * MENU_ROW_H };
        let max_scroll = (n - shown) * MENU_ROW_H;
        self.surf.clip_reset();
        self.surf.fill(area.x, area.y, area.w, area.h, menu_bg());
        // the list owns the frame's press and wheel, its scrollbar included
        let was_pressed = core::mem::replace(&mut self.pressed, pressed);
        let (mut sy, on_bar) = self.sb_input(list.id, &body, list.sy, max_scroll, n * MENU_ROW_H);
        self.pressed = was_pressed;
        if let Some(h) = &held {
            sy -= super::wheel_px(h.scroll, h.scroll_px, MENU_ROW_H);
        }
        sy = sy.clamp(0, max_scroll);
        let row_w = if max_scroll > 0 { body.w - SCROLL_W } else { body.w };
        let (mx, my) = self.mouse;
        let over_rows = mx >= body.x && mx < body.x + row_w && my >= body.y && my < body.y + body.h;
        let last = list.rows.len() - 1;
        // the pointer picks the row only when it moved or clicks, so that the arrow keys can leave it
        if over_rows && !on_bar && key.is_none() {
            list.hot = Some((((my - body.y + sy) / MENU_ROW_H) as usize).min(last));
        }
        let mut close = false;
        match key {
            Some(k) if k.code == key::UP || k.code == key::DOWN => {
                let from = list.hot.unwrap_or(list.active);
                let to = if k.code == key::UP { from.saturating_sub(1) } else { (from + 1).min(last) };
                list.hot = Some(to);
                let top = to as i32 * MENU_ROW_H;
                sy = sy.clamp((top + MENU_ROW_H - body.h).max(0), top);
            }
            Some(k) if k.code == key::ENTER => list.pick = list.hot,
            Some(k) if k.code == key::ESC => close = true,
            _ => {}
        }
        list.sy = sy;
        if pressed && !on_bar {
            if over_rows {
                list.pick = list.hot;
            } else if !area.contains(mx, my) {
                close = true;
            }
        }
        let fh = font_height(Font::Body);
        self.surf.clip(body.x, body.y, body.w, body.h);
        for (i, row) in list.rows.iter().enumerate() {
            let y = body.y + i as i32 * MENU_ROW_H - sy;
            if y + MENU_ROW_H <= body.y || y >= body.y + body.h {
                continue;
            }
            let hot = list.hot == Some(i);
            if hot {
                self.surf.fill(body.x, y, row_w, MENU_ROW_H, accent());
            }
            let ink = if hot { on_accent() } else { fg() };
            let mark_y = y + (MENU_ROW_H - LIST_PICTURE) / 2;
            if i == list.active {
                draw_tick(&mut self.surf, area.x + TICK_X, mark_y, ink);
            }
            if !row.pixels.is_empty() {
                let mut p = OnSurface { surf: &mut self.surf, edge: 0 };
                p.pixels(area.x + PICTURE_X, mark_y, LIST_PICTURE, &row.pixels);
            } else if !row.icon.is_empty() {
                self.surf.icon12(&row.icon, area.x + PICTURE_X, mark_y, ink);
            }
            let mut end = body.x + row_w + BORDER - END_X;
            if row.sound != TabSound::Silent {
                end -= LIST_PICTURE;
                self.surf.icon12(sound_icon(row.sound), end, mark_y, ink);
                end -= 8;
            }
            let title = fit_text(Font::Body, &row.title, end - (area.x + TITLE_X));
            self.surf.text(Font::Body, area.x + TITLE_X, y + (MENU_ROW_H - fh) / 2, &title, ink);
        }
        self.surf.clip_reset();
        self.sb_draw(list.id, &body, sy, max_scroll, n * MENU_ROW_H);
        self.surf.fill(area.x, area.y, BORDER, area.h, line());
        self.surf.fill(area.x + area.w - BORDER, area.y, BORDER, area.h, line());
        self.surf.fill(area.x, area.y + area.h - BORDER, area.w, BORDER, line());
        if close || list.pick.is_some() {
            self.animate = true; // draw again at once: the strip takes the choice, the list is gone
        }
        if !close {
            list.fresh = false;
            self.tab_list = Some(list);
        }
    }
}
