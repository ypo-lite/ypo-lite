//! What makes the shared frame (title bar, tabs, carrying a tab between
//! windows) y-plore's: the window class, the message, the timer, the system
//! menu's items. Set once at the start of the process, see `frame::set_identity`.

use crate::ui::frame::{self, FrameIdentity, TabIcon};
use crate::ui::navbar::{Shortcut, with_key};
use crate::ui::timers::ANIM_TIMER;
use crate::ui::{looks, sidebar, toplevel};
use y_plore::controls::paint::glyph;
use y_plore::msgs::WM_TAB_HOVER;

/// The system menu's *Exit y-plore* (every window closes, all kept in the
/// session): posted as `WM_SYSCOMMAND` for the window to handle. A system
/// command of our own: below `0xF000`, a multiple of 16.
pub const SC_EXIT: u32 = 0x0010;
/// The system menu's *Settings…*: the settings app (see `settings_app`).
pub const SC_SETTINGS: u32 = 0x0020;

/// `COPYDATASTRUCT::dwData` of carried tabs ("YPLT").
const CARRY_MAGIC: usize = 0x5950_4C54;
/// A `YpoLite.*` class: y-snap leaves it alone, and it is click-through, so
/// the strip's search for a window under a point looks through it.
const GHOST_CLASS: &str = "YpoLite.YPlore.TabGhost";

/// Gives the frame y-plore's identity; call before the first window.
pub fn init() {
    frame::set_identity(FrameIdentity {
        window_class: y_plore::ipc::CLASS,
        ghost_class: GHOST_CLASS,
        carry_magic: CARRY_MAGIC,
        hover_message: WM_TAB_HOVER,
        anim_timer: ANIM_TIMER,
        quick_jump: true,
        menu_button: false,
        system_items,
        tab_icon,
    });
}

/// The icon of the tab of `path`: the folder's look, or what it is (the
/// tabs' style of icons).
fn tab_icon(path: &str, _key: u64, dark: bool, size: i32) -> TabIcon {
    sidebar::folder_icon(
        path,
        glyph::FOLDER,
        &toplevel::look_for(path),
        looks::folder_icons().tabs,
        dark,
        size,
    )
}

/// Ours, after Close; their keys are the ones in use, which `<keys>` may
/// change.
fn system_items() -> Vec<(u32, String)> {
    vec![
        (SC_SETTINGS, with_key("Settings…", Shortcut::Settings)),
        (SC_EXIT, with_key("Exit Y-Plore", Shortcut::Exit)),
    ]
}

/// The `icon_key` of a tab showing `path`: a hash of its folder's look, so
/// the strip repaints when the look changes.
pub fn icon_key(path: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    toplevel::look_for(path).hash(&mut hasher);
    hasher.finish()
}
