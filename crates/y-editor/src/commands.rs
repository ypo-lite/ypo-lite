//! What the keys can ask for, by the names `<keys>` writes, with their keys
//! unless the settings say otherwise.

#[cfg(feature = "bookmarks")]
use windows::Win32::UI::Input::KeyboardAndMouse::VK_F2;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_ADD, VK_DIVIDE, VK_DOWN, VK_F3, VK_F5, VK_F10, VK_NUMPAD0, VK_OEM_2, VK_OEM_COMMA,
    VK_OEM_MINUS, VK_OEM_PLUS, VK_SUBTRACT, VK_TAB, VK_UP,
};
use y_core::keys::{Clash, KeyEntry, KeyTable, Keys};
use y_text::encoding::{Encoding, LineEnding};
use y_textedit::{BinaryView, Language, Markup};

use crate::identity::names;

pub(crate) use table::COMMANDS;
use table::Listed;

mod table;

/// The codes of [`Command::Host`] start here, over those of the names.
const HOST_CODES: usize = 0x8000;

/// The codes of [`Command::Jump`] start here.
const JUMP_CODES: usize = 0x1_0000;

/// The codes of [`Command::SessionPick`], and the place that means the name
/// typed.
const SESSION_CODES: usize = 0x200_0000;

/// The codes of [`Command::RecentPick`], over every other.
const RECENT_CODES: usize = 0x300_0000;
/// The [`Command::SessionPick`] of the name typed on the card, not one of
/// those listed.
pub const TYPED_NAME: u32 = 0xFFFF;

/// What a command of the bookmarks does to them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookmarkStep {
    /// Sets or takes away: they are to be written down.
    Marked,
    /// Goes to one.
    Moved,
}

/// Which of the two `editing` is, if it is of the bookmarks.
pub fn bookmark_step(editing: y_textedit::Command) -> Option<BookmarkStep> {
    use y_textedit::Command as Editing;
    match editing {
        Editing::ToggleBookmark | Editing::ClearBookmarks => Some(BookmarkStep::Marked),
        Editing::NextBookmark | Editing::PreviousBookmark => Some(BookmarkStep::Moved),
        _ => None,
    }
}

/// What the editor can be asked to do, by a key, a menu or the palette.
///
/// A new one is a variant, a row of `COMMANDS` (without it it has no name:
/// no key, no line in the palette) and an arm of `run_command`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// A new, empty document.
    New,
    /// Chooses files to open.
    Open,
    /// Saves the document.
    Save,
    /// Saves it under another name.
    SaveAs,
    /// Reads the file again.
    Reload,
    /// Refuses the edits, or takes them again.
    ReadOnly,
    /// Shows what another program adds to the file.
    Follow,
    /// Closes the tab.
    CloseTab,
    /// Closes the unpinned tabs but one.
    CloseOthers,
    /// Closes the unpinned tabs after one.
    CloseRight,
    /// Closes all the unpinned tabs.
    CloseAll,
    /// Pins the tab, or unpins it.
    PinTab,
    /// Opens the file closed last.
    ReopenTab,
    /// Copies the file's full path.
    CopyPath,
    /// Copies the file's name.
    CopyName,
    /// Shows the file in Explorer.
    ShowInExplorer,
    /// The tab gets a window of its own.
    MoveToWindow,
    /// Shows the tab after this one.
    NextTab,
    /// Shows the tab before this one.
    PreviousTab,
    /// Opens the search.
    Find,
    /// Opens the search with *Replace*.
    Replace,
    /// Goes to the next match.
    FindNext,
    /// Goes to the previous match.
    FindPrevious,
    /// Asks for a line to go to.
    GoToLine,
    /// The list of the document's bookmarks, to jump to one.
    Bookmarks,
    /// The bookmark chosen in that list, by its place (no name, no key).
    Jump(u32),
    /// Saves the open files as a named session.
    SessionSave,
    /// Loads a named session.
    SessionLoad,
    /// Renames a named session.
    SessionRename,
    /// Deletes a named session.
    SessionDelete,
    /// The session chosen on that card, by its place (no name, no key).
    SessionPick(u32),
    /// The recent files, on a card.
    Recent,
    /// The file chosen among them, by its place (no name, no key).
    RecentPick(u32),
    /// Forgets the recent files.
    ClearRecent,
    /// The preview beside the text.
    Preview,
    /// The preview alone.
    PreviewOnly,
    /// The internal clipboard on, its list at the right; or off.
    ClipboardPanel,
    /// Windows' clipboard pasted, whichever one is in use.
    PasteSystem,
    /// A binary file looked at so.
    ShowAs(BinaryView),
    /// And the next way, round the three.
    NextView,
    /// Shows or hides the numbers of the lines.
    LineNumbers,
    /// Wraps long lines, or lets them run off the window.
    WordWrap,
    /// Shows or hides spaces, line breaks and control characters.
    SpecialCharacters,
    /// The text at this percentage of the settings' size.
    Zoom(u32),
    /// Larger text.
    ZoomIn,
    /// Smaller text.
    ZoomOut,
    /// The settings' size again.
    ZoomReset,
    /// The settings app; the settings file if there is none.
    Settings,
    /// Opens the settings file.
    SettingsFile,
    /// The menu of the title bar's button.
    Menu,
    /// The list of every command, to type the name of one.
    Palette,
    /// Closes the program.
    Exit,
    /// Reads the file again in this encoding.
    Reopen(Encoding),
    /// The encoding, and whether with a byte-order mark, of the next save.
    Encode(Encoding, bool),
    /// The line ending of the next save.
    Breaks(LineEnding),
    /// What the document is written in.
    Language(Language),
    /// Tab writes spaces, or a tab, in this document.
    IndentSpaces(bool),
    /// The cells a tab takes in this document.
    TabWidth(usize),
    /// One of the editor's own.
    Edit(y_textedit::Command),
    /// One of the application around the editor, by its place in
    /// [`names::Names::commands`].
    Host(u16),
}

/// A command the application around the editor adds to the editor's own.
pub struct HostCommand {
    /// What `<keys>` writes; none of the editor's names.
    pub name: &'static str,
    /// The group it is listed under, and what it is called there.
    pub group: &'static str,
    /// What it is called in that group.
    pub label: &'static str,
    /// The icon of its row in the app's menu.
    pub glyph: char,
    /// Its default keys, the one the menus show first. A key given here is
    /// taken from the editor's command that has it by default.
    pub keys: &'static [Keys],
}

impl HostCommand {
    /// Of the application that is running; `None` for a place it has not.
    fn at(place: u16) -> Option<&'static Self> {
        names::get().commands.get(usize::from(place))
    }
}

/// Every command that has a name: the editor's, then the host's.
pub fn all() -> impl Iterator<Item = Command> {
    let host = (0..names::get().commands.len()).map(|place| Command::Host(place as u16));
    COMMANDS.iter().map(|listed| listed.command).chain(host)
}

/// A Markdown helper, as the editor runs it.
pub const fn markdown(markup: Markup) -> Command {
    Command::Edit(y_textedit::Command::Markdown(markup))
}

impl Command {
    /// The command `<keys>` writes as `name`.
    pub fn from_name(name: &str) -> Option<Self> {
        all().find(|command| command.name() == name)
    }

    /// What `<keys>` writes for it; empty for one that has no name.
    pub fn name(self) -> &'static str {
        if let Command::Host(place) = self {
            return HostCommand::at(place).map_or("", |host| host.name);
        }
        self.listed().map_or("", |listed| listed.name)
    }

    /// A number for it, never 0, to send it in a message.
    pub fn code(self) -> usize {
        if let Command::Host(place) = self {
            return HOST_CODES + usize::from(place);
        }
        if let Command::RecentPick(n) = self {
            return RECENT_CODES + n as usize;
        }
        if let Command::SessionPick(n) = self {
            return SESSION_CODES + n as usize;
        }
        if let Command::Jump(n) = self {
            return JUMP_CODES + n as usize;
        }
        COMMANDS
            .iter()
            .position(|listed| listed.command == self)
            .map_or(0, |place| place + 1)
    }

    /// The command of a [`Command::code`].
    pub fn from_code(code: usize) -> Option<Self> {
        if let Some(n) = code.checked_sub(RECENT_CODES) {
            return u32::try_from(n).ok().map(Command::RecentPick);
        }
        if let Some(n) = code.checked_sub(SESSION_CODES) {
            return u32::try_from(n).ok().map(Command::SessionPick);
        }
        if let Some(n) = code.checked_sub(JUMP_CODES) {
            return u32::try_from(n).ok().map(Command::Jump);
        }
        if let Some(n) = code.checked_sub(HOST_CODES) {
            return u16::try_from(n).ok().map(Command::Host);
        }
        COMMANDS
            .get(code.checked_sub(1)?)
            .map(|listed| listed.command)
    }

    /// Its row in [`COMMANDS`], if it has a name.
    fn listed(self) -> Option<&'static Listed> {
        COMMANDS.iter().find(|listed| listed.command == self)
    }

    /// The group it is listed under, and what it is called there: the words
    /// of the menus and of the palette.
    pub fn title(self) -> (&'static str, &'static str) {
        if let Command::Host(place) = self {
            return HostCommand::at(place).map_or(("", ""), |host| (host.group, host.label));
        }
        if let Some(listed) = self.listed() {
            return (listed.group, listed.label);
        }
        // Those with no name.
        match self {
            Command::Jump(_) => ("Bookmarks", "Jump"),
            Command::SessionPick(_) => ("Sessions", "Choose"),
            Command::RecentPick(_) => ("File", "Open"),
            Command::Zoom(_) => ("View", "Zoom"),
            _ => ("", ""),
        }
    }

    /// Whether it acts on the text of the tab: a tab of the host's has none.
    pub(crate) fn needs_text(self) -> bool {
        match self {
            Command::Host(_)
            | Command::SessionPick(_)
            | Command::RecentPick(_)
            | Command::Zoom(_) => false,
            _ => self.listed().is_none_or(|listed| listed.needs_text),
        }
    }
}

/// The default keys; the first of a command's is the one the menus show.
fn defaults() -> Vec<(Keys, Command)> {
    with_host(names::get().commands, editor_defaults())
}

/// The keys of `host`'s commands, then the `editor`'s that none of them took.
fn with_host(host: &[HostCommand], editor: Vec<(Keys, Command)>) -> Vec<(Keys, Command)> {
    let mut all: Vec<(Keys, Command)> = host
        .iter()
        .enumerate()
        .flat_map(|(place, one)| {
            one.keys
                .iter()
                .map(move |&k| (k, Command::Host(place as u16)))
        })
        .collect();
    let taken = all.len();
    for (keys, command) in editor {
        if !all[..taken].iter().any(|&(k, _)| k == keys) {
            all.push((keys, command));
        }
    }
    all
}

fn editor_defaults() -> Vec<(Keys, Command)> {
    let letter = |c: u8| u16::from(c);
    let edit = Command::Edit;
    use y_textedit::Command as Editing;
    vec![
        (Keys::ctrl(letter(b'N')), Command::New),
        (Keys::ctrl(letter(b'T')), Command::New),
        (Keys::ctrl(letter(b'O')), Command::Open),
        (Keys::ctrl(letter(b'R')), Command::Recent),
        (Keys::ctrl(letter(b'S')), Command::Save),
        (Keys::ctrl_shift(letter(b'S')), Command::SaveAs),
        (Keys::plain(VK_F5.0), Command::Reload),
        (Keys::plain(VK_F10.0), Command::Menu),
        (Keys::ctrl(letter(b'W')), Command::CloseTab),
        (Keys::ctrl_shift(letter(b'T')), Command::ReopenTab),
        (Keys::ctrl(VK_TAB.0), Command::NextTab),
        (Keys::ctrl_shift(VK_TAB.0), Command::PreviousTab),
        (Keys::ctrl(letter(b'F')), Command::Find),
        (Keys::ctrl(letter(b'H')), Command::Replace),
        (Keys::plain(VK_F3.0), Command::FindNext),
        (
            Keys {
                shift: true,
                ..Keys::plain(VK_F3.0)
            },
            Command::FindPrevious,
        ),
        (Keys::ctrl(letter(b'G')), Command::GoToLine),
        #[cfg(feature = "bookmarks")]
        (Keys::ctrl(VK_F2.0), edit(Editing::ToggleBookmark)),
        #[cfg(feature = "bookmarks")]
        (Keys::plain(VK_F2.0), edit(Editing::NextBookmark)),
        #[cfg(feature = "bookmarks")]
        (
            Keys {
                shift: true,
                ..Keys::plain(VK_F2.0)
            },
            edit(Editing::PreviousBookmark),
        ),
        (Keys::ctrl_shift(letter(b'M')), Command::Preview),
        (Keys::ctrl_shift(letter(b'H')), Command::NextView),
        (Keys::ctrl_shift(letter(b'V')), Command::ClipboardPanel),
        (
            Keys {
                alt: true,
                ..Keys::ctrl(letter(b'V'))
            },
            Command::PasteSystem,
        ),
        (Keys::ctrl_shift(letter(b'P')), Command::Palette),
        (Keys::alt(letter(b'Z')), Command::WordWrap),
        (Keys::ctrl(VK_OEM_COMMA.0), Command::Settings),
        (Keys::ctrl(letter(b'B')), markdown(Markup::Bold)),
        (Keys::ctrl(letter(b'I')), markdown(Markup::Italic)),
        (Keys::ctrl(letter(b'K')), markdown(Markup::Link)),
        (Keys::ctrl(letter(b'Z')), edit(Editing::Undo)),
        (Keys::ctrl(letter(b'Y')), edit(Editing::Redo)),
        (Keys::ctrl_shift(letter(b'Z')), edit(Editing::Redo)),
        (Keys::ctrl(letter(b'X')), edit(Editing::Cut)),
        (Keys::ctrl(letter(b'C')), edit(Editing::Copy)),
        (Keys::ctrl(letter(b'V')), edit(Editing::Paste)),
        (Keys::ctrl(letter(b'A')), edit(Editing::SelectAll)),
        (Keys::ctrl(letter(b'D')), edit(Editing::Duplicate)),
        (Keys::ctrl_shift(letter(b'D')), edit(Editing::SelectNext)),
        (Keys::alt(VK_UP.0), edit(Editing::MoveLinesUp)),
        (Keys::alt(VK_DOWN.0), edit(Editing::MoveLinesDown)),
        (Keys::ctrl_shift(letter(b'K')), edit(Editing::DeleteLines)),
        (Keys::ctrl(letter(b'J')), edit(Editing::JoinLines)),
        // `/` on a US keyboard, `:` on a French one.
        (Keys::ctrl(VK_OEM_2.0), edit(Editing::ToggleComment)),
        (Keys::ctrl(VK_DIVIDE.0), edit(Editing::ToggleComment)),
        (Keys::ctrl_shift(letter(b'U')), edit(Editing::UpperCase)),
        (Keys::ctrl(letter(b'U')), edit(Editing::LowerCase)),
        (Keys::ctrl(VK_OEM_PLUS.0), Command::ZoomIn),
        (Keys::ctrl(VK_ADD.0), Command::ZoomIn),
        (Keys::ctrl(VK_OEM_MINUS.0), Command::ZoomOut),
        (Keys::ctrl(VK_SUBTRACT.0), Command::ZoomOut),
        (Keys::ctrl(letter(b'0')), Command::ZoomReset),
        (Keys::ctrl(VK_NUMPAD0.0), Command::ZoomReset),
    ]
}

/// The keys `command` has when the settings say nothing of it.
pub fn defaults_of(command: Command) -> Vec<Keys> {
    defaults()
        .into_iter()
        .filter(|(_, own)| *own == command)
        .map(|(keys, _)| keys)
        .collect()
}

/// Whether `keys` is taken as a shortcut: anything else is typing.
pub fn is_shortcut(keys: Keys) -> bool {
    keys.ctrl || keys.alt || (0x70..=0x87).contains(&keys.key)
}

/// The defaults with the file's entries over them.
pub fn table(given: &[KeyEntry<Command>]) -> (KeyTable<Command>, Vec<Clash<Command>>) {
    KeyTable::new(&defaults(), given)
}

/// The keys menus show for `command`, empty if it has none.
pub fn hint(keys: &KeyTable<Command>, command: Command) -> String {
    keys.keys_of(command)
        .next()
        .map(|k| k.label())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_has_a_name_that_reads_back() {
        for listed in COMMANDS {
            assert_eq!(listed.command.name(), listed.name);
            assert!(!listed.group.is_empty() && !listed.label.is_empty());
        }
        // The host's too: none may take a name of the editor's.
        for command in all() {
            let name = command.name();
            assert!(!name.is_empty());
            assert_eq!(Command::from_code(command.code()), Some(command));
            assert_eq!(Command::from_name(name), Some(command));
        }
        assert!(
            defaults()
                .iter()
                .all(|(_, command)| !command.name().is_empty())
        );
    }

    #[test]
    fn a_key_of_the_host_leaves_the_editors_command() {
        const SAVE: Keys = Keys::ctrl(b'S' as u16);
        const FREE: Keys = Keys::ctrl_alt(b'G' as u16);
        const HOST: &[HostCommand] = &[HostCommand {
            name: "stage",
            group: "Git",
            label: "Stage",
            glyph: 'x',
            keys: &[SAVE, FREE],
        }];
        let editor = vec![
            (SAVE, Command::Save),
            (Keys::ctrl(b'O' as u16), Command::Open),
        ];
        let keys: Vec<_> = with_host(HOST, editor)
            .into_iter()
            .map(|(_, c)| c)
            .collect();
        assert_eq!(keys, [Command::Host(0), Command::Host(0), Command::Open]);
    }
}
