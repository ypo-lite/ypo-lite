//! Tests of `edit`.

use std::path::PathBuf;

use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_CONTROL, MOD_SHIFT};

use super::*;
use crate::model::Target;

fn load(body: &str) -> Settings {
    Settings::parse(
        PathBuf::from("test.xml"),
        &format!("<y-coustic>{body}</y-coustic>"),
    )
    .expect("loads")
}

fn hotkeys() -> Settings {
    load(
        r#"<hotkeys>
            <!-- first -->
            <hotkey key="Win+F1" action="mute"/>
            <!-- second -->
            <hotkey key="Win+F2" action="volume-up"/>
            <!-- third -->
            <hotkey key="Win+F3" action="volume-down"/>
        </hotkeys>"#,
    )
}

fn lead(settings: &Settings, index: usize) -> &str {
    &settings.kept.hotkeys[index].lead[0].text
}

#[test]
fn a_comment_moves_with_its_entry() {
    let mut settings = hotkeys();
    assert_eq!(settings.move_entry_down(List::Hotkeys, 0), Some(1));
    assert_eq!(lead(&settings, 0), "second");
    assert_eq!(lead(&settings, 1), "first");
    assert_eq!(settings.hotkeys[1].action.name(), "mute");

    assert_eq!(settings.move_entry_up(List::Hotkeys, 2), Some(1));
    assert_eq!(lead(&settings, 1), "third");

    assert_eq!(settings.move_entry_up(List::Hotkeys, 0), None);
    assert_eq!(settings.move_entry_down(List::Hotkeys, 2), None);
    assert_eq!(settings.move_entry_down(List::Hotkeys, 9), None);
}

#[test]
fn removing_an_entry_removes_its_comments_and_nobody_elses() {
    let mut settings = hotkeys();
    assert!(settings.remove_entry(List::Hotkeys, 1));
    assert_eq!(settings.hotkeys.len(), 2);
    assert_eq!(lead(&settings, 0), "first");
    assert_eq!(lead(&settings, 1), "third");
    assert!(!settings.remove_entry(List::Hotkeys, 5));
    let text = settings.to_xml();
    assert!(!text.contains("second"), "{text}");
}

#[test]
fn a_new_entry_has_no_comments_and_the_others_keep_theirs() {
    let mut settings = hotkeys();
    let binding = settings.hotkeys[0];
    assert_eq!(settings.insert_hotkey(1, binding), 1);
    assert!(settings.kept.hotkeys[1].is_empty());
    assert_eq!(lead(&settings, 0), "first");
    assert_eq!(lead(&settings, 2), "second");

    // Past the end is the end.
    assert_eq!(settings.insert_hotkey(99, binding), 4);

    assert_eq!(settings.duplicate_entry(List::Hotkeys, 0), Some(1));
    assert!(settings.kept.hotkeys[1].is_empty());
    assert_eq!(settings.duplicate_entry(List::Hotkeys, 99), None);
}

#[test]
fn a_list_built_without_parts_can_still_be_edited() {
    let mut settings = hotkeys();
    let binding = settings.hotkeys[0];
    settings.kept.hotkeys.clear();
    settings.hotkeys.push(binding);
    assert_eq!(settings.move_entry_up(List::Hotkeys, 3), Some(2));
    assert_eq!(settings.kept.hotkeys.len(), settings.hotkeys.len());
}

#[test]
fn an_edited_file_saves_with_the_comments_where_the_entries_went() {
    let mut settings = hotkeys();
    settings.move_entry_down(List::Hotkeys, 0);
    let text = settings.to_xml();
    let second = text.find("<!-- second -->").unwrap();
    let first = text.find("<!-- first -->").unwrap();
    assert!(second < first, "{text}");
    let again = Settings::parse(PathBuf::from("test.xml"), &text).unwrap();
    assert_eq!(again.hotkeys, settings.hotkeys);
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
}

#[test]
fn a_group_s_layers_are_edited_apart_and_keep_their_comments() {
    let mut settings = load(
        r#"<controls>
            <!-- keys -->
            <keys up="Win+NumAdd">
                <!-- bare -->
                <layer mod="none" target="master"/>
                <layer mod="Shift" target="mic"/>
            </keys>
            <keys mute="Win+Alt+M" target="mic"/>
        </controls>"#,
    );
    assert_eq!(settings.len_of(List::Keys), 2);
    assert_eq!(settings.group_layer_count(0), 2);
    // A target-aimed group has no layers of its own to edit.
    assert_eq!(settings.group_layer_count(1), 0);
    let extra = Layer {
        modifiers: MOD_CONTROL.0,
        target: Target::Focused,
    };
    assert_eq!(settings.insert_group_layer(1, 0, extra), None);

    assert_eq!(settings.insert_group_layer(0, 1, extra), Some(1));
    assert_eq!(settings.group_layer_count(0), 3);
    assert_eq!(settings.kept.keys[0].layers[0].lead[0].text, "bare");
    assert!(settings.kept.keys[0].layers[1].is_empty());

    // The comment stays with its layer through a move.
    assert_eq!(settings.move_group_layer(0, 0, true), Some(1));
    assert_eq!(settings.kept.keys[0].layers[1].lead[0].text, "bare");
    assert_eq!(settings.move_group_layer(0, 2, true), None);

    assert!(settings.remove_group_layer(0, 1));
    assert_eq!(settings.group_layer_count(0), 2);
    assert!(!settings.remove_group_layer(0, 9));
    let text = settings.to_xml();
    assert!(!text.contains("bare"), "{text}");
    assert!(text.contains("<!-- keys -->"), "{text}");
}

#[test]
fn a_group_s_scope_and_its_layers_can_be_copied() {
    let mut settings = load(
        r#"<controls>
            <keys up="Win+NumAdd">
                <layer mod="none" target="master"/>
                <layer mod="Shift" target="mic"/>
            </keys>
            <keys mute="Win+Alt+M" target="mic"/>
        </controls>"#,
    );
    // The target group takes the layers of the first.
    assert!(settings.copy_group_layers(0, 1));
    assert_eq!(settings.group_layer_count(1), 2);
    assert_eq!(
        settings.controls.keys[0].scope,
        settings.controls.keys[1].scope
    );
    assert!(
        !settings.copy_group_layers(0, 1),
        "nothing changes the second time"
    );
    assert!(!settings.copy_group_layers(0, 0));
    assert!(!settings.copy_group_layers(0, 9));

    // And back to one target: the layers' comments go with them.
    assert!(settings.set_group_scope(1, Scope::Target(Target::Mic)));
    assert_eq!(settings.group_layer_count(1), 0);
    assert!(!settings.set_group_scope(1, Scope::Target(Target::Mic)));
}

#[test]
fn removing_or_moving_a_group_takes_its_layers_and_their_comments_along() {
    let mut settings = load(
        r#"<controls>
            <keys up="F1"><!-- one --><layer mod="none"/></keys>
            <keys up="F2"><!-- two --><layer mod="Ctrl"/></keys>
        </controls>"#,
    );
    assert_eq!(settings.move_entry_down(List::Keys, 0), Some(1));
    assert_eq!(settings.kept.keys[1].layers[0].lead[0].text, "one");
    assert_eq!(settings.kept.keys[0].layers[0].lead[0].text, "two");
    assert!(settings.remove_entry(List::Keys, 0));
    assert_eq!(settings.kept.keys.len(), 1);
    assert_eq!(settings.kept.keys[0].layers[0].lead[0].text, "one");

    assert_eq!(settings.duplicate_entry(List::Keys, 0), Some(1));
    assert_eq!(settings.group_layer_count(1), 1);
    assert!(settings.kept.keys[1].is_empty(), "a copy has no comments");
}

#[test]
fn what_is_used_twice_is_found() {
    let settings = load(
        r#"<hotkeys>
            <hotkey key="Win+F1" action="mute"/>
            <hotkey key="Win+F1" action="volume-up"/>
        </hotkeys>"#,
    );
    assert_eq!(settings.hotkeys.len(), 2);
    assert_eq!(settings.crossing_warnings().len(), 1);

    let mut mouse = load(r#"<mouse><wheel mod="Alt"/></mouse>"#);
    let again = mouse.mouse[0];
    mouse.insert_mouse(1, again);
    assert_eq!(mouse.shadowed_mouse_bindings(), vec![1]);
    mouse.mouse[1].modifiers = MOD_ALT.0 | MOD_SHIFT.0;
    assert!(mouse.shadowed_mouse_bindings().is_empty());
}

#[test]
fn modifiers_toggle_one_key_at_a_time() {
    let mut modifiers = 0;
    modifiers = toggle_modifier(modifiers, MOD_CONTROL);
    assert!(has_modifier(modifiers, MOD_CONTROL));
    modifiers = toggle_modifier(modifiers, MOD_SHIFT);
    assert!(has_modifier(modifiers, MOD_SHIFT));
    modifiers = toggle_modifier(modifiers, MOD_CONTROL);
    assert!(!has_modifier(modifiers, MOD_CONTROL));
    assert!(has_modifier(modifiers, MOD_SHIFT));
    assert!(!has_modifier(modifiers, MOD_ALT));
}
