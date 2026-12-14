//! What the left button is doing between its press and its release: a press
//! that may become a drag, or a rectangle being drawn. No window, tested
//! alone.

use super::select::Selection;

#[derive(Default)]
pub enum Gesture {
    #[default]
    None,
    /// The button went down on a row, at this point of the client area. If
    /// the pointer goes far enough with it down, a drag of the selection
    /// starts; if it comes up first and `deferred`, the click was meant for
    /// this row alone: **a press on a selected item does not drop the other
    /// selected ones before the button is released**, or they could not be
    /// dragged together.
    ///
    /// `again`: it was the only selected row, with the focus, and the press
    /// was on its name: a click that stays alone (no second one) renames it,
    /// as Explorer's does.
    Press {
        row: usize,
        at: (i32, i32),
        deferred: bool,
        again: bool,
    },
    /// A rectangle drawn from `from` (a client x, and a height among the rows)
    /// to `to` (a point of the client area). `base` is what was selected
    /// before, kept if Ctrl was held.
    Rubber {
        from: (i32, i32),
        to: (i32, i32),
        base: Option<Selection>,
    },
}

/// Whether the pointer, from `from` to `to`, has gone far enough with the
/// button down for a drag to start: out of the rectangle of `half` (the
/// system's drag size, halved) around where it went down.
pub fn is_drag(from: (i32, i32), to: (i32, i32), half: (i32, i32)) -> bool {
    (to.0 - from.0).abs() > half.0.max(1) || (to.1 - from.1).abs() > half.1.max(1)
}

/// `(left, top, right, bottom)` of the rectangle between two corners, in
/// whichever order they are.
pub fn between(a: (i32, i32), b: (i32, i32)) -> (i32, i32, i32, i32) {
    (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1))
}

/// How many pixels a rectangle selection scrolls at each tick of its timer
/// when the pointer is `beyond` the area the rows are seen in (the distance
/// outside it, positive): faster the further, never less than one row's half.
pub fn scroll_step(beyond: i32, row: i32) -> i32 {
    (row / 2).max(1) + beyond / 4
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_move_is_still_a_click_and_a_larger_one_is_a_drag() {
        let half = (2, 2);
        assert!(!is_drag((10, 10), (12, 12), half));
        assert!(!is_drag((10, 10), (8, 9), half));
        assert!(is_drag((10, 10), (13, 10), half));
        assert!(is_drag((10, 10), (10, 7), half));
        // A system that says nothing is not a drag at the first pixel.
        assert!(!is_drag((10, 10), (11, 10), (0, 0)));
    }

    #[test]
    fn the_rectangle_is_the_same_whichever_corner_came_first() {
        assert_eq!(between((10, 40), (30, 5)), (10, 5, 30, 40));
        assert_eq!(between((30, 5), (10, 40)), (10, 5, 30, 40));
    }

    #[test]
    fn scrolling_at_the_edge_is_faster_the_further_out() {
        assert_eq!(scroll_step(0, 20), 10);
        assert!(scroll_step(100, 20) > scroll_step(10, 20));
        assert_eq!(scroll_step(0, 1), 1);
    }
}
