//! Where the rows are: sizes and scrolling in pixels, and where the keys take
//! the focus. No window, tested alone.
//!
//! The places come from the one layout code, [`place`](super::place): details
//! are one cell per lane, flowing down, as wide as the columns; the grid
//! ([`Cells`]) as many cells to a lane as the window's width holds. A "row"
//! here is an item; its height (`row`) is its lane's, so what goes up and
//! down (scrolling, a lane painted again) is the same in both.

use windows::Win32::Foundation::RECT;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_NEXT, VK_PRIOR, VK_UP,
};

use super::place::{Area, Arrow, Flow, Plan, Shape, Spec};

/// The grid's cells, across: their width, and the room left of the first
/// and right of the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    pub width: i32,
    pub left: i32,
    pub inset: i32,
}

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
    /// The grid's cells; `None`: rows with columns.
    pub grid: Option<Cells>,
    /// The list layout's columns' width: items flow down then across, and
    /// scroll **sideways** (`scroll_x`); `None`: down.
    pub list: Option<i32>,
}

impl Geometry {
    /// Where everything is, along the rows' own heights (0: the first row's
    /// top), the columns as wide as `across`.
    fn plan(&self, across: i32) -> Plan {
        if let Some(width) = self.list {
            return Plan::new(
                Shape::Items(self.rows),
                Spec {
                    flow: Flow::Across,
                    per: (self.view_height() / self.row.max(1)).max(1) as usize,
                    cell: (width, self.row),
                    heading: 0,
                    left: 0,
                    width,
                },
            );
        }
        if let Some(cells) = self.grid {
            let room = self.width - cells.left - cells.inset;
            return Plan::new(
                Shape::Items(self.rows),
                Spec {
                    flow: Flow::Down,
                    per: (room / cells.width.max(1)).max(1) as usize,
                    cell: (cells.width, self.row),
                    heading: 0,
                    left: cells.left,
                    width: self.width,
                },
            );
        }
        Plan::new(
            Shape::Items(self.rows),
            Spec {
                flow: Flow::Down,
                per: 1,
                cell: (across, self.row),
                heading: 0,
                left: 0,
                width: across,
            },
        )
    }

    fn rows_plan(&self) -> Plan {
        self.plan(self.content.max(1))
    }

    /// The height of all the rows together (the list's: the view's, it does
    /// not scroll down).
    pub fn content_height(&self) -> i32 {
        if self.sideways() {
            return self.view_height();
        }
        self.rows_plan().length()
    }

    /// Whether the items flow across and scroll sideways: the list layout.
    pub fn sideways(&self) -> bool {
        self.list.is_some()
    }

    /// How long the items are along their flow: the list's width.
    pub fn length(&self) -> i32 {
        self.rows_plan().length()
    }

    /// The scroll position along the flow, and the view's length there.
    fn along(&self) -> (i32, i32) {
        if self.sideways() {
            (self.scroll_x, self.width)
        } else {
            (self.scroll, self.view_height())
        }
    }

    /// The height of the area the rows are seen in.
    pub fn view_height(&self) -> i32 {
        (self.height - self.top).max(1)
    }

    /// Rows wholly seen at once.
    pub fn rows_per_page(&self) -> usize {
        (self.view_height() / self.row).max(1) as usize
    }

    pub fn max_scroll(&self) -> i32 {
        (self.content_height() - self.view_height()).max(0)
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

    /// The items to a lane: 1 in details.
    pub fn per_lane(&self) -> usize {
        self.rows_plan().spec.per
    }

    /// The items at least partly seen.
    pub fn shown(&self) -> std::ops::Range<usize> {
        let (scroll, view) = self.along();
        self.rows_plan().visible(scroll, view).0
    }

    /// An item's cell in the client area (in details, its row as wide as the
    /// columns, scrolled sideways with them).
    pub fn cell(&self, row: usize) -> Option<RECT> {
        let area = self.rows_plan().area(row)?;
        let (left, top) = (area.x - self.scroll_x, self.top + area.y - self.scroll);
        Some(RECT {
            left,
            top,
            right: left + area.width,
            bottom: top + area.height,
        })
    }

    /// The items whose cells meet a rectangle of the content (x scrolled
    /// with the columns, y from [`content_y`](Self::content_y)).
    pub fn cells_touched(&self, left: i32, top: i32, right: i32, bottom: i32) -> Vec<usize> {
        let mut found = Vec::new();
        let area = Area {
            x: left,
            y: top.max(0),
            width: right - left + 1,
            height: bottom - top.max(0) + 1,
        };
        if area.width > 0 && area.height > 0 {
            self.rows_plan().covered(area, |line, _| found.push(line));
        }
        found
    }

    /// Where an arrow takes the focus from `row` in the grid; `slot` is the
    /// column the keyboard was last in.
    pub fn step(&self, row: usize, arrow: Arrow, slot: usize) -> Option<usize> {
        self.rows_plan().step(row, arrow, slot)
    }

    /// About a page further, from `row`.
    pub fn page(&self, row: usize, forward: bool, slot: usize) -> usize {
        self.rows_plan().page(row, self.along().1, forward, slot)
    }

    /// The column of `row` in its lane.
    pub fn slot_of(&self, row: usize) -> usize {
        self.rows_plan().slot_of(row).unwrap_or(0)
    }

    /// The first row at least partly seen.
    pub fn first_row(&self) -> usize {
        let (scroll, view) = self.along();
        let (seen, _) = self.rows_plan().visible(scroll, view);
        seen.start
    }

    /// Where `row` starts, in the window's client area. A row past the last
    /// is where it would be.
    pub fn row_top(&self, row: usize) -> i32 {
        let at = self
            .rows_plan()
            .area(row)
            .map_or(row as i32 * self.row, |area| area.y);
        self.top + at - self.scroll
    }

    /// The row at a point of the client area; `across` is the width the
    /// columns take (a point to the right of them is on no row).
    pub fn row_at(&self, x: i32, y: i32, across: i32) -> Option<usize> {
        if y < self.top || across <= 0 {
            return None;
        }
        if self.grid.is_some() || self.sideways() {
            // A point right of the last cell of a lane (under the last of a
            // column) is on none.
            let plan = self.rows_plan();
            let line = plan.hit(x, self.content_y(y))?;
            let area = plan.area(line)?;
            let inside = x >= area.x
                && x < area.x + area.width
                && (area.y..area.y + area.height).contains(&self.content_y(y));
            return inside.then_some(line);
        }
        self.plan(across).hit(x, self.content_y(y))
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
        let top = top.max(0);
        let (seen, _) = self.rows_plan().visible(top, bottom - top + 1);
        (!seen.is_empty()).then(|| seen.start..=seen.end - 1)
    }

    /// The scroll that shows `row` with the least change: down, or (the
    /// list, [`sideways`](Self::sideways)) to the right.
    pub fn scroll_to_show(&self, row: usize) -> i32 {
        let (scroll, view) = self.along();
        self.rows_plan().showing(row, scroll, view)
    }

    /// The scroll that puts `row` at the top (the list: its column at the
    /// left), as far as the items allow.
    pub fn scroll_to_top(&self, row: usize) -> i32 {
        let plan = self.rows_plan();
        if self.sideways() {
            let at = plan.area(row).map_or(plan.length(), |area| area.x);
            return self.clamp_x(at);
        }
        let at = plan.area(row).map_or(plan.length(), |area| area.y);
        self.clamp(at)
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
            grid: None,
            list: None,
        }
    }

    /// A list of columns 100 wide, items 50 high: four to a column in the
    /// view's 200 under no header, 500 wide (five columns seen).
    fn list(rows: usize, scroll_x: i32) -> Geometry {
        let mut g = Geometry {
            row: 50,
            top: 26,
            scroll_x,
            list: Some(100),
            ..geometry(rows, 0)
        };
        g.content = g.length();
        g
    }

    #[test]
    fn a_list_flows_down_then_across_and_scrolls_sideways() {
        let g = list(30, 0);
        assert_eq!(g.per_lane(), 4);
        assert_eq!(g.content, 8 * 100, "eight columns");
        assert_eq!(g.max_scroll(), 0, "nothing down");
        assert_eq!(g.max_scroll_x(), 300);
        assert_eq!(g.row_at(10, 26 + 60, g.content), Some(1));
        assert_eq!(g.row_at(110, 26 + 10, g.content), Some(4));
        assert_eq!(g.row_at(710, 26 + 160, g.content), None, "under the last");
        assert_eq!(g.shown(), 0..20);
        assert_eq!(
            g.scroll_to_show(25),
            200,
            "its column (600 to 700) at the right edge"
        );
        assert_eq!(g.scroll_to_top(9), 200);
        assert_eq!(g.step(1, Arrow::Down, 0), Some(2));
        assert_eq!(g.step(1, Arrow::Right, 0), Some(5));
        let scrolled = list(30, 150);
        assert_eq!(scrolled.first_row(), 4, "the column partly seen");
        let cell = scrolled.cell(4).unwrap();
        assert_eq!((cell.left, cell.top), (100 - 150, 26));
    }

    /// A grid of cells 100 wide, from 10 to 10 short of the right (500 wide:
    /// four cells), 50 high.
    fn grid(rows: usize, scroll: i32) -> Geometry {
        Geometry {
            row: 50,
            top: 0,
            content: 500,
            grid: Some(Cells {
                width: 100,
                left: 10,
                inset: 10,
            }),
            ..geometry(rows, scroll)
        }
    }

    #[test]
    fn a_grid_puts_as_many_cells_in_a_lane_as_fit() {
        let g = grid(10, 0);
        assert_eq!(g.per_lane(), 4);
        assert_eq!(g.content_height(), 3 * 50);
        assert_eq!(g.row_at(15, 5, 500), Some(0));
        assert_eq!(g.row_at(115, 55, 500), Some(5));
        assert_eq!(g.row_at(5, 5, 500), None, "left of the first cell");
        assert_eq!(g.row_at(450, 5, 500), None, "right of the last");
        assert_eq!(g.row_at(215, 105, 500), None, "past the last item");
        assert_eq!(g.row_top(5), 50);
        let cell = g.cell(6).unwrap();
        assert_eq!(
            (cell.left, cell.top, cell.right, cell.bottom),
            (210, 50, 310, 100)
        );
        assert_eq!(g.cells_touched(50, 20, 160, 60), vec![0, 1, 4, 5]);
        assert_eq!(g.step(1, Arrow::Down, 1), Some(5));
        assert_eq!(g.step(3, Arrow::Right, 3), Some(4), "on to the next lane");
        assert_eq!(g.slot_of(6), 2);
        assert_eq!(geometry(10, 0).per_lane(), 1, "details");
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
