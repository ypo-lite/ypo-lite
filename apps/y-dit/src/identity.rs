//! What makes the shared frame y-dit's: see `y_core::frame::FrameIdentity`.

use windows::Win32::UI::WindowsAndMessaging::WM_APP;
use y_core::frame::{self, FrameIdentity, TabIcon};
use y_core::paint::Rgba;

use crate::config::tabicons::Look;

/// The system menu's *Exit y-dit*: a command of our own, below `0xF000` and a
/// multiple of 16.
pub const SC_EXIT: u32 = 0x0010;
/// The timer of the tabs' slide.
pub const ANIM_TIMER: usize = 1;
/// A tab dragged over a strip (see `FrameIdentity::hover_message`).
pub const WM_TAB_HOVER: u32 = WM_APP + 1;
/// The right-click menu was closed: `wparam` is the row chosen (0: none).
pub const WM_MENU_DONE: u32 = WM_APP + 2;
/// The Open dialog was closed, and its files are waiting.
pub const WM_OPEN_PICKED: u32 = WM_APP + 3;
/// The Save As dialog was closed: `wparam` is the document's tab.
pub const WM_SAVE_PICKED: u32 = WM_APP + 4;
/// Losing a document's changes to reload it was accepted: `wparam` is its tab,
/// `lparam` the `Command::code` of the encoding chosen (0: the one found).
pub const WM_RELOAD_CONFIRMED: u32 = WM_APP + 5;
/// The search worker has answered.
pub const WM_SEARCH: u32 = WM_APP + 6;
/// Something was asked on the search's card: `wparam` is its `Action`.
pub const WM_FIND_ACTION: u32 = WM_APP + 7;
/// A key in a box of the card, sent: `wparam` is the key, `lparam` the box.
/// Answered 1 if it was taken.
pub const WM_FIND_KEY: u32 = WM_APP + 8;
/// The command palette is done: `wparam` is the `Command::code` chosen (0:
/// none).
pub const WM_PALETTE_DONE: u32 = WM_APP + 9;
/// The zoom panel chose a value: `wparam` is the percentage.
pub const WM_ZOOM_SET: u32 = WM_APP + 10;
/// The zoom panel is to be closed: `wparam` is its window.
pub const WM_ZOOM_CLOSE: u32 = WM_APP + 11;
/// An image was chosen for a Markdown document.
pub const WM_IMAGE_PICKED: u32 = WM_APP + 12;
/// A table's size was chosen (columns, rows), and its grid asks to be closed.
pub const WM_TABLE_PICKED: u32 = WM_APP + 13;
pub const WM_TABLE_CLOSE: u32 = WM_APP + 14;
/// Another start of y-dit asked something of this window.
pub const WM_ASKED: u32 = WM_APP + 15;

/// Gives the frame y-dit's identity; call before the first window.
pub fn init() {
    frame::set_identity(FrameIdentity {
        window_class: crate::CLASS,
        ghost_class: "YpoLite.YDit.TabGhost",
        // "YDIT".
        carry_magic: 0x5944_4954,
        hover_message: WM_TAB_HOVER,
        anim_timer: ANIM_TIMER,
        quick_jump: false,
        menu_button: true,
        system_items,
        tab_icon,
    });
}

fn system_items() -> Vec<(u32, String)> {
    vec![(SC_EXIT, "Exit y-dit".to_string())]
}

/// A document's icon: the symbol and colour its label carries (see
/// `config::tabicons`).
fn tab_icon(_path: &str, key: u64, dark: bool, _size: i32) -> TabIcon {
    let look = Look::from_key(key);
    TabIcon {
        glyph: look.symbol.to_string(),
        color: Some(Rgba::rgb(look.rgb(dark))),
        image: None,
    }
}
