//! What makes the shared frame y-dit's: see `y_core::frame::FrameIdentity`.

use windows::Win32::UI::WindowsAndMessaging::WM_APP;
use y_core::frame::{self, FrameIdentity, TabIcon};

/// The system menu's *Exit y-dit*: a command of our own, below `0xF000` and a
/// multiple of 16.
pub const SC_EXIT: u32 = 0x0010;
/// The timer of the tabs' slide.
pub const ANIM_TIMER: usize = 1;
/// A tab dragged over a strip (see `FrameIdentity::hover_message`).
pub const WM_TAB_HOVER: u32 = WM_APP + 1;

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
        system_items,
        tab_icon,
    });
}

fn system_items() -> Vec<(u32, String)> {
    vec![(SC_EXIT, "Exit y-dit".to_string())]
}

/// A document's icon: the page glyph of the icon font, in the text's colour.
fn tab_icon(_path: &str, _dark: bool, _size: i32) -> TabIcon {
    TabIcon {
        glyph: "\u{E8A5}".to_string(),
        color: None,
        image: None,
    }
}
