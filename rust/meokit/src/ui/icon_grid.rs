//! `Ui::icon_grid`: items as tiles with their names under them, flowing left to right (or at positions the
//! caller chose), with selection, a rubber band, the keyboard and renaming in place. It knows nothing about
//! files: the caller gives names, icons and what is faded, and gets the events of a table. The layout itself
//! is pure arithmetic in `crate::grid_layout`.

use super::*;
use crate::dragmodel;
use crate::grid_layout::{label_lines, Area, GridSize, Layout, CELL_PAD_Y, MARGIN, NAME_GAP, NAME_LINE};

/// Width of the name field while an item is renamed.
const RENAME_W: i32 = 72;
/// Space between the name field's border and the name.
const RENAME_PAD: i32 = 4;
/// Space beside a name on its plate.
const PLATE_PAD: i32 = 4;
/// How far a rubber band dragged past the edge scrolls in one frame.
const BAND_SCROLL: i32 = 12;

/// One item of a grid.
pub struct GridItem<'a> {
    pub name: &'a str,
    pub icon: Icon,
    /// Drawn at 55 % (hidden or cut).
    pub dim: bool,
}

/// How a grid looks and what it shows besides its items.
pub struct GridOptions<'a> {
    pub size: GridSize,
    /// Where each cell stands, from the grid's top left corner; `None` lets the cells flow.
    pub positions: Option<&'a [(i32, i32)]>,
    /// Fill the grid's area with the window background. A desktop draws its own.
    pub background: bool,
    /// The item being renamed and its new name.
    pub rename: Option<(usize, &'a mut String)>,
    /// A dim line centred in the area when there are no items.
    pub empty: Option<&'a str>,
    /// Names stand on a small plate, to be readable on a picture (a desktop).
    pub plates: bool,
    /// The item a drag would drop onto.
    pub drop_target: Option<usize>,
    /// Draw a picture of its own in an item's tile square, over the given color; false leaves the colored
    /// tile. Called for the items that are on screen, in the order they are drawn.
    pub picture: Option<&'a mut dyn FnMut(&mut Surface, usize, Rect, Color) -> bool>,
    /// The items whose tile carries the mark of a shortcut: an arrow on a small square in its corner.
    pub badges: &'a [bool],
}

impl<'a> GridOptions<'a> {
    pub fn new(size: GridSize) -> GridOptions<'a> {
        GridOptions { size, positions: None, background: true, rename: None, empty: None, plates: false, drop_target: None, picture: None, badges: &[] }
    }
}

/// What happened in a grid. `event` is that of a table (`Header` never happens).
pub struct GridResponse {
    pub event: TableEvent,
    /// Enter was pressed in the name field.
    pub renamed: bool,
}

/// The rubber band being drawn: the grid, where it started (content coordinates) and what was selected then.
pub(super) struct Band {
    id: u32,
    x: i32,
    y: i32,
    base: Vec<usize>,
}

/// The shortcut mark at a tile's lower left corner: an arrow up and to the right on a square of the window's
/// colour.
fn badge(s: &mut Surface, tile: Rect) {
    let side = tile.w * 3 / 8;
    let (x, y) = (tile.x, tile.y + tile.h - side);
    s.rrect(x, y, side, side, RADIUS / 2, bg());
    let (lo, hi) = (side / 4, side - 1 - side / 4);
    let ink = fg();
    s.line(x + lo, y + hi, x + hi, y + lo, 1, ink);
    s.line(x + hi - side / 3, y + lo, x + hi, y + lo, 1, ink);
    s.line(x + hi, y + lo, x + hi, y + lo + side / 3, 1, ink);
}

impl Ui {
    /// A grid of items filling `height` pixels (or `FILL`) of the column. See the module documentation.
    pub fn icon_grid(&mut self, items: &[GridItem], sel: &mut Selection, opts: GridOptions, height: i32) -> GridResponse {
        let GridOptions { size, positions, background, mut rename, empty, plates, drop_target, mut picture, badges } = opts;
        sel.truncate(items.len());
        let w = self.width_available();
        let h = if height == FILL { self.height_available().max(size.cell_h(2)) } else { height };
        let renaming = rename.as_ref().map(|r| r.0);
        let heights: Vec<i32> = items
            .iter()
            .enumerate()
            .map(|(i, it)| if renaming == Some(i) { size.cell_h(1) + CTRL_H - NAME_LINE } else { size.cell_h(size.lines(it.name)) })
            .collect();
        let lay = |width: i32| match positions {
            Some(p) => Layout::placed(size, p, &heights),
            None => Layout::flow(size, width, &heights),
        };
        let mut layout = lay(w);
        if layout.height > h {
            layout = lay(w - SCROLL_W); // the scroll bar takes room, so the columns may be fewer
        }
        let mut event = TableEvent::None;
        let mut renamed = false;
        let role = self.dnd.role();
        self.scroll_view(h, layout.height, NAME_LINE, |ui, view| {
        let id = view.id;
        let keyboard_ring = ui.focusable(id);
        if ui.autofocus && renaming.is_none() {
            ui.focus = id;
            ui.autofocus = false;
        }
        let step = ui.drag_scroll(role, view.rect, layout.height - view.rect.h, BAND_SCROLL);
        view.scroll_to(view.offset + step);
        if let Some(i) = ui.follow_arm(id) {
            sel.set(i);
            event = TableEvent::Select(i);
        }
        let (mx, my) = ui.mouse;
        let hover = ui.hovered(&view.rect);
        let (cx, cy) = (mx - view.rect.x, view.content_y(my));
        let mut reveal = core::mem::take(&mut ui.reveal);

        // ---- the pointer ----
        let in_field = renaming.and_then(|i| layout.cells.get(i)).is_some_and(|c| c.contains(cx, cy));
        ui.row_middle = None;
        if let Some(down) = ui.middle_click.filter(|_| hover && !in_field) {
            let item_at = |x: i32, y: i32| layout.at(x - view.rect.x, view.content_y(y));
            ui.row_middle = item_at(mx, my).filter(|&i| item_at(down.0, down.1) == Some(i) && view.rect.contains(down.0, down.1));
        }
        if hover && (ui.pressed || ui.right_pressed) && !in_field {
            ui.take_pointer(id);
            let hit = layout.at(cx, cy);
            if ui.right_pressed {
                // a right click keeps a multi-selection it lands on, otherwise selects the item
                match hit {
                    Some(i) if !sel.is_selected(i) => sel.set(i),
                    None => sel.clear(),
                    _ => {}
                }
                event = TableEvent::Menu(hit);
            } else {
                match hit {
                    Some(i) if ui.press_mods & MOD_CTRL != 0 => sel.toggle(i),
                    Some(i) if ui.press_mods & MOD_SHIFT != 0 => sel.extend_to(i),
                    Some(i) if role.source && dragmodel::keeps_selection(sel.is_selected(i), sel.count()) => {}
                    Some(i) => sel.set(i),
                    None => {
                        let base = if ui.press_mods & MOD_CTRL != 0 { sel.indices() } else { Vec::new() };
                        if base.is_empty() {
                            sel.clear();
                        }
                        ui.band = Some(Band { id, x: cx, y: cy, base });
                    }
                }
                if let Some(i) = hit.filter(|&i| role.source && sel.is_selected(i)) {
                    ui.arm_drag(id, i, ui.press_mods & (MOD_CTRL | MOD_SHIFT) == 0 && sel.count() > 1);
                }
                event = match hit {
                    Some(i) if ui.double && sel.count() == 1 => TableEvent::Open(i),
                    _ => TableEvent::Select(hit.unwrap_or(0)),
                };
            }
        }
        let mut band_area = None;
        match ui.band.as_ref() {
            Some(b) if b.id == id && ui.mouse_down => {
                // past the top or bottom edge the grid scrolls and the band goes with it
                let step = if my < view.rect.y { -BAND_SCROLL } else if my >= view.rect.y + view.rect.h { BAND_SCROLL } else { 0 };
                view.scroll_to(view.offset + step);
                let area = Area::between(b.x, b.y, cx, view.content_y(my));
                let mut marked = b.base.clone();
                marked.extend(layout.touched(&area));
                sel.clear();
                for &i in &marked {
                    sel.add(i);
                }
                sel.cursor = marked.last().copied();
                sel.anchor = marked.first().copied();
                band_area = Some(area);
                event = TableEvent::Select(sel.cursor.unwrap_or(0));
                if step != 0 {
                    ui.request_frame();
                }
            }
            Some(b) if b.id == id => ui.band = None,
            _ => {}
        }

        // ---- the keyboard ----
        let focused = ui.focus == id;
        if focused && renaming.is_none() && event == TableEvent::None {
            if let Some(k) = ui.widget_key() {
                let n = items.len();
                let cur = sel.cursor.filter(|&c| c < n);
                let plain = k.mods & (MOD_CTRL | MOD_ALT) == 0;
                let arrow = matches!(k.code, key::LEFT | key::RIGHT | key::UP | key::DOWN | key::HOME | key::END | key::PGUP | key::PGDN);
                if plain && arrow && n > 0 {
                    let to = match (k.code, cur) {
                        (key::HOME, _) => 0,
                        (key::END, _) => n - 1,
                        (_, None) => 0,
                        // cells at chosen places are not in reading order: go by where they stand
                        (key::LEFT, Some(c)) if positions.is_some() => layout.horizontal(c, false).unwrap_or(c),
                        (key::RIGHT, Some(c)) if positions.is_some() => layout.horizontal(c, true).unwrap_or(c),
                        (key::LEFT, Some(c)) => c.saturating_sub(1),
                        (key::RIGHT, Some(c)) => (c + 1).min(n - 1),
                        (key::UP, Some(c)) => layout.vertical(c, false).unwrap_or(c),
                        (key::DOWN, Some(c)) => layout.vertical(c, true).unwrap_or(c),
                        (code, Some(c)) => layout.page(c, code == key::PGDN, view.rect.h).unwrap_or(c),
                    };
                    if k.mods & MOD_SHIFT != 0 {
                        sel.extend_to(to);
                    } else {
                        sel.set(to);
                    }
                    reveal = true;
                    event = TableEvent::Select(to);
                } else if k.code == key::ENTER && plain && cur.is_some() {
                    event = TableEvent::Open(cur.unwrap_or(0));
                } else if k.mods & MOD_CTRL != 0 && k.code == 'a' as u32 {
                    sel.select_all(n);
                    event = TableEvent::Select(sel.cursor.unwrap_or(0));
                } else {
                    event = TableEvent::Key(k);
                }
            } else if let Some(c) = ui.ch.and_then(char::from_u32) {
                event = TableEvent::Char(c); // Space too: the caller may open a preview with it
            }
        }
        if reveal {
            if let Some(c) = sel.cursor.and_then(|i| layout.cells.get(i)) {
                view.reveal(c.y - MARGIN, c.h + 2 * MARGIN);
            }
        }

        if let Some(to) = ui.scroll_to.take() {
            view.scroll_to(to);
        }

        // ---- draw ----
        let r = view.rect;
        ui.list_scroll = view.offset;
        let offset = view.offset;
        let lit = ui.dnd.zone(role.zone, r, |x, y| {
            let i = layout.at(x - r.x, y - r.y + offset)?;
            let c = &layout.cells[i];
            Some((i, Rect { x: r.x + c.x, y: r.y + c.y - offset, w: c.w, h: c.h }))
        });
        if background {
            ui.surf.fill(r.x, r.y, r.w, r.h, bg());
        }
        if let (true, Some(text)) = (items.is_empty(), empty) {
            let tx = r.x + (r.w - text_width(Font::Body, text)) / 2;
            ui.surf.text(Font::Body, tx, r.y + (r.h - font_height(Font::Body)) / 2, text, text2());
        }
        let active = ui.focused;
        let mut field = None;
        for (i, (item, c)) in items.iter().zip(&layout.cells).enumerate() {
            if !view.is_visible(c.y, c.h) {
                continue;
            }
            let (x, y) = (r.x + c.x, view.screen_y(c.y));
            let hot = hover && band_area.is_none() && c.contains(cx, cy);
            let target = drop_target == Some(i) || lit == Some(i);
            // no selection fill while the item is dragged away or is itself the target of a drop
            let lifted = item.dim && ui.dnd.lifting();
            let is_sel = sel.is_selected(i) && renaming != Some(i) && !target && !lifted;
            let on_sel = is_sel && active;
            let under = if on_sel {
                accent()
            } else if is_sel {
                line()
            } else if hot || target {
                hover_bg()
            } else {
                bg()
            };
            if is_sel || hot || target {
                ui.surf.fill(x, y, c.w, c.h, under);
            }
            if target {
                ui.surf.border(x, y, c.w, c.h, RADIUS_NONE, BORDER, accent_line());
            }
            let tile = Rect { x: x + (c.w - size.tile()) / 2, y: y + CELL_PAD_Y, w: size.tile(), h: size.tile() };
            let drawn = picture.as_mut().is_some_and(|p| p(&mut ui.surf, i, tile, under));
            if !drawn {
                if let Some(name) = art_name(item.icon) {
                    crate::appicon::draw_system(&mut ui.surf, tile.x, tile.y, tile.w, name);
                } else if let Some(color) = tile_color(item.icon) {
                    let inset = (size.tile() - size.glyph()) / 2;
                    ui.surf.rrect(tile.x, tile.y, tile.w, tile.h, RADIUS, color);
                    ui.surf.icon(size.glyph(), icon_name(item.icon), tile.x + inset, tile.y + inset, on_accent());
                }
            }
            if badges.get(i) == Some(&true) {
                badge(&mut ui.surf, tile);
            }
            if item.dim {
                ui.fade(tile.x, tile.y, tile.w, tile.h, under);
            }
            let ink = if on_sel { on_accent() } else { fg() };
            let ink = if item.dim { mix(ink, under, FADED_ALPHA) } else { ink };
            let ty = tile.y + tile.h + NAME_GAP;
            if renaming == Some(i) {
                field = Some(Rect { x: x + (c.w - RENAME_W) / 2, y: ty, w: RENAME_W, h: CTRL_H });
            } else {
                let (first, second) = label_lines(item.name, size.chars());
                if plates && !is_sel && !hot {
                    let widest = second.as_deref().map_or(0, |s| text_width(Font::Small, s)).max(text_width(Font::Small, &first));
                    let lines = 1 + second.is_some() as i32;
                    let w = (widest + 2 * PLATE_PAD).min(c.w);
                    ui.surf.rrect(x + (c.w - w) / 2, ty, w, lines * NAME_LINE, RADIUS, bg());
                }
                for (k, text) in core::iter::once(first).chain(second).enumerate() {
                    let tx = x + (c.w - text_width(Font::Small, &text)) / 2;
                    let line_y = ty + k as i32 * NAME_LINE + (NAME_LINE - font_height(Font::Small)) / 2;
                    ui.surf.text(Font::Small, tx, line_y, &text, ink);
                }
            }
            if focused && ui.focused && keyboard_ring && sel.cursor == Some(i) && renaming.is_none() && !(item.dim && ui.dnd.lifting()) {
                // at the cell's edge, in the text color of what it stands on
                ui.surf.border(x, y, c.w, c.h, RADIUS_NONE, FOCUS_RING, if on_sel { on_accent() } else { accent_line() });
            }
        }
        if let Some(a) = band_area {
            // the accent line with a line of the window's colour inside it, seen over selected items too
            let (x, y) = (r.x + a.x, view.screen_y(a.y));
            ui.surf.border(x, y, a.w, a.h, RADIUS_NONE, BORDER, accent_line());
            if a.w > 2 * BORDER && a.h > 2 * BORDER {
                ui.surf.border(x + BORDER, y + BORDER, a.w - 2 * BORDER, a.h - 2 * BORDER, RADIUS_NONE, BORDER, bg());
            }
        }

        // ---- the name field, over the cell ----
        match (field, rename.as_mut()) {
            (Some(at), Some((i, name))) => {
                let first = ui.renaming != Some((id, *i));
                if first {
                    ui.renaming = Some((id, *i));
                    ui.autofocus = true;
                }
                let field_id = ui.next_id;
                renamed = ui.text_input_padded(at, name, true, false, RENAME_PAD).1;
                if first {
                    // the part before the extension is selected: typing replaces the name, not the kind
                    let stem = name.rfind('.').filter(|&p| p > 0).unwrap_or(name.len());
                    let st = ui.state(field_id);
                    st.cur = Cursor::at(stem);
                    st.cur.anchor = Some(0);
                    // show the name from its start: the field scrolls only as far as the caret needs
                    st.sx = 0;
                    ui.request_frame();
                }
            }
            (_, None) => ui.renaming = None,
            _ => {}
        }
        });
        GridResponse { event, renamed }
    }
}
