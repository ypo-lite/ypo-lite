//! The Keys screen: Y-View's commands, for `ypo_ui::keys_screen`.

use windows::Win32::UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS;
use y_view::command::{self, Command, GROUPS};
use y_view::config::Config;
use ypo_ui::keys_screen::Commands;

/// A key to be added starts bare: a letter alone is a key in a viewer.
pub const NEW_MODIFIERS: HOT_KEY_MODIFIERS = HOT_KEY_MODIFIERS(0);

pub fn commands(config: &Config) -> Commands<Command> {
    let (table, clashes) = command::key_table(&config.keys);
    let of_group = |group| command::all().filter(move |command| command.title().0 == group);
    Commands {
        table,
        clashes,
        all: GROUPS.into_iter().flat_map(of_group).collect(),
        groups: GROUPS.to_vec(),
        title: Command::title,
        name: |command| command.name().unwrap_or_default(),
        defaults_of: command::defaults_of,
        is_shortcut: |_| true,
        lists_every_command: true,
        search_hint: "A command, or a key: rename, ctrl+c",
        note: "A key another command has is taken from it. On the grid, a letter or a digit \
               types a name: such a key works over a picture only. Changing a key rewrites \
               <keys>, and comments inside it are lost.",
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
    use y_core::keys::{KeyEdit, Keys};
    use ypo_ui::keys_screen::{KeysMsg, KeysUi, listed, problem, settle};

    use super::*;

    #[test]
    fn a_taken_key_is_said_and_ok_makes_the_edit() {
        let commands = commands(&Config::default());
        let ctrl_c = Keys::ctrl(u16::from(b'C'));
        assert!(!problem(&commands, Command::Copy, None, ctrl_c).1);
        assert_eq!(
            problem(&commands, Command::Copy, Some(ctrl_c), ctrl_c),
            (None, true)
        );
        let (said, fine) = problem(&commands, Command::Rename, None, ctrl_c);
        assert!(fine && said.is_some_and(|s| s.contains("Copy the file")));

        let mut ui = KeysUi::default();
        let open = KeysMsg::Open(Command::Rename, None);
        assert!(settle(&mut ui, open, NEW_MODIFIERS).is_none());
        let m = VIRTUAL_KEY(u16::from(b'M'));
        settle(&mut ui, KeysMsg::Key(m), NEW_MODIFIERS);
        assert_eq!(
            settle(&mut ui, KeysMsg::Closed { accepted: true }, NEW_MODIFIERS),
            Some(KeyEdit::Set(Command::Rename, None, Keys::plain(m.0)))
        );
        assert!(ui.open.is_none());
    }

    #[test]
    fn a_search_goes_through_every_group_and_reads_keys() {
        let commands = commands(&Config::default());
        let mut ui = KeysUi::default();
        let with_a_key = listed(&commands, &ui);
        assert!(with_a_key.contains(&Command::Copy) && !with_a_key.contains(&Command::Smooth));
        ui.shown = 1;
        assert_eq!(listed(&commands, &ui).len(), command::all().count());
        ui.shown = 2;
        assert_eq!(listed(&commands, &ui)[0].title().0, GROUPS[0]);
        ui.search = "copy the path".to_owned();
        assert_eq!(listed(&commands, &ui), [Command::CopyPath]);
        ui.search = "ctrl+c".to_owned();
        assert!(listed(&commands, &ui).contains(&Command::Copy));
    }
}
