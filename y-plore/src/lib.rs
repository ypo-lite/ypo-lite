//! y-plore: the light file explorer of the suite. The library holds what has
//! no window of its own (or a control the app builds on); the app is
//! `src/main.rs` and `src/ui/` (see `docs/design/phase-1-plan.md`).
//!
//! | Module | What |
//! | --- | --- |
//! | `model` | A tab, the path helpers, the go-to box and its completion: no window, no disk |
//! | `listing` | A folder's entries, its reader thread, the icons of types and of files |
//! | `imagecache` | Which images of files are wanted, there, or to drop (no window, no disk) |
//! | `controls` | Text as shown (wide strings, fonts, times, sizes), the GDI painter, our popup menu, dark mode for controls |
//! | `shell` | File operations, clipboard, watchers, the shell's menu in a helper process |
//! | `vcs` | Git: finding and running it, a repository's status; WSL (later) |
//! | `metrics` | The process's memory figures |
//! | `msgs` | Every private window message (`WM_APP + n`), the library's and the app's |
//! | `look` | A folder's own look: glyph and colour, or an icon of a file (no window, no disk) |
//! | `places` | What the sidebar lists: known folders, drives (read on a worker), WSL |
//! | `quickjump` | Quick jump (`Ctrl+P`): the items, their ranking and tags (no window, no disk) |
//! | `tree` | The sidebar's folder tree and the folder cache the windows share (no window, no disk) |
//! | `settings` | The user's settings, `y-plore.xml` (y-plore never writes it) |
//! | `folders` | What is said about given folders, `y-plore-folders.xml`: favourites, looks, git trust; written by y-plore and the settings app |
//! | `state` | The session and the state file, `y-plore-state.txt` |
//! | `shortcuts` | y-plore's window-wide keys as a table, and the keys a favourite can have (no window) |
//! | `ipc` | The names y-plore and its settings app share: the executable, the screens, the window class |
//! | `worker` | Worker threads: one that cannot start is said in the log |

pub mod controls;
pub mod folders;
pub mod imagecache;
pub mod ipc;
pub mod listing;
pub mod look;
pub mod metrics;
pub mod model;
pub mod msgs;
pub mod places;
pub mod quickjump;
pub mod settings;
pub mod shell;
pub mod shortcuts;
pub mod startpage;
pub mod state;
pub mod tree;
pub mod vcs;
pub mod worker;
