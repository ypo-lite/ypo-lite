//! The app's window: the router (`app`), the custom frame, the navigation bar
//! and its suggestions, the folder's list, the status bar, the GDI painter and
//! `--stats`.

pub mod app;
pub mod clipmarks;
pub mod contextmenu;
pub mod drivetip;
pub mod filecache;
pub use y_core::frame;
pub mod frameid;
pub mod gitcolumn;
pub mod gitdialog;
pub mod gitpanel;
pub mod gitstyle;
pub mod instance;
pub mod listimages;
pub mod lookpicker;
pub mod looks;
pub mod navbar;
pub mod ownlist;
pub mod popup;
pub mod rename;
pub mod settings_app;
pub mod settings_watch;
pub mod sidebar;
pub mod startpage;
pub mod stats;
pub mod statusbar;
pub mod tabmenu;
pub mod tabtip;
pub mod timers;
pub mod toplevel;
pub mod view;
pub mod viewmenu;
