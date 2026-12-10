//! Tests of tap and shake detection.

use super::*;

fn held(modifiers: HOT_KEY_MODIFIERS) -> Held {
    Held {
        modifiers: modifiers.0,
        button: false,
    }
}

use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_CONTROL};

const NONE: HOT_KEY_MODIFIERS = HOT_KEY_MODIFIERS(0);

fn ctrl_double() -> Taps {
    Taps::new(vec![(7, Tap::new(TapKey::Ctrl))])
}

/// A press and a release `hold` ms later.
fn tap(taps: &mut Taps, key: TapKey, at: u32, hold: u32) -> Option<u16> {
    taps.key(key, false, true, at);
    taps.key(key, false, false, at + hold)
}

#[test]
fn two_quick_taps_fire() {
    let mut taps = ctrl_double();
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1000, 80), None);
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1250, 80), Some(7));
    // It starts over afterwards.
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1600, 80), None);
}

#[test]
fn a_press_held_too_long_is_not_a_tap() {
    let mut taps = ctrl_double();
    // Press, hold, release, press again: what Windows would count.
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1000, 600), None);
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1700, 80), None);
    // The second one is where a new count begins.
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1900, 80), Some(7));
}

#[test]
fn taps_too_far_apart_do_not_add_up() {
    let mut taps = ctrl_double();
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1000, 80), None);
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1600, 80), None);
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1900, 80), Some(7));
}

#[test]
fn another_key_in_between_or_during_starts_over() {
    let mut taps = ctrl_double();
    tap(&mut taps, TapKey::Ctrl, 1000, 80);
    taps.other();
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1200, 80), None);

    // Ctrl+C: the press is spoiled, and so is the count.
    let mut taps = ctrl_double();
    tap(&mut taps, TapKey::Ctrl, 1000, 80);
    taps.key(TapKey::Ctrl, false, true, 1150);
    taps.other();
    assert_eq!(taps.key(TapKey::Ctrl, false, false, 1220), None);
    assert_eq!(tap(&mut taps, TapKey::Ctrl, 1300, 80), None);
}

#[test]
fn another_modifier_spoils_the_taps() {
    let mut taps = ctrl_double();
    tap(&mut taps, TapKey::Ctrl, 1000, 80);
    // Ctrl+Shift: Shift pressed while Ctrl is down.
    taps.key(TapKey::Ctrl, false, true, 1150);
    taps.key(TapKey::Shift, false, true, 1170);
    taps.key(TapKey::Shift, false, false, 1200);
    assert_eq!(taps.key(TapKey::Ctrl, false, false, 1220), None);
}

#[test]
fn auto_repeat_never_fires() {
    let mut taps = ctrl_double();
    taps.key(TapKey::Ctrl, false, true, 1000);
    for i in 1..20 {
        taps.key(TapKey::Ctrl, false, true, 1000 + 500 + i * 33);
    }
    assert_eq!(taps.key(TapKey::Ctrl, false, false, 2300), None);
}

#[test]
fn a_side_and_a_count_can_be_asked_for() {
    let mut right = Tap::new(TapKey::Shift);
    right.side = Side::Right;
    right.count = 3;
    let mut taps = Taps::new(vec![(1, right)]);
    let mut press = |at: u32, right: bool| {
        taps.key(TapKey::Shift, right, true, at);
        taps.key(TapKey::Shift, right, false, at + 60)
    };
    assert_eq!(press(1000, false), None);
    assert_eq!(press(1200, true), None);
    assert_eq!(press(1400, true), None);
    assert_eq!(press(1600, true), Some(1));
}

/// A pointer path sampled every 8 ms starting at `t0`.
fn path(
    shakes: &mut Shakes,
    modifiers: HOT_KEY_MODIFIERS,
    t0: u32,
    steps: u32,
    at: impl Fn(f32) -> (f32, f32),
) -> Option<u16> {
    let mut fired = None;
    for i in 0..steps {
        let t = t0 + i * 8;
        let (x, y) = at((t - t0) as f32 / 1000.0);
        if let Some(style) = shakes.on_move(x as i32, y as i32, t, || held(modifiers)) {
            fired.get_or_insert(style);
        }
    }
    fired
}

/// Back and forth: 6 half-periods of 300 px in 0.4 s (4500 px/s).
fn back_and_forth(t: f32) -> (f32, f32) {
    let phase = (t * 7.5).fract();
    let x = if phase < 0.5 {
        phase * 2.0
    } else {
        2.0 - phase * 2.0
    };
    (500.0 + x * 300.0, 400.0)
}

fn circle(t: f32) -> (f32, f32) {
    let angle = t * 15.7;
    (800.0 + 200.0 * angle.cos(), 500.0 + 200.0 * angle.sin())
}

#[test]
fn a_horizontal_shake_fires_and_a_slow_sweep_does_not() {
    let mut shakes = Shakes::new(vec![(3, Shake::new(NONE))]);
    assert_eq!(path(&mut shakes, NONE, 10_000, 90, back_and_forth), Some(3));

    let mut shakes = Shakes::new(vec![(3, Shake::new(NONE))]);
    // Across the screen in a second: fast enough, but one direction.
    let sweep = |t: f32| (t * 1800.0, 300.0 + t * 100.0);
    assert_eq!(path(&mut shakes, NONE, 10_000, 120, sweep), None);
}

#[test]
fn a_circle_fires_only_when_asked_for() {
    let mut only_circle = Shake::new(NONE);
    only_circle.shapes = [false, false, true];
    let mut shakes = Shakes::new(vec![(5, only_circle)]);
    assert_eq!(path(&mut shakes, NONE, 10_000, 120, circle), Some(5));

    let mut only_horizontal = Shake::new(NONE);
    only_horizontal.shapes = [true, false, false];
    let mut shakes = Shakes::new(vec![(5, only_horizontal)]);
    assert_eq!(path(&mut shakes, NONE, 10_000, 120, circle), None);

    let mut only_circle = Shake::new(NONE);
    only_circle.shapes = [false, false, true];
    let mut shakes = Shakes::new(vec![(5, only_circle)]);
    assert_eq!(path(&mut shakes, NONE, 10_000, 90, back_and_forth), None);
}

#[test]
fn a_trigger_wants_exactly_its_modifiers() {
    let mut shakes = Shakes::new(vec![(1, Shake::new(MOD_CONTROL))]);
    assert_eq!(path(&mut shakes, NONE, 10_000, 90, back_and_forth), None);
    let mut shakes = Shakes::new(vec![(1, Shake::new(MOD_CONTROL))]);
    assert_eq!(
        path(&mut shakes, MOD_CONTROL, 10_000, 90, back_and_forth),
        Some(1)
    );
    // Strict without a modifier: Ctrl held means the other trigger's.
    let mut shakes = Shakes::new(vec![(2, Shake::new(NONE))]);
    assert_eq!(
        path(&mut shakes, MOD_CONTROL, 10_000, 90, back_and_forth),
        None
    );
}

#[test]
fn a_button_down_is_a_drag_not_a_shake() {
    let mut shakes = Shakes::new(vec![(3, Shake::new(NONE))]);
    let mut fired = None;
    for i in 0..90u32 {
        let t = 10_000 + i * 8;
        let (x, y) = back_and_forth((t - 10_000) as f32 / 1000.0);
        let down = Held {
            modifiers: 0,
            button: true,
        };
        fired = fired.or(shakes.on_move(x as i32, y as i32, t, || down));
    }
    assert_eq!(fired, None);
}

#[test]
fn after_a_detection_it_is_quiet_for_the_cooldown() {
    let mut shakes = Shakes::new(vec![(3, Shake::new(NONE))]);
    let mut count = 0;
    // Two seconds of continuous shaking: the cooldown is one second.
    for i in 0..250u32 {
        let t = 10_000 + i * 8;
        let (x, y) = back_and_forth((t - 10_000) as f32 / 1000.0);
        if shakes
            .on_move(x as i32, y as i32, t, || held(NONE))
            .is_some()
        {
            count += 1;
        }
    }
    assert!((2..=3).contains(&count), "fired {count} times");
}

#[test]
fn the_buffer_wraps_around_a_long_move() {
    // Minutes of slow movement must not overflow or fire.
    let mut shakes = Shakes::new(vec![(3, Shake::new(NONE))]);
    let slow = |t: f32| ((t * 40.0) % 800.0, 300.0);
    assert_eq!(path(&mut shakes, NONE, 5_000, 20_000, slow), None);
}
