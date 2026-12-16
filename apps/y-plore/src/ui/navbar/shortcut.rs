//! Window-wide shortcuts, caught in the message loop before the focused
//! control sees them: the go-to box, history, and the tabs. The table (what
//! a key means, which keys a favourite can have) is the library's
//! (`y_plore::shortcuts`); here are the keys held and the window's state.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, MSG, WM_KEYDOWN, WM_SYSKEYDOWN};

use std::cell::RefCell;

use y_plore::settings::favourites::{Favourite, Keys};
pub use y_plore::shortcuts::Shortcut;
use y_plore::shortcuts::{KeyEntry, KeyTable, favourite_keys};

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
    let shortcut = KEY_TABLE.with_borrow(|table| {
        table.decide(
            key_down(VK_CONTROL.0),
            key_down(VK_MENU.0),
            key_down(VK_SHIFT.0),
            crate::ui::frame::dragging(),
            msg.wParam.0 as u16,
        )
    });
    // *Properties* is for the list: a box being typed in keeps its keys
    // (`Alt+Enter` in quick jump opens in a new tab).
    shortcut.filter(|&s| s != Shortcut::Properties || !is_text_box(msg.hwnd))
}

/// Whether `hwnd` is an edit control.
fn is_text_box(hwnd: HWND) -> bool {
    let mut class = [0u16; 8];
    // SAFETY: a buffer of ours; a dead handle gives nothing.
    let length = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;
    String::from_utf16_lossy(&class[..length]).eq_ignore_ascii_case("edit")
}

thread_local! {
    /// The keys in use (`<keys>`; see `set_key_table`).
    static KEY_TABLE: RefCell<KeyTable> = RefCell::new(KeyTable::default());
    /// Each favourite's key, by index (see `set_favourite_keys`).
    static FAVOURITE_KEYS: RefCell<Vec<Option<Keys>>> = const { RefCell::new(Vec::new()) };
}

/// The keys in use: the defaults with `<keys>`' entries over them (what is
/// wrong in them was said when the file was read). Before the favourites'
/// keys, which are checked against it.
pub fn set_key_table(entries: &[KeyEntry]) {
    KEY_TABLE.set(KeyTable::new(entries).0);
}

/// The key a menu shows for `shortcut`: the first of its keys in use, or
/// nothing when `<keys>` left it none.
pub fn key_text(shortcut: Shortcut) -> String {
    KEY_TABLE.with_borrow(|table| {
        table
            .keys_of(shortcut)
            .next()
            .map(|keys| keys.label())
            .unwrap_or_default()
    })
}

/// A Win32 menu's text: `label`, then a tab and the key in use, if any.
pub fn with_key(label: &str, shortcut: Shortcut) -> String {
    match key_text(shortcut) {
        key if key.is_empty() => label.to_string(),
        key => format!("{label}\t{key}"),
    }
}

/// The favourites' keys, as `settings::favourites::keys` gives them: what
/// the message loop looks for after the built-in shortcuts. A key that is
/// one of ours, or another favourite's, is left out, and said.
pub fn set_favourite_keys(favourites: &[Favourite]) -> Vec<String> {
    let (keys, warnings) = KEY_TABLE.with_borrow(|table| favourite_keys(favourites, table));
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
