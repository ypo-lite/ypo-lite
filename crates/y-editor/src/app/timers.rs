//! The window's timers: their ids and periods. 1 is the frame's
//! (`identity::ANIM_TIMER`), the host's are `identity::HOST_TIMERS`.

/// Refreshes the status bar while lines are being counted.
pub(super) const INDEX_TIMER: usize = 2;
pub(super) const INDEX_MS: u32 = 250;
/// Looks for the end of a save.
pub(super) const SAVE_TIMER: usize = 3;
pub(super) const SAVE_MS: u32 = 150;
/// The preview is cut again this long after the last change.
pub(super) const PREVIEW_TIMER: usize = 4;
pub(super) const PREVIEW_MS: u32 = 200;
/// The preview's renderer is given back when it has been idle for the time it
/// asks.
pub(super) const IDLE_TIMER: usize = 5;
/// The caret's blinking, at the system's rate, while the window has the focus.
pub(super) const BLINK_TIMER: usize = 6;
/// How often a followed file is looked at.
pub(super) const FOLLOW_TIMER: usize = 7;
pub(super) const FOLLOW_MS: u32 = 500;
/// The session is written this long after the last change.
pub(super) const SESSION_TIMER: usize = 8;
pub(super) const SESSION_MS: u32 = 2000;
/// The longest an edit waits to be written, typing going on.
pub(super) const SESSION_MAX_MS: u32 = 10_000;
/// How often the writing under way is looked at.
pub(super) const SESSION_DONE_MS: u32 = 200;
/// How often a window given a tab is looked for.
pub(super) const MOVE_TIMER: usize = 9;
pub(super) const MOVE_MS: u32 = 100;
/// After the find card is closed, what it took is given back.
pub(super) const RELEASE_TIMER: usize = 10;
pub(super) const RELEASE_MS: u32 = 1000;
/// The first edit not yet written has waited long enough.
pub(super) const SESSION_MAX_TIMER: usize = 11;
/// A writing of the session is under way.
pub(super) const SESSION_DONE_TIMER: usize = 12;
