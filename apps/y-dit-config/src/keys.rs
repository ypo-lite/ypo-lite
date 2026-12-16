//! `<keys>`: the keys a command has (y-dit's own, with the file's entries over
//! them), and how they are changed. A key chosen for a command is taken from
//! the one that had it, so what is written never gives a key twice.

use y_core::keys::{KeyEntry, Keys};
use y_editor::commands::{self, Command};
use y_editor::config::{Settings, SettingsFile};

/// What the screen calls `command`: its group, and its words there.
pub fn title(command: Command) -> (&'static str, &'static str) {
    command.title()
}

/// The groups, in the order their first command comes.
pub fn groups() -> Vec<&'static str> {
    let mut groups: Vec<&str> = Vec::new();
    for command in commands::all() {
        let (group, _) = title(command);
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    groups
}

/// The keys `command` has, the first being the one menus show.
pub fn keys_of(settings: &Settings, command: Command) -> Vec<Keys> {
    let (table, _) = commands::table(&settings.key_entries);
    table.keys_of(command).collect()
}

/// The command that has `keys`.
pub fn holder(settings: &Settings, keys: Keys) -> Option<Command> {
    commands::table(&settings.key_entries).0.find(keys)
}

/// Whether y-dit takes `keys` as a shortcut: anything else is typing.
pub fn is_shortcut(keys: Keys) -> bool {
    keys.ctrl || keys.alt || (0x70..=0x87).contains(&keys.key)
}

/// What the file writes for `command` that it does not get.
pub fn clash(settings: &Settings, command: Command) -> Option<String> {
    let (_, clashes) = commands::table(&settings.key_entries);
    let clash = clashes.iter().find(|clash| clash.lost == command)?;
    let (group, words) = title(clash.kept);
    Some(format!(
        "⚠ {} is also written for {group}: {words}, which has it",
        clash.keys.label()
    ))
}

/// Gives `command` the keys `keys`, and takes them from any other entry.
fn put(file: &mut SettingsFile, command: Command, keys: Vec<Keys>) {
    for at in (0..file.settings.key_entries.len()).rev() {
        let entry = &mut file.settings.key_entries[at];
        if entry.action == command || !entry.keys.iter().any(|k| keys.contains(k)) {
            continue;
        }
        entry.keys.retain(|k| !keys.contains(k));
        if entry.keys == commands::defaults_of(entry.action) {
            file.keys().remove(at);
        }
    }
    let entries = &file.settings.key_entries;
    let own = entries.iter().position(|entry| entry.action == command);
    // Its own keys again need no entry.
    if keys == commands::defaults_of(command) {
        if let Some(at) = own {
            file.keys().remove(at);
        }
        return;
    }
    match own {
        Some(at) => file.settings.key_entries[at].keys = keys,
        None => file.keys().push(KeyEntry {
            action: command,
            keys,
        }),
    }
}

/// `new` in the place of `old`, or after the command's other keys.
pub fn set(file: &mut SettingsFile, command: Command, old: Option<Keys>, new: Keys) {
    let mut keys = keys_of(&file.settings, command);
    if !is_shortcut(new) || keys.contains(&new) {
        return;
    }
    match old.and_then(|old| keys.iter().position(|&k| k == old)) {
        Some(at) => keys[at] = new,
        None => keys.push(new),
    }
    put(file, command, keys);
}

pub fn remove(file: &mut SettingsFile, command: Command, old: Keys) {
    let mut keys = keys_of(&file.settings, command);
    if keys.contains(&old) {
        keys.retain(|&k| k != old);
        put(file, command, keys);
    }
}

/// Back to y-dit's own keys for `command`.
pub fn reset(file: &mut SettingsFile, command: Command) {
    let own = commands::defaults_of(command);
    if keys_of(&file.settings, command) != own {
        put(file, command, own);
    }
}

#[cfg(test)]
mod tests;
