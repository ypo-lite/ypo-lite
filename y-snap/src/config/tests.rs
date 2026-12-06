//! Tests of the `y-snap.xml` reader and writer.

use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_WIN};

use super::read::parse_modifiers;
use super::*;

/// Round-trips `text` through a real file: `load_from` is the only way in,
/// and going through it keeps the tests honest about the whole path.
fn load(name: &str, text: &str) -> Settings {
    let path = std::env::temp_dir().join(format!("y-snap-{name}.xml"));
    std::fs::write(&path, text).expect("temporary file");
    let settings = Settings::load_from(path.clone()).expect("loads");
    let _ = std::fs::remove_file(&path);
    settings
}

#[test]
fn reads_hotkeys() {
    let settings = load(
        "hotkeys",
        r#"<y-snap>
             <hotkeys>
               <hotkey key="Win+Space" action="overlay" target="pointed"/>
               <hotkey key="Win+Escape" action="close" steal-from-shell="true"/>
             </hotkeys>
           </y-snap>"#,
    );

    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.hotkeys.len(), 2);

    assert_eq!(settings.hotkeys[0].action, Action::Overlay);
    assert_eq!(settings.hotkeys[0].target, Target::Pointed);
    assert!(!settings.hotkeys[0].steal);

    assert_eq!(settings.hotkeys[1].hotkey.to_string(), "Win+Esc");
    assert_eq!(settings.hotkeys[1].target, Target::Focused);
    assert!(settings.hotkeys[1].steal);
}

#[test]
fn keeps_the_good_bindings_and_reports_the_bad() {
    let settings = load(
        "warnings",
        r#"<y-snap>
             <hotkeys>
               <hotkey key="Win+Nope" action="close"/>
               <hotkey key="Win+F8" action="minimise"/>
               <hotkey key="Win+F9" action="minimize" target="whatever" colour="red"/>
             </hotkeys>
           </y-snap>"#,
    );

    assert_eq!(settings.hotkeys.len(), 1);
    assert_eq!(settings.hotkeys[0].action, Action::Minimize);
    assert_eq!(settings.hotkeys[0].target, Target::Focused);
    assert_eq!(settings.warnings.len(), 4, "{:?}", settings.warnings);
    assert!(settings.warnings[0].starts_with("line 3:"));
}

#[test]
fn reads_mouse_gestures() {
    let settings = load(
        "mouse",
        r#"<y-snap>
             <mouse>
               <drag button="left" mod="Alt"/>
               <resize button="right"/>
               <switch button="left" mod="Alt"/>
               <drag button="wheel"/>
             </mouse>
           </y-snap>"#,
    );

    let drag = settings.mouse.drag.expect("drag");
    assert_eq!(drag.button, Button::Left);
    assert_eq!(drag.modifiers, MOD_ALT);

    // No mod attribute: Alt, the default.
    assert_eq!(settings.mouse.resize.expect("resize").modifiers, MOD_ALT);
    // `<switch>` is no longer a gesture, and `wheel` no longer a button:
    // both warn, and the drag read above is left alone.
    assert_eq!(drag.button, Button::Left);
    assert_eq!(settings.warnings.len(), 2, "{:?}", settings.warnings);
}

#[test]
fn reads_mouse_shortcuts_and_round_trips_them() {
    let settings = load(
        "shortcuts",
        r#"<y-snap>
             <mouse>
               <drag button="left" mod="Alt"/>
               <shortcut button="middle" mod="Win" action="overlay"/>
               <shortcut button="wheel-right" mod="none" action="pin-toggle"/>
               <shortcut button="x1" mod="Alt" action="desktop-move" desktop="2" target="focused"/>
             </mouse>
           </y-snap>"#,
    );

    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let shortcuts = &settings.mouse_shortcuts;
    assert_eq!(shortcuts.len(), 3);
    assert_eq!(shortcuts[0].trigger, MouseTrigger::Middle);
    assert_eq!(shortcuts[0].modifiers, MOD_WIN);
    assert_eq!(shortcuts[0].target, Target::Pointed);
    assert_eq!(shortcuts[1].modifiers.0, 0);
    assert_eq!(shortcuts[2].target, Target::Focused);
    assert_eq!(shortcuts[2].desktop, 2);

    let xml = settings.to_xml();
    assert!(!xml.contains(r#"action="overlay" target"#), "{xml}");
    let saved = std::env::temp_dir().join("y-snap-shortcuts-roundtrip.xml");
    std::fs::write(&saved, &xml).expect("writes");
    let reloaded = Settings::load_from(saved.clone()).expect("reloads");
    let _ = std::fs::remove_file(&saved);
    assert!(reloaded.warnings.is_empty(), "{:?}", reloaded.warnings);
    assert_eq!(reloaded.mouse_shortcuts, settings.mouse_shortcuts);
}

#[test]
fn refused_mouse_shortcuts_warn_and_keep_the_others() {
    let settings = load(
        "shortcuts-bad",
        r#"<y-snap>
             <mouse>
               <drag button="left" mod="Alt"/>
               <shortcut button="left" mod="none" action="close"/>
               <shortcut button="right" mod="none" action="close"/>
               <shortcut button="left" mod="Alt" action="close"/>
               <shortcut button="middle" action="close"/>
               <shortcut button="wheel" mod="Win" action="close"/>
               <shortcut button="middle" mod="Win" action="desktop-list"/>
               <shortcut button="middle" mod="Win" action="close" colour="red"/>
               <shortcut button="middle" mod="Win+Win" action="pin-toggle"/>
               <shortcut button="middle" mod="Win" action="minimize"/>
               <drag button="x1"/>
             </mouse>
           </y-snap>"#,
    );

    // Kept: the first Win+middle only. The `Win+Win` one is the same
    // combination, so it is a duplicate.
    assert_eq!(settings.mouse_shortcuts.len(), 1);
    assert_eq!(settings.mouse_shortcuts[0].action, Action::Close);
    // plain left, plain right, Alt+left (drag), missing mod, bad button,
    // desktop-list, colour attribute, duplicate, duplicate, <drag x1>.
    assert_eq!(settings.warnings.len(), 10, "{:?}", settings.warnings);
}

#[test]
fn allow_maximized_is_off_by_default_and_round_trips_when_on() {
    let off = load(
        "maximized-off",
        r#"<y-snap><mouse><drag button="left"/></mouse></y-snap>"#,
    );
    assert!(!off.mouse.allow_maximized);
    assert!(!off.to_xml().contains("allow-maximized"));

    let on = load(
        "maximized-on",
        r#"<y-snap><mouse allow-maximized="true"><drag button="left"/></mouse></y-snap>"#,
    );
    assert!(on.warnings.is_empty(), "{:?}", on.warnings);
    assert!(on.mouse.allow_maximized);

    let saved = std::env::temp_dir().join("y-snap-maximized-roundtrip.xml");
    std::fs::write(&saved, on.to_xml()).expect("writes");
    let reloaded = Settings::load_from(saved.clone()).expect("reloads");
    let _ = std::fs::remove_file(&saved);
    assert!(reloaded.mouse.allow_maximized);
    assert!(reloaded.warnings.is_empty(), "{:?}", reloaded.warnings);
}

#[test]
fn a_bad_allow_maximized_is_a_warning_and_means_off() {
    let settings = load(
        "maximized-bad",
        r#"<y-snap><mouse allow-maximized="sometimes"><drag button="left"/></mouse></y-snap>"#,
    );
    assert!(!settings.mouse.allow_maximized);
    assert_eq!(settings.warnings.len(), 1, "{:?}", settings.warnings);
    assert!(settings.mouse.drag.is_some());
}

#[test]
fn shortcut_problem_names_the_clash() {
    let mouse = Mouse {
        drag: Some(Gesture {
            button: Button::Left,
            modifiers: MOD_ALT,
        }),
        resize: None,
        allow_maximized: false,
    };
    let shortcut = |trigger, modifiers| MouseShortcut {
        trigger,
        modifiers,
        action: Action::Close,
        target: Target::Pointed,
        desktop: 0,
        style: None,
    };

    assert_eq!(
        shortcut_problem(&shortcut(MouseTrigger::Left, MOD_ALT), &[], &mouse),
        Some(ShortcutProblem::Gesture("drag"))
    );
    assert_eq!(
        shortcut_problem(&shortcut(MouseTrigger::Left, MOD_WIN), &[], &mouse),
        None
    );
    let earlier = [shortcut(MouseTrigger::X1, MOD_WIN)];
    assert_eq!(
        shortcut_problem(&shortcut(MouseTrigger::X1, MOD_WIN), &earlier, &mouse),
        Some(ShortcutProblem::Duplicate)
    );
}

#[test]
fn reads_the_overlay() {
    let settings = load(
        "overlay",
        r##"<y-snap>
             <overlay theme="dark" columns="5" back-color="#101010" alpha="200">
               <group id="desktops" columns="9" tile-height="48"/>
               <action key="M" action="minimize" label="Minimize" icon="M"/>
               <action action="desktop-list" group="desktops"/>
               <action action="close"/>
             </overlay>
           </y-snap>"##,
    );

    let overlay = &settings.overlay;
    assert_eq!(overlay.columns, 5);
    assert_eq!(overlay.alpha, 200);
    assert_eq!(overlay.palette.back, Color::rgb(16, 16, 16));
    // Untouched by back-color, but taken from the dark theme.
    assert_eq!(overlay.palette.text, Color::rgb(255, 255, 255));

    assert_eq!(overlay.groups.len(), 1);
    assert_eq!(overlay.groups[0].columns, Some(9));
    assert_eq!(overlay.groups[0].tile_width, None);

    // The keyless `close` is dropped, `desktop-list` is allowed to be.
    assert_eq!(overlay.items.len(), 2);
    assert_eq!(overlay.items[1].action, Action::DesktopList);
    assert!(overlay.items[1].key.is_none());
    assert_eq!(settings.warnings.len(), 1);
}

#[test]
fn warns_about_and_ignores_a_second_min_button_section() {
    let settings = load(
        "minbutton-duplicate",
        r#"<y-snap>
             <minbutton right-click-action="minimize"/>
             <minbutton right-click-action="always-on-top">
               <action action="traynize" label="Traynize"/>
             </minbutton>
           </y-snap>"#,
    );

    assert_eq!(settings.warnings.len(), 1);
    assert!(
        settings.warnings[0].contains("second <minbutton>"),
        "{:?}",
        settings.warnings
    );
    // The first one wins; the second's tile never gets read at all.
    assert_eq!(
        settings.min_button.right_click_action,
        Some(Action::Minimize)
    );
    assert!(settings.min_button.items.is_empty());
}

#[test]
fn reads_the_min_button() {
    let settings = load(
        "minbutton",
        r#"<y-snap>
             <minbutton hover-delay="500" columns="2" right-click-action="minimize">
               <action action="traynize" label="Traynize"/>
             </minbutton>
           </y-snap>"#,
    );

    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.min_button.hover_delay_ms, 500);
    assert_eq!(settings.min_button.columns, 2);
    assert_eq!(
        settings.min_button.right_click_action,
        Some(Action::Minimize)
    );
    assert_eq!(settings.min_button.items.len(), 1);
}

#[test]
fn min_button_defaults_to_traynize_on_right_click() {
    let settings = load("minbutton-defaults", r#"<y-snap><minbutton/></y-snap>"#);

    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.min_button.hover_delay_ms, 700);
    assert_eq!(settings.min_button.columns, 0);
    assert_eq!(
        settings.min_button.right_click_action,
        Some(Action::Traynize)
    );
    assert!(settings.min_button.items.is_empty());
}

#[test]
fn min_button_right_click_can_be_turned_off() {
    let settings = load(
        "minbutton-none",
        r#"<y-snap><minbutton right-click-action="none"/></y-snap>"#,
    );

    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.min_button.right_click_action, None);
}

#[test]
fn no_min_button_section_disables_everything() {
    let settings = load("minbutton-absent", "<y-snap></y-snap>");

    assert_eq!(settings.min_button.right_click_action, None);
    assert!(settings.min_button.items.is_empty());
}

#[test]
fn rejects_a_desktop_list_right_click_action() {
    let settings = load(
        "minbutton-bad-rightclick",
        r#"<y-snap><minbutton right-click-action="desktop-list"/></y-snap>"#,
    );

    // Keeps the default rather than adopting a nonsensical override.
    assert_eq!(
        settings.min_button.right_click_action,
        Some(Action::Traynize)
    );
    assert_eq!(settings.warnings.len(), 1);
}

/// The file shipped in `rsc/` is what a user starts from, and it is also
/// the only complete example of the schema. It has to load clean.
#[test]
fn the_default_configuration_is_valid() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("rsc")
        .join(FILE_NAME);

    let settings = Settings::load_from(path).expect("loads");
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.hotkeys.len(), 4);
    assert!(settings.mouse.drag.is_some());
    assert!(settings.mouse.resize.is_some());
    assert_eq!(settings.overlay.groups.len(), 1);
    assert_eq!(settings.overlay.items.len(), 18);
    assert_eq!(settings.min_button.items.len(), 2);
}

/// `to_xml` has to produce exactly what `load_from` would accept back —
/// the round trip a settings app relies on to save without losing or
/// corrupting anything it did not touch.
#[test]
fn round_trips_the_default_configuration_through_to_xml() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("rsc")
        .join(FILE_NAME);
    let original = Settings::load_from(path).expect("loads");

    let saved = std::env::temp_dir().join("y-snap-roundtrip.xml");
    original.save_to(&saved).expect("writes");
    let reloaded = Settings::load_from(saved.clone()).expect("reloads");
    let _ = std::fs::remove_file(&saved);

    assert!(reloaded.warnings.is_empty(), "{:?}", reloaded.warnings);
    assert_eq!(reloaded.hotkeys.len(), original.hotkeys.len());
    for (before, after) in original.hotkeys.iter().zip(&reloaded.hotkeys) {
        assert_eq!(before.hotkey.to_string(), after.hotkey.to_string());
        assert_eq!(before.action, after.action);
        assert_eq!(before.target, after.target);
        assert_eq!(before.desktop, after.desktop);
        assert_eq!(before.steal, after.steal);
    }

    assert_eq!(
        original.mouse.drag.map(|g| g.button),
        reloaded.mouse.drag.map(|g| g.button)
    );
    assert_eq!(
        original.mouse.resize.map(|g| g.button),
        reloaded.mouse.resize.map(|g| g.button)
    );

    assert_eq!(reloaded.overlay.groups.len(), original.overlay.groups.len());
    assert_eq!(reloaded.overlay.items.len(), original.overlay.items.len());
    assert_eq!(reloaded.overlay.palette.back, original.overlay.palette.back);
    assert_eq!(reloaded.overlay.palette.text, original.overlay.palette.text);
    assert_eq!(reloaded.overlay.columns, original.overlay.columns);

    assert_eq!(
        reloaded.min_button.items.len(),
        original.min_button.items.len()
    );
    assert_eq!(
        reloaded.min_button.right_click_action,
        original.min_button.right_click_action
    );
}

#[test]
fn saving_keeps_the_theme_and_writes_only_changed_colours() {
    let settings = load(
        "theme-dark",
        r##"<y-snap><overlay theme="dark" back-color="#101010"/></y-snap>"##,
    );
    assert_eq!(settings.overlay.theme, Theme::Dark);

    let xml = settings.to_xml();
    assert!(xml.contains(r#"theme="dark""#), "{xml}");
    assert!(xml.contains("back-color="), "{xml}");
    assert!(!xml.contains("text-color="), "{xml}");

    let reloaded = load("theme-dark-reloaded", &xml);
    assert_eq!(reloaded.overlay.theme, Theme::Dark);
    assert_eq!(reloaded.overlay.palette.back, Color::rgb(0x10, 0x10, 0x10));
    assert_eq!(reloaded.overlay.palette.text, Palette::DARK.text);
}

#[test]
fn an_auto_theme_is_not_frozen_into_colours_on_save() {
    let settings = load("theme-auto", r#"<y-snap><overlay columns="5"/></y-snap>"#);
    assert_eq!(settings.overlay.theme, Theme::Auto);

    let xml = settings.to_xml();
    assert!(!xml.contains("theme="), "{xml}");
    assert!(!xml.contains("-color="), "{xml}");
}

#[test]
fn a_broken_document_is_fatal() {
    let path = std::env::temp_dir().join("y-snap-broken.xml");
    std::fs::write(&path, "<y-snap>\n  <hotkeys>\n</y-snap>").expect("temporary file");

    let error = Settings::load_from(path.clone()).expect_err("malformed");
    assert!(matches!(error, LoadError::Malformed(..)));
    assert!(error.to_string().contains("line 3"));

    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_missing_file_says_where_it_looked() {
    let path = std::env::temp_dir().join("y-snap-absent.xml");
    let _ = std::fs::remove_file(&path);

    let error = Settings::load_from(path.clone()).expect_err("missing");
    assert!(matches!(error, LoadError::Missing(_)));
    assert!(error.to_string().contains("y-snap-absent.xml"));
}

/// A first save on a new machine: the folder is missing too, and what
/// lands there has to load back.
#[test]
fn an_empty_configuration_saves_into_a_new_folder_and_loads_back() {
    let directory = std::env::temp_dir().join("y-snap-first-save");
    let _ = std::fs::remove_dir_all(&directory);
    let path = directory.join("nested").join(FILE_NAME);

    Settings::empty(path.clone()).save().expect("saves");
    let loaded = Settings::load_from(path).expect("loads");

    assert!(loaded.hotkeys.is_empty());
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn expands_environment_variables_in_a_path() {
    unsafe { std::env::set_var("Y_SNAP_TEST_DIR", "C:\\somewhere") };

    assert_eq!(
        expand("%Y_SNAP_TEST_DIR%\\y-snap.xml"),
        "C:\\somewhere\\y-snap.xml"
    );
    assert_eq!(expand("%NOT_SET_ANYWHERE%\\x"), "%NOT_SET_ANYWHERE%\\x");
    assert_eq!(expand("50% done"), "50% done");
    assert_eq!(expand("plain"), "plain");
}

#[test]
fn reads_modifier_sets() {
    assert_eq!(parse_modifiers("Win+Alt"), Some(MOD_WIN | MOD_ALT));
    assert_eq!(parse_modifiers(" alt "), Some(MOD_ALT));
    assert_eq!(parse_modifiers("none"), Some(HOT_KEY_MODIFIERS(0)));
    assert_eq!(parse_modifiers("hyper"), None);
}
