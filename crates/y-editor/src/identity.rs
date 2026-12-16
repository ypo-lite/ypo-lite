//! What makes the shared frame the application's: see
//! `y_core::frame::FrameIdentity`.

pub mod names;

use std::ops::Range;

use windows::Win32::UI::WindowsAndMessaging::WM_APP;
use y_core::frame::{self, FrameIdentity, TabIcon};
use y_core::paint::Rgba;

use crate::config::tabicons::Look;

/// The editor's own messages are over this: under it are those of the shared
/// components a host puts in the window ([`SHARED_MESSAGES`]).
const EDITOR: u32 = WM_APP + 0x80;

/// The system menu's *Exit*: a command of our own, below `0xF000` and a
/// multiple of 16.
pub(crate) const SC_EXIT: u32 = 0x0010;
/// The timer of the tabs' slide.
pub(crate) const ANIM_TIMER: usize = 1;
/// A tab dragged over a strip (see `FrameIdentity::hover_message`).
pub(crate) const WM_TAB_HOVER: u32 = EDITOR + 1;
/// The right-click menu was closed: `wparam` is the row chosen (0: none).
pub(crate) const WM_MENU_DONE: u32 = EDITOR + 2;
/// The Open dialog was closed, and its files are waiting.
pub(crate) const WM_OPEN_PICKED: u32 = EDITOR + 3;
/// The Save As dialog was closed: `wparam` is the document's tab.
pub(crate) const WM_SAVE_PICKED: u32 = EDITOR + 4;
/// Losing a document's changes to reload it was accepted: `wparam` is its tab,
/// `lparam` the `Command::code` of the encoding chosen (0: the one found).
pub(crate) const WM_RELOAD_CONFIRMED: u32 = EDITOR + 5;
/// The search worker has answered.
pub(crate) const WM_SEARCH: u32 = EDITOR + 6;
/// Something was asked on the search's card: `wparam` is its `Action`.
pub(crate) const WM_FIND_ACTION: u32 = EDITOR + 7;
/// A key in a box of the card, sent: `wparam` is the key, `lparam` the box.
/// Answered 1 if it was taken.
pub(crate) const WM_FIND_KEY: u32 = EDITOR + 8;
/// The command palette is done: `wparam` is the `Command::code` chosen (0:
/// none).
pub(crate) const WM_PALETTE_DONE: u32 = EDITOR + 9;
/// The zoom panel chose a value: `wparam` is the percentage.
pub(crate) const WM_ZOOM_SET: u32 = EDITOR + 10;
/// The zoom panel is to be closed: `wparam` is its window.
pub(crate) const WM_ZOOM_CLOSE: u32 = EDITOR + 11;
/// An image was chosen for a Markdown document.
pub(crate) const WM_IMAGE_PICKED: u32 = EDITOR + 12;
/// A table's size was chosen (columns, rows), and its grid asks to be closed.
pub(crate) const WM_TABLE_PICKED: u32 = EDITOR + 13;
pub(crate) const WM_TABLE_CLOSE: u32 = EDITOR + 14;
/// Another start of the program asked something of this window.
pub(crate) const WM_ASKED: u32 = EDITOR + 15;

/// The answer to "close and lose the changes?": `wparam` is the document's id.
pub(crate) const WM_CLOSE_ANSWER: u32 = EDITOR + 16;
/// A key pressed in a child window, sent by the message loop: `wparam` is the
/// key. Answered 1 if it ran a command.
pub(crate) const WM_CHILD_KEY: u32 = EDITOR + 17;

/// The messages of the shared components a host puts in the window (y-plore's
/// list numbers its own from `WM_APP + 1`): given to the host.
pub const SHARED_MESSAGES: Range<u32> = WM_APP + 1..EDITOR;
/// The messages left to the application around the editor (`app::Host`);
/// the editor's own are under them.
pub const HOST_MESSAGES: Range<u32> = WM_APP + 0x100..WM_APP + 0x200;
/// The timers left to it, likewise.
pub const HOST_TIMERS: Range<usize> = 100..200;
const _: () = assert!(WM_CHILD_KEY < HOST_MESSAGES.start);

/// Gives the frame the application's identity; call before the first window.
pub(crate) fn init() {
    let ours = names::get();
    frame::set_identity(FrameIdentity {
        window_class: ours.main_class,
        ghost_class: ours.ghost_class,
        carry_magic: ours.carry_magic,
        hover_message: WM_TAB_HOVER,
        anim_timer: ANIM_TIMER,
        quick_jump: ours.magnifier.is_some(),
        menu_button: true,
        system_items,
        tab_icon,
    });
}

fn system_items() -> Vec<(u32, String)> {
    vec![(SC_EXIT, format!("Exit {}", names::get().title))]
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
