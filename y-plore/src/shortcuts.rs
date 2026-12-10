//! y-plore's window-wide shortcuts, as a table: what a key means, and which
//! keys a favourite can have. Pure (no window): the window reads the keys
//! held and asks here (`ui/navbar/shortcut.rs`); the settings app asks too,
//! to say which favourite key y-plore would refuse.
//!
//! Each action has a stable name, as `<keys>` writes it (roadmap slice 17,
//! `docs/design/keys-plan.md`); [`DEFAULTS`] gives their keys, and a
//! [`KeyTable`] is the defaults with the file's entries over them.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_ESCAPE, VK_F4, VK_F6, VK_F7, VK_F8, VK_LEFT, VK_NEXT, VK_OEM_COMMA, VK_PRIOR, VK_RIGHT,
    VK_TAB, VK_UP,
};

use crate::folders::FILE_NAME;
use crate::settings::favourites::{self, Favourite};
use crate::settings::keys::Keys;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Shortcut {
    GoBox = 1,
    Back,
    Forward,
    Up,
    NewTab,
    CloseTab,
    ReopenTab,
    NextTab,
    PrevTab,
    /// Ctrl+1 to Ctrl+8: that tab; Ctrl+9: the last one.
    Tab1,
    Tab2,
    Tab3,
    Tab4,
    Tab5,
    Tab6,
    Tab7,
    Tab8,
    Tab9,
    /// Esc while a tab is being dragged.
    CancelDrag,
    /// Ctrl+N: a new window.
    NewWindow,
    /// Ctrl+Shift+Q: every window closes, all kept in the session.
    Exit,
    /// Ctrl+B: the sidebar shown or hidden.
    Sidebar,
    /// F6 and Shift+F6: the focus to the next part (bar, sidebar, list).
    NextPane,
    PrevPane,
    /// Ctrl+D: the current folder added to the favourites, or removed.
    ToggleFavourite,
    /// Ctrl+S: the current folder put on the shelf, or taken off.
    ToggleShelf,
    /// Ctrl+P: quick jump.
    QuickJump,
    /// Ctrl+F: the focus to the filter box.
    Filter,
    /// Ctrl+Shift+E: the sidebar shows its other view (Places, Folders).
    SidebarView,
    /// Ctrl+G: git shown or hidden here, or its trust asked.
    Git,
    /// `Ctrl+Shift+G`: the git panel.
    GitPanel,
    /// `Alt+V`: the view menu (the status bar's View button).
    ViewMenu,
    /// `Ctrl+,`: the settings app.
    Settings,
    /// `F7`: the focus pane's selection copied into the other pane's folder
    /// (dual pane); nothing with one pane.
    CopyToOther,
    /// `F8`: the same, moved.
    MoveToOther,
    /// The tab's second pane shown or hidden (dual pane): no key by default.
    SecondPane,
    /// `Ctrl+Alt+N`: *Open second pane here*, on the tab shown.
    SecondPaneHere,
    /// `Ctrl+Alt+P`: a tab picked goes into the second pane of the tab shown.
    PairOtherHere,
    /// `Ctrl+Alt+O`: the tab shown goes into the second pane of a tab picked.
    PairIntoOther,
    /// *Split into two tabs*, on the tab shown: no key by default.
    SplitPair,
    /// *Close second pane*, on the tab shown: no key by default.
    CloseSecond,
}

pub const ALL: [Shortcut; 41] = [
    Shortcut::GoBox,
    Shortcut::Back,
    Shortcut::Forward,
    Shortcut::Up,
    Shortcut::NewTab,
    Shortcut::CloseTab,
    Shortcut::ReopenTab,
    Shortcut::NextTab,
    Shortcut::PrevTab,
    Shortcut::Tab1,
    Shortcut::Tab2,
    Shortcut::Tab3,
    Shortcut::Tab4,
    Shortcut::Tab5,
    Shortcut::Tab6,
    Shortcut::Tab7,
    Shortcut::Tab8,
    Shortcut::Tab9,
    Shortcut::CancelDrag,
    Shortcut::NewWindow,
    Shortcut::Exit,
    Shortcut::Sidebar,
    Shortcut::NextPane,
    Shortcut::PrevPane,
    Shortcut::ToggleFavourite,
    Shortcut::ToggleShelf,
    Shortcut::QuickJump,
    Shortcut::Filter,
    Shortcut::SidebarView,
    Shortcut::Git,
    Shortcut::GitPanel,
    Shortcut::ViewMenu,
    Shortcut::Settings,
    Shortcut::CopyToOther,
    Shortcut::MoveToOther,
    Shortcut::SecondPane,
    Shortcut::SecondPaneHere,
    Shortcut::PairOtherHere,
    Shortcut::PairIntoOther,
    Shortcut::SplitPair,
    Shortcut::CloseSecond,
];

impl Shortcut {
    pub fn from(value: usize) -> Option<Shortcut> {
        ALL.into_iter().find(|s| *s as usize == value)
    }

    /// For Ctrl+1…9: the number, counting from 1.
    pub fn tab_number(self) -> Option<usize> {
        let first = Shortcut::Tab1 as usize;
        let value = self as usize;
        (value >= first && value <= Shortcut::Tab9 as usize).then(|| value - first + 1)
    }

    /// Its name in `<keys>`. `None`: not one a key is given to (`Esc` while
    /// a tab is dragged cancels the drag, whatever the file says).
    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Shortcut::GoBox => "go-box",
            Shortcut::Back => "back",
            Shortcut::Forward => "forward",
            Shortcut::Up => "up",
            Shortcut::NewTab => "new-tab",
            Shortcut::CloseTab => "close-tab",
            Shortcut::ReopenTab => "reopen-tab",
            Shortcut::NextTab => "next-tab",
            Shortcut::PrevTab => "previous-tab",
            Shortcut::Tab1 => "tab-1",
            Shortcut::Tab2 => "tab-2",
            Shortcut::Tab3 => "tab-3",
            Shortcut::Tab4 => "tab-4",
            Shortcut::Tab5 => "tab-5",
            Shortcut::Tab6 => "tab-6",
            Shortcut::Tab7 => "tab-7",
            Shortcut::Tab8 => "tab-8",
            Shortcut::Tab9 => "tab-9",
            Shortcut::CancelDrag => return None,
            Shortcut::NewWindow => "new-window",
            Shortcut::Exit => "exit",
            Shortcut::Sidebar => "sidebar",
            Shortcut::NextPane => "next-part",
            Shortcut::PrevPane => "previous-part",
            Shortcut::ToggleFavourite => "favourite",
            Shortcut::ToggleShelf => "shelf",
            Shortcut::QuickJump => "quick-jump",
            Shortcut::Filter => "filter",
            Shortcut::SidebarView => "sidebar-view",
            Shortcut::Git => "git",
            Shortcut::GitPanel => "git-panel",
            Shortcut::ViewMenu => "view-menu",
            Shortcut::Settings => "settings",
            Shortcut::CopyToOther => "copy-to-other",
            Shortcut::MoveToOther => "move-to-other",
            Shortcut::SecondPane => "second-pane",
            Shortcut::SecondPaneHere => "second-pane-here",
            Shortcut::PairOtherHere => "pair-other-here",
            Shortcut::PairIntoOther => "pair-into-other",
            Shortcut::SplitPair => "split-pair",
            Shortcut::CloseSecond => "close-second",
        })
    }

    /// The action named so in `<keys>` (case ignored).
    pub fn from_name(name: &str) -> Option<Shortcut> {
        let name = name.trim();
        ALL.into_iter()
            .find(|s| s.name().is_some_and(|n| n.eq_ignore_ascii_case(name)))
    }
}

const fn letter(c: u8) -> u16 {
    c as u16
}

/// Every action's keys before `<keys>` says otherwise. An action may have
/// several; `Esc` while dragging is not here (see [`KeyTable::decide`]).
pub const DEFAULTS: &[(Keys, Shortcut)] = &[
    (Keys::ctrl(letter(b'L')), Shortcut::GoBox),
    (Keys::alt(letter(b'D')), Shortcut::GoBox),
    (Keys::plain(VK_F4.0), Shortcut::GoBox),
    (Keys::alt(VK_LEFT.0), Shortcut::Back),
    (Keys::alt(VK_RIGHT.0), Shortcut::Forward),
    (Keys::alt(VK_UP.0), Shortcut::Up),
    (Keys::ctrl(letter(b'T')), Shortcut::NewTab),
    (Keys::ctrl_shift(letter(b'T')), Shortcut::ReopenTab),
    (Keys::ctrl(letter(b'W')), Shortcut::CloseTab),
    (Keys::ctrl(VK_TAB.0), Shortcut::NextTab),
    (Keys::ctrl(VK_NEXT.0), Shortcut::NextTab),
    (Keys::ctrl_shift(VK_TAB.0), Shortcut::PrevTab),
    (Keys::ctrl(VK_PRIOR.0), Shortcut::PrevTab),
    (Keys::ctrl(letter(b'1')), Shortcut::Tab1),
    (Keys::ctrl(letter(b'2')), Shortcut::Tab2),
    (Keys::ctrl(letter(b'3')), Shortcut::Tab3),
    (Keys::ctrl(letter(b'4')), Shortcut::Tab4),
    (Keys::ctrl(letter(b'5')), Shortcut::Tab5),
    (Keys::ctrl(letter(b'6')), Shortcut::Tab6),
    (Keys::ctrl(letter(b'7')), Shortcut::Tab7),
    (Keys::ctrl(letter(b'8')), Shortcut::Tab8),
    (Keys::ctrl(letter(b'9')), Shortcut::Tab9),
    (Keys::ctrl(letter(b'N')), Shortcut::NewWindow),
    (Keys::ctrl_shift(letter(b'Q')), Shortcut::Exit),
    (Keys::ctrl(letter(b'B')), Shortcut::Sidebar),
    (Keys::plain(VK_F6.0), Shortcut::NextPane),
    (Keys::shift(VK_F6.0), Shortcut::PrevPane),
    (Keys::ctrl(letter(b'D')), Shortcut::ToggleFavourite),
    (Keys::ctrl(letter(b'S')), Shortcut::ToggleShelf),
    (Keys::ctrl(letter(b'P')), Shortcut::QuickJump),
    (Keys::ctrl(letter(b'F')), Shortcut::Filter),
    (Keys::ctrl_shift(letter(b'E')), Shortcut::SidebarView),
    (Keys::ctrl(letter(b'G')), Shortcut::Git),
    (Keys::ctrl_shift(letter(b'G')), Shortcut::GitPanel),
    (Keys::alt(letter(b'V')), Shortcut::ViewMenu),
    (Keys::ctrl(VK_OEM_COMMA.0), Shortcut::Settings),
    (Keys::plain(VK_F7.0), Shortcut::CopyToOther),
    (Keys::plain(VK_F8.0), Shortcut::MoveToOther),
    (Keys::ctrl_alt(letter(b'N')), Shortcut::SecondPaneHere),
    (Keys::ctrl_alt(letter(b'P')), Shortcut::PairOtherHere),
    (Keys::ctrl_alt(letter(b'O')), Shortcut::PairIntoOther),
];

/// The keys in use: [`DEFAULTS`], with `<keys>`' entries over them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyTable {
    entries: Vec<(Keys, Shortcut)>,
}

impl Default for KeyTable {
    fn default() -> Self {
        Self {
            entries: DEFAULTS.to_vec(),
        }
    }
}

/// One `<key>` of `<keys>`: an action and the keys it takes instead of
/// its own (none: no key).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEntry {
    pub action: Shortcut,
    pub keys: Vec<Keys>,
}

/// A key `<keys>` gave to two actions: the later entry goes without it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clash {
    pub keys: Keys,
    pub kept: Shortcut,
    pub lost: Shortcut,
}

impl KeyTable {
    /// The defaults, with each action of `given` taking the keys given
    /// instead of its own (none: no key). A key given takes it from another
    /// action's default too, without a word: that is what was asked. A key
    /// given to two actions stays with the first, and is a [`Clash`].
    pub fn new(given: &[KeyEntry]) -> (KeyTable, Vec<Clash>) {
        let mut entries: Vec<(Keys, Shortcut)> = Vec::new();
        let mut clashes = Vec::new();
        for KeyEntry {
            action: shortcut,
            keys,
        } in given
        {
            for &keys in keys {
                match entries.iter().find(|(k, _)| *k == keys) {
                    Some(&(_, kept)) if kept != *shortcut => clashes.push(Clash {
                        keys,
                        kept,
                        lost: *shortcut,
                    }),
                    Some(_) => {}
                    None => entries.push((keys, *shortcut)),
                }
            }
        }
        let named = |shortcut: Shortcut| given.iter().any(|entry| entry.action == shortcut);
        for &(keys, shortcut) in DEFAULTS {
            if !named(shortcut) && !entries.iter().any(|(k, _)| *k == keys) {
                entries.push((keys, shortcut));
            }
        }
        (KeyTable { entries }, clashes)
    }

    /// What a key means, given the modifiers held.
    pub fn decide(
        &self,
        ctrl: bool,
        alt: bool,
        shift: bool,
        dragging: bool,
        key: u16,
    ) -> Option<Shortcut> {
        // Esc is the cancelling of a drag, and only that: it is not taken
        // from the controls otherwise.
        if dragging && !ctrl && !alt && !shift && key == VK_ESCAPE.0 {
            return Some(Shortcut::CancelDrag);
        }
        let pressed = Keys {
            ctrl,
            alt,
            shift,
            key,
        };
        self.find(pressed)
    }

    /// The action of a key, if any.
    pub fn find(&self, keys: Keys) -> Option<Shortcut> {
        self.entries
            .iter()
            .find(|(k, _)| *k == keys)
            .map(|&(_, shortcut)| shortcut)
    }

    /// The keys of an action, the first being the one menus show.
    pub fn keys_of(&self, shortcut: Shortcut) -> impl Iterator<Item = Keys> + '_ {
        self.entries
            .iter()
            .filter(move |(_, s)| *s == shortcut)
            .map(|&(keys, _)| keys)
    }
}

/// What a key means with the default keys: pure, so it can be tested.
pub fn decide(ctrl: bool, alt: bool, shift: bool, dragging: bool, key: u16) -> Option<Shortcut> {
    if dragging && !ctrl && !alt && !shift && key == VK_ESCAPE.0 {
        return Some(Shortcut::CancelDrag);
    }
    let pressed = Keys {
        ctrl,
        alt,
        shift,
        key,
    };
    DEFAULTS
        .iter()
        .find(|(k, _)| *k == pressed)
        .map(|&(_, shortcut)| shortcut)
}

/// Each favourite's key as y-plore takes it (`favourites::keys`), and what
/// it says about those it leaves out: a key that is one of its own, or
/// another favourite's.
pub fn favourite_keys(
    favourites: &[Favourite],
    table: &KeyTable,
) -> (Vec<Option<Keys>>, Vec<String>) {
    let mut keys = favourites::keys(favourites);
    let mut warnings = Vec::new();
    for index in 0..keys.len() {
        let Some(k) = keys[index] else { continue };
        let ours = table.find(k).is_some();
        let again = keys[..index].contains(&Some(k));
        if ours || again {
            warnings.push(format!(
                "{FILE_NAME}: {} for the favourite \"{}\" is {}; it is not used",
                k.label(),
                favourites[index].name,
                if ours {
                    "one of y-plore's own keys"
                } else {
                    "another favourite's key"
                }
            ));
            keys[index] = None;
        }
    }
    (keys, warnings)
}

#[cfg(test)]
mod tests;
