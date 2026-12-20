//! `<keys>`: the keys a command has (Y-View's own, with the file's entries over
//! them), and how they are changed. A key chosen for a command is taken from
//! the one that had it, so what is written never gives a key twice.

use y_core::keys::{KeyEntry, Keys};
use y_view::command::{self, Command};
use y_view::config::Config;

/// The keys `command` has, the first being the one menus show.
pub fn keys_of(config: &Config, command: Command) -> Vec<Keys> {
    let (table, _) = command::key_table(&config.keys);
    table.keys_of(command).collect()
}

/// The command that has `keys`.
pub fn holder(config: &Config, keys: Keys) -> Option<Command> {
    command::key_table(&config.keys).0.find(keys)
}

/// What the file writes for `command` that it does not get.
pub fn clash(config: &Config, command: Command) -> Option<String> {
    let (_, clashes) = command::key_table(&config.keys);
    let clash = clashes.iter().find(|clash| clash.lost == command)?;
    let (group, words) = clash.kept.title();
    Some(format!(
        "⚠ {} is also written for {group}: {words}, which has it",
        clash.keys.label()
    ))
}

/// Gives `command` the keys `keys`, and takes them from any other entry.
fn put(config: &mut Config, command: Command, keys: Vec<Keys>) {
    let entries = &mut config.keys;
    entries.retain_mut(|entry| {
        if entry.action == command || !entry.keys.iter().any(|key| keys.contains(key)) {
            return true;
        }
        entry.keys.retain(|key| !keys.contains(key));
        entry.keys != command::defaults_of(entry.action)
    });
    let own = entries.iter().position(|entry| entry.action == command);
    // Its own keys again need no entry.
    if keys == command::defaults_of(command) {
        if let Some(at) = own {
            entries.remove(at);
        }
        return;
    }
    match own {
        Some(at) => entries[at].keys = keys,
        None => entries.push(KeyEntry {
            action: command,
            keys,
        }),
    }
}

/// `new` in the place of `old`, or after the command's other keys.
pub fn set(config: &mut Config, command: Command, old: Option<Keys>, new: Keys) {
    let mut keys = keys_of(config, command);
    if keys.contains(&new) {
        return;
    }
    match old.and_then(|old| keys.iter().position(|&key| key == old)) {
        Some(at) => keys[at] = new,
        None => keys.push(new),
    }
    put(config, command, keys);
}

pub fn remove(config: &mut Config, command: Command, old: Keys) {
    let mut keys = keys_of(config, command);
    if keys.contains(&old) {
        keys.retain(|&key| key != old);
        put(config, command, keys);
    }
}

/// Back to Y-View's own keys for `command`.
pub fn reset(config: &mut Config, command: Command) {
    let own = command::defaults_of(command);
    if keys_of(config, command) != own {
        put(config, command, own);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u16 = b'S' as u16;
    const M: u16 = b'M' as u16;

    #[test]
    fn a_key_given_is_taken_from_the_one_that_had_it() {
        let mut config = Config::default();
        // Sidebar's own key, given to Rename.
        set(&mut config, Command::Rename, None, Keys::plain(S));
        assert_eq!(holder(&config, Keys::plain(S)), Some(Command::Rename));
        assert!(keys_of(&config, Command::Sidebar).is_empty());
        // Moved again: the sidebar has its own back.
        set(
            &mut config,
            Command::Rename,
            Some(Keys::plain(S)),
            Keys::plain(M),
        );
        assert_eq!(holder(&config, Keys::plain(S)), Some(Command::Sidebar));
        assert_eq!(clash(&config, Command::Rename), None);
    }

    #[test]
    fn a_command_back_to_its_own_keys_leaves_no_entry() {
        let mut config = Config::default();
        set(&mut config, Command::Sidebar, None, Keys::plain(M));
        reset(&mut config, Command::Sidebar);
        assert!(config.keys.is_empty());
        remove(&mut config, Command::Sidebar, Keys::plain(S));
        assert!(keys_of(&config, Command::Sidebar).is_empty());
        set(&mut config, Command::Sidebar, None, Keys::plain(S));
        assert!(config.keys.is_empty());
    }

    #[test]
    fn a_reset_takes_the_default_back() {
        let mut config = Config::default();
        set(&mut config, Command::Rename, None, Keys::plain(S));
        reset(&mut config, Command::Sidebar);
        assert_eq!(holder(&config, Keys::plain(S)), Some(Command::Sidebar));
        // Rename's entry is down to its own key, so it is gone.
        assert!(config.keys.is_empty());
    }
}
