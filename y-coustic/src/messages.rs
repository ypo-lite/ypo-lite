//! Every private window message and timer id of the application, in one place.
//!
//! The owner window receives them all, so their numbers share one space: a
//! number given twice would show up as two features firing together. The
//! messages come in blocks of sixteen per sender (`WM_APP_FIRST` + 0 for the
//! audio and mouse, + 16 for the panel, + 32 for the HUD and the tray icon's
//! wheel), the timers are `0xC0_0001` and up. A new one is taken from the
//! free numbers here, not in the module that sends it.

use y_core::ids::WM_APP_FIRST;

// --- Audio and mouse (+0) ----------------------------------------------------

/// Posted when a watched endpoint's volume or mute changed from outside.
/// `wParam` is the `Flow` as `Flow::to_wparam` encodes it.
pub const WM_ENDPOINT_CHANGED: u32 = WM_APP_FIRST;

/// Posted when the default device of a flow changed. Same `wParam`.
pub const WM_DEFAULT_DEVICE_CHANGED: u32 = WM_APP_FIRST + 1;

/// Posted to the owner when a wheel binding has delta waiting. `wParam` is
/// the binding's index in the list given to `MouseHook::install`; the delta
/// is read with `mouse::take_wheel`.
pub const WM_MOUSE_WHEEL: u32 = WM_APP_FIRST + 2;

/// Posted to the owner when a button binding fires, on the release. `wParam`
/// is the binding's index.
pub const WM_MOUSE_ACTION: u32 = WM_APP_FIRST + 3;

// --- The panel (+16) ---------------------------------------------------------

/// Posted by the panel's handler: `wParam` is the opening's generation, as for
/// every `WM_PANEL_*`.
pub const WM_PANEL_CLOSE: u32 = WM_APP_FIRST + 16;
/// `lParam`: the virtual key in the low word, the modifiers above.
pub const WM_PANEL_KEY: u32 = WM_APP_FIRST + 17;
/// `lParam`: the client position, see `y_core::window::lparam_point`.
pub const WM_PANEL_DOWN: u32 = WM_APP_FIRST + 18;
/// The pointer moved. `lParam`: the client position.
pub const WM_PANEL_MOVE: u32 = WM_APP_FIRST + 19;
/// The left button came up.
pub const WM_PANEL_UP: u32 = WM_APP_FIRST + 20;
/// The middle button went down. `lParam`: the client position.
pub const WM_PANEL_MIDDLE: u32 = WM_APP_FIRST + 21;
/// `lParam`: the client position in the low 32 bits, the wheel delta (signed)
/// from bit 32.
pub const WM_PANEL_WHEEL: u32 = WM_APP_FIRST + 22;
/// The panel got the keyboard focus (after waiting for a click to take it).
pub const WM_PANEL_FOCUSED: u32 = WM_APP_FIRST + 23;

// --- The HUD and the tray icon's wheel (+32) ---------------------------------

/// Posted by the HUD's handler: the pointer came onto the HUD.
pub const WM_HUD_ENTER: u32 = WM_APP_FIRST + 32;
/// The pointer left the HUD.
pub const WM_HUD_LEAVE: u32 = WM_APP_FIRST + 33;
/// The left button went down on the HUD. `lParam`: the client position.
pub const WM_HUD_DOWN: u32 = WM_APP_FIRST + 34;
/// The pointer moved with the left button held (captured).
pub const WM_HUD_MOVE: u32 = WM_APP_FIRST + 35;
/// The left button came up.
pub const WM_HUD_UP: u32 = WM_APP_FIRST + 36;
/// Posted by the wheel hook: delta waits to be taken (`hud::take_wheel`).
pub const WM_HUD_WHEEL: u32 = WM_APP_FIRST + 37;
/// Posted by the tray icon's wheel hook (`hud::take_tray_wheel`); not a HUD
/// message.
pub const WM_TRAY_WHEEL: u32 = WM_APP_FIRST + 38;

// --- Timers: the `wParam` of a `WM_TIMER` -------------------------------------

/// Hides the HUD.
pub const HUD_HIDE_TIMER: usize = 0xC0_0001;
/// Has the owner refresh the panel's rows while the panel is open.
pub const PANEL_REFRESH_TIMER: usize = 0xC0_0002;
/// Shows the HUD once the pointer has rested on the tray icon for
/// `hover-delay`.
pub const TRAY_HOVER_TIMER: usize = 0xC0_0003;
/// Ends the wait for a second click: the single click it was holding back then
/// acts.
pub const TRAY_CLICK_TIMER: usize = 0xC0_0004;
/// Steps a fade of the HUD; alive only during one.
pub const HUD_FADE_TIMER: usize = 0xC0_0005;
