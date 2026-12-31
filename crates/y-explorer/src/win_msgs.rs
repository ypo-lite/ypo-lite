//! Every private window message of y-plore (`WM_APP + n`), the library's and
//! the app's, in one place so a number is never taken twice: a new message
//! takes the next free number, and says what its `wParam` and `lParam` carry.
//! The module that sends or handles a message re-exports it, so it is still
//! reached as `navbar::WM_NAV_KEY` and the like.
//!
//! Free: 2 to 9. Next after the last: 68.
//!
//! A `Box<T>` in `lParam` is put there by `y_core::window::post_box` and
//! taken back, once, by `y_core::window::take_box` (or the sending module's
//! own `take`/`received`).
//!
//! Some go between processes: `WM_TAB_HOVER` (to another y-plore's window,
//! whose class is ours) and `WM_HELPER_*` (to and from the shell menu's
//! helper process, which is this executable). Their numbers must not change
//! while two versions can run side by side.

use windows::Win32::UI::WindowsAndMessaging::WM_APP;

// --- Library -------------------------------------------------------------------

/// What the lister posts to the window that asked for a listing (`listing::
/// lister`): `wParam` = the generation, `lParam` = a `Box<Update>`.
pub const WM_LISTED: u32 = WM_APP + 1;

// --- What every file list answers (`list/controller/control.rs`) ------------------------

/// Sent to a file list: is the row `wParam` on the screen? The answer 1 means
/// yes (a window that is gone answers 0).
pub const WM_LIST_ROW_SHOWN: u32 = WM_APP + 55;
/// Sent to a file list: paint the row `wParam` again.
pub const WM_LIST_ROW_REDRAW: u32 = WM_APP + 56;
/// The start page: open a folder (`lParam` a box of its path; `wParam` bit 1:
/// in a background tab; bit 2: from the second pane's page).
pub const WM_START_OPEN: u32 = WM_APP + 57;
/// The recent folders changed (one visited, removed, cleared): a start page
/// shown lists them again. No parameters.
pub const WM_RECENT: u32 = WM_APP + 58;
/// The start page: the menu of a tile (`lParam` a box of
/// `(path, is a recent folder, screen x, screen y)`; `wParam` 1: from the
/// second pane's page).
pub const WM_START_MENU: u32 = WM_APP + 59;

// --- The go-to box, its suggestions, the rename box (`pathbox`, `suggest`,
// y-plore's `ui/navbar`, `rename.rs`) ------------------------------------------

/// A key the box hands to the main window: `wParam` = the key, `lParam` 0
/// for `WM_KEYDOWN`, 1 for `WM_CHAR`. The answer 1 means handled.
pub const WM_NAV_KEY: u32 = WM_APP + 10;
/// The box's text changed (posted, read later: it also fires when we set it).
pub const WM_NAV_CHANGED: u32 = WM_APP + 11;
/// Posted by the suggestions popup to its owner when a row is clicked:
/// `wParam` = the row.
pub const WM_NAV_PICK: u32 = WM_APP + 12;
/// A window-wide shortcut, from the message loop: `wParam` = the
/// `navbar::Shortcut`, or `FAVOURITE_BASE` + a favourite's index.
pub const WM_NAV_SHORTCUT: u32 = WM_APP + 13;
/// A worker's result: `lParam` = a `Box<NavResult>`.
pub const WM_NAV_RESULT: u32 = WM_APP + 14;

// --- The app's window (`ui/app.rs` and the pieces it owns) ---------------------

/// What the file-operations thread posts when a job ends (`Box<Outcome>`).
pub const WM_FILEOP: u32 = WM_APP + 15;
/// A key of the rename box for the main window: `wParam` = the key,
/// `lParam` 0 for `WM_KEYDOWN`, 1 for `WM_CHAR`. The answer 1 means "swallow
/// it" (the tip has been shown).
pub const WM_RENAME_KEY: u32 = WM_APP + 16;
/// Files are dragged over the list: sent by its `RoutedTarget` with a
/// `&mut DragQuery` in `lParam` (a folder row under the pointer takes them,
/// else the folder shown).
pub const WM_LIST_DRAG: u32 = WM_APP + 17;
/// Something changed in the folder shown.
pub const WM_CHANGED: u32 = WM_APP + 18;
/// A drag out of the list ended: `wParam` the effect, or `usize::MAX` if it
/// could not start.
pub const WM_DRAGDONE: u32 = WM_APP + 19;
/// Files could not be opened (by a program of `<open-with>` or by Windows'
/// own): `lParam` a `Box<String>`, what the status bar says.
pub const WM_OPEN_FAILED: u32 = WM_APP + 66;
/// The state file could not be written: `lParam` a `Box<String>`, what the
/// status bar says.
pub const WM_STATE_FAILED: u32 = WM_APP + 67;

// --- The shell menu's helper process (`shell/menuhost.rs`) ---------------------

/// Posted by the helper to the explorer's window when its menu is built:
/// `LPARAM` is the helper's window.
pub const WM_HELPER_READY: u32 = WM_APP + 20;
/// To the helper's window: show the menu at (`WPARAM`, `LPARAM`).
pub const WM_HELPER_SHOW: u32 = WM_APP + 21;
/// To the helper's own window once created: build the menu.
pub const WM_HELPER_PREPARE: u32 = WM_APP + 22;

// --- Menus, tabs, drag and drop -------------------------------------------------

/// A context menu ended (`Box<MenuResult>`).
pub const WM_MENU_DONE: u32 = WM_APP + 23;
/// The tab list menu ended: `wParam` the id of what was picked
/// (`tabmenu::Picked`), or 0.
pub const WM_TAB_PICKED: u32 = WM_APP + 24;
/// A middle click on a row of the list, posted to the window: `wParam` is
/// the row, `lParam` the list's window (which pane it is).
pub const WM_LIST_MIDDLE: u32 = WM_APP + 25;
/// A command of a tab's menu: `wParam` its id (0: dismissed), `lParam` the tab.
pub const WM_TAB_COMMAND: u32 = WM_APP + 26;
/// Posted by a window dragging a tab to the window whose strip the pointer
/// is over: `wParam` 0 = gone, 1 = over it with a tab, 2 = with a pinned
/// one; `lParam` = the pointer's screen x. Between processes too: the class
/// is ours, so the number means the same.
pub const WM_TAB_HOVER: u32 = WM_APP + 27;
/// Files are dragged over the window (outside the list): sent by its
/// `RoutedTarget` with a `&mut DragQuery` in `lParam`.
pub const WM_STRIP_DRAG: u32 = WM_APP + 28;
/// Items dropped on the empty strip, sorted into folders and files by a
/// worker (`Box<Vec<(String, bool)>>` in `lParam`, the screen x in `wParam`).
pub const WM_STRIP_OPEN: u32 = WM_APP + 29;
/// A folder handed over by a second start (`Box<Option<String>>` in
/// `lParam`), posted to the most recently active window.
pub const WM_INSTANCE_OPEN: u32 = WM_APP + 30;
/// A name to select once listed: a boxed `String` in `LPARAM`.
pub const WM_SELECT_NAME: u32 = WM_APP + 65;

// --- The sidebar, the settings, the looks --------------------------------------

/// The places were read: `lParam` = a `Box<Found>` (or 0: the shared places
/// changed, see `sidebar::received`).
pub const WM_PLACES: u32 = WM_APP + 31;
/// A command of the sidebar's menu: `wParam` = the command (1 new tab, 2
/// new window), `lParam` = a `Box<String>`, the folder.
pub const WM_SIDEBAR_COMMAND: u32 = WM_APP + 32;
/// `y-plore.xml` was read again: `lParam` = a `Box<Loaded>`, to the receiver.
pub const WM_SETTINGS_READ: u32 = WM_APP + 33;
/// The settings for this window: `lParam` = a `Box<Loaded>`.
pub const WM_SETTINGS_APPLY: u32 = WM_APP + 34;
/// A favourite added or removed by a worker: `lParam` = a `Box<String>`,
/// what to say.
pub const WM_FAVOURITE_DONE: u32 = WM_APP + 35;
/// Items dropped on the shelf's zone, sorted by a worker: `lParam` = a
/// `Box<Vec<(String, bool)>>` (path, is a folder), as `WM_STRIP_OPEN`.
pub const WM_SHELF_DROP: u32 = WM_APP + 36;
/// Sent (not posted) by a window whose dragged tab was dropped over this
/// window: `lParam` = a `&ShelfTab`. Answers 1 if the tab's folder was put on
/// the shelf, because the point was on the shelf's zone.
pub const WM_SHELF_TAB: u32 = WM_APP + 37;
/// The folders' looks changed (set from the picker, or read from
/// `y-plore.xml`): every window repaints its tabs and sidebar.
pub const WM_LOOKS: u32 = WM_APP + 38;
/// Posted by the look picker to its owner when a choice is made: `lParam` =
/// a `Box<(String, Look)>`, the folder and the look it now has.
pub const WM_LOOK_CHOSEN: u32 = WM_APP + 39;
/// A thread read a file's icon of the catalog: `lParam` = a
/// `Box<looks::Loaded>`, to the window that receives the settings.
pub const WM_ICON_LOADED: u32 = WM_APP + 45;
/// The worker read a file's own icon for the list: `lParam` = a
/// `Box<filecache::Arrived>`, to the window that receives the settings.
pub const WM_FILE_ICON: u32 = WM_APP + 46;

// --- Git (`ui/app/git.rs`) -------------------------------------------------------

/// A look at git ended: `lParam` = a `Box<Answered>`.
pub const WM_GIT_LOOKED: u32 = WM_APP + 47;
/// git started to read: `wParam` = the pane that looked (0 main, 1 second),
/// `lParam` = a `Box<(String, String)>`, the folder looked at and the
/// repository's root.
pub const WM_GIT_READING: u32 = WM_APP + 48;
/// A repository was looked at, to be asked about: `lParam` = a
/// `Box<Proposal>`.
pub const WM_GIT_PROPOSAL: u32 = WM_APP + 49;
/// The trust dialog closed: `lParam` = a `Box<Chosen>`.
pub const WM_GIT_ANSWER: u32 = WM_APP + 50;
/// git was shown or hidden somewhere: every window looks again.
pub const WM_GIT_CHOICES: u32 = WM_APP + 51;
/// Something changed in a repository shown, posted by its watcher: `wParam` =
/// the repository's id (`vcs::onscreen::Repo::id`).
pub const WM_GIT_CHANGED: u32 = WM_APP + 52;
/// The git panel's: `lParam` = a `Box<gitpanel::Event>`.
pub const WM_GIT_PANEL: u32 = WM_APP + 53;
/// Where a line of the git panel leads: `lParam` = a
/// `Box<(String, Option<String>)>`, the folder and the name to select in it.
pub const WM_GIT_LOCATED: u32 = WM_APP + 54;

// --- Quick jump, the filter, the folder tree -----------------------------------

/// Quick jump chose a row: the window takes it with `take_choice`.
pub const WM_NAV_JUMP: u32 = WM_APP + 40;
/// Another window asks this one to show its tab `wParam` and come to the
/// front (quick jump chose a tab here).
/// `lParam` 1: with the focus on that tab's second pane (dual pane).
pub const WM_SWITCH_TAB: u32 = WM_APP + 41;
/// A key of the filter box the window decides on: `wParam` = the key (Esc,
/// Enter, Down or Tab).
pub const WM_FILTER_KEY: u32 = WM_APP + 42;
/// The filter box's text changed (posted, read later: it also fires when we
/// set the text ourselves).
pub const WM_FILTER_CHANGED: u32 = WM_APP + 43;
/// A folder of the tree was listed: by a worker, or the cache took another
/// window's listing: `lParam` = a `Box<TreeListed>`.
pub const WM_TREE_LISTED: u32 = WM_APP + 44;

// --- The view menu (`ui/viewmenu.rs`) -----------------------------------------------

/// A choice in the view menu, to its owner: `lParam` = a `Box<viewmenu::Shown>`,
/// what the tab should show now.
pub const WM_VIEW_CHOSEN: u32 = WM_APP + 60;
/// The view menu closed (its owner's View button no longer shows it open).
pub const WM_VIEW_MENU_CLOSED: u32 = WM_APP + 61;

// --- The second pane (dual pane, `ui/app/pane.rs`) -----------------------------
// Its list, its lister and its watcher cannot say which pane they are: they
// post the main pane's messages under these numbers instead.

/// [`WM_LISTED`], for the second pane's lister.
pub const WM_LISTED_SECOND: u32 = WM_APP + 62;
/// [`WM_LIST_DRAG`], from the second pane's list's `RoutedTarget`.
pub const WM_LIST_DRAG_SECOND: u32 = WM_APP + 63;
/// [`WM_CHANGED`], from the second pane's folder watcher.
pub const WM_CHANGED_SECOND: u32 = WM_APP + 64;
