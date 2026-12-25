//! What the window can be told to do, the names `<keys>` gives these commands
//! in `y-view.xml`, and their keys.

mod titles;

pub use titles::{GROUPS, all};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_ADD, VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_F2, VK_F4, VK_F11, VK_HOME, VK_LEFT,
    VK_NEXT, VK_NUMPAD0, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SPACE,
    VK_SUBTRACT, VK_TAB, VK_UP,
};
use y_core::keys::{Clash, KeyEntry, KeyList, KeyTable, Keys};

use crate::config::{Config, ReadAhead, StripSide, Underlay};
use crate::decode::Depth;
use crate::folder::{Kinds, SortKey};
use crate::orientation::Orientation;
use crate::view::Mode;
use crate::walk::Step;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// The page of places, in the tab shown.
    Start,
    Go(Step),
    /// An arrow key: across and down.
    Arrow(i32, i32),
    ZoomIn,
    ZoomOut,
    Look(Mode),
    KeepZoom,
    Smooth,
    Turn(Orientation),
    FullScreen,
    /// A screen back or forth: a picture when viewing.
    Page(i32),
    /// Between the picture and the grid.
    Browse,
    /// What is selected on the grid; elsewhere, to the grid.
    Open,
    /// The same, a picture going to a tab of its own.
    OpenNewTab,
    StripSide(StripSide),
    PinTab,
    /// The View button's popup.
    ViewMenu,
    /// The keys to the filter box.
    Filter,
    /// The toolbar's address becomes a box to type a path in.
    TypePath,
    /// Names under the grid's pictures.
    Names,
    /// To the recycle bin.
    Delete,
    DeletePermanently,
    Rename,
    /// The file or folder, to the clipboard.
    Copy,
    CopyPicture,
    CopyPath,
    /// The clipboard's picture, in a new tab.
    PastePicture,
    /// A pasted picture to a PNG file.
    SavePicture,
    ShowInExplorer,
    ShowInPlore,
    OpenWith,
    /// Windows' dialog about the file or folder.
    Properties,
    Strip,
    /// The places and folders beside the grid.
    Sidebar,
    SortBy(SortKey),
    Descending,
    ReadAhead(ReadAhead),
    Depth(Depth),
    Underlay(Underlay),
    StatusBar,
    Settings,
    /// Where the tab was before, and after that.
    GoBack,
    GoForward,
    /// The folder above.
    GoUp,
    /// What the grid lists.
    Show(Kinds),
    HiddenFiles,
    NewTab,
    CloseTab,
    /// The tab after, or before.
    NextTab(i32),
    /// Whether one tab only is the browser.
    OneBrowser,
    /// Whether a file opened from outside goes to a tab here.
    OpenInTab,
    /// Leaves the full screen or the grid first.
    Escape,
    Close,
}

/// The commands a key can be given to, by their names in `<keys>`.
const NAMES: &[(&str, Command)] = &[
    ("start", Command::Start),
    ("previous", Command::Go(Step::Previous)),
    ("next", Command::Go(Step::Next)),
    ("page-back", Command::Page(-1)),
    ("page-forward", Command::Page(1)),
    ("first", Command::Go(Step::First)),
    ("last", Command::Go(Step::Last)),
    ("left", Command::Arrow(-1, 0)),
    ("right", Command::Arrow(1, 0)),
    ("up", Command::Arrow(0, -1)),
    ("down", Command::Arrow(0, 1)),
    ("zoom-in", Command::ZoomIn),
    ("zoom-out", Command::ZoomOut),
    ("fit", Command::Look(Mode::Whole)),
    ("actual-size", Command::Look(Mode::Zoom(1.0))),
    ("fit-width", Command::Look(Mode::Width)),
    ("fill", Command::Look(Mode::Fill)),
    ("turn-right", Command::Turn(Orientation::RIGHT)),
    ("turn-left", Command::Turn(Orientation::LEFT)),
    ("flip-horizontal", Command::Turn(Orientation::MIRROR)),
    ("flip-vertical", Command::Turn(Orientation::FLIP)),
    ("full-screen", Command::FullScreen),
    ("browse", Command::Browse),
    ("open", Command::Open),
    ("open-in-new-tab", Command::OpenNewTab),
    ("strip-bottom", Command::StripSide(StripSide::Bottom)),
    ("strip-left", Command::StripSide(StripSide::Left)),
    ("strip-right", Command::StripSide(StripSide::Right)),
    ("pin-tab", Command::PinTab),
    ("view-menu", Command::ViewMenu),
    ("filter", Command::Filter),
    // y-plore's name for it.
    ("go-box", Command::TypePath),
    ("file-names", Command::Names),
    ("delete", Command::Delete),
    ("delete-permanently", Command::DeletePermanently),
    ("rename", Command::Rename),
    ("copy", Command::Copy),
    ("copy-picture", Command::CopyPicture),
    ("copy-path", Command::CopyPath),
    ("paste-picture", Command::PastePicture),
    ("save-picture", Command::SavePicture),
    ("show-in-explorer", Command::ShowInExplorer),
    ("show-in-y-plore", Command::ShowInPlore),
    ("open-with", Command::OpenWith),
    // y-plore's name for it.
    ("properties", Command::Properties),
    ("strip", Command::Strip),
    ("sidebar", Command::Sidebar),
    ("status-bar", Command::StatusBar),
    ("settings", Command::Settings),
    ("keep-zoom", Command::KeepZoom),
    ("smooth", Command::Smooth),
    ("sort-name", Command::SortBy(SortKey::Name)),
    ("sort-date", Command::SortBy(SortKey::Date)),
    ("sort-size", Command::SortBy(SortKey::Size)),
    ("sort-type", Command::SortBy(SortKey::Type)),
    ("sort-descending", Command::Descending),
    ("read-ahead-none", Command::ReadAhead(ReadAhead::None)),
    ("read-ahead-next", Command::ReadAhead(ReadAhead::Next)),
    ("read-ahead-both", Command::ReadAhead(ReadAhead::Both)),
    ("bits-24", Command::Depth(Depth::Bits24)),
    ("bits-32", Command::Depth(Depth::Bits32)),
    ("underlay-none", Command::Underlay(Underlay::None)),
    ("underlay-soft", Command::Underlay(Underlay::Soft)),
    ("underlay-full", Command::Underlay(Underlay::Full)),
    ("one-browser", Command::OneBrowser),
    ("go-back", Command::GoBack),
    ("go-forward", Command::GoForward),
    ("go-up", Command::GoUp),
    ("show-pictures", Command::Show(Kinds::Pictures)),
    ("show-folders", Command::Show(Kinds::Folders)),
    ("show-all", Command::Show(Kinds::All)),
    ("hidden-files", Command::HiddenFiles),
    ("open-in-tab", Command::OpenInTab),
    ("new-tab", Command::NewTab),
    ("close-tab", Command::CloseTab),
    ("next-tab", Command::NextTab(1)),
    ("previous-tab", Command::NextTab(-1)),
    ("back", Command::Escape),
    ("close-window", Command::Close),
];

impl Command {
    pub fn from_name(name: &str) -> Option<Command> {
        NAMES
            .iter()
            .find(|(n, _)| *n == name)
            .map(|&(_, command)| command)
    }

    pub fn name(self) -> Option<&'static str> {
        NAMES
            .iter()
            .find(|(_, command)| *command == self)
            .map(|&(name, _)| name)
    }
}

const fn letter(c: u8) -> Keys {
    Keys::plain(c as u16)
}

fn defaults() -> Vec<(Keys, Command)> {
    let plain = |key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY| Keys::plain(key.0);
    // A digit of the row, and the same of the pad.
    let pad = |n: u16| Keys::plain(VK_NUMPAD0.0 + n);
    vec![
        (Keys::ctrl(u16::from(b'O')), Command::Start),
        (plain(VK_BACK), Command::Go(Step::Previous)),
        (plain(VK_SPACE), Command::Go(Step::Next)),
        (plain(VK_PRIOR), Command::Page(-1)),
        (plain(VK_NEXT), Command::Page(1)),
        (plain(VK_HOME), Command::Go(Step::First)),
        (plain(VK_END), Command::Go(Step::Last)),
        (plain(VK_LEFT), Command::Arrow(-1, 0)),
        (plain(VK_RIGHT), Command::Arrow(1, 0)),
        (plain(VK_UP), Command::Arrow(0, -1)),
        (plain(VK_DOWN), Command::Arrow(0, 1)),
        (plain(VK_OEM_PLUS), Command::ZoomIn),
        (plain(VK_ADD), Command::ZoomIn),
        (plain(VK_OEM_MINUS), Command::ZoomOut),
        (plain(VK_SUBTRACT), Command::ZoomOut),
        (letter(b'0'), Command::Look(Mode::Whole)),
        (pad(0), Command::Look(Mode::Whole)),
        (letter(b'1'), Command::Look(Mode::Zoom(1.0))),
        (pad(1), Command::Look(Mode::Zoom(1.0))),
        (letter(b'2'), Command::Look(Mode::Width)),
        (pad(2), Command::Look(Mode::Width)),
        (letter(b'3'), Command::Look(Mode::Fill)),
        (pad(3), Command::Look(Mode::Fill)),
        (letter(b'R'), Command::Turn(Orientation::RIGHT)),
        (letter(b'L'), Command::Turn(Orientation::LEFT)),
        (letter(b'H'), Command::Turn(Orientation::MIRROR)),
        (letter(b'V'), Command::Turn(Orientation::FLIP)),
        (plain(VK_F11), Command::FullScreen),
        (plain(VK_TAB), Command::Browse),
        (plain(VK_RETURN), Command::Open),
        (Keys::ctrl(VK_RETURN.0), Command::OpenNewTab),
        (letter(b'T'), Command::Strip),
        (letter(b'S'), Command::Sidebar),
        (Keys::ctrl(u16::from(b'B')), Command::StatusBar),
        (Keys::ctrl(u16::from(b'T')), Command::NewTab),
        (Keys::ctrl(u16::from(b'W')), Command::CloseTab),
        (Keys::ctrl(VK_TAB.0), Command::NextTab(1)),
        (Keys::ctrl(VK_NEXT.0), Command::NextTab(1)),
        (Keys::ctrl_shift(VK_TAB.0), Command::NextTab(-1)),
        (Keys::ctrl(VK_PRIOR.0), Command::NextTab(-1)),
        (plain(VK_ESCAPE), Command::Escape),
        (Keys::alt(VK_LEFT.0), Command::GoBack),
        (Keys::alt(VK_RIGHT.0), Command::GoForward),
        (Keys::alt(VK_UP.0), Command::GoUp),
        (Keys::ctrl(u16::from(b'H')), Command::HiddenFiles),
        (Keys::ctrl(u16::from(b'F')), Command::Filter),
        (Keys::ctrl(u16::from(b'L')), Command::TypePath),
        (Keys::alt(u16::from(b'D')), Command::TypePath),
        (plain(VK_F4), Command::TypePath),
        (Keys::alt(u16::from(b'V')), Command::ViewMenu),
        (plain(VK_DELETE), Command::Delete),
        (Keys::shift(VK_DELETE.0), Command::DeletePermanently),
        (plain(VK_F2), Command::Rename),
        (Keys::ctrl(u16::from(b'C')), Command::Copy),
        (Keys::ctrl_shift(u16::from(b'C')), Command::CopyPicture),
        (Keys::ctrl_alt(u16::from(b'C')), Command::CopyPath),
        (Keys::ctrl_shift(u16::from(b'V')), Command::PastePicture),
        (Keys::ctrl(u16::from(b'S')), Command::SavePicture),
        (Keys::ctrl(u16::from(b'E')), Command::ShowInExplorer),
        (Keys::ctrl_shift(u16::from(b'E')), Command::ShowInPlore),
        (Keys::ctrl_shift(u16::from(b'O')), Command::OpenWith),
        (Keys::alt(VK_RETURN.0), Command::Properties),
    ]
}

/// The keys `command` has when the file gives it none of its own.
pub fn defaults_of(command: Command) -> Vec<Keys> {
    let keys = defaults().into_iter();
    keys.filter(|&(_, other)| other == command)
        .map(|(keys, _)| keys)
        .collect()
}

/// The keys in use: the defaults, with `given` over them.
pub fn key_table(given: &[KeyEntry<Command>]) -> (KeyTable<Command>, Vec<Clash<Command>>) {
    KeyTable::new(&defaults(), given)
}

/// `<keys>` as the settings app changes it.
impl KeyList<Command> for Config {
    fn entries(&self) -> &[KeyEntry<Command>] {
        &self.keys
    }

    fn replace_keys(&mut self, at: usize, keys: Vec<Keys>) {
        self.keys[at].keys = keys;
    }

    fn remove_entry(&mut self, at: usize) {
        self.keys.remove(at);
    }

    fn add_entry(&mut self, entry: KeyEntry<Command>) {
        self.keys.push(entry);
    }

    fn table(&self) -> KeyTable<Command> {
        key_table(&self.keys).0
    }

    fn defaults_of(&self, action: Command) -> Vec<Keys> {
        defaults_of(action)
    }
}

/// The command of a key. Shift held with a key that has none of its own is
/// let pass: `+` is Shift and `=` on some keyboards.
pub fn command_of(table: &KeyTable<Command>, keys: Keys) -> Option<Command> {
    table.find(keys).or_else(|| {
        let bare = Keys {
            shift: false,
            ..keys
        };
        keys.shift.then(|| table.find(bare)).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_is_one_command() {
        for &(name, command) in NAMES {
            assert_eq!(Command::from_name(name), Some(command), "{name}");
            assert_eq!(command.name(), Some(name), "{name}");
        }
        for (_, command) in defaults() {
            assert!(command.name().is_some(), "{command:?}");
        }
    }

    #[test]
    fn a_key_given_replaces_the_default() {
        let given = [KeyEntry {
            action: Command::Sidebar,
            keys: vec![Keys::ctrl(u16::from(b'B'))],
        }];
        let (table, clashes) = key_table(&given);
        assert!(clashes.is_empty());
        let of = |keys| command_of(&table, keys);
        assert_eq!(of(Keys::ctrl(u16::from(b'B'))), Some(Command::Sidebar));
        assert_eq!(of(letter(b'S')), None);
        assert_eq!(of(Keys::shift(VK_OEM_PLUS.0)), Some(Command::ZoomIn));
        assert_eq!(of(Keys::ctrl_shift(VK_TAB.0)), Some(Command::NextTab(-1)));
    }
}
