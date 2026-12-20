//! The file browser of y-plore, for y-code too: the file list and what it
//! stands on. Out of y-plore 2026-12-15 (y-code's designs, D9); how each part
//! works is in `apps/y-plore/docs/design`.
//!
//! | Module | What |
//! | --- | --- |
//! | `list` | The file list: `read` (a folder's entries and its reader thread), `watch` (its changes), `fileops` (delete, rename, copy, move), `controller` (the list of a folder shown, sorted, filtered; what the application is told), `control` (the list's window: layouts, painting, mouse and keyboard, renaming, accessibility), `marks`, `clipmarks`, `clipfiles` (files cut or copied, and the clipboard's list), `name_box` (the rename box) |
//! | `sidebar` | The pane left of the list: `places` (known folders, drives read on a worker, WSL) or `tree` (the folder tree and the folder cache the windows share) |
//! | `startpage` | The page of places shown for no folder: its layout and its window |
//! | `tab` | A tab, the path helpers, the go-to box and its completion, the history: no window, no disk |
//! | `look` | How a folder looks (`look`), the catalog of looks kept for the process (`looks`) |
//! | `vcs` | How git's states look: `style`, `marks`, `badge`, `gitcolumn`, `gitstyle` (git itself is `y_git`) |
//! | `icons` | The shell's icons (`system`), a file's own (`own`), the list's image lists (`listimages`), their cache (`filecache`) and its bookkeeping (`imagecache`) |
//! | `viewpop`, `filterbox` | The View button and its popup of choices; a toolbar's filter box |
//! | `pathbar` | The breadcrumb's layout and painting |
//! | `pathbox`, `suggest` | "Type a path": the go-to box in the breadcrumb's place, and the list of suggestions under it |
//! | `controls` | Text as shown, the painter, our popup menu, dark mode for controls |
//! | `win_msgs` | Every private window message of y-plore, the library's and the app's |
//! | `process_window` | The window that gets what a thread read for the whole process |
//! | `process_memory`, `threads` | The process's memory figures, worker threads |
//!
//! **One per process**: the looks, the icons and the marks are kept for the
//! UI thread, which all of an application's windows run on.

pub mod controls;
pub mod filterbox;
pub mod icons;
pub mod list;
pub mod look;
pub mod pathbar;
pub mod pathbox;
pub mod pathfit;
pub mod process_memory;
pub mod process_window;
pub mod sidebar;
pub mod startpage;
pub mod suggest;
pub mod tab;
pub mod threads;
pub mod vcs;
pub mod viewpop;
pub mod win_msgs;
