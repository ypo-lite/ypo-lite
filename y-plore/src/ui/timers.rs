//! Every timer of the main window, in one place so an id is never taken
//! twice: the window and its frame (the title bar) share one `WM_TIMER`. A
//! new timer takes the next free id. Other windows (the popup menu, the
//! list, the shell menu's helper) have their own ids, which may be the same
//! numbers.
//!
//! Next free: 11.

/// Refreshes the status line shortly after the selection stops changing (a
/// select-all fires a notification per row).
pub const STATUS_TIMER: usize = 1;
/// Ticks while a folder is being read, so the status line can say how long.
pub const LOADING_TIMER: usize = 2;
/// `--stats`: keeps the memory in the status line current.
pub const STATS_TIMER: usize = 3;
/// Waits for the changes to stop coming before reading the folder again.
pub const WATCH_TIMER: usize = 4;
/// The slide of the tabs after a reorder: the window routes its `WM_TIMER`
/// to `Frame::animation_step`.
pub const ANIM_TIMER: usize = 5;
/// Files held over a tab for a moment switch to it.
pub const SWITCH_TIMER: usize = 6;
/// The pointer (or the keyboard mark) has rested on a drive: its overlay shows.
pub const DRIVE_TIP_TIMER: usize = 7;
/// The read of a repository its changes ask for.
pub const GIT_TIMER: usize = 8;
/// The clipboard was busy when it changed: it is read again (`clipmarks`).
pub const CLIP_TIMER: usize = 9;
/// [`WATCH_TIMER`], for the second pane's folder.
pub const WATCH_TIMER_SECOND: usize = 10;
