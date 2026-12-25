//! The Keys screen: the editor's commands, for `ypo_ui::keys_screen`.

use windows::Win32::UI::Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_CONTROL};
use y_editor::commands::{self, Command};
use y_editor::config::Settings;
use ypo_ui::keys_screen::Commands;

/// A key to be added starts with Ctrl: without it, it would be typing.
pub const NEW_MODIFIERS: HOT_KEY_MODIFIERS = MOD_CONTROL;

/// The groups, in the order their first command comes.
fn groups() -> Vec<&'static str> {
    let mut groups: Vec<&str> = Vec::new();
    for command in commands::all() {
        let (group, _) = command.title();
        if !groups.contains(&group) {
            groups.push(group);
        }
    }
    groups
}

pub fn commands(settings: &Settings) -> Commands<Command> {
    let (table, clashes) = commands::table(&settings.key_entries);
    Commands {
        table,
        clashes,
        all: commands::all().collect(),
        groups: groups(),
        title: Command::title,
        name: Command::name,
        defaults_of: commands::defaults_of,
        is_shortcut: commands::is_shortcut,
        lists_every_command: false,
        search_hint: "A command, or a key: save, ctrl+s",
        note: "A key another command has is taken from it. The editor's own keys (arrows, Home, \
               End, Tab, Enter…) are not listed.",
    }
}

#[cfg(test)]
mod tests;
