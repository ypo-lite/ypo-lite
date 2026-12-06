//! The low-level mouse hook: drag, resize, and hovering over a window's
//! minimize button.
//!
//! One `WH_MOUSE_LL` hook does all three, for the same reason
//! [`y_core::hotkey`]'s override path uses `WH_KEYBOARD_LL`: it runs on the
//! thread that installed it — this application's own message-loop thread —
//! so no DLL has to be injected into the target process to see clicks and
//! movement over windows that belong to it. HulK needed a DLL for exactly
//! this; a same-process low-level hook does not.
//!
//! Everything the hook procedure itself does has to stay cheap: Windows
//! silently removes a hook that takes longer than `LowLevelHooksTimeout`
//! (300 ms by default) to return. Anything that draws — showing or
//! repainting the minimize-button popup — is posted to the owner window
//! instead of done here, so it happens on the next pass through the
//! ordinary message loop rather than inside the hook. Actually moving or
//! resizing a window is posted the same way and for the same reason — see
//! [`gesture`]'s own doc comment for why a resize's `SetWindowPos` in
//! particular cannot safely happen inside the hook.
//!
//! # Two concerns, one hook
//!
//! Sharing the hook does not mean sharing the logic. What it does is split
//! two ways that have nothing to do with each other:
//!
//! * [`gesture`] — dragging and resizing windows. Driven by mouse buttons
//!   and modifier keys.
//! * [`hover`] — whether the pointer is over a window's minimize button,
//!   for [`crate::min_overlay`]'s popup. Driven by `WM_MOUSEMOVE` alone.
//!
//! This module is only the plumbing between them: installing and
//! uninstalling the hook, owning one of each behind [`hook::HookState`], and
//! routing each message to whichever one cares about it.
//!
//! # The watchdog
//!
//! `LowLevelHooksTimeout` (see above) cuts both ways: Windows does not just
//! decline to wait past 300 ms, it silently *unhooks* a callback that
//! overruns it, with nothing telling the application that happened. Lost
//! that way, this hook stops seeing anything at all — clicks, moves, all of
//! it — until the process reinstalls it, which nothing here otherwise ever
//! has a reason to do. The symptom is exactly as confusing as it sounds: a
//! drag that never receives its button-up and so never ends, and normal
//! clicks nearby that quietly stop registering with this hook, both for no
//! visible reason. [`MouseHook::check_liveness`] is AltSnap's own recovery
//! for this (`REHOOK_TIMER`): polled every few seconds from an ordinary
//! `WM_TIMER`, comparing `GetCursorPos` against the last point
//! [`hook::mouse_hook`]'s own `WM_MOUSEMOVE` arm recorded. Real mouse movement
//! reaches a live hook essentially immediately, so any disagreement between
//! the two means the hook is gone, and it's reinstalled.
//!
//! # Ignored results
//!
//! In the hook and in the files beside it, `PostMessageW` and `SetTimer`
//! results are ignored. The hook can do nothing about a failure (it has
//! 300 ms and no way to report), and a lost post is one missed hover or
//! gesture frame: the next mouse move posts again.

mod geometry;
mod gesture;
mod hook;
mod hover;
mod pending;
mod shortcut;

pub use geometry::{point_in, visual_window_rect};
pub use hook::{MouseHook, set_overlay_hwnd, take_min_hover_target};
pub use hover::{confirm_min_button, min_button_rect, min_popup_top, probe_min_button};
pub use pending::{apply_pending_gesture, apply_pending_monitor};
