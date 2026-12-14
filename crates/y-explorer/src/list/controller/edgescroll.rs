//! Scrolling while files are held near the top or the bottom of the list, so
//! that a drop can reach a folder row out of view. No window, tested alone.
//!
//! There is no timer: OLE calls `DragOver` again and again while the pointer
//! rests over a drop target (MFC's `COleDropTarget::OnDragScroll` relies on it
//! too), so each call scrolls by the time gone since the one before.
//!
//! * The edges are one row high, inside the rows' area; over the header counts
//!   as the top edge at its fastest.
//! * Nothing scrolls before the pointer has stayed in an edge for [`DELAY`]: a
//!   drag that only crosses one on its way in does not move the list.
//! * The speed grows towards the outside: 5 rows a second at the inner side of
//!   an edge, 20 at the list's border.
//! * Up and down, but for the list layout, which scrolls only sideways: its
//!   edges are the left and the right ([`Area::sideways`]), the same way.
//!   Details' columns do not scroll sideways (they are seldom wider than the
//!   window, and the drop goes into a row wherever it is pointed at along it).

use std::time::{Duration, Instant};

/// How long the pointer stays in an edge before the rows move.
pub const DELAY: Duration = Duration::from_millis(250);

/// Rows a second, at the inner side of an edge and at the list's border.
const SLOW: i32 = 5;
const FAST: i32 = 20;

/// Where the rows are seen, in the list's client area: from `top` (under the
/// header) to `bottom` (excluded); `row` a row's height. `sideways`: the
/// list layout's, `top` and `bottom` are its left and right, and the
/// pointer's x counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub top: i32,
    pub bottom: i32,
    pub row: i32,
    pub sideways: bool,
}

/// The edge the pointer is in, since when, when it last scrolled, and what is
/// left of a pixel (in thousandths) from the last step.
#[derive(Debug, Default)]
pub struct EdgeScroll {
    since: Option<(i32, Instant)>,
    last: Option<Instant>,
    carry: i32,
}

impl EdgeScroll {
    /// The pointer left, or the files were dropped.
    pub fn stop(&mut self) {
        *self = EdgeScroll::default();
    }

    /// The pixels to scroll now (negative: up) for the pointer at client `y`.
    pub fn step(&mut self, y: i32, area: Area, now: Instant) -> i32 {
        let band = area.row.max(8).min(((area.bottom - area.top) / 3).max(1));
        let (direction, depth) = if y < area.top + band {
            (-1, (area.top + band - y).min(band))
        } else if y >= area.bottom - band {
            (1, (y - (area.bottom - band) + 1).min(band))
        } else {
            self.stop();
            return 0;
        };
        let start = match self.since {
            Some((d, start)) if d == direction => start,
            _ => {
                *self = EdgeScroll {
                    since: Some((direction, now)),
                    ..EdgeScroll::default()
                };
                return 0;
            }
        };
        let from = start + DELAY;
        if now < from {
            return 0;
        }
        let from = self.last.unwrap_or(from);
        self.last = Some(now);
        // Calls far apart (the pointer resting, a busy source) do not jump.
        let ms = now.duration_since(from).as_millis().min(200) as i32;
        let speed = area.row.max(1) * (SLOW + (FAST - SLOW) * depth / band);
        let thousandths = speed * ms + self.carry;
        self.carry = thousandths % 1000;
        direction * (thousandths / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: Area = Area {
        top: 26,
        bottom: 426,
        row: 20,
        sideways: false,
    };

    fn after(start: Instant, ms: u64) -> Instant {
        start + Duration::from_millis(ms)
    }

    #[test]
    fn nothing_scrolls_in_the_middle_nor_before_the_delay() {
        let mut edge = EdgeScroll::default();
        let t = Instant::now();
        assert_eq!(edge.step(200, AREA, t), 0);
        assert_eq!(edge.step(30, AREA, t), 0, "just in");
        assert_eq!(edge.step(30, AREA, after(t, 200)), 0, "still waiting");
        assert!(edge.step(30, AREA, after(t, 350)) < 0, "up, at last");
        // Out of the edge and back: the delay again.
        assert_eq!(edge.step(200, AREA, after(t, 400)), 0);
        assert_eq!(edge.step(30, AREA, after(t, 450)), 0);
        assert_eq!(edge.step(30, AREA, after(t, 600)), 0);
    }

    #[test]
    fn the_bottom_scrolls_down_and_faster_further_out() {
        let t = Instant::now();
        let scrolled = |y: i32| {
            let mut edge = EdgeScroll::default();
            edge.step(y, AREA, t);
            edge.step(y, AREA, after(t, 250));
            edge.step(y, AREA, after(t, 350))
        };
        let inner = scrolled(AREA.bottom - 20);
        let outer = scrolled(AREA.bottom - 1);
        assert!(inner > 0 && outer > inner, "{inner} {outer}");
        // 100 ms: 5 rows a second at the inner side, 20 at the border.
        assert_eq!(inner, 10, "5 rows of 20 pixels a second");
        assert_eq!(outer, 40, "20 rows of 20 pixels a second");
        // Over the header: up, at the fastest.
        assert_eq!(scrolled(3), -40);
    }

    #[test]
    fn small_steps_add_up_and_a_long_wait_does_not_jump() {
        let mut edge = EdgeScroll::default();
        let t = Instant::now();
        edge.step(AREA.bottom - 20, AREA, t);
        // 5 rows a second of 20 pixels: 0.1 pixel a millisecond.
        let total: i32 = (0..20)
            .map(|i| edge.step(AREA.bottom - 20, AREA, after(t, 250 + 5 * (i + 1))))
            .sum();
        assert_eq!(total, 10, "100 ms in steps of 5");
        let jump = edge.step(AREA.bottom - 20, AREA, after(t, 5_000));
        assert_eq!(jump, 20, "at most 200 ms at once");
    }

    #[test]
    fn a_short_list_keeps_a_middle() {
        let small = Area {
            top: 26,
            bottom: 56,
            row: 20,
            sideways: false,
        };
        let mut edge = EdgeScroll::default();
        let t = Instant::now();
        edge.step(41, small, t);
        assert_eq!(edge.step(41, small, after(t, 400)), 0, "the middle");
    }
}
