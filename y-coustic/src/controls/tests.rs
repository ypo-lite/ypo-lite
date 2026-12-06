//! Tests of `controls`.

use super::*;

fn key(text: &str) -> Option<Hotkey> {
    Some(Hotkey::parse(text).expect("valid"))
}

fn media_group(plain: Plain, scope: Scope) -> KeysGroup {
    KeysGroup {
        up: key("VolumeUp"),
        down: key("VolumeDown"),
        mute: key("VolumeMute"),
        plain,
        scope,
    }
}

fn numpad_group(scope: Scope) -> KeysGroup {
    KeysGroup {
        up: key("Win+NumAdd"),
        down: key("Win+NumSub"),
        mute: key("Win+Numpad0"),
        plain: Plain::Windows,
        scope,
    }
}

fn layer(modifiers: u32, target: Target) -> Layer {
    Layer { modifiers, target }
}

/// The bare keys on the master, Shift on the microphone.
fn layers() -> Scope {
    Scope::Layers(vec![
        layer(0, Target::Master),
        layer(MOD_SHIFT.0, Target::Mic),
    ])
}

fn controls(keys: Vec<KeysGroup>) -> Controls {
    Controls { keys }
}

fn texts(bindings: &[Binding]) -> Vec<String> {
    bindings
        .iter()
        .map(|b| format!("{} {} {}", b.hotkey, b.action.name(), b.target.name()))
        .collect()
}

#[test]
fn plain_windows_leaves_the_bare_media_keys_alone() {
    let controls = controls(vec![media_group(Plain::Windows, layers())]);
    let (bindings, warnings) = expand(&[], &controls);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        texts(&bindings),
        [
            "Shift+VolumeUp volume-up mic",
            "Shift+VolumeDown volume-down mic",
            "Shift+VolumeMute mute mic",
        ]
    );
}

#[test]
fn plain_replace_takes_the_bare_media_keys() {
    let controls = controls(vec![media_group(Plain::Replace, layers())]);
    let (bindings, warnings) = expand(&[], &controls);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(bindings.len(), 6);
    assert!(texts(&bindings).contains(&"VolumeUp volume-up master".to_owned()));
    assert!(texts(&bindings).contains(&"Shift+VolumeMute mute mic".to_owned()));
}

#[test]
fn media_keys_use_the_hook_only_and_the_others_do_not() {
    let controls = controls(vec![
        media_group(Plain::Replace, layers()),
        numpad_group(layers()),
    ]);
    let (bindings, _) = expand(&[], &controls);
    assert_eq!(bindings.len(), 12);
    for binding in &bindings {
        let media = is_media_key(binding.hotkey.key);
        assert_eq!(binding.hook_only, media, "{}", binding.hotkey);
    }
}

#[test]
fn a_group_that_is_not_media_gets_every_one_of_its_layers() {
    // `plain` has nothing to say about it: its bare keys already carry Win.
    let controls = controls(vec![numpad_group(layers())]);
    let (bindings, warnings) = expand(&[], &controls);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        texts(&bindings),
        [
            "Win+NumAdd volume-up master",
            "Win+NumSub volume-down master",
            "Win+Numpad0 mute master",
            "Win+Shift+NumAdd volume-up mic",
            "Win+Shift+NumSub volume-down mic",
            "Win+Shift+Numpad0 mute mic",
        ]
    );
}

#[test]
fn a_group_with_a_target_controls_that_and_nothing_else() {
    let mute = KeysGroup {
        up: None,
        down: None,
        mute: key("Win+Alt+M"),
        plain: Plain::Windows,
        scope: Scope::Target(Target::Mic),
    };
    let focused = KeysGroup {
        up: key("Win+Alt+PageUp"),
        down: key("Win+Alt+PageDown"),
        mute: None,
        plain: Plain::Windows,
        scope: Scope::Target(Target::Focused),
    };
    let (bindings, warnings) = expand(&[], &controls(vec![mute, focused]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        texts(&bindings),
        [
            "Win+Alt+M mute mic",
            "Win+Alt+PageUp volume-up focused",
            "Win+Alt+PageDown volume-down focused",
        ]
    );
}

#[test]
fn groups_do_not_share_layers() {
    // The media group has three layers, the microphone's mute has none of
    // them: the keys of one are not crossed with the layers of the other.
    let media = media_group(
        Plain::Replace,
        Scope::Layers(vec![
            layer(0, Target::Master),
            layer(MOD_SHIFT.0, Target::Mic),
            layer(MOD_CONTROL.0, Target::Focused),
        ]),
    );
    let mute = KeysGroup {
        up: None,
        down: None,
        mute: key("Win+Alt+M"),
        plain: Plain::Windows,
        scope: Scope::Target(Target::Mic),
    };
    let (bindings, warnings) = expand(&[], &controls(vec![media, mute]));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(bindings.len(), 9 + 1);
    assert_eq!(
        bindings
            .iter()
            .filter(|b| b.hotkey.to_string() == "Win+Alt+M")
            .count(),
        1
    );
}

#[test]
fn a_target_is_the_one_layer_with_no_modifier() {
    assert_eq!(
        Scope::Target(Target::Mic).layers(),
        vec![layer(0, Target::Mic)]
    );
    assert!(Scope::default().layers().is_empty());
}

#[test]
fn a_group_with_only_some_keys_expands_only_those() {
    let group = KeysGroup {
        up: key("F11"),
        down: None,
        mute: key("F10"),
        plain: Plain::Windows,
        scope: Scope::Layers(vec![layer(MOD_CONTROL.0, Target::Master)]),
    };
    let (bindings, _) = expand(&[], &controls(vec![group]));
    assert_eq!(
        texts(&bindings),
        ["Ctrl+F11 volume-up master", "Ctrl+F10 mute master"]
    );
}

#[test]
fn the_original_modifiers_survive_the_expansion() {
    let controls = controls(vec![numpad_group(Scope::Layers(vec![layer(
        MOD_CONTROL.0 | MOD_SHIFT.0,
        Target::Mic,
    )]))]);
    let (bindings, _) = expand(&[], &controls);
    assert_eq!(bindings[0].hotkey.to_string(), "Win+Ctrl+Shift+NumAdd");
    // `Hotkey::parse` set no-repeat; the expansion keeps it.
    assert!(bindings[0].hotkey.modifiers.0 & MOD_NOREPEAT.0 != 0);
}

#[test]
fn a_collision_keeps_the_first_use_and_names_the_group_of_the_second() {
    let single = Binding {
        hotkey: Hotkey::parse("Shift+VolumeUp").unwrap(),
        action: Action::Mute,
        target: Target::Master,
        hook_only: true,
    };
    let controls = controls(vec![media_group(Plain::Windows, layers())]);
    let (bindings, warnings) = expand(&[single], &controls);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("Shift+VolumeUp"));
    assert!(warnings[0].contains("the keys VolumeUp / VolumeDown / VolumeMute"));
    assert_eq!(bindings.len(), 3);
    assert_eq!(bindings[0].action, Action::Mute, "the single one wins");
}

#[test]
fn two_singles_on_one_key_collide_too() {
    let one = Binding {
        hotkey: Hotkey::parse("Win+F1").unwrap(),
        action: Action::Mute,
        target: Target::Master,
        hook_only: false,
    };
    let (bindings, warnings) = expand(&[one, one], &Controls::default());
    assert_eq!(bindings.len(), 1);
    assert_eq!(warnings.len(), 1);
}

#[test]
fn two_groups_on_one_key_collide_and_the_first_wins() {
    let first = numpad_group(Scope::Target(Target::Master));
    let second = numpad_group(Scope::Target(Target::Mic));
    let (bindings, warnings) = expand(&[], &controls(vec![first, second]));
    assert_eq!(bindings.len(), 3);
    assert!(bindings.iter().all(|b| b.target == Target::Master));
    assert_eq!(warnings.len(), 3, "{warnings:?}");
}

#[test]
fn an_alt_layer_is_kept_and_warned_about_with_its_group() {
    let controls = controls(vec![numpad_group(Scope::Layers(vec![layer(
        MOD_ALT.0,
        Target::Master,
    )]))]);
    let (bindings, warnings) = expand(&[], &controls);
    assert_eq!(bindings.len(), 3);
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("Alt"));
    assert!(warnings[0].contains("Win+NumAdd"));
}

#[test]
fn a_layer_on_an_application_is_expanded_without_a_warning() {
    let scope = Scope::Layers(vec![
        layer(MOD_CONTROL.0, Target::Focused),
        layer(MOD_SHIFT.0, Target::Mic),
    ]);
    let controls = controls(vec![
        media_group(Plain::Windows, scope.clone()),
        numpad_group(scope),
    ]);
    let (bindings, warnings) = expand(&[], &controls);
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        bindings
            .iter()
            .filter(|b| b.target == Target::Focused)
            .count(),
        6
    );
    assert_eq!(
        bindings.iter().filter(|b| b.target == Target::Mic).count(),
        6
    );
    assert_eq!(bindings.len(), 12);
}

#[test]
fn every_binding_and_every_problem_knows_where_it_comes_from() {
    let single = Binding {
        hotkey: Hotkey::parse("Shift+VolumeUp").unwrap(),
        action: Action::Mute,
        target: Target::Master,
        hook_only: true,
    };
    let alt = KeysGroup {
        up: key("F1"),
        down: None,
        mute: None,
        plain: Plain::Windows,
        scope: Scope::Layers(vec![layer(MOD_ALT.0, Target::Master)]),
    };
    let nothing = media_group(Plain::Windows, Scope::default());
    let media = media_group(Plain::Windows, layers());
    let expansion = expand_origins(&[single], &controls(vec![alt, nothing, media]));

    // The single hotkey comes first, then the layers of the groups.
    assert_eq!(expansion.bindings[0].1, Origin::Hotkey(0));
    assert!(
        expansion
            .bindings
            .iter()
            .any(|(_, origin)| *origin == Origin::Layer { group: 0, layer: 0 })
    );

    let places: Vec<Place> = expansion.problems.iter().map(|p| p.place).collect();
    // Alt on the first group's only layer; the second group controls nothing;
    // the third group's Shift+VolumeUp is the single hotkey's.
    assert!(
        places.contains(&Place::Layer { group: 0, layer: 0 }),
        "{places:?}"
    );
    assert!(places.contains(&Place::Group(1)), "{places:?}");
    assert!(
        places.contains(&Place::Layer { group: 2, layer: 1 }),
        "{places:?}"
    );
    assert_eq!(places.len(), 3);

    // `expand` says the same in words.
    let (bindings, warnings) = expand(&[single], &controls(vec![]));
    assert_eq!(bindings.len(), 1);
    assert!(warnings.is_empty());
}

#[test]
fn a_group_with_nothing_to_control_expands_to_nothing_and_says_so() {
    let (bindings, warnings) = expand(
        &[],
        &controls(vec![media_group(Plain::Replace, Scope::default())]),
    );
    assert!(bindings.is_empty());
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].contains("controls nothing"));

    let (bindings, warnings) = expand(&[], &Controls::default());
    assert!(bindings.is_empty() && warnings.is_empty());
}

#[test]
fn modifiers_parse_and_format() {
    assert_eq!(parse_modifiers("none"), Some(0));
    assert_eq!(parse_modifiers("NONE"), Some(0));
    assert_eq!(
        parse_modifiers("ctrl + shift"),
        Some(MOD_CONTROL.0 | MOD_SHIFT.0)
    );
    assert_eq!(parse_modifiers("Win+Alt"), Some(MOD_WIN.0 | MOD_ALT.0));
    assert_eq!(parse_modifiers("Ctrl+none"), None);
    assert_eq!(parse_modifiers("Hyper"), None);
    assert_eq!(parse_modifiers(""), None);

    for text in ["none", "Win", "Ctrl+Shift", "Win+Ctrl+Alt+Shift"] {
        assert_eq!(format_modifiers(parse_modifiers(text).unwrap()), text);
    }
}

#[test]
fn plain_names_round_trip() {
    for plain in [Plain::Windows, Plain::Replace] {
        assert_eq!(Plain::from_name(plain.name()), Some(plain));
    }
    assert_eq!(Plain::from_name("both"), None);
}

#[test]
fn the_section_writes_back_what_it_read() {
    let controls = controls(vec![
        media_group(Plain::Replace, layers()),
        numpad_group(Scope::Target(Target::Master)),
    ]);
    let mut settings = crate::config::Settings::empty(std::path::PathBuf::from("test.xml"));
    settings.controls = controls;
    let out = settings.to_xml();
    assert!(
        out.contains(r#"<keys up="VolumeUp" down="VolumeDown" mute="VolumeMute" plain="replace">"#)
    );
    assert!(out.contains(
        r#"<keys up="Win+NumAdd" down="Win+NumSub" mute="Win+Numpad0" target="master"/>"#
    ));
    assert!(out.contains(r#"<layer mod="Shift" target="mic"/>"#));
    assert!(out.contains(r#"<layer mod="none" target="master"/>"#));
}
