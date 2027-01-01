//! A disk as a bar: its parts as wide as their share, each with its name where it fits. The drawing of the Disks
//! app (the 32 px of the parts inside 2 px of padding and the frame), for every program that shows a disk.

use super::*;

/// The height of the bar.
pub const DISK_BAR_H: i32 = 38;
const PAD: i32 = 2;
const PART_GAP: i32 = 2;
const PART_MIN_W: i32 = 4;

impl Ui {
    /// Draw the bar in `r` (its height is [`DISK_BAR_H`]). `parts`: the name, the colour and the size of each, in
    /// the order they lie on the disk; an empty name is not written.
    pub fn disk_bar(&mut self, r: Rect, parts: &[(&str, Color, u64)]) {
        let s = self.canvas();
        s.fill(r.x, r.y, r.w, r.h, theme::bg());
        s.border(r.x, r.y, r.w, r.h, theme::RADIUS_NONE, theme::BORDER, theme::line());
        let edge = theme::BORDER + PAD;
        let inner = Rect { x: r.x + edge, y: r.y + edge, w: r.w - 2 * edge, h: r.h - 2 * edge };
        let n = parts.len() as i32;
        // every part gets its least width; the rest is shared by size
        let shared = (inner.w - (n - 1).max(0) * PART_GAP - n * PART_MIN_W).max(0);
        let total: u64 = parts.iter().map(|p| p.2).sum::<u64>().max(1);
        let mut x = inner.x;
        let mut before = 0u64;
        for &(name, color, size) in parts {
            let at = |bytes: u64| (u128::from(bytes) * shared as u128 / u128::from(total)) as i32;
            let width = PART_MIN_W + at(before + size) - at(before);
            before += size;
            s.fill(x, inner.y, width, inner.h, color);
            let name_w = text_width(Font::Small, name);
            if !name.is_empty() && name_w <= width - 2 * PART_GAP {
                // the light design writes on its dark grey parts in the background colour
                let ink = if color == theme::text2() && !theme::is_dark() { theme::bg() } else { theme::on_accent() };
                s.text(Font::Small, x + (width - name_w) / 2, inner.y + (inner.h - font_height(Font::Small)) / 2, name, ink);
            }
            x += width + PART_GAP;
        }
    }
}
