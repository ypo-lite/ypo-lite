//! The path bar: which parts of the breadcrumb are shown for the segments'
//! widths and what the pointer can be over (pure, tested), and how its
//! buttons, fields and crumbs are painted. The bar itself, and what a click
//! does, are the application's.

use y_core::frame::Palette;

use crate::controls::paint::{Align, Font, Gdi, Rect, Rgba};

/// What is under the pointer in the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    None,
    /// The sidebar's toggle, left of the history buttons.
    Sidebar,
    /// The second pane's toggle, while the tab has one (dual pane).
    SecondPane,
    Back,
    Forward,
    Up,
    /// The button of the other commands' menu, at the bar's right end.
    More,
    /// The settings button, right of it.
    Settings,
    Overflow,
    /// The other pane's path, in the split address bar.
    OtherPane,
    Segment(usize),
    Chevron(usize),
    Empty,
}

/// The parts of the breadcrumb, left to right, for segments that are
/// `widths` wide (text and padding): the leading ones that do not fit fold
/// into one overflow button, and an empty end is kept to click on.
pub fn crumb_parts(widths: &[f32], boxed: Rect, scale: f32) -> Vec<(Hit, Rect)> {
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

/// The sizes the bar is painted with, scaled.
pub struct Sizes {
    /// A lit button's or crumb's corners.
    pub radius: f32,
    pub ui: f32,
    pub icon: f32,
    pub chevron: f32,
}

/// The buttons at the bar's left, `states` saying which are enabled.
pub fn paint_buttons(
    p: &mut Gdi,
    buttons: &[(Hit, Rect)],
    states: &[bool],
    hovered: Hit,
    colors: &Palette,
    sizes: &Sizes,
) {
    let disabled = colors.text.with_alpha(90);
    for ((hit, rect), on) in buttons.iter().zip(states) {
        if *hit == hovered && *on {
            p.fill(*rect, sizes.radius, colors.hover);
        }
        let glyph = match hit {
            Hit::Sidebar => "\u{E8A0}",
            Hit::SecondPane => "\u{E8A1}",
            Hit::Back => "\u{E72B}",
            Hit::Forward => "\u{E72A}",
            Hit::More => "\u{E712}",
            Hit::Settings => "\u{E713}",
            _ => "\u{E74A}",
        };
        p.text(
            *rect,
            glyph,
            Font::Icon,
            sizes.icon,
            if *on { colors.text } else { disabled },
            Align::Center,
        );
    }
}

/// A text field's look: its border `edge`, `fill` inside.
pub fn field(p: &mut Gdi, rect: Rect, radius: f32, edge: Rgba, fill: Rgba) {
    p.fill(rect, radius, edge);
    p.fill(
        Rect::new(rect.x + 1.0, rect.y + 1.0, rect.w - 2.0, rect.h - 2.0),
        radius - 1.0,
        fill,
    );
}

/// The breadcrumb: the overflow mark, the folders' names and the chevrons
/// between them.
pub fn paint_crumbs(
    p: &mut Gdi,
    crumbs: &[(Hit, Rect)],
    labels: &[String],
    hovered: Hit,
    colors: &Palette,
    sizes: &Sizes,
) {
    for (hit, rect) in crumbs {
        if *hit == hovered {
            p.fill(*rect, sizes.radius, colors.hover);
        }
        match hit {
            Hit::Overflow => p.text(
                *rect,
                "\u{00AB}",
                Font::Ui,
                sizes.ui,
                colors.text,
                Align::Center,
            ),
            Hit::Segment(i) => p.text(
                *rect,
                &labels[*i],
                Font::Ui,
                sizes.ui,
                colors.text,
                Align::Center,
            ),
            Hit::Chevron(_) => p.text(
                *rect,
                "\u{E76C}",
                Font::Icon,
                sizes.chevron,
                colors.text,
                Align::Center,
            ),
            _ => {}
        }
    }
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
