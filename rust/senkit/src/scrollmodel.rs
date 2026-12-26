//! The arithmetic of vertical scrolling, shared by the scroll area (`ui/scroll.rs`) and by anything that
//! scrolls rows. Pure logic in pixels, tested on the host by `tools/test-input.sh`.

use core::ops::Range;

/// The largest offset of `content_h` pixels of content in a view `view_h` pixels tall (0: it all fits).
pub fn max_offset(view_h: i32, content_h: i32) -> i32 {
    content_h.saturating_sub(view_h).max(0)
}

/// `offset` kept inside the content.
pub fn clamp(offset: i32, view_h: i32, content_h: i32) -> i32 {
    offset.clamp(0, max_offset(view_h, content_h))
}

/// The offset after scrolling just far enough to show the content from `y` for `h` pixels. A part taller
/// than the view is shown from its top.
pub fn reveal(offset: i32, y: i32, h: i32, view_h: i32, content_h: i32) -> i32 {
    let mut to = offset;
    if y + h > to + view_h {
        to = y + h - view_h;
    }
    if y < to {
        to = y;
    }
    clamp(to, view_h, content_h)
}

/// The rows of height `row_h` (of `count`) that are at least partly inside the view.
pub fn visible_rows(offset: i32, row_h: i32, count: usize, view_h: i32) -> Range<usize> {
    if row_h <= 0 || view_h <= 0 {
        return 0..0;
    }
    let first = (offset.max(0) / row_h) as usize;
    let end = ((offset.max(0) + view_h + row_h - 1) / row_h) as usize;
    first.min(count)..end.min(count)
}

/// The row of height `row_h` (of `count`) under `y` pixels below the top of a view `view_h` tall.
pub fn row_at(y: i32, view_h: i32, offset: i32, row_h: i32, count: usize) -> Option<usize> {
    if y < 0 || y >= view_h || row_h <= 0 {
        return None;
    }
    let row = (y + offset) / row_h;
    (row >= 0 && (row as usize) < count).then_some(row as usize)
}

/// How many rows Page Up and Page Down move: a view's worth less one, at least one.
pub fn page_rows(view_h: i32, row_h: i32) -> i32 {
    (view_h / row_h.max(1) - 1).max(1)
}

/// The rows of a table inside `inner_h` pixels, under a header of `head_h` (0: none): (offset, height).
pub fn under_header(inner_h: i32, head_h: i32) -> (i32, i32) {
    (head_h, (inner_h - head_h).max(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_that_fits_does_not_scroll() {
        assert_eq!(max_offset(100, 80), 0);
        assert_eq!(clamp(50, 100, 80), 0);
    }

    #[test]
    fn offset_stays_inside_the_content() {
        assert_eq!(max_offset(100, 250), 150);
        assert_eq!(clamp(-5, 100, 250), 0);
        assert_eq!(clamp(999, 100, 250), 150);
    }

    #[test]
    fn reveal_moves_only_as_far_as_needed() {
        assert_eq!(reveal(50, 60, 20, 100, 500), 50); // already visible
        assert_eq!(reveal(50, 10, 20, 100, 500), 10); // above
        assert_eq!(reveal(0, 120, 20, 100, 500), 40); // below
        assert_eq!(reveal(0, 200, 300, 100, 500), 200); // taller than the view: its top
    }

    #[test]
    fn visible_rows_include_the_partly_visible_ones() {
        assert_eq!(visible_rows(0, 20, 100, 100), 0..5);
        assert_eq!(visible_rows(10, 20, 100, 100), 0..6);
        assert_eq!(visible_rows(45, 20, 4, 100), 2..4);
        assert_eq!(visible_rows(0, 20, 0, 100), 0..0);
    }

    #[test]
    fn row_under_the_pointer_follows_the_row_height() {
        assert_eq!(row_at(23, 100, 0, 22, 10), Some(1));
        assert_eq!(row_at(23, 100, 0, 24, 10), Some(0));
        assert_eq!(row_at(23, 100, 10, 24, 10), Some(1));
        assert_eq!(row_at(-1, 100, 30, 24, 10), None);
        assert_eq!(row_at(100, 100, 0, 24, 10), None);
        assert_eq!(row_at(60, 100, 0, 24, 2), None); // below the last row
    }

    #[test]
    fn paging_follows_the_row_height() {
        assert_eq!(page_rows(240, 22), 9);
        assert_eq!(page_rows(240, 24), 9);
        assert_eq!(page_rows(240, 40), 5);
        assert_eq!(page_rows(10, 24), 1);
    }

    #[test]
    fn a_header_takes_its_height_from_the_rows() {
        assert_eq!(under_header(200, 23), (23, 177));
        assert_eq!(under_header(200, 0), (0, 200));
        assert_eq!(under_header(10, 23), (23, 0));
    }
}
