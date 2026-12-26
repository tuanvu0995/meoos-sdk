//! Flex and grid layout: the closure is run once for every cell, with the layout cursor in that cell and
//! `width_available` and `height_available` being the cell's size. What does not fit a cell is cut off.
//! The vertical gap is the one between widgets, the horizontal one the one of a row.

use super::{Rect, Ui, FILL};
use crate::layoutmodel::{self, Size};
use crate::theme::ROW_GAP;

impl Ui {
    /// Cells side by side over the available width, `height` pixels tall (or `FILL`).
    pub fn flex_row(&mut self, height: i32, sizes: &[Size], mut f: impl FnMut(&mut Ui, usize)) {
        let w = self.width_available();
        let h = if height == FILL { self.height_available() } else { height };
        let r = self.place(w, h);
        for (i, (x, w)) in layoutmodel::tracks(r.w, ROW_GAP, sizes).into_iter().enumerate() {
            self.cell(Rect { x: r.x + x, y: r.y, w, h: r.h }, |ui| f(ui, i));
        }
    }

    /// Cells one under the other over the available width; `height` (or `FILL`) is shared among them.
    pub fn flex_column(&mut self, height: i32, sizes: &[Size], mut f: impl FnMut(&mut Ui, usize)) {
        let w = self.width_available();
        let h = if height == FILL { self.height_available() } else { height };
        let r = self.place(w, h);
        for (i, (y, h)) in layoutmodel::tracks(r.h, self.gap, sizes).into_iter().enumerate() {
            self.cell(Rect { x: r.x, y: r.y + y, w: r.w, h }, |ui| f(ui, i));
        }
    }

    /// `count` cells in rows of `columns`, every row `row_h` pixels tall, filled left to right.
    pub fn grid(&mut self, columns: &[Size], row_h: i32, count: usize, mut f: impl FnMut(&mut Ui, usize)) {
        if columns.is_empty() || count == 0 {
            return;
        }
        let w = self.width_available();
        let gap = self.gap;
        let rows = ((count - 1) / columns.len() + 1) as i32;
        let r = self.place(w, rows * row_h + (rows - 1) * gap);
        let tracks = layoutmodel::tracks(r.w, ROW_GAP, columns);
        for i in 0..count {
            let (x, w) = tracks[i % columns.len()];
            let y = r.y + (i / columns.len()) as i32 * (row_h + gap);
            self.cell(Rect { x: r.x + x, y, w, h: row_h }, |ui| f(ui, i));
        }
    }

    /// A grid of equal columns, as many of at least `min_w` pixels as fit.
    pub fn grid_auto(&mut self, min_w: i32, row_h: i32, count: usize, f: impl FnMut(&mut Ui, usize)) {
        let n = layoutmodel::columns_of(self.width_available(), min_w, ROW_GAP);
        let columns = alloc::vec![Size::Fr(1); n];
        self.grid(&columns, row_h, count, f);
    }

    /// Run `f` with the layout and the clip of one cell.
    pub(super) fn cell(&mut self, r: Rect, f: impl FnOnce(&mut Ui)) {
        let layout = (self.cx, self.cy, self.x0, self.x1, self.reserve, self.row.take());
        self.cx = r.x;
        self.cy = r.y;
        self.x0 = r.x;
        self.x1 = r.x + r.w;
        self.reserve = (self.h - self.pad_b - (r.y + r.h)).max(0);
        let saved = self.clip_enter(&r);
        f(self);
        self.clip_leave(saved);
        (self.cx, self.cy, self.x0, self.x1, self.reserve, self.row) = layout;
    }
}
