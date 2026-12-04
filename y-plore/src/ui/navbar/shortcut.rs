//! Window-wide shortcuts, caught in the message loop before the focused
//! control sees them: the go-to box, history, and the tabs.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_ESCAPE, VK_F4, VK_F6, VK_LEFT, VK_MENU, VK_NEXT, VK_OEM_COMMA,
    VK_PRIOR, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{MSG, WM_KEYDOWN, WM_SYSKEYDOWN};

use std::cell::RefCell;

use y_plore::settings::FILE_NAME;
use y_plore::settings::favourites::{self, Favourite, Keys};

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
}

const ALL: [Shortcut; 33] = [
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
];

/// `WM_NAV_SHORTCUT` values from here on are favourites: this plus its
/// index.
pub const FAVOURITE_BASE: usize = 1000;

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
}

pub(super) fn key_down(key: u16) -> bool {
    // SAFETY: a plain key state query.
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

/// What a key means, given the modifiers held: pure, so it can be tested.
fn decide(ctrl: bool, alt: bool, shift: bool, dragging: bool, key: u16) -> Option<Shortcut> {
    let letter = |c: u8| key == u16::from(c);
    match (ctrl, alt, shift) {
        // Esc is the cancelling of a drag, and only that: it is not taken
        // from the controls otherwise.
        (false, false, false) if dragging && key == VK_ESCAPE.0 => Some(Shortcut::CancelDrag),
        (true, false, false) if letter(b'L') => Some(Shortcut::GoBox),
        (false, true, false) if letter(b'D') => Some(Shortcut::GoBox),
        (false, true, false) if letter(b'V') => Some(Shortcut::ViewMenu),
        (false, false, false) if key == VK_F4.0 => Some(Shortcut::GoBox),
        (false, true, false) if key == VK_LEFT.0 => Some(Shortcut::Back),
        (false, true, false) if key == VK_RIGHT.0 => Some(Shortcut::Forward),
        (false, true, false) if key == VK_UP.0 => Some(Shortcut::Up),
        (true, false, false) if letter(b'T') => Some(Shortcut::NewTab),
        (true, false, true) if letter(b'T') => Some(Shortcut::ReopenTab),
        (true, false, false) if letter(b'W') => Some(Shortcut::CloseTab),
        (true, false, false) if letter(b'N') => Some(Shortcut::NewWindow),
        (true, false, true) if letter(b'Q') => Some(Shortcut::Exit),
        (true, false, false) if letter(b'B') => Some(Shortcut::Sidebar),
        (true, false, false) if letter(b'D') => Some(Shortcut::ToggleFavourite),
        (true, false, false) if letter(b'S') => Some(Shortcut::ToggleShelf),
        (true, false, false) if letter(b'P') => Some(Shortcut::QuickJump),
        (true, false, false) if letter(b'F') => Some(Shortcut::Filter),
        (true, false, true) if letter(b'E') => Some(Shortcut::SidebarView),
        (true, false, false) if letter(b'G') => Some(Shortcut::Git),
        (true, false, true) if letter(b'G') => Some(Shortcut::GitPanel),
        (true, false, false) if key == VK_OEM_COMMA.0 => Some(Shortcut::Settings),
        (false, false, false) if key == VK_F6.0 => Some(Shortcut::NextPane),
        (false, false, true) if key == VK_F6.0 => Some(Shortcut::PrevPane),
        (true, false, false) if key == VK_TAB.0 || key == VK_NEXT.0 => Some(Shortcut::NextTab),
        (true, false, true) if key == VK_TAB.0 => Some(Shortcut::PrevTab),
        (true, false, false) if key == VK_PRIOR.0 => Some(Shortcut::PrevTab),
        (true, false, false) if (u16::from(b'1')..=u16::from(b'9')).contains(&key) => {
            Shortcut::from(Shortcut::Tab1 as usize + usize::from(key - u16::from(b'1')))
        }
        _ => None,
    }
}

/// Window-wide shortcuts, to be caught before the focused control sees them.
pub fn shortcut_for(msg: &MSG) -> Option<Shortcut> {
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return None;
    }
    decide(
        key_down(VK_CONTROL.0),
        key_down(VK_MENU.0),
        key_down(VK_SHIFT.0),
        crate::ui::frame::dragging(),
        msg.wParam.0 as u16,
    )
}

thread_local! {
    /// Each favourite's key, by index (see `set_favourite_keys`).
    static FAVOURITE_KEYS: RefCell<Vec<Option<Keys>>> = const { RefCell::new(Vec::new()) };
}

/// The favourites' keys, as `settings::favourites::keys` gives them: what
/// the message loop looks for after the built-in shortcuts. A key that is
/// one of ours, or another favourite's, is left out, and said.
pub fn set_favourite_keys(favourites: &[Favourite]) -> Vec<String> {
    let (keys, warnings) = favourite_keys(favourites);
    FAVOURITE_KEYS.set(keys);
    warnings
}

/// `set_favourite_keys` without the window: pure, tested.
fn favourite_keys(favourites: &[Favourite]) -> (Vec<Option<Keys>>, Vec<String>) {
    let mut keys = favourites::keys(favourites);
    let mut warnings = Vec::new();
    for index in 0..keys.len() {
        let Some(k) = keys[index] else { continue };
        let ours = decide(k.ctrl, k.alt, k.shift, false, k.key).is_some();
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

/// The favourite (its index) whose key this is.
pub fn favourite_for(msg: &MSG) -> Option<usize> {
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return None;
    }
    let pressed = Keys {
        ctrl: key_down(VK_CONTROL.0),
        alt: key_down(VK_MENU.0),
        shift: key_down(VK_SHIFT.0),
        key: msg.wParam.0 as u16,
    };
    FAVOURITE_KEYS.with_borrow(|keys| keys.iter().position(|k| *k == Some(pressed)))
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
        let (keys, warnings) = favourite_keys(&list);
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
    fn every_shortcut_survives_the_trip_through_a_message() {
        for shortcut in ALL {
            assert_eq!(Shortcut::from(shortcut as usize), Some(shortcut));
        }
        assert_eq!(Shortcut::from(0), None);
    }
}
