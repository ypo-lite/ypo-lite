//! The card's scroll bar, when there is more than it shows: where it is, and
//! what a press and a drag on it do to the list. The arithmetic is
//! `y_core::scrollbar`'s; no window.

use y_core::scrollbar::{Scroll, Thumb, TrackHit};

use super::list::{List, VISIBLE};

/// The strip at the list's right that takes the mouse, and the shortest thumb,
/// in device-independent pixels.
pub(super) const STRIP: f32 = 12.0;
const SHORTEST: f32 = 20.0;

/// The bar's place in the card, in pixels.
#[derive(Clone, Copy)]
pub(super) struct Bar {
    pub left: f32,
    pub top: f32,
    pub length: f32,
    pub scale: f32,
}

impl Bar {
    fn scroll(list: &List) -> Scroll {
        Scroll {
            total: list.shown.len(),
            visible: VISIBLE,
            first: list.top,
        }
    }

    pub(super) fn needed(list: &List) -> bool {
        Self::scroll(list).scrollable()
    }

    /// The thumb, from the track's start.
    pub(super) fn thumb(self, list: &List) -> Option<Thumb> {
        Self::scroll(list).thumb(self.length, SHORTEST * self.scale)
    }

    pub(super) fn holds(self, list: &List, x: i32, y: i32) -> bool {
        Self::needed(list) && x as f32 >= self.left && y as f32 >= self.top
    }

    /// A press at height `y`: on the thumb, how far from its start (to drag
    /// it); beside it, a page that way.
    pub(super) fn press(self, list: &mut List, y: i32) -> Option<f32> {
        let at = y as f32 - self.top;
        let page = VISIBLE as isize - 1;
        match Self::scroll(list).hit(at, self.length, SHORTEST * self.scale)? {
            TrackHit::Thumb(from_start) => return Some(from_start),
            TrackHit::Before => list.scroll(-page),
            TrackHit::After => list.scroll(page),
        }
        None
    }

    /// The thumb, held `from_start` of its start, is dragged to height `y`.
    pub(super) fn drag(self, list: &mut List, y: i32, from_start: f32) {
        let start = y as f32 - self.top - from_start;
        list.top = Self::scroll(list).first_at(start, self.length, SHORTEST * self.scale);
    }
}

#[cfg(test)]
mod tests {
    use super::super::list::Row;
    use super::*;
    use crate::commands::Command;

    #[test]
    fn a_press_pages_or_takes_the_thumb_and_a_drag_scrolls() {
        let rows = (0..48).map(|n| Row::new(Command::Save, format!("row {n}")));
        let mut list = List::new(rows.collect(), Vec::new());
        let bar = Bar {
            left: 500.0,
            top: 40.0,
            length: 336.0,
            scale: 1.0,
        };
        assert!(bar.holds(&list, 505, 50) && !bar.holds(&list, 490, 50));
        assert_eq!(bar.press(&mut list, 370), None);
        assert_eq!(list.top, VISIBLE - 1);
        assert_eq!(bar.press(&mut list, 41), None);
        assert_eq!(list.top, 0);
        let held = bar.press(&mut list, 50).expect("the thumb");
        bar.drag(&mut list, 1000, held);
        assert_eq!(list.top, 48 - VISIBLE, "never past the end");
        bar.drag(&mut list, 0, held);
        assert_eq!(list.top, 0);
    }
}
