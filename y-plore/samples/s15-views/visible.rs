//! Question 3: which items are on screen, from their rectangles. The
//! control's top index and count per page say nothing in icon view
//! (documented).
//!
//! It relies on items being placed **in order**: down then across (list), or
//! across then down. A binary search finds both ends, in a few tens of
//! messages whatever the count. No window here: unit tested.

use std::ops::Range;

/// The items whose span along the scrolling axis crosses `0..length`.
/// `span` gives an item's near and far edge on that axis, in client
/// coordinates; neither goes back as the number grows.
pub fn range(count: usize, length: i32, mut span: impl FnMut(usize) -> (i32, i32)) -> Range<usize> {
    let mut first_where = |from: usize, test: &mut dyn FnMut((i32, i32)) -> bool| {
        let (mut low, mut high) = (from, count);
        while low < high {
            let middle = low + (high - low) / 2;
            if test(span(middle)) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        low
    };
    let start = first_where(0, &mut |(_, far)| far > 0);
    let end = first_where(start, &mut |(near, _)| near >= length);
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_of_a_grid_scrolled_down() {
        // 4 across, cells 100 high, scrolled by 250, a window of 300.
        let span = |at: usize| {
            let near = (at / 4) as i32 * 100 - 250;
            (near, near + 100)
        };
        assert_eq!(range(1000, 300, span), 8..24);
    }

    #[test]
    fn empty_and_short_lists() {
        assert_eq!(range(0, 300, |_| (0, 0)), 0..0);
        assert_eq!(
            range(3, 300, |at| (at as i32 * 10, at as i32 * 10 + 10)),
            0..3
        );
    }

    #[test]
    fn few_questions_for_many_items() {
        let mut asked = 0;
        let found = range(100_000, 600, |at| {
            asked += 1;
            let near = at as i32 * 20 - 1_000_000;
            (near, near + 20)
        });
        assert_eq!(found, 50_000..50_030);
        assert!(asked < 40, "{asked} questions");
    }
}
