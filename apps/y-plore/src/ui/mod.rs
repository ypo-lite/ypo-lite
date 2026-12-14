//! The app's window: the router (`app`), the custom frame, the navigation bar
//! and its suggestions, the folder's list, the status bar, the GDI painter and
//! `--stats`.

pub use y_explorer::icons::filecache;
pub use y_explorer::list::clipmarks;
pub use y_explorer::list::controller as view;
pub use y_explorer::list::name_box as rename;
pub use y_explorer::look::looks;
pub use y_explorer::sidebar;
pub use y_explorer::vcs::{gitcolumn, gitstyle};
pub mod app;
pub mod contextmenu;
pub mod drivetip;
pub use y_core::frame;
pub mod frameid;
pub mod gitpanel;
pub mod instance;
pub mod lookpicker;
pub mod navbar;
pub mod popup;
pub mod settings_app;
pub mod settings_watch;
pub mod startpage;
pub mod stats;
pub mod statusbar;
pub mod tabmenu;
pub mod tabtip;
pub mod timers;
pub mod toplevel;
pub mod viewmenu;
