//! The sizes a zoom goes through, a notch or a key at a time: fixed ones, and
//! those the picture and the window give (the whole picture seen, as wide as
//! the window, the window covered).

use crate::view::{LIMITS, Mode};

/// The fixed sizes, in percent, unless the settings give others.
pub const PERCENTS: [f64; 22] = [
    2.0, 5.0, 10.0, 15.0, 25.0, 33.33, 50.0, 66.67, 75.0, 100.0, 125.0, 150.0, 200.0, 300.0, 400.0,
    600.0, 800.0, 1200.0, 1600.0, 2000.0, 2400.0, 3200.0,
];

/// A fixed size this close to a computed one is left out: a step between the
/// two would hardly be seen.
const NEAR: f64 = 0.03;
/// Two sizes this close are the same one.
const SAME: f64 = 0.005;

fn apart(a: f64, b: f64) -> f64 {
    (a / b - 1.0).abs()
}

/// Whether two zooms show the same size: more than one name can then stand for
/// what is seen.
pub fn same(a: f64, b: f64) -> bool {
    apart(a, b) < SAME
}

/// The computed sizes of a picture of `natural` in `room`, each with the mode
/// that gives it, so that it follows the window afterwards.
pub fn computed(natural: (u32, u32), room: (u32, u32)) -> Vec<(f64, Mode)> {
    let across = Mode::Width.scale(natural, room);
    let cover = Mode::Fill.scale(natural, room);
    let whole = Mode::Whole.scale(natural, room);
    let mut found: Vec<(f64, Mode)> = Vec::new();
    let named = [
        (whole, Mode::Whole),
        (across, Mode::Width),
        (cover, Mode::Fill),
    ];
    for (scale, mode) in named {
        let within = (LIMITS.0..=LIMITS.1).contains(&scale);
        if within && found.iter().all(|&(s, _)| !same(scale, s)) {
            found.push((scale, mode));
        }
    }
    found
}

/// Every size a step stops at, smallest first. 100 % stays beside a computed
/// size close to it.
fn stops(percents: &[f64], natural: (u32, u32), room: (u32, u32)) -> Vec<(f64, Mode)> {
    let mut stops = computed(natural, room);
    let computed = stops.len();
    for &percent in percents {
        let scale = (percent / 100.0).clamp(LIMITS.0, LIMITS.1);
        let near = if percent == 100.0 { SAME } else { NEAR };
        if stops[..computed]
            .iter()
            .all(|&(s, _)| apart(scale, s) >= near)
        {
            stops.push((scale, Mode::Zoom(scale)));
        }
    }
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    stops
}

/// The next stop from `scale`, closer or further; none past the last one.
pub fn next(
    percents: &[f64],
    scale: f64,
    closer: bool,
    natural: (u32, u32),
    room: (u32, u32),
) -> Option<Mode> {
    let stops = stops(percents, natural, room);
    let found = if closer {
        stops.iter().find(|&&(s, _)| s > scale * (1.0 + SAME))
    } else {
        stops.iter().rev().find(|&&(s, _)| s < scale * (1.0 - SAME))
    };
    found.map(|&(_, mode)| mode)
}

/// Where `scale` is along a slider going from the smallest zoom to the largest,
/// from 0 to 1. Equal ratios take equal lengths.
pub fn position(scale: f64) -> f64 {
    ((scale / LIMITS.0).ln() / (LIMITS.1 / LIMITS.0).ln()).clamp(0.0, 1.0)
}

/// The mode of the slider at `at`: a computed size or 100 % if it is close.
pub fn at_position(at: f64, natural: (u32, u32), room: (u32, u32)) -> Mode {
    /// How close, in lengths of the slider.
    const SNAP: f64 = 0.012;
    let mut marks = computed(natural, room);
    marks.push((1.0, Mode::Zoom(1.0)));
    let off = |scale: f64| (position(scale) - at).abs();
    match marks
        .into_iter()
        .min_by(|a, b| off(a.0).total_cmp(&off(b.0)))
    {
        Some((scale, mode)) if off(scale) < SNAP => mode,
        _ => Mode::Zoom(LIMITS.0 * (LIMITS.1 / LIMITS.0).powf(at.clamp(0.0, 1.0))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHOTO: (u32, u32) = (4000, 3000);
    const ROOM: (u32, u32) = (1000, 800);

    fn step(from: f64, closer: bool) -> Option<Mode> {
        next(&PERCENTS, from, closer, PHOTO, ROOM)
    }

    #[test]
    fn a_step_goes_through_the_fixed_and_the_computed_sizes() {
        // Whole at 25 %, the window covered at 26.7 %.
        assert_eq!(step(0.15, true), Some(Mode::Whole));
        assert_eq!(step(0.25, true), Some(Mode::Fill));
        assert_eq!(step(800.0 / 3000.0, true), Some(Mode::Zoom(0.3333)));
        assert_eq!(step(0.3333, false), Some(Mode::Fill));
        assert_eq!(step(0.9, true), Some(Mode::Zoom(1.0)));
        assert_eq!(step(32.0, true), None);
        assert_eq!(step(0.02, false), None);
    }

    #[test]
    fn a_small_picture_can_be_brought_to_the_window() {
        let found = computed((100, 100), ROOM);
        assert_eq!(found, [(8.0, Mode::Whole), (10.0, Mode::Width)]);
        // It is first shown at 100 %; "Fit" enlarges it.
        assert_eq!(Mode::Fit.scale((100, 100), ROOM), 1.0);
        assert_eq!(Mode::Whole.scale((100, 100), ROOM), 8.0);
    }

    #[test]
    fn the_slider_snaps_and_comes_back() {
        assert_eq!(at_position(position(1.01), PHOTO, ROOM), Mode::Zoom(1.0));
        assert_eq!(at_position(position(0.251), PHOTO, ROOM), Mode::Whole);
        let Mode::Zoom(zoom) = at_position(position(2.0), PHOTO, ROOM) else {
            panic!("a free zoom");
        };
        assert!(apart(zoom, 2.0) < 1e-6);
    }
}
