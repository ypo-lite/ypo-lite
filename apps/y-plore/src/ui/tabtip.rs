//! The window's tooltip: the shared one of the tabs
//! ([`y_core::frame::tip::TabTip`]: a tab's folder), which y-plore also puts
//! over the status bar's View button (the size, spacing and sort).

use y_plore::controls::dark::UxDark;

pub use y_core::frame::tip::TabTip;

/// What [`TabTip::hover`] is given for the View button, as its "tab".
pub const VIEW_BUTTON: usize = usize::MAX;

/// What [`TabTip::hover`] is given for the other pane's path in the split bar.
pub const OTHER_PATH: usize = usize::MAX - 1;

/// The tooltip follows the system's dark or light look.
pub fn apply_theme(tip: &mut TabTip, ux: &UxDark, dark: bool) {
    ux.allow_for_window(tip.window(), dark);
    tip.set_dark(dark);
}
