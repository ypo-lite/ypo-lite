//! Tests of the `y-coustic.xml` reader and writer.

use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_SHIFT};

use super::*;

fn load(text: &str) -> Settings {
    Settings::parse(PathBuf::from("test.xml"), text).expect("loads")
}

fn doc(body: &str) -> String {
    format!("<y-coustic>{body}</y-coustic>")
}

#[test]
fn the_default_configuration_is_valid() {
    let settings = load(DEFAULT_XML);
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.step, DEFAULT_STEP);
    assert_eq!(settings.hud, HudConfig::default());
    let bindings = settings.bindings();
    for action in [Action::Mute, Action::VolumeUp, Action::VolumeDown] {
        assert!(bindings.iter().any(|b| b.action == action), "{action:?}");
    }
    // The numpad keys on the master, the microphone one layer up, and the
    // bare volume keys left to Windows.
    let spelled: Vec<_> = bindings.iter().map(|b| b.hotkey.to_string()).collect();
    assert!(spelled.contains(&"Win+NumAdd".to_owned()), "{spelled:?}");
    assert!(
        spelled.contains(&"Shift+VolumeUp".to_owned()),
        "{spelled:?}"
    );
    assert!(!spelled.contains(&"VolumeUp".to_owned()), "{spelled:?}");
    assert!(settings.has_media_group());
    assert!(!settings.replaces_windows_volume());
}

/// `docs/examples/y-coustic.xml` is what the docs point to as the
/// complete example: it must keep loading with no warning, and keep using
/// everything the reader knows.
#[test]
fn the_full_example_is_valid_and_uses_every_feature() {
    let settings = load(include_str!("../../docs/examples/y-coustic.xml"));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);

    assert_eq!(settings.step, 5);
    assert_eq!(settings.watch, Watch::default());
    assert_eq!(settings.hud, HudConfig::default());
    assert_eq!(settings.controls.keys.len(), 3);
    assert_eq!(settings.controls.keys[0].scope.layers().len(), 2);
    assert_eq!(
        settings.controls.keys[2].scope,
        Scope::Target(Target::Focused)
    );
    assert_eq!(settings.hotkeys.len(), 5);
    assert_eq!(settings.mouse.len(), 5);
    assert_eq!(settings.mixer, MixerConfig::default());
    assert_eq!(settings.tray, TrayConfig::default());

    // 3 volume keys on the Shift layer only (plain="windows"), plus
    // 3 numpad keys x 2 layers, plus the 2 keys aimed at the focused
    // application, plus the 5 singles.
    let bindings = settings.bindings();
    assert_eq!(bindings.len(), 3 + 6 + 2 + 5);

    // Every action, both targets and the media route show up.
    for action in [
        Action::VolumeUp,
        Action::VolumeDown,
        Action::Mute,
        Action::SetVolume(30),
    ] {
        assert!(bindings.iter().any(|b| b.action == action), "{action:?}");
    }
    for target in [Target::Master, Target::Mic] {
        assert!(bindings.iter().any(|b| b.target == target), "{target:?}");
    }
    assert!(bindings.iter().any(|b| b.hook_only));
    assert!(bindings.iter().any(|b| !b.hook_only));

    // And it survives a save.
    let again = load(&settings.to_xml());
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.bindings(), bindings);
}

#[test]
fn an_empty_document_gives_the_defaults() {
    let settings = load("<y-coustic/>");
    assert!(settings.warnings.is_empty());
    assert_eq!(settings.step, DEFAULT_STEP);
    assert!(settings.hotkeys.is_empty());
    assert_eq!(settings.hud, HudConfig::default());
}

#[test]
fn a_malformed_document_aborts_with_its_line() {
    let error = Settings::parse(
        PathBuf::from("x.xml"),
        "<y-coustic>\n<volume>\n</y-coustic>",
    )
    .unwrap_err();
    assert!(matches!(error, LoadError::Malformed(..)));
}

#[test]
fn the_step_is_clamped_with_a_warning() {
    for (text, expected) in [("0", 1), ("31", 30), ("12", 12)] {
        let settings = load(&doc(&format!("<volume step=\"{text}\"/>")));
        assert_eq!(settings.step, expected);
        assert_eq!(settings.warnings.len(), usize::from(text != "12"));
    }
    let settings = load(&doc("<volume step=\"loud\"/>"));
    assert_eq!(settings.step, DEFAULT_STEP);
    assert_eq!(settings.warnings.len(), 1);
}

#[test]
fn reads_hotkeys() {
    let settings = load(&doc(r#"<hotkeys>
            <hotkey key="Win+NumAdd" action="volume-up"/>
            <hotkey key="Win+F9" action="set-volume" value="30"/>
            <hotkey key="Win+F10" action="mute" target="master"/>
        </hotkeys>"#));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.hotkeys.len(), 3);
    assert_eq!(settings.hotkeys[0].action, Action::VolumeUp);
    assert_eq!(settings.hotkeys[1].action, Action::SetVolume(30));
    assert_eq!(settings.hotkeys[2].target, Target::Master);
}

#[test]
fn keeps_the_good_bindings_and_reports_the_bad() {
    let settings = load(&doc(r#"<hotkeys>
            <hotkey key="Win+F1" action="explode"/>
            <hotkey key="Win+Nonsense" action="mute"/>
            <hotkey key="Win+F2" action="set-volume"/>
            <hotkey key="Win+F3" action="set-volume" value="101"/>
            <hotkey key="Win+F4" action="volume"/>
            <hotkey action="mute"/>
            <hotkey key="Win+F5"/>
            <hotkey key="Win+F6" action="mute" colour="red"/>
            <hotkey key="Win+F7" action="mute" target="speakers"/>
            <volume/>
        </hotkeys>"#));
    assert_eq!(settings.hotkeys.len(), 1, "{:?}", settings.warnings);
    assert_eq!(settings.hotkeys[0].action, Action::Mute);
    assert_eq!(settings.warnings.len(), 10, "{:?}", settings.warnings);
    assert!(settings.warnings.iter().all(|w| w.starts_with("line ")));
}

#[test]
fn the_microphone_is_a_target() {
    let settings = load(&doc(r#"<hotkeys>
            <hotkey key="Win+F1" action="mute" target="mic"/>
            <hotkey key="Win+F2" action="set-volume" target="mic" value="40"/>
        </hotkeys>"#));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.hotkeys.len(), 2);
    assert!(settings.hotkeys.iter().all(|b| b.target == Target::Mic));

    // And it survives a save: `target` and `value` are written back.
    let again = load(&settings.to_xml());
    assert_eq!(again.hotkeys, settings.hotkeys);
}

#[test]
fn the_panel_is_an_action_for_a_hotkey_and_a_button() {
    let settings = load(&doc(r#"<hotkeys>
            <hotkey key="Win+Alt+V" action="mixer"/>
            <hotkey key="Win+Alt+B" action="mixer" target="mic"/>
        </hotkeys>
        <mouse>
            <button button="x1" action="mixer"/>
        </mouse>"#));
    assert_eq!(settings.hotkeys.len(), 2);
    assert_eq!(settings.hotkeys[0].action, Action::Mixer);
    assert_eq!(settings.hotkeys[1].target, Target::Master, "no target");
    assert_eq!(settings.mouse[0].action, Some(Action::Mixer));
    // Only the target given to the second hotkey is reported.
    assert_eq!(settings.warnings.len(), 1, "{:?}", settings.warnings);
    assert!(settings.warnings[0].contains("takes no target"));
}

#[test]
fn reads_the_panel_section() {
    let settings = load(&doc(
        r#"<mixer anchor="cursor" max-rows="12" system-sounds="false"/>"#,
    ));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.mixer.anchor, Anchor::Cursor);
    assert_eq!(settings.mixer.max_rows, 12);
    assert!(!settings.mixer.system_sounds);
    assert_eq!(load(&doc("")).mixer, MixerConfig::default());
}

#[test]
fn panel_mistakes_are_warnings_and_defaults() {
    let settings = load(&doc(
        r#"<mixer anchor="moon" max-rows="99" system-sounds="maybe" colour="red"/>"#,
    ));
    // Bad anchor, row count clamped, bad bool, unknown attribute.
    assert_eq!(settings.warnings.len(), 4, "{:?}", settings.warnings);
    assert_eq!(settings.mixer.anchor, Anchor::Tray);
    assert_eq!(settings.mixer.max_rows, *MAX_ROWS_RANGE.end());
    assert!(settings.mixer.system_sounds);
}

#[test]
fn the_panel_section_survives_a_round_trip() {
    let settings = load(&doc(
        r#"<mixer anchor="hud" max-rows="5" system-sounds="false"/>"#,
    ));
    let again = load(&settings.to_xml());
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.mixer, settings.mixer);
}

#[test]
fn the_applications_are_targets() {
    let settings = load(&doc(r#"<hotkeys>
            <hotkey key="Win+F1" action="mute" target="pointed"/>
            <hotkey key="Win+F2" action="volume-up" target="focused"/>
        </hotkeys>
        <mouse>
            <wheel mod="Alt+Shift" target="pointed"/>
            <button button="middle" mod="Alt+Shift" action="mute" target="focused"/>
        </mouse>"#));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.hotkeys[0].target, Target::Pointed);
    assert_eq!(settings.hotkeys[1].target, Target::Focused);
    assert_eq!(settings.mouse[0].target, Target::Pointed);
    assert_eq!(settings.mouse[1].target, Target::Focused);
}

#[test]
fn an_unknown_section_is_a_warning() {
    let settings = load(&doc("<frobnicate/><tray/>"));
    assert_eq!(settings.warnings.len(), 1, "{:?}", settings.warnings);
    assert!(settings.warnings[0].contains("unknown element"));
}

#[test]
fn reads_the_tray_section() {
    let settings = load(&doc(r#"<tray hover-delay="250"/>"#));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.tray.hover_delay, 250);
    assert_eq!(load(&doc("")).tray, TrayConfig::default());
    assert_eq!(load(&doc("")).tray.hover_delay, 600);
    // Zero turns the hover off, and is not a mistake.
    let off = load(&doc(r#"<tray hover-delay="0"/>"#));
    assert!(off.warnings.is_empty());
    assert_eq!(off.tray.hover_delay, 0);
}

#[test]
fn tray_mistakes_are_warnings_and_defaults() {
    let settings = load(&doc(r#"<tray hover-delay="soon" colour="red"/>"#));
    assert_eq!(settings.warnings.len(), 2, "{:?}", settings.warnings);
    assert_eq!(settings.tray.hover_delay, DEFAULT_HOVER_DELAY);

    let clamped = load(&doc(r#"<tray hover-delay="99999"/>"#));
    assert_eq!(clamped.warnings.len(), 1);
    assert_eq!(clamped.tray.hover_delay, *HOVER_DELAY_RANGE.end());
}

#[test]
fn tray_click_actions_are_read_and_checked() {
    let settings = load(&doc(
        r#"<tray click="hud" double-click="mute" middle-click="mute-mic"/>"#,
    ));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.tray.click, TrayAction::Hud);
    assert_eq!(settings.tray.double_click, TrayAction::Mute);
    assert_eq!(settings.tray.middle_click, TrayAction::MuteMic);

    let bad = load(&doc(r#"<tray click="dance"/>"#));
    assert_eq!(bad.warnings.len(), 1);
    assert_eq!(bad.tray.click, TrayAction::Mixer);
    assert_eq!(bad.tray.double_click, TrayAction::None);

    assert_eq!(load(&doc("")).tray.icon, appearance::Rule::Fixed);
    let rule = load(&doc(r#"<tray icon="mic-muted"/>"#));
    assert_eq!(rule.tray.icon, appearance::Rule::MicMuted);
    assert_eq!(load(&rule.to_xml()).tray.icon, appearance::Rule::MicMuted);
    let wrong = load(&doc(r#"<tray icon="sparkle"/>"#));
    assert_eq!(wrong.warnings.len(), 1);
    assert_eq!(wrong.tray.icon, appearance::Rule::Fixed);

    assert!(load(&doc("")).tray.wheel);
    assert!(!load(&doc(r#"<tray wheel="false"/>"#)).tray.wheel);
    let round = load(&doc(r#"<tray wheel="false"/>"#));
    assert!(!load(&round.to_xml()).tray.wheel);
}

#[test]
fn colors_are_read_per_kind_and_survive_a_round_trip() {
    let settings = load(&doc(r##"<colors panel="#101010" accent="#00FF00">
                <microphone accent="#D9534F" muted="#888"/>
                <application text="#EEEEEE"/>
            </colors>"##));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let colors = settings.hud.colors;
    assert_eq!(colors.all.panel, Color::parse("#101010"));
    assert_eq!(colors.all.accent, Color::parse("#00FF00"));
    assert_eq!(colors.microphone.accent, Color::parse("#D9534F"));
    assert_eq!(colors.microphone.muted, Color::parse("#888888"));
    assert_eq!(colors.application.text, Color::parse("#EEEEEE"));
    assert_eq!(colors.master, Tint::default());

    let again = load(&settings.to_xml());
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.hud.colors, colors);
    assert_eq!(load(&doc("")).hud.colors, Colors::default());
}

#[test]
fn colour_mistakes_are_warnings() {
    let settings = load(&doc(
        r##"<colors panel="red" shade="1"><master accent="#12"/><speaker/></colors>"##,
    ));
    assert_eq!(settings.warnings.len(), 4, "{:?}", settings.warnings);
    assert_eq!(settings.hud.colors, Colors::default());
}

#[test]
fn the_hud_fade_defaults_to_none_and_is_clamped() {
    assert_eq!(load(&doc("")).hud.fade, 0);
    assert_eq!(load(&doc(r#"<hud fade="150"/>"#)).hud.fade, 150);
    let clamped = load(&doc(r#"<hud fade="99999"/>"#));
    assert_eq!(clamped.hud.fade, *FADE_RANGE.end());
    assert_eq!(clamped.warnings.len(), 1);
    let round = load(&doc(r#"<hud fade="200"/>"#));
    assert_eq!(load(&round.to_xml()).hud.fade, 200);
}

#[test]
fn the_tray_section_survives_a_round_trip() {
    let settings = load(&doc(
        r#"<tray hover-delay="0" click="volume-up" double-click="mixer" middle-click="mute"/>"#,
    ));
    let again = load(&settings.to_xml());
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.tray, settings.tray);
}

fn mouse_of(body: &str) -> Settings {
    load(&doc(&format!("<mouse>{body}</mouse>")))
}

#[test]
fn reads_wheels_and_buttons() {
    let settings = mouse_of(
        r#"<wheel mod="Alt"/>
           <wheel mod="Alt+Shift" target="mic" invert="true"/>
           <wheel mod="Ctrl" axis="horizontal"/>
           <button button="middle" mod="Alt" action="mute"/>
           <button button="X1" action="set-volume" value="30" target="mic"/>"#,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let mouse = &settings.mouse;
    assert_eq!(mouse.len(), 5);
    assert_eq!(mouse[0].input, Input::Wheel);
    assert_eq!(mouse[0].modifiers, MOD_ALT.0);
    assert_eq!(mouse[0].action, None);
    assert_eq!(mouse[1].target, Target::Mic);
    assert!(mouse[1].invert);
    assert_eq!(mouse[2].input, Input::WheelTilt);
    assert_eq!(mouse[3].input, Input::Middle);
    assert_eq!(mouse[3].action, Some(Action::Mute));
    assert_eq!(mouse[4].input, Input::X1);
    assert_eq!(mouse[4].modifiers, 0);
    assert_eq!(mouse[4].action, Some(Action::SetVolume(30)));
}

#[test]
fn a_bare_wheel_or_main_button_is_refused() {
    let settings = mouse_of(
        r#"<wheel/>
           <wheel mod="none"/>
           <button button="left" action="mute"/>
           <button button="middle" mod="none" action="mute"/>"#,
    );
    assert!(settings.mouse.is_empty());
    assert_eq!(settings.warnings.len(), 4, "{:?}", settings.warnings);
    assert!(settings.warnings.iter().all(|w| w.contains("needs a mod")));
}

#[test]
fn mouse_mistakes_are_warnings_and_the_rest_loads() {
    let settings = mouse_of(
        r#"<wheel mod="Hyper"/>
           <wheel mod="Alt" axis="diagonal"/>
           <wheel mod="Alt" target="speakers"/>
           <button mod="Alt" action="mute"/>
           <button button="wheel" mod="Alt" action="mute"/>
           <button button="middle" mod="Alt" action="volume"/>
           <button button="middle" mod="Alt" action="mixer"/>
           <button button="middle" mod="Alt"/>
           <knob/>
           <wheel mod="Shift"/>"#,
    );
    // The mixer button is valid now; the rest of its neighbours are not.
    assert_eq!(settings.mouse.len(), 2);
    assert_eq!(settings.mouse[1].modifiers, MOD_SHIFT.0);
    assert_eq!(settings.warnings.len(), 8, "{:?}", settings.warnings);
}

#[test]
fn a_second_binding_on_the_same_input_is_ignored() {
    let settings = mouse_of(
        r#"<wheel mod="Alt"/>
           <wheel mod="alt" target="mic"/>
           <button button="middle" mod="Alt" action="mute"/>"#,
    );
    assert_eq!(settings.mouse.len(), 2);
    assert_eq!(settings.mouse[0].target, Target::Master);
    assert_eq!(settings.warnings.len(), 1);
    assert!(settings.warnings[0].contains("earlier binding"));
}

#[test]
fn the_mouse_section_survives_a_round_trip() {
    let settings = mouse_of(
        r#"<wheel mod="Alt"/>
           <wheel mod="Alt+Shift" target="mic" invert="true"/>
           <wheel mod="Ctrl" axis="horizontal"/>
           <button button="middle" mod="Alt" action="mute" target="mic"/>
           <button button="x2" action="set-volume" value="0"/>"#,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let again = load(&settings.to_xml());
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.mouse, settings.mouse);
}
#[test]
fn reads_controls_and_expands_them() {
    let settings = load(&doc(r#"<controls>
            <keys up="VolumeUp" down="VolumeDown" mute="VolumeMute" plain="replace">
                <layer mod="none" target="master"/>
                <layer mod="Shift" target="mic"/>
            </keys>
            <keys up="F11" mute="F10" target="mic"/>
        </controls>"#));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.controls.keys.len(), 2);
    assert_eq!(settings.controls.keys[0].scope.layers().len(), 2);
    assert_eq!(settings.controls.keys[1].scope, Scope::Target(Target::Mic));
    assert!(settings.hotkeys.is_empty(), "the singles stay as written");
    // 3 media keys x 2 layers, 2 keys x the one target.
    assert_eq!(settings.bindings().len(), 8);
    assert!(settings.replaces_windows_volume());
}

#[test]
fn reports_what_is_wrong_in_controls_and_keeps_the_rest() {
    let settings = load(&doc(r#"<controls>
            <keys up="Win+Nonsense" down="F12"/>
            <keys/>
            <keys up="F1" plain="both" target="mic"/>
            <keys up="F2" colour="red" target="mic"/>
            <keys up="F3">
                <layer mod="Hyper"/>
                <layer mod="Ctrl" target="speakers"/>
                <layer mod="Ctrl"/>
                <frobnicate/>
            </keys>
            <layer mod="Ctrl"/>
            <frobnicate/>
        </controls>"#));
    // Bad key, a group that controls nothing, empty group, bad plain,
    // unknown attribute, bad mod, bad target, unknown child of a group, a
    // layer outside a group, unknown child of <controls>.
    assert_eq!(settings.warnings.len(), 10, "{:?}", settings.warnings);
    assert_eq!(settings.controls.keys.len(), 4);
    assert_eq!(settings.controls.keys[3].scope.layers().len(), 1);
}

#[test]
fn a_layer_outside_a_group_is_warned_about_and_kept_as_a_comment() {
    let original = load(&doc(r#"<controls>
            <keys up="F1" target="master"/>
            <layer mod="Shift" target="mic"/>
        </controls>"#));
    assert_eq!(original.warnings.len(), 1, "{:?}", original.warnings);
    assert!(original.warnings[0].contains("belongs inside a <keys>"));
    // The group is not crossed with it.
    assert_eq!(original.bindings().len(), 1);

    let text = original.to_xml();
    assert!(
        text.contains(r#"<!-- <layer mod="Shift" target="mic"/> -->"#),
        "{text}"
    );
    let again = load(&text);
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
}

#[test]
fn a_group_with_layers_and_a_target_follows_its_layers() {
    let settings = load(&doc(r#"<controls>
            <keys up="F1" target="mic"><layer mod="Ctrl" target="focused"/></keys>
        </controls>"#));
    assert_eq!(settings.warnings.len(), 1, "{:?}", settings.warnings);
    let bindings = settings.bindings();
    assert_eq!(bindings.len(), 1);
    assert_eq!(bindings[0].target, Target::Focused);
    // Written back as what it means: its layers.
    let text = settings.to_xml();
    assert!(!text.contains(r#"target="mic""#), "{text}");
}

#[test]
fn each_group_keeps_its_own_layers_through_a_save() {
    let original = load(&doc(r#"<controls>
            <keys up="VolumeUp" plain="replace">
                <!-- master -->
                <layer mod="none" target="master"/>
                <layer mod="Shift" target="mic"/>
                <!-- after the layers -->
            </keys>

            <!-- a mute of its own -->
            <keys mute="Win+Alt+M" target="mic"/>
        </controls>"#));
    assert!(original.warnings.is_empty(), "{:?}", original.warnings);
    assert_eq!(original.kept.keys[0].layers[0].lead[0].text, "master");
    assert_eq!(original.kept.keys[0].tail[0].text, "after the layers");
    assert_eq!(original.kept.keys[1].part.lead[0].text, "a mute of its own");

    let text = original.to_xml();
    let again = load(&text);
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(values(&again), values(&original));
    assert_eq!(again.kept.comment_count(), original.kept.comment_count());
    assert_eq!(again.to_xml(), text);
}

#[test]
fn a_layer_on_an_application_expands_like_any_other() {
    let settings = load(&doc(r#"<controls>
            <keys up="F1"><layer mod="Ctrl" target="focused"/></keys>
        </controls>"#));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let bindings = settings.bindings();
    assert_eq!(bindings.len(), 1);
    assert_eq!(bindings[0].target, Target::Focused);
}

#[test]
fn a_collision_between_a_layer_and_a_hotkey_is_reported_at_load() {
    let settings = load(&doc(r#"<controls>
            <keys up="F1"><layer mod="Shift" target="mic"/></keys>
        </controls>
        <hotkeys><hotkey key="Shift+F1" action="mute"/></hotkeys>"#));
    assert_eq!(settings.warnings.len(), 1, "{:?}", settings.warnings);
    assert!(settings.warnings[0].contains("Shift+F1"));
    assert_eq!(settings.bindings().len(), 1);
}

#[test]
fn the_tray_toggle_flips_plain_and_survives_a_save() {
    let mut settings = load(DEFAULT_XML);
    assert!(!settings.replaces_windows_volume());

    settings.set_replace_windows_volume(true);
    assert!(settings.replaces_windows_volume());
    // The numpad group is not a media group and is left as it was.
    assert_eq!(settings.controls.keys[1].plain, Plain::Windows);
    assert!(
        settings
            .bindings()
            .iter()
            .any(|b| b.hotkey.to_string() == "VolumeUp")
    );

    let again = load(&settings.to_xml());
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.controls, settings.controls);
    assert!(again.replaces_windows_volume());
    assert_eq!(again.bindings(), settings.bindings());

    settings.set_replace_windows_volume(false);
    assert!(
        !settings
            .bindings()
            .iter()
            .any(|b| b.hotkey.to_string() == "VolumeUp")
    );
}

#[test]
fn a_single_hotkey_on_a_media_key_goes_through_the_hook() {
    let settings = load(&doc(r#"<hotkeys>
            <hotkey key="Win+VolumeMute" action="mute"/>
            <hotkey key="Win+F1" action="mute"/>
        </hotkeys>"#));
    assert!(settings.hotkeys[0].hook_only);
    assert!(!settings.hotkeys[1].hook_only);
}

#[test]
fn reads_the_watch_section() {
    let settings = load("<y-coustic/>");
    assert_eq!(settings.watch, Watch::default());
    assert_eq!(settings.watch.master, WatchMode::Off);
    assert_eq!(settings.watch.microphone, WatchMode::Hud);

    let settings = load(&doc("<watch master=\"tray\" microphone=\"off\"/>"));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    assert_eq!(settings.watch.master, WatchMode::Tray);
    assert_eq!(settings.watch.microphone, WatchMode::Off);

    let settings = load(&doc("<watch master=\"loud\" mic=\"hud\"/>"));
    assert_eq!(settings.warnings.len(), 2, "{:?}", settings.warnings);
    assert_eq!(settings.watch, Watch::default());
}

#[test]
fn a_second_section_is_reported() {
    let settings = load(&doc("<volume step=\"3\"/><volume step=\"9\"/>"));
    assert_eq!(settings.step, 3);
    assert_eq!(settings.warnings.len(), 1);
}

#[test]
fn the_hud_is_interactive_unless_told_otherwise() {
    assert!(load(&doc("")).hud.interactive);
    assert!(load(&doc("<hud/>")).hud.interactive);
    let off = load(&doc(r#"<hud interactive="false"/>"#));
    assert!(off.warnings.is_empty(), "{:?}", off.warnings);
    assert!(!off.hud.interactive);

    let bad = load(&doc(r#"<hud interactive="sometimes"/>"#));
    assert_eq!(bad.warnings.len(), 1);
    assert!(bad.hud.interactive, "the default");

    let again = load(&off.to_xml());
    assert!(!again.hud.interactive);
}
#[test]
fn reads_the_overlay() {
    let settings = load(&doc("<hud position=\"top-center\" timeout=\"800\"/>"));
    assert!(settings.warnings.is_empty());
    assert_eq!(settings.hud.position, Position::TopCenter);
    assert_eq!(settings.hud.timeout, 800);

    let settings = load(&doc("<hud position=\"nowhere\" timeout=\"5\"/>"));
    assert_eq!(
        settings.hud,
        HudConfig {
            timeout: 100,
            ..HudConfig::default()
        }
    );
    assert_eq!(settings.warnings.len(), 2);
}

#[test]
fn reads_the_look_of_the_overlay() {
    let settings = load(&doc(
        r#"<hud style="ring" position="follow-cursor" scale="150" radius="0"
            border="2" opacity="80" font="Consolas"/>"#,
    ));
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let hud = settings.hud;
    assert_eq!(hud.style, Style::Ring);
    assert_eq!(hud.position, Position::FollowCursor);
    assert_eq!(
        (hud.scale, hud.radius, hud.border, hud.opacity),
        (150, 0, 2, 80)
    );
    assert_eq!(hud.font, "Consolas");

    // Out of range is clamped, an unknown style keeps the default; each warns.
    let settings = load(&doc(r#"<hud style="blob" scale="900" opacity="0"/>"#));
    assert_eq!(settings.hud.style, Style::Bar);
    assert_eq!(settings.hud.scale, 300);
    assert_eq!(settings.hud.opacity, 10);
    assert_eq!(settings.warnings.len(), 3);
}

#[test]
fn every_style_and_position_has_a_name_that_reads_back() {
    for style in [
        Style::Bar,
        Style::VBar,
        Style::Ring,
        Style::Text,
        Style::Compact,
    ] {
        assert_eq!(Style::from_name(style.name()), Some(style));
    }
    for position in [
        Position::TopLeft,
        Position::TopCenter,
        Position::TopRight,
        Position::CenterLeft,
        Position::Center,
        Position::CenterRight,
        Position::BottomLeft,
        Position::BottomCenter,
        Position::BottomRight,
        Position::FollowCursor,
    ] {
        assert_eq!(Position::from_name(position.name()), Some(position));
    }
}

/// The settings without what is only about the file's text: what two
/// loads of the same meaning must share.
fn values(settings: &Settings) -> Settings {
    let mut values = settings.clone();
    values.kept = Kept::default();
    values.warnings.clear();
    values
}

#[test]
fn the_shipped_file_survives_a_load_and_a_save_with_its_comments() {
    let shipped = include_str!("../../rsc/y-coustic.xml");
    let original = Settings::parse(PathBuf::from("test.xml"), shipped).expect("loads");
    assert!(original.warnings.is_empty(), "{:?}", original.warnings);
    assert!(original.kept.comment_count() > 5);

    let text = original.to_xml();
    let again = Settings::parse(PathBuf::from("test.xml"), &text).expect("loads");
    assert!(again.warnings.is_empty(), "{:?}\n{text}", again.warnings);
    assert_eq!(values(&again), values(&original));
    assert_eq!(again.kept.comment_count(), original.kept.comment_count());
    let comment = |text: &str| text.matches("<!--").count();
    assert_eq!(comment(&text), comment(shipped));
}

#[test]
fn saving_over_a_file_keeps_a_backup_and_leaves_no_temporary() {
    let directory = std::env::temp_dir().join(format!("y-coustic-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("y-coustic.xml");
    std::fs::write(&path, "<y-coustic><volume step=\"3\"/></y-coustic>").unwrap();

    let settings = load(&doc(r#"<volume step="9"/>"#));
    settings.write_safely(&path, true).unwrap();

    let saved = Settings::load_from(path.clone()).unwrap();
    assert_eq!(saved.step, 9);
    let backup = std::fs::read_to_string(directory.join("y-coustic.xml.bak")).unwrap();
    assert!(backup.contains("step=\"3\""));
    assert!(!directory.join("y-coustic.xml.tmp").exists());
    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn saving_twice_gives_the_same_bytes() {
    let shipped = include_str!("../../rsc/y-coustic.xml");
    let first = Settings::parse(PathBuf::from("test.xml"), shipped)
        .expect("loads")
        .to_xml();
    let second = Settings::parse(PathBuf::from("test.xml"), &first)
        .expect("loads")
        .to_xml();
    assert_eq!(first, second);
}

#[test]
fn unknown_attributes_and_unusable_elements_survive_a_save() {
    let original = load(&doc(r#"<hotkeys>
            <hotkey key="Win+F1" action="mute" colour="red"/>
            <hotkey key="Win+F2" action="frobnicate"/>
            <hotkey key="Win+F3" action="mute"/>
        </hotkeys>
        <frob size="3"/>"#));
    assert_eq!(original.hotkeys.len(), 2);
    assert_eq!(original.warnings.len(), 3, "{:?}", original.warnings);

    let text = original.to_xml();
    assert!(text.contains(r#"colour="red""#), "{text}");
    assert!(
        text.contains(r#"<!-- <hotkey key="Win+F2" action="frobnicate"/> -->"#),
        "{text}"
    );
    assert!(text.contains(r#"<!-- <frob size="3"/> -->"#), "{text}");

    // The rejected elements are comments now, nothing more to lose or to
    // warn about; the unknown attribute is kept, and still warned.
    let again = load(&text);
    assert_eq!(again.warnings.len(), 1, "{:?}", again.warnings);
    assert_eq!(values(&again), values(&original));
    assert_eq!(again.to_xml(), text);
}

#[test]
fn comments_in_each_list_stay_with_their_entry_and_the_blank_lines_stay() {
    let original = load(&doc(r#"<controls>
            <!-- the keys -->
            <keys up="Win+NumAdd" target="master"/>

            <!-- the second group -->
            <keys up="Win+NumSub" target="mic"/>
            <!-- after the last group -->
        </controls>
        <hotkeys>
            <!-- one -->
            <hotkey key="Win+F1" action="mute"/>

            <hotkey key="Win+F2" action="mute"/>
        </hotkeys>
        <mouse>
            <!-- the wheel -->
            <wheel mod="Alt"/>
        </mouse>"#));
    assert!(original.warnings.is_empty(), "{:?}", original.warnings);
    assert_eq!(original.kept.keys[0].part.lead[0].text, "the keys");
    assert_eq!(original.kept.keys[1].part.lead[0].text, "the second group");
    assert!(original.kept.keys[1].part.lead[0].blank_before);
    assert_eq!(original.kept.hotkeys[0].lead[0].text, "one");
    assert!(original.kept.hotkeys[1].blank_before);
    assert_eq!(original.kept.mouse[0].lead[0].text, "the wheel");
    assert_eq!(
        original.kept.section("controls").unwrap().tail[0].text,
        "after the last group"
    );

    let text = original.to_xml();
    let again = load(&text);
    assert_eq!(again.kept.comment_count(), original.kept.comment_count());
    assert_eq!(again.to_xml(), text);
    let one = text.find("<!-- one -->").unwrap();
    let first = text.find(r#"key="Win+F1""#).unwrap();
    assert!(one < first);
}

#[test]
fn round_trips_through_to_xml() {
    let original = load(&doc(r#"<volume step="8"/>
        <hotkeys>
            <hotkey key="Win+Alt+NumAdd" action="volume-up"/>
            <hotkey key="Ctrl+F9" action="set-volume" value="45"/>
            <hotkey key="Win+Numpad0" action="mute"/>
        </hotkeys>
        <watch master="hud" microphone="tray"/>
        <hud style="vbar" position="top-right" timeout="2000" scale="120"
            border="1" opacity="90" font="Cascadia &amp; Co"/>"#));
    assert!(original.warnings.is_empty(), "{:?}", original.warnings);

    let text = original.to_xml();
    let again = load(&text);
    assert!(again.warnings.is_empty(), "{:?}\n{text}", again.warnings);
    assert_eq!(values(&again), values(&original));
}

#[test]
fn saves_and_reloads_through_a_file() {
    let path = std::env::temp_dir()
        .join("y-coustic-config-test")
        .join(FILE_NAME);
    let mut settings = Settings::empty(path.clone());
    settings.step = 7;
    settings.save().expect("saves");

    let loaded = Settings::load_from(path.clone()).expect("loads");
    assert_eq!(loaded.step, 7);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());

    assert!(matches!(
        Settings::load_from(path),
        Err(LoadError::Missing(_))
    ));
}

#[test]
fn expands_environment_variables_in_paths() {
    assert_eq!(expand("100%"), "100%");
    assert_eq!(
        expand("%Y_COUSTIC_SURELY_UNSET%\\a"),
        "%Y_COUSTIC_SURELY_UNSET%\\a"
    );
    // SAFETY: tests in this crate touch no other variable.
    unsafe { std::env::set_var("Y_COUSTIC_TEST_DIR", "C:\\x") };
    assert_eq!(expand("%Y_COUSTIC_TEST_DIR%\\a.xml"), "C:\\x\\a.xml");
}
