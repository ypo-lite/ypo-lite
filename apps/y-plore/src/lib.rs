//! y-plore: the light file explorer of the suite. The library holds what has
//! no window of its own (or a control the app builds on); the app is
//! `src/main.rs` and `src/ui/` (see `docs/design/skeleton.md`).
//!
//! **The file list and what it stands on are the crate `y-explorer`**, shared
//! with y-code (`crates/y-explorer`, whose own table says what is in it). Its
//! modules are named here too, as before: `controls`, `imagecache`,
//! `listing`, `look`, `metrics`, `model`, `msgs`, `places`, `tree`, `worker`.
//!
//! | Module | What |
//! | --- | --- |
//! | `shell` | File operations, clipboard, watchers, the shell's menu in a helper process |
//! | `vcs` | Git (`y_git`) and how its states look (`y_explorer::vcs`) |
//! | `quickjump` | Quick jump (`Ctrl+P`): the items, their ranking and tags (no window, no disk) |
//! | `settings` | The user's settings, `y-plore.xml` (y-plore never writes it) |
//! | `folders` | What is said about given folders, `y-plore-folders.xml`: favourites, looks, git trust; written by y-plore and the settings app |
//! | `state` | The session and the state file, `y-plore-state.txt` |
//! | `shortcuts` | y-plore's window-wide keys as a table, and the keys a favourite can have (no window) |
//! | `ipc` | The names y-plore and its settings app share: the executable, the screens, the window class |
//! | `startpage` | The start page (y-explorer's) |

pub use y_explorer::icons::imagecache;
pub use y_explorer::list::read as listing;
pub use y_explorer::process_memory as metrics;
pub use y_explorer::process_window;
pub use y_explorer::sidebar::arrange;
pub use y_explorer::sidebar::places;
pub use y_explorer::sidebar::tree;
pub use y_explorer::tab as model;
pub use y_explorer::threads as worker;
pub use y_explorer::win_msgs as msgs;
pub use y_explorer::{controls, look};
pub mod folders;
pub mod ipc;
pub mod quickjump;
pub mod settings;
pub mod shell;
pub mod shortcuts;
pub use y_explorer::startpage;
pub mod state;
pub mod vcs;
