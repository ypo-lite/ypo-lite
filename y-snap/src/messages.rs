//! Every private window message and timer id of the application, in one
//! table.
//!
//! They all go to the one owner window (`YSnap::on_message` in `main.rs`),
//! so they share one number space: a message is `WM_APP_FIRST + n`, a timer
//! is an id of its own. Two of the same number would be handled as one
//! another with no error, so a new one takes the next free `n` here, and the
//! test at the bottom fails on a duplicate.
//!
//! The finder's two (`WM_FINDER_TRIGGER`, `FINDER_TIMER_ID`) are defined in
//! the library (`finder/`), which the binary's modules cannot be reached
//! from; they are re-exported so this table is still the whole list.

use y_core::ids::WM_APP_FIRST;

pub use y_snap::finder::TIMER_ID as FINDER_TIMER_ID;
pub use y_snap::finder::input::WM_FINDER_TRIGGER; // + 10

/// Posted to the owner window when the window whose minimize button the
/// pointer is over changes — never carries anything worth reading in
/// `wParam`; it means "hide whatever the popup is showing", both when the
/// button was just left and when a different one was just entered. Showing
/// the popup back up happens later, on [`MIN_HOVER_TIMER_ID`] — see
/// `mouse/hover.rs`'s module doc comment for why the two are split. Posted by
/// the mouse hook, handled by `on_min_hover`.
pub const WM_MIN_HOVER: u32 = WM_APP_FIRST;

/// Posted to the owner window when a tile of the minimize-button popup is
/// clicked. `wParam` is its index into the `MinOverlay` that posted it.
pub const WM_MIN_ACTION: u32 = WM_APP_FIRST + 1;

/// Posted to the owner window when a drag or resize in progress has a new
/// target rect to apply. The window and rect are read from `PENDING_APPLY`
/// (`mouse/pending.rs`), not carried in the message — see `mouse/gesture.rs`
/// for why `SetWindowPos` itself has to happen outside the hook.
pub const WM_APPLY_GESTURE: u32 = WM_APP_FIRST + 2;

/// Posted to the owner window when a plain right-click lands on, and lifts
/// off, the same minimize button. `wParam` is the target `HWND`. Handled by
/// `on_min_rightclick`.
pub const WM_MIN_RIGHTCLICK: u32 = WM_APP_FIRST + 3;

/// Posted to the owner window when a tile of the action overlay is activated,
/// by click or by key. `wParam` is its index into `ActionOverlay`'s own tile
/// list.
pub const WM_OVERLAY_ACTION: u32 = WM_APP_FIRST + 4;

/// Posted to the owner window on `Escape` — close the action overlay without
/// acting.
pub const WM_OVERLAY_CLOSE: u32 = WM_APP_FIRST + 5;

/// Posted to the owner window whenever the pointer moves onto, off, or
/// between tiles of the action overlay. `wParam` is the tile index, or
/// `usize::MAX` for "no tile" — there is no realistic grid large enough for
/// that to collide with a real index.
pub const WM_OVERLAY_HOVER: u32 = WM_APP_FIRST + 6;

/// Posted to the owner window when the pointer moves onto, off, or between
/// tiles of the minimize-button popup. `wParam` is the tile index,
/// `usize::MAX` for "off every tile".
pub const WM_MIN_TILE_HOVER: u32 = WM_APP_FIRST + 7;

/// Posted to the owner window when a mouse shortcut fires. `wParam` is the
/// index into the list given to `MouseHook::install`, `lParam` the target
/// `HWND` (null for an action that needs no window). The window was chosen in
/// the hook, at the press: resolving it later could pick another one if the
/// pointer had moved on. Handled by `on_mouse_shortcut`.
pub const WM_MOUSE_SHORTCUT: u32 = WM_APP_FIRST + 8;

/// Posted to the owner window when the pointer of a pinned drag (a maximized
/// window, with `allow-maximized` off) has reached another monitor. The
/// window and the point are read from `PENDING_MONITOR`
/// (`mouse/pending.rs`).
pub const WM_GESTURE_MONITOR: u32 = WM_APP_FIRST + 9;

// `WM_FINDER_TRIGGER` is WM_APP_FIRST + 10: posted when an automatic finder
// trigger fires, `wParam` the index of the style to play (see above).

/// `WM_TIMER` id of the mouse hook's watchdog: see
/// `MouseHook::check_liveness`.
pub const REHOOK_TIMER_ID: usize = 1;

/// `WM_TIMER` id that fires once the pointer has sat still over a minimize
/// button for its configured dwell delay. Armed and reset by
/// `Hover::update`, read (and stopped) by `take_min_hover_target`.
pub const MIN_HOVER_TIMER_ID: usize = 2;

/// `WM_TIMER` id of the check that a hidden window has not died or reappeared.
pub const PURGE_TIMER_ID: usize = 3;

// `FINDER_TIMER_ID` is 4: the finder's animation frames (see above).

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_messages_share_a_number() {
        let mut messages = [
            WM_MIN_HOVER,
            WM_MIN_ACTION,
            WM_APPLY_GESTURE,
            WM_MIN_RIGHTCLICK,
            WM_OVERLAY_ACTION,
            WM_OVERLAY_CLOSE,
            WM_OVERLAY_HOVER,
            WM_MIN_TILE_HOVER,
            WM_MOUSE_SHORTCUT,
            WM_GESTURE_MONITOR,
            WM_FINDER_TRIGGER,
        ];
        messages.sort_unstable();
        assert!(messages.windows(2).all(|pair| pair[0] != pair[1]));
    }

    #[test]
    fn no_two_timers_share_an_id() {
        let mut timers = [
            REHOOK_TIMER_ID,
            MIN_HOVER_TIMER_ID,
            PURGE_TIMER_ID,
            FINDER_TIMER_ID,
        ];
        timers.sort_unstable();
        assert!(timers.windows(2).all(|pair| pair[0] != pair[1]));
    }
}
