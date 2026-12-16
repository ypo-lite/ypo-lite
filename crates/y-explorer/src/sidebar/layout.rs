//! The sidebar's geometry, pure (tested): its width within limits, the rows
//! (headings and places, all the same height), the edge dragged to resize
//! it, the scroll bar, hit-testing and scrolling. Sidebar-local pixels: (0, 0) is its
//! top-left corner.
//!
//! The edge is on the side the list is on: the right for a sidebar at the
//! left ([`Dock`]).
//!
//! Every row has the same height so that one back buffer, a row high, is
//! reused to paint each row in turn (see `mod.rs`): the pane costs a few
//! dozen kilobytes per window, not a buffer as tall as itself. Scrolling
//! goes by whole rows for the same reason: a row is never cut at the top.

use y_core::scrollbar::{Scroll, Thumb, TrackHit};

/// A row's height, in device-independent pixels.
pub const ROW_H: f32 = 28.0;
/// The width of the edge that resizes the sidebar.
pub const EDGE_W: f32 = 5.0;
/// The scroll bar's width, left of that edge (there only when the rows do
/// not fit).
pub const BAR_W: f32 = 8.0;
/// The least height of its thumb, so that it can be caught.
const MIN_THUMB: f32 = 24.0;
/// The sidebar's width limits, and the least the list keeps.
pub const MIN_W: f32 = 140.0;
pub const MAX_W: f32 = 480.0;
const MIN_LIST: f32 = 200.0;

/// The sidebar's width in pixels for `dip` at `scale`, within its limits,
/// leaving the list at least its own minimum of the `client` width.
pub fn width_px(dip: f32, scale: f32, client: i32) -> i32 {
    let wanted = dip.clamp(MIN_W, MAX_W) * scale;
    let room = (client as f32 - MIN_LIST * scale).max(MIN_W * scale);
    wanted.min(room).round() as i32
}

/// The width in device-independent pixels for a width dragged to `px`.
pub fn width_dip(px: f32, scale: f32) -> u16 {
    (px / scale).clamp(MIN_W, MAX_W).round() as u16
}

/// The side of the window the sidebar is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dock {
    #[default]
    Left,
    Right,
}

/// Where the sidebar is and what it holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    /// The first row shown (scrolling is by whole rows).
    pub first: usize,
    pub rows: usize,
    pub dock: Dock,
}

/// What is under a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    None,
    Row(usize),
    /// The scroll bar (thumb or track).
    Bar,
    /// The edge: drag to resize.
    Edge,
}

impl Geometry {
    pub fn row_h(&self) -> f32 {
        (ROW_H * self.scale).round()
    }

    /// How many rows fit, whole.
    pub fn visible(&self) -> usize {
        (self.height / self.row_h()).floor().max(0.0) as usize
    }

    /// The top of row `index`, if it is shown.
    pub fn row_top(&self, index: usize) -> Option<f32> {
        (index >= self.first && index < self.first + self.visible())
            .then(|| (index - self.first) as f32 * self.row_h())
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if x < 0.0 || y < 0.0 || x >= self.width || y >= self.height {
            return Hit::None;
        }
        let edge = EDGE_W * self.scale;
        let on_edge = match self.dock {
            Dock::Left => x >= self.width - edge,
            Dock::Right => x < edge,
        };
        if on_edge {
            return Hit::Edge;
        }
        if self.scroll().scrollable() && x >= self.bar_left() {
            return Hit::Bar;
        }
        let index = self.first + (y / self.row_h()) as usize;
        if index < self.rows && self.row_top(index).is_some() {
            Hit::Row(index)
        } else {
            Hit::None
        }
    }

    /// The rows as the scroll bar sees them.
    pub fn scroll(&self) -> Scroll {
        Scroll {
            total: self.rows,
            visible: self.visible(),
            first: self.first,
        }
    }

    /// The width the rows leave to the scroll bar and the edge (0: no bar,
    /// the rows go under the edge).
    pub fn lane(&self) -> f32 {
        if self.scroll().scrollable() {
            ((BAR_W + EDGE_W) * self.scale).round()
        } else {
            0.0
        }
    }

    /// The scroll bar's left side.
    pub fn bar_left(&self) -> f32 {
        self.width - self.lane()
    }

    /// The thumb, if there is a scroll bar.
    pub fn thumb(&self) -> Option<Thumb> {
        self.scroll().thumb(self.height, MIN_THUMB * self.scale)
    }

    /// What the scroll bar has at height `y`.
    pub fn bar_hit(&self, y: f32) -> Option<TrackHit> {
        self.scroll().hit(y, self.height, MIN_THUMB * self.scale)
    }

    /// The first row shown with the thumb dragged to `top`.
    pub fn first_at(&self, top: f32) -> usize {
        self.scroll()
            .first_at(top, self.height, MIN_THUMB * self.scale)
    }

    /// The first row shown, kept so the rows fill the height when they can.
    pub fn clamp_first(&self, first: usize) -> usize {
        first.min(self.scroll().max_first())
    }

    /// The first row shown so that row `index` is.
    pub fn first_showing(&self, index: usize) -> usize {
        let visible = self.visible().max(1);
        if index < self.first {
            index
        } else if index >= self.first + visible {
            index + 1 - visible
        } else {
            self.first
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn geometry(rows: usize, first: usize) -> Geometry {
        // 10 rows of 28 px fit.
        Geometry {
            width: 220.0,
            height: 290.0,
            scale: 1.0,
            first,
            rows,
            dock: Dock::Left,
        }
    }

    #[test]
    fn the_width_stays_within_its_limits_and_leaves_room_for_the_list() {
        assert_eq!(width_px(220.0, 1.0, 1200), 220);
        assert_eq!(
            width_px(50.0, 1.0, 1200),
            140,
            "not narrower than the minimum"
        );
        assert_eq!(
            width_px(900.0, 1.5, 3000),
            720,
            "not wider than the maximum"
        );
        assert_eq!(width_px(400.0, 1.0, 500), 300, "the list keeps 200");
        assert_eq!(
            width_px(220.0, 1.0, 250),
            140,
            "the sidebar keeps its minimum"
        );
        assert_eq!(width_dip(330.0, 1.5), 220);
        assert_eq!(width_dip(10.0, 1.0), 140);
    }

    #[test]
    fn a_point_falls_on_a_row_or_the_edge() {
        let g = geometry(5, 0);
        assert_eq!(g.hit(10.0, 0.0), Hit::Row(0));
        assert_eq!(g.hit(10.0, 57.0), Hit::Row(2));
        assert_eq!(
            g.hit(10.0, 5.0 * 28.0 + 1.0),
            Hit::None,
            "below the last row"
        );
        assert_eq!(g.hit(217.0, 30.0), Hit::Edge);
        assert_eq!(g.hit(-1.0, 30.0), Hit::None);
    }

    #[test]
    fn a_sidebar_at_the_right_has_its_edge_at_its_left() {
        let g = Geometry {
            dock: Dock::Right,
            ..geometry(20, 0)
        };
        assert_eq!(g.hit(2.0, 30.0), Hit::Edge);
        assert_eq!(g.hit(10.0, 30.0), Hit::Row(1));
        assert_eq!(g.hit(210.0, 30.0), Hit::Bar);
        assert_eq!(g.hit(217.0, 30.0), Hit::Bar);
    }

    #[test]
    fn scrolling_goes_by_whole_rows_and_shows_the_cursor() {
        let g = geometry(30, 4);
        assert_eq!(g.visible(), 10);
        assert_eq!(g.hit(10.0, 0.0), Hit::Row(4));
        assert_eq!(g.row_top(3), None, "above the first shown");
        assert_eq!(g.row_top(5), Some(28.0));
        assert_eq!(g.clamp_first(25), 20, "the last rows fill the height");
        assert_eq!(geometry(5, 0).clamp_first(3), 0, "nothing to scroll");
        assert_eq!(g.first_showing(2), 2);
        assert_eq!(g.first_showing(20), 11);
        assert_eq!(g.first_showing(8), 4, "already shown");
    }

    #[test]
    fn a_scroll_bar_is_there_only_when_the_rows_do_not_fit() {
        let fits = geometry(10, 0);
        assert_eq!(fits.thumb(), None);
        assert_eq!(fits.hit(210.0, 30.0), Hit::Row(1));

        let g = geometry(20, 0);
        assert_eq!(g.hit(206.0, 30.0), Hit::Row(1));
        assert_eq!(g.hit(210.0, 30.0), Hit::Bar);
        assert_eq!(g.hit(217.0, 30.0), Hit::Edge);
    }
}
