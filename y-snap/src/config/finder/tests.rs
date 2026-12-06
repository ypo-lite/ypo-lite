//! Tests of the `<finder>` reader and writer.

use super::*;
use crate::config::Settings;
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_CONTROL, MOD_SHIFT};

fn load(name: &str, text: &str) -> Settings {
    let path = std::env::temp_dir().join(format!("y-snap-finder-{name}.xml"));
    std::fs::write(&path, text).expect("temporary file");
    let settings = Settings::load_from(path.clone()).expect("loads");
    let _ = std::fs::remove_file(&path);
    settings
}

#[test]
fn no_section_means_the_defaults_and_no_automatic_trigger() {
    let settings = load("absent", "<y-snap></y-snap>");
    assert_eq!(settings.finder, Finder::default());
    assert!(settings.finder.styles.is_empty());
    assert!(settings.warnings.is_empty());
    // The action still has a look to play.
    assert_eq!(settings.finder.style(None).look, Look::default());
}

#[test]
fn the_defaults_are_the_tuned_values() {
    let strict = Shake::new(HOT_KEY_MODIFIERS(0));
    assert_eq!(
        (strict.speed, strict.reversals, strict.segment),
        (3000, 3, 120)
    );
    let held = Shake::new(MOD_CONTROL);
    assert_eq!((held.speed, held.reversals), (1200, 2));
    let tap = Tap::new(TapKey::Ctrl);
    assert_eq!((tap.count, tap.max_hold_ms, tap.max_gap_ms), (2, 200, 400));
    assert!(Finder::default().guard);
}

#[test]
fn reads_styles_with_their_triggers() {
    let settings = load(
        "all",
        r##"<y-snap>
             <finder guard="false" size="200" color="#00C8FF">
               <exclude process="Game.EXE"/>
               <exclude process="vlc"/>
               <style name="quick" shape="halo" auto-color="true" duration="1500">
                 <tap key="ctrl" hold="150" gap="350"/>
                 <shake mod="Ctrl"/>
               </style>
               <style name="radar" default="true" dim="70" recall="center">
                 <shake shapes="horizontal, vertical" speed="2500" dominance="2.0"/>
                 <tap key="Shift" side="right" count="3"/>
               </style>
               <style name="screens" shape="monitor">
                 <shake shapes="circle" degrees="540" circle-speed="1800"
                        window="800" segment="100" reversals="4" cooldown="1200"/>
                 <shake mod="Ctrl+Shift"/>
               </style>
             </finder>
           </y-snap>"##,
    );
    assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
    let finder = &settings.finder;
    assert!(!finder.guard);
    assert_eq!(finder.exclude, ["game", "vlc"]);
    assert_eq!(finder.look.size, 200);
    assert_eq!(finder.styles.len(), 3);
    assert_eq!(finder.default_style, 1);

    // Looks cascade: finder defaults, then the style.
    let quick = &finder.styles[0];
    assert_eq!(quick.look.shape, Shape::Halo);
    assert_eq!(quick.look.size, 200);
    assert_eq!(quick.look.color, Color::rgb(0x00, 0xC8, 0xFF));
    assert!(quick.look.auto_color);
    assert_eq!(quick.look.duration_ms, 1500);
    let radar = &finder.styles[1];
    assert_eq!(radar.look.shape, Shape::Beacon);
    assert_eq!((radar.look.dim, radar.look.recall), (70, Recall::Center));

    let tap = quick.taps[0];
    assert_eq!((tap.key, tap.side, tap.count), (TapKey::Ctrl, Side::Any, 2));
    assert_eq!((tap.max_hold_ms, tap.max_gap_ms), (150, 350));
    // A held modifier relaxes the defaults.
    let held = quick.shakes[0];
    assert_eq!(held.modifiers, MOD_CONTROL);
    assert_eq!((held.speed, held.reversals), (1200, 2));
    assert!(held.all_shapes());

    let shake = radar.shakes[0];
    assert_eq!(shake.shapes, [true, true, false]);
    assert_eq!((shake.speed, shake.dominance), (2500, 2.0));
    let tap = radar.taps[0];
    assert_eq!(
        (tap.key, tap.side, tap.count),
        (TapKey::Shift, Side::Right, 3)
    );

    let circle = finder.styles[2].shakes[0];
    assert_eq!(circle.shapes, [false, false, true]);
    assert_eq!((circle.circle_degrees, circle.circle_speed), (540, 1800));
    assert_eq!((circle.window_ms, circle.segment), (800, 100));
    assert_eq!((circle.reversals, circle.cooldown_ms), (4, 1200));
    assert_eq!(
        finder.styles[2].shakes[1].modifiers,
        MOD_CONTROL | MOD_SHIFT
    );

    // The action can ask for a style by name, or take the default one.
    assert_eq!(finder.style(Some("screens")).look.shape, Shape::Monitor);
    assert_eq!(finder.style(None).name, "radar");
    assert_eq!(finder.style(Some("missing")).name, "radar");
}

#[test]
fn a_bad_value_is_a_warning_and_keeps_the_default() {
    let settings = load(
        "bad",
        r##"<y-snap>
             <finder shape="sparkle" duration="12" size="big" color="red" wobble="1">
               <exclude/>
               <surprise/>
               <style name="a" recall="teleport" auto-color="maybe">
                 <tap key="ctrl" count="9" side="middle"/>
                 <shake shapes="wiggle" dominance="9.5"/>
                 <dance/>
               </style>
             </finder>
           </y-snap>"##,
    );
    let finder = &settings.finder;
    let default = Look::default();
    assert_eq!(finder.look, default);
    assert!(finder.exclude.is_empty());
    let style = &finder.styles[0];
    assert_eq!(style.look, default);
    assert_eq!(style.taps[0], Tap::new(TapKey::Ctrl));
    assert_eq!(
        style.shakes[0].dominance,
        Shake::new(HOT_KEY_MODIFIERS(0)).dominance
    );
    assert!(style.shakes[0].all_shapes());

    let all = settings.warnings.join("\n");
    for expected in [
        "unknown shape",
        "outside 300..5000",
        "size is \"big\"",
        "not a colour",
        "no wobble attribute",
        "needs a process name",
        "<surprise> does not belong in <finder>",
        "unknown recall",
        "auto-color \"maybe\" is not true or false",
        "count is 9",
        "unknown side",
        "shapes \"wiggle\"",
        "dominance is 9.5",
        "<dance> does not belong in <style>",
    ] {
        assert!(all.contains(expected), "{expected:?} missing from:\n{all}");
    }
    assert_eq!(settings.warnings.len(), 14, "{all}");
}

#[test]
fn what_cannot_work_is_skipped_with_a_warning() {
    let settings = load(
        "skipped",
        r##"<y-snap>
             <finder>
               <style/>
               <style name="one">
                 <tap/>
                 <tap key="hyper"/>
                 <shake mod="hyper"/>
                 <tap key="ctrl"/>
                 <shake shapes="circle"/>
               </style>
               <style name="one"/>
               <style name="two" default="true">
                 <tap key="Control"/>
                 <shake shapes="circle,vertical"/>
                 <shake shapes="circle"/>
               </style>
               <style name="three" default="true"/>
             </finder>
           </y-snap>"##,
    );
    let finder = &settings.finder;
    let names: Vec<_> = finder.styles.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["one", "two", "three"]);
    assert_eq!(finder.default_style, 1);
    assert_eq!(finder.styles[0].taps.len(), 1);
    assert_eq!(finder.styles[0].shakes.len(), 1);
    // The same tap, and a circle already taken, are left to the first.
    assert!(finder.styles[1].taps.is_empty());
    assert_eq!(finder.styles[1].shakes.len(), 1);
    assert_eq!(finder.styles[1].shakes[0].shapes, [false, true, false]);

    let all = settings.warnings.join("\n");
    for expected in [
        "needs a name",
        "needs a key",
        "unknown tap key",
        "not a set of modifiers",
        "second style named \"one\"",
        "already used by another trigger",
        "second default style",
    ] {
        assert!(all.contains(expected), "{expected:?} missing from:\n{all}");
    }
}

#[test]
fn a_second_section_is_ignored_with_a_warning() {
    let settings = load(
        "twice",
        r#"<y-snap><finder size="100"/><finder size="300"/></y-snap>"#,
    );
    assert_eq!(settings.finder.look.size, 100);
    assert_eq!(settings.warnings.len(), 1);
    assert!(settings.warnings[0].contains("second <finder>"));
}

#[test]
fn a_default_finder_is_not_written() {
    let settings = load("quiet", "<y-snap><finder/></y-snap>");
    assert!(!settings.to_xml().contains("<finder"));
}

#[test]
fn only_what_changed_is_written_and_it_reads_back() {
    let mut settings = load("round", "<y-snap></y-snap>");
    let finder = &mut settings.finder;
    finder.look.color = Color::rgb(1, 2, 3);
    finder.exclude = vec!["game".into(), "vlc".into()];
    let mut quick = Style::new("quick", finder.look);
    quick.look.shape = Shape::Halo;
    quick.look.auto_color = true;
    quick.look.all_monitors = true;
    quick.taps.push(Tap::new(TapKey::Ctrl));
    let mut shake = Shake::new(MOD_CONTROL);
    shake.speed = 900;
    shake.dominance = 1.75;
    quick.shakes.push(shake);
    let mut radar = Style::new("radar", finder.look);
    let mut tap = Tap::new(TapKey::Shift);
    tap.side = Side::Left;
    tap.count = 3;
    radar.taps.push(tap);
    let mut circle = Shake::new(HOT_KEY_MODIFIERS(0));
    circle.shapes = [false, false, true];
    radar.shakes.push(circle);
    finder.styles = vec![quick, radar];
    finder.default_style = 1;

    let xml = settings.to_xml();
    assert!(
        xml.contains(
            "<style name=\"quick\" shape=\"halo\" auto-color=\"true\" all-monitors=\"true\">"
        ),
        "{xml}"
    );
    assert!(xml.contains("speed=\"900\""), "{xml}");
    assert!(xml.contains("shapes=\"circle\""), "{xml}");
    assert!(xml.contains("default=\"true\""), "{xml}");
    assert!(!xml.contains("segment"), "defaults stay out: {xml}");
    assert!(!xml.contains("duration="), "defaults stay out: {xml}");
    assert!(!xml.contains("hold="), "defaults stay out: {xml}");

    let path = std::env::temp_dir().join("y-snap-finder-roundtrip.xml");
    std::fs::write(&path, &xml).expect("temporary file");
    let reloaded = Settings::load_from(path.clone()).expect("reloads");
    let _ = std::fs::remove_file(&path);
    assert!(reloaded.warnings.is_empty(), "{:?}", reloaded.warnings);
    assert_eq!(reloaded.finder, settings.finder);
}

#[test]
fn process_names_are_compared_without_case_or_extension() {
    assert_eq!(normalize_process(" Game.EXE "), "game");
    assert_eq!(normalize_process("vlc"), "vlc");
    assert_eq!(normalize_process(".exe"), "");
}

#[test]
fn every_name_round_trips() {
    for shape in Shape::ALL {
        assert_eq!(Shape::from_name(shape.name()), Some(shape));
    }
    for key in TapKey::ALL {
        assert_eq!(TapKey::from_name(key.name()), Some(key));
    }
    for shape in ShakeShape::ALL {
        assert_eq!(ShakeShape::from_name(shape.name()), Some(shape));
    }
    assert_eq!(Shape::from_name("Beacon"), None);
}

/// Finder bindings in the hotkey and mouse sections: the warnings they raise.
mod bindings {
    use crate::config::Settings;

    fn load(name: &str, text: &str) -> Settings {
        let path = std::env::temp_dir().join(format!("y-snap-finder-bindings-{name}.xml"));
        std::fs::write(&path, text).expect("temporary file");
        let settings = Settings::load_from(path.clone()).expect("loads");
        let _ = std::fs::remove_file(&path);
        settings
    }

    #[test]
    fn a_binding_picks_a_style_by_name_and_it_reads_back() {
        let settings = load(
            "pick",
            r#"<y-snap>
                 <hotkeys>
                   <hotkey key="Ctrl+Alt+F" action="find-mouse" style="radar"/>
                   <hotkey key="Ctrl+Alt+G" action="find-mouse"/>
                 </hotkeys>
                 <mouse>
                   <shortcut button="middle" mod="Win" action="find-mouse" style="quick"/>
                 </mouse>
                 <finder>
                   <style name="quick"/>
                   <style name="radar"/>
                 </finder>
               </y-snap>"#,
        );
        assert!(settings.warnings.is_empty(), "{:?}", settings.warnings);
        assert_eq!(settings.hotkeys[0].style, Some(1));
        assert_eq!(settings.hotkeys[1].style, None);
        assert_eq!(settings.mouse_shortcuts[0].style, Some(0));

        let xml = settings.to_xml();
        assert!(
            xml.contains("action=\"find-mouse\" style=\"radar\""),
            "{xml}"
        );
        assert!(
            xml.contains("action=\"find-mouse\" style=\"quick\""),
            "{xml}"
        );
    }

    #[test]
    fn an_unknown_style_or_a_style_on_another_action_is_a_warning() {
        let settings = load(
            "unknown",
            r#"<y-snap>
                 <hotkeys>
                   <hotkey key="Ctrl+Alt+F" action="find-mouse" style="nope"/>
                   <hotkey key="Ctrl+Alt+G" action="minimize" style="quick"/>
                 </hotkeys>
                 <finder><style name="quick"/></finder>
               </y-snap>"#,
        );
        assert_eq!(settings.hotkeys[0].style, None);
        assert_eq!(settings.hotkeys[1].style, None);
        let all = settings.warnings.join("\n");
        assert!(all.contains("no finder style named"), "{all}");
        assert!(all.contains("only applies to the find-mouse"), "{all}");
    }
}
