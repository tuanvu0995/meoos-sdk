//! Selectable rows that stand apart, for a window that draws its table to a design of its own: the toolkit keeps
//! the selection, the pointer, the keys and the focus, the app paints the cells.

use super::{key, Rect, Ui};
use crate::gfx::Surface;
use crate::theme::{self, PANEL_GAP, RADIUS_NONE, TABLE_ROW_H};

impl Ui {
    /// `count` rows of table height, each `PANEL_GAP` below what is above it and `inset` from both sides. `paint`
    /// draws one row's cells; its last argument says that the row is filled with the accent. A click selects, and
    /// Up, Down, Home and End move while the rows have the focus. One Tab stop. True when the selection changed.
    /// Call it where the layout has no gap between widgets (after `edge_to_edge`).
    pub fn spaced_rows(&mut self, count: usize, selected: &mut Option<usize>, inset: i32, mut paint: impl FnMut(&mut Surface, usize, Rect, bool)) -> bool {
        let stop = self.id();
        let mut changed = false;
        if self.focusable(stop) && count > 0 {
            let at = selected.map(|s| s as i32).unwrap_or(-1);
            let to = self.widget_key().and_then(|k| match k.code {
                key::DOWN => Some(at + 1),
                key::UP => Some(at - 1),
                key::HOME => Some(0),
                key::END => Some(count as i32 - 1),
                _ => None,
            });
            if let Some(to) = to {
                *selected = Some(to.clamp(0, count as i32 - 1) as usize);
                changed = true;
            }
        }
        let width = self.width_available();
        for i in 0..count {
            self.spacer(PANEL_GAP);
            let line = self.place(width, TABLE_ROW_H);
            let r = Rect { x: line.x + inset, y: line.y, w: line.w - 2 * inset, h: line.h };
            let id = self.id();
            let (hover, _, clicked) = self.press_area(id, &r, true);
            if clicked {
                self.focus = stop;
                changed |= *selected != Some(i);
                *selected = Some(i);
            }
            let chosen = *selected == Some(i);
            let accent = chosen && self.focused;
            if chosen {
                self.surf.fill(r.x, r.y, r.w, r.h, if accent { theme::accent() } else { theme::line() });
            } else if hover {
                self.surf.fill(r.x, r.y, r.w, r.h, theme::hover_bg());
            }
            paint(&mut self.surf, i, r, accent);
            if chosen && self.focus == stop {
                self.focus_ring(&r, RADIUS_NONE, accent);
            }
        }
        changed
    }
}
