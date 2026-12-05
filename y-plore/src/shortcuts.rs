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
mod tests {
    #[test]
    fn a_favourite_key_that_is_ours_or_taken_is_left_out() {
        let favourite = |name: &str, key: Option<Keys>| Favourite {
            path: String::new(),
            name: name.into(),
            key,
            look: Default::default(),
        };
        let ctrl_l = Keys {
            ctrl: true,
            alt: false,
            shift: false,
            key: u16::from(b'L'),
        };
        let list = [
            favourite("a", None),
            favourite("b", Some(ctrl_l)),
            favourite("c", Some(Keys::alt_digit(1))),
            favourite("d", Some(Keys::alt_digit(1))),
        ];
        let (keys, warnings) = favourite_keys(&list, &KeyTable::default());
        assert_eq!(
            keys,
            [
                Some(Keys::alt_digit(2)),
                None,
                Some(Keys::alt_digit(1)),
                None
            ]
        );
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert_eq!(
            decide(true, false, false, false, u16::from(b'D')),
            Some(Shortcut::ToggleFavourite)
        );
    }

    use super::*;

    #[test]
    fn the_tab_keys_are_the_browsers() {
        let key = |c: u8| u16::from(c);
        assert_eq!(
            decide(true, false, false, false, key(b'T')),
            Some(Shortcut::NewTab)
        );
        assert_eq!(
            decide(true, false, true, false, key(b'T')),
            Some(Shortcut::ReopenTab)
        );
        assert_eq!(
            decide(true, false, false, false, key(b'W')),
            Some(Shortcut::CloseTab)
        );
        assert_eq!(
            decide(true, false, false, false, key(b'N')),
            Some(Shortcut::NewWindow)
        );
        assert_eq!(
            decide(true, false, true, false, key(b'Q')),
            Some(Shortcut::Exit)
        );
        assert_eq!(
            decide(true, false, false, false, key(b'Q')),
            None,
            "Ctrl+Q alone is nothing"
        );
        assert_eq!(
            decide(true, false, false, false, VK_OEM_COMMA.0),
            Some(Shortcut::Settings)
        );
        assert_eq!(
            decide(true, false, false, false, key(b'B')),
            Some(Shortcut::Sidebar)
        );
        assert_eq!(
            decide(false, false, false, false, VK_F6.0),
            Some(Shortcut::NextPane)
        );
        assert_eq!(
            decide(false, false, true, false, VK_F6.0),
            Some(Shortcut::PrevPane)
        );
        assert_eq!(
            decide(false, false, false, false, VK_F7.0),
            Some(Shortcut::CopyToOther)
        );
        assert_eq!(
            decide(false, false, false, false, VK_F8.0),
            Some(Shortcut::MoveToOther)
        );
        assert_eq!(decide(true, false, false, false, VK_F7.0), None);
        assert_eq!(
            decide(true, false, false, false, VK_TAB.0),
            Some(Shortcut::NextTab)
        );
        assert_eq!(
            decide(true, false, true, false, VK_TAB.0),
            Some(Shortcut::PrevTab)
        );
        assert_eq!(
            decide(true, false, false, false, VK_NEXT.0),
            Some(Shortcut::NextTab)
        );
        assert_eq!(
            decide(true, false, false, false, VK_PRIOR.0),
            Some(Shortcut::PrevTab)
        );
        assert_eq!(
            decide(false, false, false, false, key(b'T')),
            None,
            "typing a T"
        );
    }

    #[test]
    fn ctrl_and_a_digit_pick_a_tab() {
        let digit = |c: u8| u16::from(c);
        let pick = |c| decide(true, false, false, false, digit(c)).and_then(Shortcut::tab_number);
        assert_eq!(pick(b'1'), Some(1));
        assert_eq!(pick(b'8'), Some(8));
        assert_eq!(pick(b'9'), Some(9));
        assert_eq!(pick(b'0'), None);
        assert_eq!(decide(false, false, false, false, digit(b'1')), None);
    }

    #[test]
    fn the_navigation_keys_are_still_there() {
        assert_eq!(
            decide(true, false, false, false, u16::from(b'L')),
            Some(Shortcut::GoBox)
        );
        assert_eq!(
            decide(false, true, false, false, VK_LEFT.0),
            Some(Shortcut::Back)
        );
        assert_eq!(
            decide(false, false, false, false, VK_F4.0),
            Some(Shortcut::GoBox)
        );
    }

    #[test]
    fn esc_is_only_taken_while_a_tab_is_dragged() {
        assert_eq!(
            decide(false, false, false, true, VK_ESCAPE.0),
            Some(Shortcut::CancelDrag)
        );
        assert_eq!(decide(false, false, false, false, VK_ESCAPE.0), None);
        assert_eq!(decide(true, false, false, true, VK_ESCAPE.0), None);
    }

    #[test]
    fn every_action_but_the_drag_has_a_name_of_its_own() {
        let names: Vec<&str> = ALL.iter().filter_map(|s| s.name()).collect();
        assert_eq!(names.len(), ALL.len() - 1);
        for (index, name) in names.iter().enumerate() {
            assert!(!names[..index].contains(name), "{name} twice");
            assert_eq!(
                Shortcut::from_name(name).and_then(Shortcut::name),
                Some(*name)
            );
        }
        assert_eq!(
            Shortcut::from_name(" Copy-To-Other "),
            Some(Shortcut::CopyToOther)
        );
        assert_eq!(Shortcut::from_name("cancel-drag"), None);
    }

    fn entry(action: Shortcut, keys: Vec<Keys>) -> KeyEntry {
        KeyEntry { action, keys }
    }

    #[test]
    fn no_default_key_has_two_actions() {
        for (index, (keys, _)) in DEFAULTS.iter().enumerate() {
            assert!(
                !DEFAULTS[..index].iter().any(|(k, _)| k == keys),
                "{}",
                keys.label()
            );
        }
        assert_eq!(KeyTable::default(), KeyTable::new(&[]).0);
    }

    #[test]
    fn the_file_s_keys_replace_an_action_s_own() {
        let f5 = Keys::plain(windows::Win32::UI::Input::KeyboardAndMouse::VK_F5.0);
        let (table, clashes) = KeyTable::new(&[
            entry(Shortcut::CopyToOther, vec![f5]),
            entry(Shortcut::Settings, Vec::new()),
            // F6 was next-part's: an entry takes it.
            entry(Shortcut::MoveToOther, vec![Keys::plain(VK_F6.0)]),
        ]);
        assert!(clashes.is_empty());
        assert_eq!(table.find(f5), Some(Shortcut::CopyToOther));
        assert_eq!(table.find(Keys::plain(VK_F7.0)), None, "its own is gone");
        assert_eq!(
            table.find(Keys::ctrl(VK_OEM_COMMA.0)),
            None,
            "none for settings"
        );
        assert_eq!(
            table.find(Keys::plain(VK_F6.0)),
            Some(Shortcut::MoveToOther)
        );
        assert_eq!(table.keys_of(Shortcut::NextPane).count(), 0);
        assert_eq!(
            table.keys_of(Shortcut::GoBox).count(),
            3,
            "the others keep theirs"
        );
        assert_eq!(
            table.decide(true, false, false, false, u16::from(b'T')),
            Some(Shortcut::NewTab)
        );
    }

    #[test]
    fn a_key_given_twice_stays_with_the_first() {
        let f5 = Keys::plain(windows::Win32::UI::Input::KeyboardAndMouse::VK_F5.0);
        let (table, clashes) = KeyTable::new(&[
            entry(Shortcut::CopyToOther, vec![f5]),
            entry(Shortcut::MoveToOther, vec![f5, Keys::plain(VK_F8.0)]),
        ]);
        assert_eq!(
            clashes,
            [Clash {
                keys: f5,
                kept: Shortcut::CopyToOther,
                lost: Shortcut::MoveToOther
            }]
        );
        assert_eq!(table.find(f5), Some(Shortcut::CopyToOther));
        assert_eq!(
            table.find(Keys::plain(VK_F8.0)),
            Some(Shortcut::MoveToOther)
        );
    }

    #[test]
    fn every_shortcut_survives_the_trip_through_a_message() {
        for shortcut in ALL {
            assert_eq!(Shortcut::from(shortcut as usize), Some(shortcut));
        }
        assert_eq!(Shortcut::from(0), None);
    }
}
