//! The layout of an icon grid as pure arithmetic (host test: tools/test_grid_layout.rs): sizes, the rule that
//! fits a name on two lines, where the cells stand, what is under a point and where an arrow key goes.

use alloc::string::String;
use alloc::vec::Vec;

/// Free space around the grid.
pub const MARGIN: i32 = 4;
/// Above the tile and below the name.
pub const CELL_PAD_Y: i32 = 4;
/// Between the tile and the name.
pub const NAME_GAP: i32 = 4;
/// Height of one line of a name (the 12 px font).
pub const NAME_LINE: i32 = 18;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GridSize {
    Small,
    Normal,
    Large,
}

impl GridSize {
    /// From a stored setting; anything unknown is the smallest.
    pub fn from_setting(v: i32) -> GridSize {
        match v {
            1 => GridSize::Normal,
            2 => GridSize::Large,
            _ => GridSize::Small,
        }
    }
    /// Side of the colored tile.
    pub fn tile(self) -> i32 {
        [32, 48, 64][self as usize]
    }
    /// Side of the drawing on the tile.
    pub fn glyph(self) -> i32 {
        [20, 28, 36][self as usize]
    }
    pub fn cell_w(self) -> i32 {
        [80, 96, 112][self as usize]
    }
    /// Characters in one line of a name.
    pub fn chars(self) -> usize {
        [10, 13, 15][self as usize]
    }
    /// Height of a cell whose name takes `lines` lines.
    pub fn cell_h(self, lines: i32) -> i32 {
        2 * CELL_PAD_Y + self.tile() + NAME_GAP + lines * NAME_LINE
    }
    /// Lines the name needs: one or two.
    pub fn lines(self, name: &str) -> i32 {
        if name.chars().count() > self.chars() { 2 } else { 1 }
    }
}

/// A name on at most two lines of `m` characters. A name that fits is one line. Otherwise the first line ends
/// after the last space, "-", "_" or "." among its `m` characters if that keeps at least 5, else at `m`; a
/// rest that is still too long shows its first `m - 10` characters, "..." and its last 7.
pub fn label_lines(name: &str, m: usize) -> (String, Option<String>) {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= m {
        return (String::from(name), None);
    }
    let cut = chars[..m].iter().rposition(|c| matches!(c, ' ' | '-' | '_' | '.')).map(|i| i + 1).filter(|&n| n >= 5).unwrap_or(m);
    let rest = &chars[cut..];
    let second = if rest.len() <= m {
        rest.iter().collect()
    } else {
        let mut s: String = rest[..m.saturating_sub(10)].iter().collect();
        s.push_str("...");
        s.extend(&rest[rest.len() - 7..]);
        s
    };
    (chars[..cut].iter().collect(), Some(second))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    /// The area between two corners given in any order.
    pub fn between(ax: i32, ay: i32, bx: i32, by: i32) -> Area {
        Area { x: ax.min(bx), y: ay.min(by), w: (ax - bx).abs() + 1, h: (ay - by).abs() + 1 }
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
    pub fn intersects(&self, o: &Area) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }
}

/// Where every cell stands, in the grid's own coordinates.
pub struct Layout {
    pub cells: Vec<Area>,
    /// Height of everything, margins included.
    pub height: i32,
}

impl Layout {
    /// Left to right, then down: a row is as high as its highest cell, each cell only as high as its name
    /// needs. `heights` has one entry per item.
    pub fn flow(size: GridSize, width: i32, heights: &[i32]) -> Layout {
        let cols = ((width - 2 * MARGIN) / size.cell_w()).max(1) as usize;
        let mut cells = Vec::with_capacity(heights.len());
        let mut y = MARGIN;
        for row in heights.chunks(cols) {
            for (col, &h) in row.iter().enumerate() {
                cells.push(Area { x: MARGIN + col as i32 * size.cell_w(), y, w: size.cell_w(), h });
            }
            y += row.iter().copied().max().unwrap_or(0);
        }
        Layout { cells, height: y + MARGIN }
    }

    /// Cells at positions the caller chose (a desktop).
    pub fn placed(size: GridSize, positions: &[(i32, i32)], heights: &[i32]) -> Layout {
        let cells: Vec<Area> = positions.iter().zip(heights).map(|(&(x, y), &h)| Area { x, y, w: size.cell_w(), h }).collect();
        let height = cells.iter().map(|c| c.y + c.h + MARGIN).max().unwrap_or(0);
        Layout { cells, height }
    }

    /// The item whose cell holds the point; the space under a short cell is empty.
    pub fn at(&self, x: i32, y: i32) -> Option<usize> {
        self.cells.iter().position(|c| c.contains(x, y))
    }

    /// Items whose cell an area touches.
    pub fn touched(&self, area: &Area) -> impl Iterator<Item = usize> + '_ {
        let area = *area;
        self.cells.iter().enumerate().filter(move |(_, c)| c.intersects(&area)).map(|(i, _)| i)
    }

    /// The item above or below `from`: in the nearest row that way, the one nearest sideways (so a short
    /// last row gives its last item).
    pub fn vertical(&self, from: usize, down: bool) -> Option<usize> {
        let f = *self.cells.get(from)?;
        let ahead = |c: &Area| if down { c.y - f.y } else { f.y - c.y };
        let near = self.cells.iter().enumerate().filter(|(_, c)| ahead(c) > 0);
        near.min_by_key(|(_, c)| (ahead(c), (c.x - f.x).abs())).map(|(i, _)| i)
    }

    /// The item left or right of `from`: the nearest one that way, where a step up or down counts double,
    /// so that the focus stays in its row when it can.
    pub fn horizontal(&self, from: usize, right: bool) -> Option<usize> {
        let f = *self.cells.get(from)?;
        let ahead = |c: &Area| if right { c.x - f.x } else { f.x - c.x };
        let near = self.cells.iter().enumerate().filter(|(_, c)| ahead(c) > 0);
        near.min_by_key(|(_, c)| ahead(c) + 2 * (c.y - f.y).abs()).map(|(i, _)| i)
    }

    /// The item about `page` pixels above or below `from`; the last step there is when the end is nearer.
    pub fn page(&self, from: usize, down: bool, page: i32) -> Option<usize> {
        let start = self.cells.get(from)?.y;
        let mut at = from;
        while let Some(next) = self.vertical(at, down) {
            if (self.cells[next].y - start).abs() > page && at != from {
                break;
            }
            at = next;
        }
        Some(at)
    }
}
