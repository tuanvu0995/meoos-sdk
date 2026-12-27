//! Tabs in the title bar of a window: sizes, hit testing, moving, closing and drawing (docs/gui.md, "Tabs in
//! the title bar"). `Ui::title_tabs` is the toolkit's use of it.
//!
//! This file needs only `core` and `alloc` and draws through `Paint`, so that a program with a toolkit of its
//! own can include it as it is. All coordinates are those of the window's pixels: (0, 0) is the top left
//! corner of its frame. The display server takes pixels and events only from the strip (`strip_width` wide,
//! from `STRIP_X`), so nothing outside it is drawn here.
//!
//! SDK: experimental

use alloc::string::String;
use alloc::vec::Vec;

/// Rows of the bar: the border, the bar and the line under it (`UI_TITLE_H`).
pub const BAR_H: i32 = 26;
/// Columns of the system before the strip: the window buttons.
pub const STRIP_X: i32 = 64;
/// Columns the system always keeps free after the strip, to move the window by.
pub const FREE_END: i32 = 48;
/// The most tabs a window has.
pub const MAX_TABS: usize = 32;

/// The widths of a tab are its pitch: the tab itself and the line after it.
const TAB_W: i32 = 160;
const TAB_MIN_W: i32 = 64;
const TAB_ACTIVE_MIN_W: i32 = 96;
const NEW_W: i32 = 24;
/// The width of the arrow button; the list of all tabs ends where the button ends.
pub const ARROW_W: i32 = 24;
const SEP: i32 = 1;
const PAD: i32 = 8;
const PICTURE: i32 = 12;
const PICTURE_GAP: i32 = 6;
const BUTTON: i32 = 16;
const END_PAD: i32 = 4;
const MARK: i32 = 2;
/// Rows of the window's frame over the top of the bar.
const FRAME: i32 = 1;
/// A press on a tab that moves further than this sideways moves the tab.
const DRAG_PX: i32 = 6;
/// The row the contents of a tab are centered on.
const MIDDLE: i32 = BAR_H / 2;

/// A 12 by 12 picture before a tab's title.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Picture<'a> {
    None,
    /// A 12 pixel icon of the system, by name.
    Icon(&'a str),
    /// 12 rows of 12 pixels, `0xAARRGGBB`.
    Pixels(&'a [u32]),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Sound {
    #[default]
    Silent,
    Playing,
    Muted,
}

/// One tab as the app has it.
#[derive(Clone, Copy, Debug)]
pub struct Tab<'a> {
    pub title: &'a str,
    pub picture: Picture<'a>,
    /// A still clock takes the place of the picture.
    pub loading: bool,
    pub sound: Sound,
}

impl<'a> Tab<'a> {
    pub fn new(title: &'a str) -> Tab<'a> {
        Tab { title, picture: Picture::None, loading: false, sound: Sound::Silent }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// The theme's colors (docs/design-system.md).
#[derive(Clone, Copy, Debug, Default)]
pub struct Colors {
    /// The title bar.
    pub bar: u32,
    /// The window's background: the active tab.
    pub window: u32,
    pub hover: u32,
    /// Lines, and what is pressed.
    pub line: u32,
    pub text: u32,
    pub dim: u32,
    pub accent: u32,
    /// The accent as a filled area (the arrow while its list is open), and what is drawn on it.
    pub accent_fill: u32,
    pub on_accent: u32,
}

/// What a function that draws a tab of its own is given.
#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    /// The tab's rectangle, which is also where it can be pressed.
    pub area: Area,
    pub active: bool,
    pub hover: bool,
    pub pressed: bool,
    /// The window has the keyboard focus.
    pub front: bool,
    pub title: &'a str,
    pub picture: Picture<'a>,
    pub colors: Colors,
}

/// How the strip reaches the pixels. `bold` is the face of window titles.
pub trait Paint {
    fn fill(&mut self, area: Area, color: u32);
    fn text(&mut self, x: i32, middle: i32, text: &str, bold: bool, color: u32);
    fn text_width(&self, text: &str, bold: bool) -> i32;
    /// A 12 pixel icon by name.
    fn icon(&mut self, name: &str, x: i32, y: i32, color: u32);
    /// A 10 pixel icon by name.
    fn small_icon(&mut self, name: &str, x: i32, y: i32, color: u32);
    fn pixels(&mut self, x: i32, y: i32, side: i32, pixels: &[u32]);
}

/// The pointer in the frame being made.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Where it is over the window; negative when it is not.
    pub x: i32,
    pub y: i32,
    pub down: bool,
    pub pressed: bool,
    pub released: bool,
    pub right_pressed: bool,
}

/// What the user did. Indices are those of the list given in this call.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Event {
    #[default]
    None,
    Select(usize),
    Close(usize),
    New,
    /// The speaker of a tab was clicked: mute it, or let it sound again.
    Mute(usize),
    /// Put the tab at `from` to the place `to` (its index after the move).
    Move { from: usize, to: usize },
    /// The arrow was clicked: show the list of all tabs under (x, y).
    List { x: i32, y: i32 },
    /// The secondary button was pressed on a tab: its menu goes at (x, y).
    Menu { tab: usize, x: i32, y: i32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    Body(usize),
    Close(usize),
    Mute(usize),
    New,
    Arrow,
}

#[derive(Clone, Copy, Debug)]
struct Press {
    part: Part,
    x: i32,
    /// From the tab's left edge to where it was taken.
    grab: i32,
    dragging: bool,
}

/// Widths that stay until the pointer leaves the strip.
#[derive(Clone, Copy, Debug)]
struct Held {
    tab: i32,
    active: i32,
    used: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub tab: usize,
    pub x: i32,
    pub w: i32,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Layout {
    pub cells: Vec<Cell>,
    pub arrow: Option<i32>,
    /// Where the "new tab" button is.
    pub new: i32,
    /// What the system is told: the width of the app's part.
    pub used: i32,
}

/// What a strip remembers from frame to frame; the app keeps one per window.
#[derive(Clone, Debug, Default)]
pub struct Strip {
    press: Option<Press>,
    held: Option<Held>,
    layout: Layout,
    pointer: (i32, i32),
    list_open: bool,
    /// The window has no frame over the bar (it is maximized).
    bare: bool,
}

fn layout(count: usize, active: usize, window_w: i32, held: Option<Held>) -> Layout {
    let count = count.min(MAX_TABS) as i32;
    let active = (active as i32).min(count - 1).max(0);
    let max = (window_w - STRIP_X - FREE_END).max(0);
    let mut l = Layout::default();
    if count == 0 {
        l.new = STRIP_X + SEP;
        l.used = (SEP + NEW_W).min(max);
        return l;
    }
    let space = max - SEP - NEW_W;
    let (mut tab, mut front) = (TAB_W, TAB_W);
    let (mut first, mut shown) = (0, count);
    let fits = |h: &Held| h.active + (count - 1) * h.tab <= space;
    let held = held.filter(fits);
    if let Some(h) = held {
        (tab, front) = (h.tab, h.active);
    } else if count * TAB_W > space {
        tab = space / count;
        front = tab;
        if tab < TAB_ACTIVE_MIN_W {
            front = TAB_ACTIVE_MIN_W;
            tab = if count > 1 { (space - front) / (count - 1) } else { space.max(0) };
            front = if count > 1 { front } else { tab };
        }
        if count > 1 && tab < TAB_MIN_W {
            // those around the active one, and the arrow lists all
            let space = max - SEP - NEW_W - ARROW_W - SEP;
            shown = (1 + (space - TAB_ACTIVE_MIN_W).max(0) / TAB_MIN_W).min(count);
            first = (active - shown / 2).clamp(0, count - shown);
            tab = if shown > 1 { (space - TAB_ACTIVE_MIN_W) / (shown - 1) } else { TAB_MIN_W };
            front = if shown > 1 { TAB_ACTIVE_MIN_W } else { space.clamp(0, TAB_ACTIVE_MIN_W) };
        }
    }
    let mut x = STRIP_X + SEP;
    for i in first..first + shown {
        let w = (if i == active { front } else { tab } - SEP).max(0);
        l.cells.push(Cell { tab: i as usize, x, w });
        x += w + SEP;
    }
    if shown < count {
        l.arrow = Some(x);
        x += ARROW_W + SEP;
    }
    l.new = x;
    l.used = (x + NEW_W - STRIP_X).min(max);
    if let Some(h) = held {
        l.used = l.used.max(h.used.min(max));
    }
    l
}

/// A tab's width with the line after it, which is what the limits are about.
fn pitch(cell: &Cell) -> i32 {
    cell.w + SEP
}

fn close_shown(cell: &Cell, active: usize) -> bool {
    pitch(cell) >= TAB_ACTIVE_MIN_W || cell.tab == active
}

fn button_at(x: i32) -> Area {
    Area { x, y: MIDDLE - BUTTON / 2, w: BUTTON, h: BUTTON }
}

fn close_area(cell: &Cell) -> Area {
    button_at(cell.x + cell.w - END_PAD - BUTTON)
}

/// Where the speaker of a tab is, if it has room for one.
fn sound_area(cell: &Cell, tab: &Tab, active: usize) -> Option<Area> {
    let least = if cell.tab == active { TAB_ACTIVE_MIN_W } else { TAB_MIN_W };
    if tab.sound == Sound::Silent || pitch(cell) <= least {
        return None;
    }
    let right = if close_shown(cell, active) { close_area(cell).x } else { cell.x + cell.w - END_PAD };
    Some(button_at(right - BUTTON))
}

impl Strip {
    pub fn new() -> Strip {
        Strip::default()
    }

    /// The width of the app's part of the bar, as of the last `update`: tell the system (`win_set_tabs_width`).
    pub fn strip_width(&self) -> i32 {
        self.layout.used
    }

    /// Say whether the app shows the list behind the arrow: the button is then drawn in the accent.
    pub fn set_list_open(&mut self, open: bool) {
        self.list_open = open;
    }

    /// Say whether the window's frame lies over the top row of the bar (the start: it does; a maximized window
    /// has none). The line on the active tab is drawn below it.
    pub fn set_framed(&mut self, framed: bool) {
        self.bare = !framed;
    }

    /// Where the tabs are, as of the last `update`.
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    fn part_at(&self, x: i32, y: i32, tabs: &[Tab], active: usize) -> Option<Part> {
        if !(0..BAR_H).contains(&y) || x < STRIP_X || x >= STRIP_X + self.layout.used {
            return None;
        }
        for cell in &self.layout.cells {
            if x >= cell.x && x < cell.x + cell.w {
                if close_shown(cell, active) && close_area(cell).contains(x, y) {
                    return Some(Part::Close(cell.tab));
                }
                if sound_area(cell, &tabs[cell.tab], active).is_some_and(|a| a.contains(x, y)) {
                    return Some(Part::Mute(cell.tab));
                }
                return Some(Part::Body(cell.tab));
            }
        }
        if self.layout.arrow.is_some_and(|a| x >= a && x < a + ARROW_W) {
            return Some(Part::Arrow);
        }
        (x >= self.layout.new && x < self.layout.new + NEW_W && tabs.len() < MAX_TABS).then_some(Part::New)
    }

    fn moving(&self, tab: usize) -> bool {
        matches!(self.press, Some(Press { part: Part::Body(i), dragging: true, .. }) if i == tab)
    }

    /// Where a dragged tab would go: the index it is put before, among the tabs as they are.
    fn drop_before(&self, x: i32) -> usize {
        for cell in &self.layout.cells {
            if x < cell.x + cell.w / 2 {
                return cell.tab;
            }
        }
        self.layout.cells.last().map_or(0, |c| c.tab + 1)
    }

    /// Lay the tabs out and take the pointer of this frame. Call it once a frame, before `draw`; an app that
    /// changes its list on the event lays out again in the next frame.
    pub fn update(&mut self, input: Input, tabs: &[Tab], active: usize, window_w: i32) -> Event {
        let tabs = &tabs[..tabs.len().min(MAX_TABS)];
        self.pointer = (input.x, input.y);
        self.layout = layout(tabs.len(), active, window_w, self.held);
        let at = self.part_at(input.x, input.y, tabs, active);
        let mut event = Event::None;
        if input.pressed {
            self.press = at.map(|part| {
                let grab = match part {
                    Part::Body(i) => self.layout.cells.iter().find(|c| c.tab == i).map_or(0, |c| input.x - c.x),
                    _ => 0,
                };
                Press { part, x: input.x, grab, dragging: false }
            });
            if let Some(Part::Body(i)) = at {
                if i != active {
                    event = Event::Select(i);
                }
            }
        } else if input.right_pressed {
            if let Some(Part::Body(i) | Part::Close(i) | Part::Mute(i)) = at {
                event = Event::Menu { tab: i, x: input.x, y: BAR_H };
            }
        }
        if let Some(press) = &mut self.press {
            if matches!(press.part, Part::Body(_)) && input.down && (input.x - press.x).abs() > DRAG_PX {
                press.dragging = true;
            }
        }
        if input.released {
            if let Some(press) = self.press.take() {
                match press.part {
                    Part::Body(from) if press.dragging && from < tabs.len() => {
                        let before = self.drop_before(input.x);
                        let to = if before > from { before - 1 } else { before };
                        if to != from {
                            event = Event::Move { from, to };
                        }
                    }
                    part if at == Some(part) => match part {
                        Part::Close(i) => {
                            let width = |active_one: bool| self.layout.cells.iter().find(|c| (c.tab == active) == active_one).map(|c| c.w);
                            let front = width(true).map_or(TAB_W, |w| w + SEP);
                            let tab = width(false).map_or(front, |w| w + SEP);
                            self.held = Some(Held { tab, active: front, used: self.layout.used });
                            event = Event::Close(i);
                        }
                        Part::Mute(i) => event = Event::Mute(i),
                        Part::New => event = Event::New,
                        Part::Arrow => event = Event::List { x: self.layout.arrow.unwrap_or(STRIP_X), y: BAR_H },
                        Part::Body(_) => {}
                    },
                    _ => {}
                }
            }
        } else if !input.down && !input.pressed {
            self.press = None;
        }
        let outside = !(0..BAR_H).contains(&input.y) || input.x < STRIP_X || input.x >= STRIP_X + self.layout.used;
        if outside && self.press.is_none() && self.held.take().is_some() {
            self.layout = layout(tabs.len(), active, window_w, None);
        }
        event
    }

    /// Draw the strip as `update` laid it out. `front`: the window has the focus. `own`, for an app whose tabs
    /// have a shape of their own, draws each tab instead of the usual drawing; sizes, moving, closing, the list
    /// and events stay as they are, and the hit area stays the tab's rectangle.
    pub fn draw<P: Paint>(&self, p: &mut P, tabs: &[Tab], active: usize, front: bool, colors: Colors, mut own: Option<&mut dyn FnMut(&mut P, &Look)>) {
        let tabs = &tabs[..tabs.len().min(MAX_TABS)];
        let used = self.layout.used;
        p.fill(Area { x: STRIP_X, y: 0, w: used, h: BAR_H - SEP }, colors.bar);
        p.fill(Area { x: STRIP_X, y: BAR_H - SEP, w: used, h: SEP }, colors.line);
        p.fill(Area { x: STRIP_X, y: 0, w: SEP, h: BAR_H - SEP }, colors.line);
        let (mx, my) = self.pointer;
        let at = self.part_at(mx, my, tabs, active);
        let pressed = self.press.map(|s| s.part);
        for cell in &self.layout.cells {
            let Some(tab) = tabs.get(cell.tab) else { break };
            let is_active = cell.tab == active;
            let hover = matches!(at, Some(Part::Body(i) | Part::Close(i) | Part::Mute(i)) if i == cell.tab);
            let held = pressed == Some(Part::Body(cell.tab));
            let area = Area { x: cell.x, y: 0, w: cell.w, h: if is_active { BAR_H } else { BAR_H - SEP } };
            let look = Look { area, active: is_active, hover, pressed: held, front, title: tab.title, picture: tab.picture, colors };
            match own.as_mut() {
                Some(draw) => draw(p, &look),
                None => {
                    self.draw_tab(p, cell, tab, &look, at, active);
                    p.fill(Area { x: cell.x + cell.w, y: 0, w: SEP, h: BAR_H - SEP }, colors.line);
                }
            }
        }
        // `quiet`: dim like the titles of the other tabs until the pointer is over it
        let button = |p: &mut P, x: i32, w: i32, part: Part, icon: &str, enabled: bool, quiet: bool| {
            let hover = at == Some(part);
            if hover {
                let color = if pressed == Some(part) { colors.line } else { colors.hover };
                p.fill(Area { x, y: 1, w, h: BAR_H - SEP - 1 }, color);
            }
            let strong = enabled && (!quiet || front && hover);
            p.icon(icon, x + (w - PICTURE) / 2, MIDDLE - PICTURE / 2, if strong { colors.text } else { colors.dim });
        };
        if let Some(x) = self.layout.arrow {
            if self.list_open {
                p.fill(Area { x, y: 0, w: ARROW_W, h: BAR_H - SEP }, colors.accent_fill);
                p.icon("down", x + (ARROW_W - PICTURE) / 2, MIDDLE - PICTURE / 2, colors.on_accent);
            } else {
                button(p, x, ARROW_W, Part::Arrow, "down", true, false);
            }
            p.fill(Area { x: x + ARROW_W, y: 0, w: SEP, h: BAR_H - SEP }, colors.line);
        }
        if self.layout.new + NEW_W <= STRIP_X + used {
            button(p, self.layout.new, NEW_W, Part::New, "plus", tabs.len() < MAX_TABS, true);
        }
        self.draw_drag(p, tabs, active, front, colors, own);
    }

    fn draw_tab<P: Paint>(&self, p: &mut P, cell: &Cell, tab: &Tab, look: &Look, at: Option<Part>, active: usize) {
        let c = look.colors;
        let down = self.press.map(|s| s.part);
        if look.active {
            p.fill(look.area, c.window);
            let top = if self.bare { 0 } else { FRAME };
            p.fill(Area { x: cell.x, y: top, w: cell.w, h: MARK }, if look.front { c.accent } else { c.line });
        } else if look.pressed {
            p.fill(look.area, c.line);
        } else if look.hover && !self.moving(cell.tab) {
            p.fill(look.area, c.hover);
        }
        let ink = if look.front && (look.active || look.hover) { c.text } else { c.dim };
        let mut x = cell.x + PAD;
        let picture_y = MIDDLE - PICTURE / 2;
        if tab.loading {
            p.icon("clock", x, picture_y, ink);
        } else {
            match tab.picture {
                Picture::Icon(name) => p.icon(name, x, picture_y, ink),
                Picture::Pixels(px) => p.pixels(x, picture_y, PICTURE, px),
                Picture::None => {}
            }
        }
        if tab.loading || tab.picture != Picture::None {
            x += PICTURE + PICTURE_GAP;
        }
        let close = close_shown(cell, active);
        let sound = sound_area(cell, tab, active);
        let right = sound.map_or(if close { close_area(cell).x } else { cell.x + cell.w - END_PAD }, |a| a.x);
        let title = fitted(p, tab.title, look.active, right - x, pitch(cell) >= TAB_ACTIVE_MIN_W);
        p.text(x, MIDDLE, &title, look.active, ink);
        if let Some(a) = sound {
            p.icon(sound_icon(tab.sound), a.x + (a.w - PICTURE) / 2, picture_y, ink);
        }
        if close {
            let a = close_area(cell);
            if at == Some(Part::Close(cell.tab)) {
                p.fill(a, if down == at { c.dim } else { c.line });
            }
            let color = if at == Some(Part::Close(cell.tab)) && down == at { c.window } else { ink };
            p.small_icon("close", a.x + 3, a.y + 3, color);
        }
    }

    /// The tab being moved follows the pointer: the tab itself in the hover color with a line around it, over
    /// whatever is under it. A line in the accent marks its new place.
    fn draw_drag<P: Paint>(&self, p: &mut P, tabs: &[Tab], active: usize, front: bool, colors: Colors, own: Option<&mut dyn FnMut(&mut P, &Look)>) {
        let Some(Press { part: Part::Body(from), grab, dragging: true, .. }) = self.press else { return };
        let Some(tab) = tabs.get(from) else { return };
        let w = self.layout.cells.iter().find(|c| c.tab == from).map_or(TAB_MIN_W, |c| c.w);
        let x = (self.pointer.0 - grab).clamp(STRIP_X, (STRIP_X + self.layout.used - w).max(STRIP_X));
        let area = Area { x, y: 1, w, h: BAR_H - 2 };
        p.fill(area, colors.line);
        let inner = Area { x: x + 1, y: 2, w: w - 2, h: BAR_H - 4 };
        p.fill(inner, colors.hover);
        // drawn as a tab under the pointer, so that its title and marks are in the full text color
        let look = Look { area: inner, active: false, hover: true, pressed: false, front, title: tab.title, picture: tab.picture, colors };
        match own {
            Some(draw) => draw(p, &look),
            None => self.draw_tab(p, &Cell { tab: from, x, w }, tab, &Look { area, ..look }, None, active),
        }
        let before = self.drop_before(self.pointer.0);
        let line_x = self.layout.cells.iter().find(|c| c.tab == before).map(|c| c.x - SEP);
        if let Some(line_x) = line_x.or_else(|| self.layout.cells.last().map(|c| c.x + c.w)) {
            p.fill(Area { x: line_x, y: 0, w: MARK, h: BAR_H }, colors.accent);
        }
    }
}

/// The 12 pixel icon of a tab's sound: the speakers of the top bar's sound block.
pub fn sound_icon(sound: Sound) -> &'static str {
    if sound == Sound::Muted { "spkmute" } else { "spk2" }
}

/// `text`, cut if it is wider than `width`, and then ended with an ellipsis if `dots`.
fn fitted<P: Paint>(p: &P, text: &str, bold: bool, width: i32, dots: bool) -> String {
    if p.text_width(text, bold) <= width {
        return String::from(text);
    }
    let room = width - if dots { p.text_width("\u{2026}", bold) } else { 0 };
    let mut out = String::new();
    if room < 0 {
        return out;
    }
    for c in text.chars() {
        out.push(c);
        if p.text_width(&out, bold) > room {
            out.pop();
            break;
        }
    }
    if dots {
        out.push('\u{2026}');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn tabs(n: usize) -> Vec<Tab<'static>> {
        vec![Tab::new("Weather"); n]
    }

    fn widths(l: &Layout) -> Vec<i32> {
        l.cells.iter().map(|c| c.w).collect()
    }

    fn click(s: &mut Strip, x: i32, y: i32, list: &[Tab], active: usize, w: i32) -> (Event, Event) {
        let down = s.update(Input { x, y, down: true, pressed: true, ..Input::default() }, list, active, w);
        let up = s.update(Input { x, y, released: true, ..Input::default() }, list, active, w);
        (down, up)
    }

    #[test]
    fn widths_shrink_together_then_the_arrow() {
        assert_eq!(widths(&layout(3, 0, 720, None)), [159, 159, 159]);
        let l = layout(5, 0, 720, None);
        assert!(l.cells.iter().all(|c| c.w == l.cells[0].w && c.w < 159 && c.w >= 95));
        let l = layout(7, 2, 720, None);
        assert_eq!(l.cells[2].w, 95);
        assert!(l.cells[0].w >= 63 && l.cells[0].w < 95 && l.arrow.is_none());
        let l = layout(20, 10, 720, None);
        assert!(l.arrow.is_some() && l.cells.len() < 20 && l.cells.iter().any(|c| c.tab == 10));
        assert!(l.cells.iter().all(|c| c.w >= 63));
        for w in [120, 200, 320, 720, 1920] {
            for n in 0..=MAX_TABS {
                for active in [0, n / 2, n.saturating_sub(1)] {
                    let l = layout(n, active, w, None);
                    assert!(l.used <= (w - STRIP_X - FREE_END).max(0), "{n} tabs in {w}");
                    assert!(l.cells.iter().all(|c| c.w >= 0 && c.x + c.w <= STRIP_X + l.used.max(0)) || w < 320, "{n} tabs in {w}");
                }
            }
        }
    }

    #[test]
    fn no_speaker_on_the_active_tab_at_its_smallest() {
        let mut tab = Tab::new("Weather");
        tab.sound = Sound::Playing;
        let cell = |tab, w| Cell { tab, x: 0, w };
        assert!(sound_area(&cell(0, 95), &tab, 0).is_none());
        assert!(sound_area(&cell(0, 96), &tab, 0).is_some());
        assert!(sound_area(&cell(1, 95), &tab, 0).is_some());
        assert!(sound_area(&cell(1, 63), &tab, 0).is_none());
        assert!(sound_area(&cell(1, 64), &tab, 0).is_some());
    }

    #[test]
    fn select_close_and_new() {
        let list = tabs(3);
        let mut s = Strip::new();
        s.update(Input { x: -1, y: -1, ..Input::default() }, &list, 0, 720);
        let second = s.layout().cells[1];
        assert_eq!(click(&mut s, second.x + 20, MIDDLE, &list, 0, 720), (Event::Select(1), Event::None));
        let close = close_area(&second);
        assert_eq!(click(&mut s, close.x + 8, close.y + 8, &list, 0, 720).1, Event::Close(1));
        let new = s.layout().new;
        assert_eq!(click(&mut s, new + 4, MIDDLE, &list, 0, 720).1, Event::New);
        // nothing below the bar or in the system's part
        assert_eq!(click(&mut s, second.x + 20, BAR_H, &list, 0, 720), (Event::None, Event::None));
        assert_eq!(click(&mut s, STRIP_X - 1, MIDDLE, &list, 0, 720), (Event::None, Event::None));
    }

    #[test]
    fn widths_stay_after_closing_until_the_pointer_leaves() {
        let mut list = tabs(7);
        let mut s = Strip::new();
        s.update(Input { x: -1, y: -1, ..Input::default() }, &list, 0, 720);
        let before = s.layout().clone();
        let close = close_area(&before.cells[0]);
        assert_eq!(click(&mut s, close.x + 8, close.y + 8, &list, 0, 720).1, Event::Close(0));
        list.pop();
        s.update(Input { x: close.x + 8, y: close.y + 8, ..Input::default() }, &list, 0, 720);
        assert_eq!(s.layout().cells[1].w, before.cells[1].w);
        assert_eq!(s.strip_width(), before.used);
        s.update(Input { x: -1, y: -1, ..Input::default() }, &list, 0, 720);
        assert!(s.layout().cells[1].w > before.cells[1].w);
    }

    #[test]
    fn a_drag_moves_a_tab() {
        let list = tabs(3);
        let mut s = Strip::new();
        s.update(Input { x: -1, y: -1, ..Input::default() }, &list, 0, 720);
        let cells = s.layout().cells.clone();
        let at = cells[0].x + 20;
        s.update(Input { x: at, y: MIDDLE, down: true, pressed: true, ..Input::default() }, &list, 0, 720);
        let end = cells[2].x + cells[2].w - 4;
        s.update(Input { x: end, y: MIDDLE, down: true, ..Input::default() }, &list, 0, 720);
        let up = s.update(Input { x: end, y: MIDDLE, released: true, ..Input::default() }, &list, 0, 720);
        assert_eq!(up, Event::Move { from: 0, to: 2 });
        // 6 pixels are not a drag
        s.update(Input { x: at, y: MIDDLE, down: true, pressed: true, ..Input::default() }, &list, 0, 720);
        s.update(Input { x: at + DRAG_PX, y: MIDDLE, down: true, ..Input::default() }, &list, 0, 720);
        let up = s.update(Input { x: at + DRAG_PX, y: MIDDLE, released: true, ..Input::default() }, &list, 0, 720);
        assert_eq!(up, Event::None);
    }
}
