use y_core::keys::parse_keys;

use super::*;

fn file(text: &str) -> SettingsFile {
    crate::tests::ours();
    SettingsFile::parse(text).expect("valid XML").0
}

fn key(text: &str) -> Keys {
    parse_keys(text).expect("a key")
}

#[test]
fn a_key_is_taken_from_the_command_that_had_it() {
    let mut file = file("<y-dit/>");
    // Save's own Ctrl+S goes to Find, with nothing written for Save.
    set(&mut file, Command::Find, Some(key("Ctrl+F")), key("Ctrl+S"));
    assert_eq!(keys_of(&file.settings, Command::Find), [key("Ctrl+S")]);
    assert!(keys_of(&file.settings, Command::Save).is_empty());
    assert_eq!(file.settings.key_entries.len(), 1);
    // Then to Open: Find is left with none, as it was written.
    set(&mut file, Command::Open, None, key("Ctrl+S"));
    assert_eq!(holder(&file.settings, key("Ctrl+S")), Some(Command::Open));
    assert!(keys_of(&file.settings, Command::Find).is_empty());
    assert!(commands::table(&file.settings.key_entries).1.is_empty());
    // Back to its own, Save takes it back.
    reset(&mut file, Command::Save);
    assert_eq!(keys_of(&file.settings, Command::Save), [key("Ctrl+S")]);
    assert_eq!(keys_of(&file.settings, Command::Open), [key("Ctrl+O")]);
    reset(&mut file, Command::Find);
    assert!(
        file.settings.key_entries.is_empty(),
        "{:?}",
        file.settings.key_entries
    );
}

#[test]
fn typing_is_not_a_shortcut_and_the_file_keeps_its_comments() {
    let mut file = file(
        "<y-dit><keys><!-- mine --><key action=\"save\" keys=\"F2\"/><key action=\"open\" keys=\"F2\"/></keys></y-dit>",
    );
    assert!(clash(&file.settings, Command::Open).is_some());
    let before = file.settings.clone();
    set(&mut file, Command::Find, None, key("Shift+A"));
    remove(&mut file, Command::Find, key("Ctrl+Q"));
    assert_eq!(file.settings, before);
    set(&mut file, Command::Save, Some(key("F2")), key("F4"));
    assert!(file.to_xml().contains("mine"));
    let (_, warnings) = SettingsFile::parse(&file.to_xml()).unwrap();
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn every_command_is_in_a_group() {
    crate::tests::ours();
    let groups = groups();
    for command in commands::all() {
        let (group, words) = title(command);
        assert!(groups.contains(&group) && !words.is_empty(), "{command:?}");
    }
}
