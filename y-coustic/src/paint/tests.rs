//! Tests of `paint`: the shapes, the colours and the rendered pictures.

use super::*;

#[test]
fn the_bar_is_empty_at_silence_and_full_at_one() {
    assert_eq!(fill_width(0.0, 100, 6), 0);
    assert_eq!(fill_width(1.0, 100, 6), 100);
    assert_eq!(fill_width(0.5, 100, 6), 50);
}

#[test]
fn a_nearly_silent_bar_keeps_its_rounded_end() {
    assert_eq!(fill_width(0.01, 100, 6), 6);
}

#[test]
fn waves_follow_the_level_and_vanish_when_muted() {
    assert_eq!(waves(0.0, false), 0);
    assert_eq!(waves(0.2, false), 1);
    assert_eq!(waves(0.5, false), 2);
    assert_eq!(waves(1.0, false), 2);
    assert_eq!(waves(1.0, true), 0);
}

#[test]
fn the_glyph_has_a_body_and_a_cross_only_when_muted() {
    assert!(in_speaker(0.18, 0.5, 0, false));
    assert!(!in_speaker(0.76, 0.5, 0, false));
    assert!(in_speaker(0.76, 0.5, 0, true)); // the cross' centre
    assert!(!in_speaker(0.5, 0.05, 2, false));
}

#[test]
fn the_microphone_glyph_is_slashed_only_when_muted() {
    assert!(in_microphone(0.5, 0.35, false)); // the capsule
    assert!(in_microphone(0.5, 0.84, false)); // the base
    assert!(!in_microphone(0.15, 0.15, false));
    assert!(in_microphone(0.5, 0.52, true)); // the middle of the slash
    assert!(!in_microphone(0.2, 0.9, true));
    assert!(!in_microphone(0.8, 0.2, true));
}

#[test]
fn the_glyph_follows_the_kind() {
    assert!(in_glyph(Kind::Master, 0.18, 0.5, 0, false)); // speaker body
    assert!(!in_glyph(Kind::Mic, 0.18, 0.5, 0, false));
    assert!(in_glyph(Kind::Mic, 0.5, 0.35, 0, false));
}

#[test]
fn each_missing_device_has_its_own_message() {
    assert_eq!(missing_text(Kind::Mic), "No microphone");
    assert_ne!(missing_text(Kind::Master), missing_text(Kind::Mic));
}

#[test]
fn a_wave_only_shows_when_asked_for() {
    // On the inner ring, level with the cone's mouth.
    assert!(in_speaker(0.5 + 0.24, 0.5, 1, false));
    assert!(!in_speaker(0.5 + 0.24, 0.5, 0, false));
    assert!(in_speaker(0.5 + 0.38, 0.5, 2, false));
    assert!(!in_speaker(0.5 + 0.38, 0.5, 1, false));
}

#[test]
fn a_capsule_is_round_at_both_ends() {
    assert!(in_capsule(50.0, 3.0, 100.0, 6.0));
    assert!(in_capsule(3.0, 3.0, 100.0, 6.0));
    assert!(!in_capsule(0.2, 0.2, 100.0, 6.0)); // outside the corner arc
    assert!(!in_capsule(99.8, 5.8, 100.0, 6.0));
}

#[test]
fn mixing_blends_toward_the_colour() {
    let below = 0xFF00_0000;
    assert_eq!(mix(below, Color::rgb(200, 100, 50), 0.0), below);
    assert_eq!(mix(below, Color::rgb(200, 100, 50), 1.0), 0xFFC8_6432);
    assert_eq!(mix(below, Color::rgb(200, 100, 50), 0.5), 0xFF64_3219);
}

#[test]
fn a_ring_is_a_band_and_its_arc_runs_clockwise_from_the_top() {
    // On the band at the right (a quarter turn), not in the middle or outside.
    assert!(in_ring(40.0, 0.0, 44.0, 8.0));
    assert!(!in_ring(0.0, 0.0, 44.0, 8.0));
    assert!(!in_ring(50.0, 0.0, 44.0, 8.0));
    // A quarter: the top and the right are filled, the bottom and the left are not.
    assert!(in_arc(0.0, -40.0, 44.0, 8.0, 0.25));
    assert!(in_arc(40.0, 0.0, 44.0, 8.0, 0.25));
    assert!(!in_arc(0.0, 40.0, 44.0, 8.0, 0.25));
    assert!(!in_arc(-40.0, 0.0, 44.0, 8.0, 0.25));
    // Everything at full, a rounded start even at a sliver.
    assert!(in_arc(-40.0, 0.0, 44.0, 8.0, 1.0));
    assert!(in_arc(0.0, -40.0, 44.0, 8.0, 0.001));
}

#[test]
fn a_skin_scales_by_size_then_by_dpi_and_keeps_its_window_when_only_drawn_things_change() {
    let mut settings = config::HudConfig::default();
    let skin = Skin::of(&settings);
    assert_eq!(skin.px(96, 100), 100);
    assert_eq!(skin.px(192, 100), 200);
    settings.scale = 150;
    assert_eq!(Skin::of(&settings).px(96, 100), 150);

    let base = Skin::of(&config::HudConfig::default());
    let drawn = Skin::of(&config::HudConfig {
        radius: 0,
        border: 3,
        opacity: 50,
        ..config::HudConfig::default()
    });
    assert!(base.same_window(&drawn));
    for different in [
        config::HudConfig {
            style: Style::Ring,
            ..config::HudConfig::default()
        },
        config::HudConfig {
            scale: 200,
            ..config::HudConfig::default()
        },
        config::HudConfig {
            font: "Consolas".into(),
            ..config::HudConfig::default()
        },
        config::HudConfig {
            interactive: false,
            ..config::HudConfig::default()
        },
    ] {
        assert!(!base.same_window(&Skin::of(&different)));
    }
}

mod colours {
    use super::*;
    use config::{Colors, Tint};

    #[test]
    fn a_colour_reaches_its_kind_and_the_general_accent_spares_the_microphone() {
        let green = Color::rgb(0, 255, 0);
        let blue = Color::rgb(0, 0, 255);
        let colors = Colors {
            all: Tint {
                accent: Some(green),
                ..Tint::default()
            },
            application: Tint {
                accent: Some(blue),
                ..Tint::default()
            },
            ..Colors::default()
        };
        assert_eq!(Palette::current(Kind::Master, false, &colors).fill, green);
        assert_eq!(Palette::current(Kind::App, false, &colors).fill, blue);
        let mic = Palette::current(Kind::Mic, false, &colors).fill;
        assert_ne!(mic, green);
        assert_eq!(
            mic,
            Palette::current(Kind::Mic, false, &Colors::default()).fill
        );

        let own = Colors {
            microphone: Tint {
                accent: Some(blue),
                ..Tint::default()
            },
            ..colors
        };
        assert_eq!(Palette::current(Kind::Mic, false, &own).fill, blue);
        // Muted is its own colour, not the accent.
        assert_ne!(Palette::current(Kind::Master, true, &colors).fill, green);
    }
}

mod render {
    use super::*;
    use crate::config::HudConfig;

    fn state(level: Level, muted: bool) -> Option<State> {
        Some(State { level, muted })
    }

    fn pixel(picture: &Rendered, x: i32, y: i32) -> u32 {
        picture.pixels[(y * picture.width + x) as usize]
    }

    fn opaque(color: Color) -> u32 {
        0xFF00_0000 | (u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b)
    }

    #[test]
    fn each_style_is_drawn_at_its_own_size_scaled_by_size_and_dpi() {
        for style in [
            Style::Bar,
            Style::VBar,
            Style::Ring,
            Style::Text,
            Style::Compact,
        ] {
            let settings = HudConfig {
                style,
                ..HudConfig::default()
            };
            let (width, height) = layout::design_size(style);
            let picture =
                render(&settings, Kind::Master, state(0.5, false), None, true, 96).unwrap();
            assert_eq!(
                (picture.width, picture.height),
                (width, height),
                "{style:?}"
            );
            assert_eq!(picture.pixels.len(), (width * height) as usize);

            let scaled = HudConfig {
                scale: 150,
                ..settings
            };
            let big = render(&scaled, Kind::Master, state(0.5, false), None, true, 192).unwrap();
            assert_eq!(big.width, width * 3, "{style:?}");
        }
    }

    #[test]
    fn the_bar_fills_as_far_as_the_level_and_in_the_colour_of_its_kind() {
        let settings = HudConfig::default();
        let (width, height) = layout::design_size(settings.style);
        let geometry = Geometry::new(settings.style, width, height, false, |length| length);
        let track = geometry.track.expect("the bar style has a track");
        let probe = (
            track.left + (track.right - track.left) * 4 / 5,
            (track.top + track.bottom) / 2,
        );

        let palette = Palette::for_theme(true, Kind::Master, false, &settings.colors);
        let high = render(&settings, Kind::Master, state(0.95, false), None, true, 96).unwrap();
        let low = render(&settings, Kind::Master, state(0.10, false), None, true, 96).unwrap();
        assert_eq!(pixel(&high, probe.0, probe.1), opaque(palette.fill));
        assert_eq!(pixel(&low, probe.0, probe.1), opaque(palette.track));

        // A live microphone is red, not the master's blue.
        let mic = render(&settings, Kind::Mic, state(0.95, false), None, true, 96).unwrap();
        let red = Palette::for_theme(true, Kind::Mic, false, &settings.colors);
        assert_eq!(pixel(&mic, probe.0, probe.1), opaque(red.fill));
        assert_ne!(red.fill, palette.fill);
    }

    #[test]
    fn the_theme_and_the_colours_come_from_the_caller_not_from_windows() {
        let settings = HudConfig::default();
        let dark = render(&settings, Kind::Master, state(0.5, false), None, true, 96).unwrap();
        let light = render(&settings, Kind::Master, state(0.5, false), None, false, 96).unwrap();
        // Left of the glyph, mid height: nothing is drawn there, only the panel.
        let at = (4, dark.height / 2);
        assert_eq!(
            pixel(&dark, at.0, at.1),
            opaque(Palette::for_theme(true, Kind::Master, false, &settings.colors).panel)
        );
        assert_eq!(
            pixel(&light, at.0, at.1),
            opaque(Palette::for_theme(false, Kind::Master, false, &settings.colors).panel)
        );

        let mut tinted = HudConfig::default();
        tinted.colors.all.panel = Some(Color::rgb(0x12, 0x34, 0x56));
        let custom = render(&tinted, Kind::Master, state(0.5, false), None, true, 96).unwrap();
        assert_eq!(
            pixel(&custom, at.0, at.1),
            opaque(Color::rgb(0x12, 0x34, 0x56))
        );
    }

    #[test]
    fn the_corners_are_cut_by_the_radius() {
        let round = HudConfig {
            radius: 12,
            ..HudConfig::default()
        };
        let square = HudConfig {
            radius: 0,
            ..HudConfig::default()
        };
        let rounded = render(&round, Kind::Master, state(0.5, false), None, true, 96).unwrap();
        let sharp = render(&square, Kind::Master, state(0.5, false), None, true, 96).unwrap();
        assert_eq!(pixel(&rounded, 0, 0) >> 24, 0, "the corner is transparent");
        assert_eq!(pixel(&sharp, 0, 0) >> 24, 0xFF, "no radius, no cut");
    }

    #[test]
    fn a_picture_comes_out_as_a_png() {
        let png = render_png(
            &HudConfig::default(),
            Kind::Master,
            state(0.4, false),
            None,
            true,
            96,
        )
        .expect("a PNG");
        assert_eq!(&png[1..4], b"PNG");
        // No device: a message instead of a bar, still a picture.
        assert!(render_png(&HudConfig::default(), Kind::Mic, None, None, false, 96).is_some());
    }
}
