//! Where the rows are: sizes and scrolling in pixels, and where the keys take
//! the focus. No window, tested alone.
//!
//! Other layouts will add their own places here later; the painter and the
//! input work from these numbers.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_NEXT, VK_PRIOR, VK_UP,
};

/// The list's window, as it is now.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    /// A row's height.
    pub row: i32,
    /// The header's height: the rows start under it.
    pub top: i32,
    /// The window's client area.
    pub width: i32,
    pub height: i32,
    /// Pixels scrolled, down and to the right.
    pub scroll: i32,
    pub scroll_x: i32,
    /// The width of the columns together.
    pub content: i32,
    pub rows: usize,
}

impl Geometry {
    /// The height of the area the rows are seen in.
    pub fn view_height(&self) -> i32 {
        (self.height - self.top).max(1)
    }

    /// Rows wholly seen at once.
    pub fn rows_per_page(&self) -> usize {
        (self.view_height() / self.row).max(1) as usize
    }

    pub fn max_scroll(&self) -> i32 {
        (self.rows as i32 * self.row - self.view_height()).max(0)
    }

    /// How far the columns can be scrolled to the right: what does not fit.
    pub fn max_scroll_x(&self) -> i32 {
        (self.content - self.width).max(0)
    }

    /// `wanted` kept inside the columns.
    pub fn clamp_x(&self, wanted: i32) -> i32 {
        wanted.clamp(0, self.max_scroll_x())
    }

    /// `wanted` kept inside the rows.
    pub fn clamp(&self, wanted: i32) -> i32 {
        wanted.clamp(0, self.max_scroll())
    }

    /// The first row at least partly seen.
    pub fn first_row(&self) -> usize {
        (self.scroll / self.row).max(0) as usize
    }

    /// Where `row` starts, in the window's client area.
    pub fn row_top(&self, row: usize) -> i32 {
        self.top + row as i32 * self.row - self.scroll
    }

    /// The row at a point of the client area; `across` is the width the
    /// columns take (a point to the right of them is on no row).
    pub fn row_at(&self, x: i32, y: i32, across: i32) -> Option<usize> {
        if y < self.top || x < 0 || x >= across {
            return None;
        }
        let row = ((y - self.top + self.scroll) / self.row) as usize;
        (row < self.rows).then_some(row)
    }

    /// A height of the client area as a height among the rows (scrolled with
    /// them): 0 is the top of the first row.
    pub fn content_y(&self, y: i32) -> i32 {
        y - self.top + self.scroll
    }

    /// The rows a band of the rows' own heights (`top` to `bottom`, both
    /// from [`content_y`](Self::content_y)) touches; none if it touches none.
    pub fn rows_touched(&self, top: i32, bottom: i32) -> Option<std::ops::RangeInclusive<usize>> {
        if self.rows == 0 || bottom < 0 {
            return None;
        }
        let first = (top.max(0) / self.row) as usize;
        if first >= self.rows {
            return None;
        }
        let last = ((bottom / self.row) as usize).min(self.rows - 1);
        Some(first..=last)
    }

    /// The scroll that shows `row` with the least change.
    pub fn scroll_to_show(&self, row: usize) -> i32 {
        let top = row as i32 * self.row;
        self.scroll
            .min(top)
            .max(top + self.row - self.view_height())
    }

    /// The scroll that puts `row` at the top, as far as the rows allow.
    pub fn scroll_to_top(&self, row: usize) -> i32 {
        self.clamp(row as i32 * self.row)
    }
}

/// Where a key of movement takes the focus; `None` for any other key, or when
/// there are no rows.
pub fn key_target(code: u16, focus: Option<usize>, rows: usize, page: usize) -> Option<usize> {
    let last = rows.checked_sub(1)?;
    match code {
        c if c == VK_UP.0 => Some(focus.map_or(0, |at| at.saturating_sub(1))),
        c if c == VK_DOWN.0 => Some(focus.map_or(0, |at| (at + 1).min(last))),
        c if c == VK_PRIOR.0 => Some(focus.unwrap_or(0).saturating_sub(page)),
        c if c == VK_NEXT.0 => Some((focus.unwrap_or(0) + page).min(last)),
        c if c == VK_HOME.0 => Some(0),
        c if c == VK_END.0 => Some(last),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(rows: usize, scroll: i32) -> Geometry {
        Geometry {
            row: 20,
            top: 26,
            width: 500,
            height: 226,
            scroll,
            scroll_x: 0,
            content: 0,
            rows,
        }
    }

    #[test]
    fn rows_are_found_under_the_header_and_inside_the_columns() {
        let g = geometry(100, 0);
        assert_eq!(g.view_height(), 200);
        assert_eq!(g.rows_per_page(), 10);
        assert_eq!(g.row_at(10, 25, 400), None, "on the header");
        assert_eq!(g.row_at(10, 26, 400), Some(0));
        assert_eq!(g.row_at(10, 46, 400), Some(1));
        assert_eq!(g.row_at(400, 46, 400), None, "right of the columns");
        let g = geometry(100, 45);
        assert_eq!(g.row_at(10, 26, 400), Some(2));
        assert_eq!(g.row_top(2), 26 + 40 - 45);
        assert_eq!(
            geometry(3, 0).row_at(10, 26 + 3 * 20, 400),
            None,
            "below the last"
        );
    }

    #[test]
    fn a_band_touches_the_rows_it_overlaps_and_no_others() {
        let g = geometry(10, 0);
        // Row 0 is 0..20, row 1 20..40, row 2 40..60.
        assert_eq!(g.rows_touched(5, 25), Some(0..=1));
        assert_eq!(g.rows_touched(25, 25), Some(1..=1));
        assert_eq!(g.rows_touched(-50, 5), Some(0..=0), "from above the first");
        assert_eq!(g.rows_touched(-50, -1), None, "all above");
        assert_eq!(
            g.rows_touched(150, 500),
            Some(7..=9),
            "past the last: kept in"
        );
        assert_eq!(g.rows_touched(200, 500), None, "all below");
        assert_eq!(geometry(0, 0).rows_touched(0, 50), None);
        // The client's heights are those of the rows once scrolled.
        let scrolled = geometry(10, 30);
        assert_eq!(scrolled.content_y(26), 30, "the top of the view");
        assert_eq!(scrolled.content_y(46), 50);
    }

    #[test]
    fn sideways_scrolling_is_what_the_columns_do_not_fit() {
        let wide = Geometry {
            content: 800,
            ..geometry(10, 0)
        };
        assert_eq!(wide.max_scroll_x(), 300);
        assert_eq!(wide.clamp_x(-4), 0);
        assert_eq!(wide.clamp_x(1_000), 300);
        let narrow = Geometry {
            content: 400,
            ..geometry(10, 0)
        };
        assert_eq!(narrow.max_scroll_x(), 0, "they fit: nothing to scroll");
    }

    #[test]
    fn scrolling_stays_inside_the_rows() {
        let g = geometry(100, 0);
        assert_eq!(g.max_scroll(), 100 * 20 - 200);
        assert_eq!(g.clamp(-5), 0);
        assert_eq!(g.clamp(1_000_000), g.max_scroll());
        assert_eq!(geometry(5, 0).max_scroll(), 0, "all of them fit");
    }

    #[test]
    fn a_row_is_shown_by_scrolling_as_little_as_possible() {
        let g = geometry(100, 100);
        assert_eq!(g.scroll_to_show(7), 100, "already seen");
        assert_eq!(g.scroll_to_show(2), 40, "above: to the top");
        assert_eq!(
            g.scroll_to_show(20),
            20 * 20 + 20 - 200,
            "below: to the bottom"
        );
        assert_eq!(g.scroll_to_top(99), g.max_scroll());
    }

    #[test]
    fn keys_move_the_focus_and_stop_at_the_ends() {
        use windows::Win32::UI::Input::KeyboardAndMouse::VK_A;
        assert_eq!(key_target(VK_DOWN.0, None, 10, 4), Some(0));
        assert_eq!(key_target(VK_DOWN.0, Some(9), 10, 4), Some(9));
        assert_eq!(key_target(VK_UP.0, Some(0), 10, 4), Some(0));
        assert_eq!(key_target(VK_NEXT.0, Some(8), 10, 4), Some(9));
        assert_eq!(key_target(VK_PRIOR.0, Some(2), 10, 4), Some(0));
        assert_eq!(key_target(VK_END.0, Some(2), 10, 4), Some(9));
        assert_eq!(key_target(VK_HOME.0, Some(2), 10, 4), Some(0));
        assert_eq!(key_target(VK_DOWN.0, None, 0, 4), None, "no rows");
        assert_eq!(
            key_target(VK_A.0, Some(1), 10, 4),
            None,
            "not a key of movement"
        );
    }
}
