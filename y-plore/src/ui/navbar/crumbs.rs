//! The breadcrumb's layout: which parts are shown for the segments' widths, and
//! what the pointer can be over. Pure, tested.

use y_plore::controls::paint::Rect;

/// What is under the pointer in the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Hit {
    None,
    /// The sidebar's toggle, left of the history buttons.
    Sidebar,
    /// The second pane's toggle, while the tab has one (dual pane).
    SecondPane,
    Back,
    Forward,
    Up,
    Overflow,
    Segment(usize),
    Chevron(usize),
    Empty,
}

/// The parts of the breadcrumb, left to right, for segments that are
/// `widths` wide (text and padding): the leading ones that do not fit fold
/// into one overflow button, and an empty end is kept to click on.
pub(super) fn crumb_parts(widths: &[f32], boxed: Rect, scale: f32) -> Vec<(Hit, Rect)> {
    let s = |v: f32| v * scale;
    let chevron = s(18.0);
    let room = boxed.w - s(12.0) - s(48.0);
    let mut first = 0;
    let total = |from: usize| widths[from..].iter().map(|w| w + chevron).sum::<f32>();
    if total(0) > room {
        first = 1;
        while first + 1 < widths.len() && total(first) + s(26.0) > room {
            first += 1;
        }
    }
    let mut parts = Vec::new();
    let mut x = boxed.x + s(4.0);
    let (y, h) = (boxed.y + s(3.0), boxed.h - s(6.0));
    if first > 0 {
        parts.push((Hit::Overflow, Rect::new(x, y, s(24.0), h)));
        x += s(26.0);
    }
    for (index, w) in widths.iter().enumerate().skip(first) {
        parts.push((Hit::Segment(index), Rect::new(x, y, *w, h)));
        x += w;
        parts.push((Hit::Chevron(index), Rect::new(x, y, chevron, h)));
        x += chevron;
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(width: f32) -> Rect {
        Rect::new(100.0, 5.0, width, 30.0)
    }

    #[test]
    fn a_short_path_shows_every_segment_with_its_chevron() {
        let parts = crumb_parts(&[40.0, 50.0, 60.0], boxed(800.0), 1.0);
        let segments = parts
            .iter()
            .filter(|(h, _)| matches!(h, Hit::Segment(_)))
            .count();
        let chevrons = parts
            .iter()
            .filter(|(h, _)| matches!(h, Hit::Chevron(_)))
            .count();
        assert_eq!((segments, chevrons), (3, 3));
        assert!(!parts.iter().any(|(h, _)| *h == Hit::Overflow));
    }

    #[test]
    fn a_long_path_folds_its_first_segments_into_an_overflow_button() {
        let widths = [60.0; 12];
        let parts = crumb_parts(&widths, boxed(400.0), 1.0);
        assert_eq!(parts[0].0, Hit::Overflow);
        // The last segment is always there, and the parts stay in the box.
        assert!(parts.iter().any(|(h, _)| *h == Hit::Segment(11)));
        let right = boxed(400.0).x + 400.0;
        assert!(parts.iter().all(|(_, r)| r.x + r.w <= right));
        // Some of the segments are folded, none duplicated.
        let first = parts
            .iter()
            .find_map(|(h, _)| match h {
                Hit::Segment(i) => Some(*i),
                _ => None,
            })
            .unwrap();
        assert!(first > 0);
    }

    #[test]
    fn an_empty_end_is_kept_to_click_on() {
        let parts = crumb_parts(&[60.0; 6], boxed(500.0), 1.0);
        let end = parts.last().map(|(_, r)| r.x + r.w).unwrap();
        assert!(
            end <= boxed(500.0).x + 500.0 - 48.0,
            "room left at the right"
        );
    }

    #[test]
    fn the_overflow_keeps_at_least_the_last_segment() {
        let parts = crumb_parts(&[300.0, 300.0], boxed(100.0), 1.0);
        assert!(parts.iter().any(|(h, _)| *h == Hit::Segment(1)));
    }
}
