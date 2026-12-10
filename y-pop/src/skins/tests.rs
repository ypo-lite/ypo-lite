use super::*;
use crate::theme::BorderOverride;

#[test]
fn theme_native_with_no_overrides_stays_unthemed() {
    assert!(resolve_design(Theme::Native, ThemeOverrides::default()).is_none());
}

#[test]
fn an_override_with_theme_left_native_still_themes_the_popup() {
    let overrides = ThemeOverrides {
        hover_back: Some(Color::rgb(0xff, 0x88, 0x00)),
        ..ThemeOverrides::default()
    };
    let design = resolve_design(Theme::Native, overrides)
        .expect("a colour override with no explicit theme must still resolve to a themed popup");
    assert_eq!(design.selected.back, Color::rgb(0xff, 0x88, 0x00));
}

#[test]
fn an_override_wins_over_the_base_theme_everywhere_else_matches_it() {
    let overrides = ThemeOverrides {
        back: Some(Color::rgb(1, 2, 3)),
        ..ThemeOverrides::default()
    };
    let design = resolve_design(Theme::Default, overrides).expect("theme=\"default\" themes");
    assert_eq!(design.base.back, Color::rgb(1, 2, 3));
    assert_eq!(
        design.base.text, DEFAULT.base.text,
        "every other slot keeps the base theme's value"
    );
}

#[test]
fn a_border_override_replaces_the_whole_border_not_one_field() {
    let overrides = ThemeOverrides {
        border: Some(BorderOverride {
            size: 2,
            round: 12,
            color: Color::rgb(9, 9, 9),
        }),
        ..ThemeOverrides::default()
    };
    let design = resolve_design(Theme::Dark, overrides).expect("theme=\"dark\" themes");
    assert_eq!(design.border.size, 2);
    assert_eq!(design.border.round, 12);
    assert_eq!(design.border.color, Color::rgb(9, 9, 9));
}

#[test]
fn a_gradient_override_replaces_the_base_themes_solid_fill() {
    let overrides = ThemeOverrides {
        background_gradient: Some(GradientOverride {
            start: Color::rgb(1, 2, 3),
            end: Color::rgb(4, 5, 6),
            direction: ConfigGradientDirection::Vertical,
        }),
        ..ThemeOverrides::default()
    };
    let design = resolve_design(Theme::Dark, overrides).expect("theme=\"dark\" themes");
    match design.fill {
        menu::Fill::Gradient(gradient) => {
            assert_eq!(gradient.start, Color::rgb(1, 2, 3));
            assert_eq!(gradient.end, Color::rgb(4, 5, 6));
            assert_eq!(gradient.direction, menu::GradientDirection::Vertical);
        }
        menu::Fill::Solid => {
            panic!("expected the override's gradient, not the base theme's solid fill")
        }
    }
}

#[test]
fn a_margin_override_replaces_the_base_themes_margin() {
    let overrides = ThemeOverrides {
        margin: Some(9),
        ..ThemeOverrides::default()
    };
    let design = resolve_design(Theme::Default, overrides).expect("theme=\"default\" themes");
    assert_eq!(design.margin, 9);
}

#[test]
fn a_padding_override_replaces_the_base_themes_padding() {
    let overrides = ThemeOverrides {
        padding: Some(7),
        ..ThemeOverrides::default()
    };
    let design = resolve_design(Theme::Default, overrides).expect("theme=\"default\" themes");
    assert_eq!(design.padding, 7);
}

/// Pins the three built-in skins to `menu.cpp`'s actual `COLORREF`
/// literals, correctly decoded (`BGR`, not `RGB` — see [`BLUE_ACCENT`]'s
/// doc comment) — a regression test for two mistakes now, not one: the
/// original made-up `LIGHT`/`DARK` values (not PortAL's skins at all),
/// and then the yellow-instead-of-blue channel-order bug in the first
/// attempt to reproduce them for real, caught by the user against a
/// real build.
#[test]
fn the_three_built_in_skins_match_portals_own_documented_values() {
    assert_eq!(DEFAULT.border.size, 1);
    assert_eq!(DEFAULT.border.round, 10);
    assert_eq!(DEFAULT.border.color, Color::rgb(0x96, 0xd9, 0xf9));
    match DEFAULT.fill {
        menu::Fill::Gradient(g) => {
            assert_eq!(g.direction, menu::GradientDirection::Vertical);
            assert_eq!(g.start, Color::rgb(0xff, 0xff, 0xff));
            assert_eq!(g.end, Color::rgb(0x96, 0xd9, 0xf9));
        }
        menu::Fill::Solid => panic!("PortAL's default skin has a background gradient"),
    }

    assert_eq!(FLAT.border.size, 1);
    assert_eq!(FLAT.border.round, 0);
    assert_eq!(FLAT.border.color, Color::rgb(0xa8, 0xd2, 0xfd));
    assert_eq!(FLAT.selected.text, Color::rgb(0x00, 0x00, 0x00));
    assert_eq!(FLAT.selected.back, Color::rgb(0xed, 0xf4, 0xfc));
    assert!(
        matches!(FLAT.fill, menu::Fill::Solid),
        "PortAL's flat skin has no gradient"
    );

    assert_eq!(DARK.border.size, 0);
    assert_eq!(DARK.border.round, 0);
    assert_eq!(DARK.base.text, Color::rgb(0xff, 0xff, 0xff));
    assert_eq!(DARK.base.back, Color::rgb(0x00, 0x00, 0x00));
    match DARK.fill {
        menu::Fill::Gradient(g) => {
            assert_eq!(g.direction, menu::GradientDirection::Horizontal);
            assert_eq!(g.start, Color::rgb(0x96, 0xd9, 0xf9));
            assert_eq!(g.end, Color::rgb(0x00, 0x00, 0x00));
        }
        menu::Fill::Solid => panic!("PortAL's dark skin has a background gradient"),
    }

    assert_eq!(
        DEFAULT.edge,
        Some(menu::EdgeRule::Idle),
        "design1.edge = PORTAL_ST_SEL"
    );
    assert_eq!(FLAT.edge, None, "design2.edge = PORTAL_ST_NONE");
    assert_eq!(
        DARK.edge,
        Some(menu::EdgeRule::Always),
        "design3.edge = PORTAL_ST_ALL"
    );

    assert!(DEFAULT.icon_backdrop.is_none());
    assert!(FLAT.icon_backdrop.is_none());
    let dark_gradient = match DARK.fill {
        menu::Fill::Gradient(g) => g,
        menu::Fill::Solid => unreachable!("checked above"),
    };
    assert_eq!(
        DARK.icon_backdrop,
        Some(dark_gradient),
        "design3's icon_gradiant and background_gradiant are the identical &cg2"
    );
}

/// WCAG's contrast ratio, from 1 (none) to 21 (black on white).
fn contrast(a: Color, b: Color) -> f32 {
    fn luminance(color: Color) -> f32 {
        let channel = |value: u8| {
            let value = f32::from(value) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
    }
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A menu paints the fill and the search window paints `selected.back`,
/// so hover text has to read on both. `DARK` isn't here: its gradient
/// runs from light blue to black, and no one colour reads on both ends.
#[test]
fn hover_text_reads_on_everything_it_is_drawn_over() {
    for (name, design) in [
        ("default", DEFAULT),
        ("flat", FLAT),
        ("graphite", GRAPHITE),
        ("midnight", MIDNIGHT),
        ("sand", SAND),
    ] {
        let mut backs = vec![design.selected.back];
        if let menu::Fill::Gradient(gradient) = design.fill {
            backs.extend([gradient.start, gradient.end]);
        }
        for back in backs {
            let ratio = contrast(design.selected.text, back);
            assert!(ratio >= 4.5, "{name}: {ratio} on {back:?}");
        }
        let ratio = contrast(design.base.text, design.base.back);
        assert!(ratio >= 4.5, "{name}: {ratio} on an idle row");
    }
}

#[test]
fn an_edge_override_replaces_the_base_themes_edge() {
    let overrides = ThemeOverrides {
        edge: Some(ConfigEdgeRule::Hover),
        ..ThemeOverrides::default()
    };
    // `default` has its own `Idle` — confirm the override actually wins.
    let design = resolve_design(Theme::Default, overrides).expect("theme=\"default\" themes");
    assert_eq!(design.edge, Some(menu::EdgeRule::Hover));
}

#[test]
fn an_edge_override_is_not_lost_when_the_base_theme_has_none() {
    let overrides = ThemeOverrides {
        edge: Some(ConfigEdgeRule::Always),
        ..ThemeOverrides::default()
    };
    // `flat` has no edge of its own (`None`) — the override must still
    // come through, not be swallowed by `.or(base.edge)`'s fallback.
    let design = resolve_design(Theme::Flat, overrides).expect("theme=\"flat\" themes");
    assert_eq!(design.edge, Some(menu::EdgeRule::Always));
}

#[test]
fn an_icon_gradient_override_replaces_the_base_themes_icon_backdrop() {
    let overrides = ThemeOverrides {
        icon_gradient: Some(GradientOverride {
            start: Color::rgb(1, 2, 3),
            end: Color::rgb(4, 5, 6),
            direction: ConfigGradientDirection::Vertical,
        }),
        ..ThemeOverrides::default()
    };
    // `default` has no icon backdrop of its own (`None`) — same "not
    // swallowed by the fallback" case as the edge override above.
    let design = resolve_design(Theme::Default, overrides).expect("theme=\"default\" themes");
    let icon_backdrop = design.icon_backdrop.expect("the override set one");
    assert_eq!(icon_backdrop.start, Color::rgb(1, 2, 3));
    assert_eq!(icon_backdrop.end, Color::rgb(4, 5, 6));
    assert_eq!(icon_backdrop.direction, menu::GradientDirection::Vertical);
}

fn search_back(xml: &str) -> Option<Color> {
    let tree = crate::config::load_str(xml, &mut Vec::new()).expect("valid");
    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    resolve_search_design(&tree).map(|design| design.base.back)
}

#[test]
fn search_follows_the_menus_unless_it_says_otherwise() {
    let menus = r#"theme="flat"><skin back-color="ebebeb"/"#;
    let light = Some(Color::rgb(0xeb, 0xeb, 0xeb));
    assert_eq!(
        search_back(&format!("<y-pop {menus}><search/><quit/></y-pop>")),
        light
    );
}

#[test]
fn a_search_theme_does_not_inherit_the_menus_skin() {
    let xml = r#"<y-pop theme="flat"><skin back-color="ebebeb"/>
        <search theme="graphite"/><quit/></y-pop>"#;
    assert_eq!(search_back(xml), Some(GRAPHITE.base.back));
}

#[test]
fn a_search_skin_replaces_the_menus_skin_on_the_menus_theme() {
    let xml = r#"<y-pop theme="dark"><skin back-color="ebebeb"/>
        <search><skin back-color="102030"/></search><quit/></y-pop>"#;
    assert_eq!(search_back(xml), Some(Color::rgb(0x10, 0x20, 0x30)));

    let xml = r#"<y-pop theme="dark"><skin back-color="ebebeb"/>
        <search><skin hover-back-color="102030"/></search><quit/></y-pop>"#;
    assert_eq!(search_back(xml), Some(DARK.base.back));
}

#[test]
fn a_search_skin_of_what_the_window_ignores_does_not_theme_it() {
    let xml = r#"<y-pop><search><skin padding="4"/></search><quit/></y-pop>"#;
    let tree = crate::config::load_str(xml, &mut Vec::new()).expect("valid");
    assert!(resolve_search_design(&tree).is_none());
    assert!(
        tree.warnings
            .iter()
            .any(|warning| warning.contains("padding")),
        "{:?}",
        tree.warnings
    );
}
