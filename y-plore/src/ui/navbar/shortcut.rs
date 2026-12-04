//! Window-wide shortcuts, caught in the message loop before the focused
//! control sees them: the go-to box, history, and the tabs. The table (what
//! a key means, which keys a favourite can have) is the library's
//! (`y_plore::shortcuts`); here are the keys held and the window's state.

use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{MSG, WM_KEYDOWN, WM_SYSKEYDOWN};

use std::cell::RefCell;

use y_plore::settings::favourites::{Favourite, Keys};
pub use y_plore::shortcuts::Shortcut;
use y_plore::shortcuts::{decide, favourite_keys};

/// `WM_NAV_SHORTCUT` values from here on are favourites: this plus its
/// index.
pub const FAVOURITE_BASE: usize = 1000;

pub(super) fn key_down(key: u16) -> bool {
    // SAFETY: a plain key state query.
    unsafe { GetKeyState(i32::from(key)) < 0 }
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
