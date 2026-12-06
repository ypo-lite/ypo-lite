use super::*;
use crate::config::load_str;
use crate::variables::Variable;

fn builtins() -> Vec<Variable> {
    vec![Variable {
        name: "win".into(),
        value: r"C:\Windows".into(),
    }]
}

#[test]
fn theme_defaults_to_native() {
    let tree = load_str("<y-pop><quit/></y-pop>", &mut builtins()).expect("valid");
    assert_eq!(tree.defaults.theme, Theme::Native);
}

#[test]
fn theme_is_read_when_given() {
    for (value, expected) in [
        ("native", Theme::Native),
        ("default", Theme::Default),
        ("flat", Theme::Flat),
        ("dark", Theme::Dark),
        ("black", Theme::Dark),
        ("graphite", Theme::Graphite),
        ("midnight", Theme::Midnight),
        ("sand", Theme::Sand),
        ("auto", Theme::Auto),
    ] {
        let xml = format!(r#"<y-pop theme="{value}"><quit/></y-pop>"#);
        let tree = load_str(&xml, &mut builtins()).expect("valid");
        assert_eq!(tree.defaults.theme, expected, "theme={value:?}");
        assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    }
}

#[test]
fn an_unknown_theme_warns_and_falls_back_to_native() {
    let tree = load_str(r#"<y-pop theme="neon"><quit/></y-pop>"#, &mut builtins()).expect("valid");

    assert_eq!(tree.defaults.theme, Theme::Native);
    assert!(
        tree.warnings
            .iter()
            .any(|warning| warning.contains("theme")),
        "{:?}",
        tree.warnings
    );
}

#[test]
fn theme_color_overrides_are_read() {
    let tree = load_str(
        r#"<y-pop><skin back-color="101010" hover-back-color="ff8800"/><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    assert_eq!(
        tree.defaults.theme_overrides.back,
        Some(Color::rgb(0x10, 0x10, 0x10))
    );
    assert_eq!(
        tree.defaults.theme_overrides.hover_back,
        Some(Color::rgb(0xff, 0x88, 0x00))
    );
    assert_eq!(tree.defaults.theme_overrides.text, None);
}

#[test]
fn an_invalid_theme_color_warns_and_is_left_unset() {
    let tree = load_str(
        r#"<y-pop><skin text-color="not-a-colour"/><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert_eq!(tree.defaults.theme_overrides.text, None);
    assert!(
        tree.warnings
            .iter()
            .any(|warning| warning.contains("not-a-colour")),
        "{:?}",
        tree.warnings
    );
}

#[test]
fn a_second_skin_is_ignored_with_a_warning() {
    let tree = load_str(
        r#"<y-pop><skin back-color="101010"/><skin back-color="202020"/><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert_eq!(
        tree.defaults.theme_overrides.back,
        Some(Color::rgb(0x10, 0x10, 0x10)),
        "only the first <skin> is read"
    );
    assert!(
        tree.warnings
            .iter()
            .any(|warning| warning.contains("second <skin>")),
        "{:?}",
        tree.warnings
    );
}

#[test]
fn a_border_element_sets_size_round_and_color_together() {
    let tree = load_str(
        r#"<y-pop><skin><border size="2" round="10" color="3a3a3a"/></skin><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    let border = tree
        .defaults
        .theme_overrides
        .border
        .expect("a <border> was given");
    assert_eq!(border.size, 2);
    assert_eq!(border.round, 10);
    assert_eq!(border.color, Color::rgb(0x3a, 0x3a, 0x3a));
}

#[test]
fn a_border_missing_an_attribute_warns_and_is_dropped_entirely() {
    let tree = load_str(
        r#"<y-pop><skin><border size="2" round="10"/></skin><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert_eq!(
        tree.defaults.theme_overrides.border, None,
        "a half-set border is dropped, not defaulted"
    );
    assert!(
        tree.warnings
            .iter()
            .any(|warning| warning.contains("color")),
        "{:?}",
        tree.warnings
    );
}

#[test]
fn a_background_gradient_needs_both_start_and_end() {
    let tree = load_str(
        r#"<y-pop><skin><background-gradient start="000000" end="ffffff" direction="v"/></skin><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    let gradient = tree
        .defaults
        .theme_overrides
        .background_gradient
        .expect("a <background-gradient> was given");
    assert_eq!(gradient.start, Color::rgb(0, 0, 0));
    assert_eq!(gradient.end, Color::rgb(255, 255, 255));
    assert_eq!(gradient.direction, GradientDirection::Vertical);

    let missing_end = load_str(
        r#"<y-pop><skin><background-gradient start="000000"/></skin><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");
    assert_eq!(
        missing_end.defaults.theme_overrides.background_gradient, None,
        "a half-set gradient is dropped, not defaulted"
    );
}

#[test]
fn margin_is_read_off_skin_directly() {
    let tree = load_str(
        r#"<y-pop><skin margin="5"/><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    assert_eq!(tree.defaults.theme_overrides.margin, Some(5));
}

#[test]
fn edge_is_read_off_skin_directly() {
    for (value, expected) in [
        ("idle", EdgeRule::Idle),
        ("hover", EdgeRule::Hover),
        ("always", EdgeRule::Always),
    ] {
        let xml = format!(r#"<y-pop><skin edge="{value}"/><quit/></y-pop>"#);
        let tree = load_str(&xml, &mut builtins()).expect("valid");
        assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
        assert_eq!(
            tree.defaults.theme_overrides.edge,
            Some(expected),
            "edge={value:?}"
        );
    }
}

#[test]
fn separator_is_read_off_skin_directly() {
    for (value, expected) in [
        ("after-icons", Some(SeparatorSpan::AfterIcons)),
        ("full", Some(SeparatorSpan::Full)),
        ("nope", None),
    ] {
        let xml = format!(r#"<y-pop><skin separator="{value}"/><quit/></y-pop>"#);
        let tree = load_str(&xml, &mut builtins()).expect("valid");
        assert_eq!(tree.defaults.theme_overrides.separator, expected);
        assert_eq!(
            tree.warnings.is_empty(),
            expected.is_some(),
            "{:?}",
            tree.warnings
        );
    }
}

#[test]
fn an_unknown_edge_value_warns_and_is_left_unset() {
    let tree = load_str(
        r#"<y-pop><skin edge="sel"/><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert_eq!(
        tree.defaults.theme_overrides.edge, None,
        "PortAL's own \"sel\"/\"unsel\"/\"true\" values are not carried over — see EdgeRule's own doc comment"
    );
    assert!(
        tree.warnings.iter().any(|warning| warning.contains("edge")),
        "{:?}",
        tree.warnings
    );
}

#[test]
fn an_icon_gradient_needs_both_start_and_end() {
    let tree = load_str(
        r#"<y-pop><skin><icon-gradient start="000000" end="ffffff" direction="v"/></skin><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    let gradient = tree
        .defaults
        .theme_overrides
        .icon_gradient
        .expect("an <icon-gradient> was given");
    assert_eq!(gradient.start, Color::rgb(0, 0, 0));
    assert_eq!(gradient.end, Color::rgb(255, 255, 255));
    assert_eq!(gradient.direction, GradientDirection::Vertical);

    let missing_end = load_str(
        r#"<y-pop><skin><icon-gradient start="000000"/></skin><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");
    assert_eq!(
        missing_end.defaults.theme_overrides.icon_gradient, None,
        "a half-set gradient is dropped, not defaulted"
    );
}

/// `<background-gradient>` and `<icon-gradient>` are independent slots
/// on the same `<skin>` — one being set must not be read as, or drop,
/// the other.
#[test]
fn background_gradient_and_icon_gradient_are_independent() {
    let tree = load_str(
        r#"<y-pop><skin>
            <background-gradient start="000000" end="ffffff"/>
            <icon-gradient start="ff0000" end="00ff00"/>
        </skin><quit/></y-pop>"#,
        &mut builtins(),
    )
    .expect("valid");

    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    let background = tree
        .defaults
        .theme_overrides
        .background_gradient
        .expect("set");
    let icon = tree.defaults.theme_overrides.icon_gradient.expect("set");
    assert_eq!(background.start, Color::rgb(0, 0, 0));
    assert_eq!(icon.start, Color::rgb(255, 0, 0));
    assert_eq!(icon.end, Color::rgb(0, 255, 0));
}
