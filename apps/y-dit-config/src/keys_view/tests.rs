use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use y_core::keys::{KeyEdit, KeyList, Keys, parse_keys};
use y_editor::config::SettingsFile;
use ypo_ui::keys_screen::{KeysMsg, KeysUi, listed, problem, settle};

use super::*;

fn set(file: &mut SettingsFile, command: Command, old: Option<Keys>, new: Keys) {
    file.apply(KeyEdit::Set(command, old, new));
}

fn remove(file: &mut SettingsFile, command: Command, old: Keys) {
    file.apply(KeyEdit::Remove(command, old));
}

fn reset(file: &mut SettingsFile, command: Command) {
    file.apply(KeyEdit::Reset(command));
}

fn keys_of(settings: &Settings, command: Command) -> Vec<Keys> {
    commands(settings).table.keys_of(command).collect()
}

fn holder(settings: &Settings, keys: Keys) -> Option<Command> {
    commands(settings).table.find(keys)
}

fn clash(settings: &Settings, command: Command) -> bool {
    commands(settings).clashes.iter().any(|c| c.lost == command)
}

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
    assert!(clash(&file.settings, Command::Open));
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
        let (group, words) = command.title();
        assert!(groups.contains(&group) && !words.is_empty(), "{command:?}");
    }
}

#[test]
fn typing_cannot_be_chosen_and_a_taken_key_is_said() {
    crate::tests::ours();
    let commands = commands(&Settings::default());
    let letter = Keys::shift(u16::from(b'A'));
    assert!(!problem(&commands, Command::Save, None, letter).1);
    let ctrl_s = Keys::ctrl(u16::from(b'S'));
    assert!(!problem(&commands, Command::Save, None, ctrl_s).1);
    assert_eq!(
        problem(&commands, Command::Save, Some(ctrl_s), ctrl_s),
        (None, true)
    );
    let (said, fine) = problem(&commands, Command::Open, None, ctrl_s);
    assert!(fine && said.is_some_and(|s| s.contains("Save")));

    let mut ui = KeysUi::default();
    let open = KeysMsg::Open(Command::Open, None);
    assert!(settle(&mut ui, open, NEW_MODIFIERS).is_none());
    let m = VIRTUAL_KEY(u16::from(b'M'));
    settle(&mut ui, KeysMsg::Key(m), NEW_MODIFIERS);
    assert_eq!(
        settle(&mut ui, KeysMsg::Closed { accepted: true }, NEW_MODIFIERS),
        Some(KeyEdit::Set(Command::Open, None, Keys::ctrl(m.0)))
    );
}

#[test]
fn a_search_goes_through_every_group_and_reads_keys() {
    crate::tests::ours();
    let commands = commands(&Settings::default());
    let mut ui = KeysUi::default();
    let with_a_key = listed(&commands, &ui);
    assert!(with_a_key.contains(&Command::Save) && !with_a_key.contains(&Command::CopyPath));
    ui.search = "copy path".to_owned();
    assert_eq!(listed(&commands, &ui), [Command::CopyPath]);
    ui.search = "ctrl+s".to_owned();
    assert!(listed(&commands, &ui).contains(&Command::Save));
    ui.search.clear();
    ui.shown = 1;
    assert_eq!(listed(&commands, &ui)[0].title().0, groups()[0]);
}
