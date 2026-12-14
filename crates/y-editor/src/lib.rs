//! The editor application: a window with the shared title bar and tabs of
//! `y_core::frame`, one `y-textedit` per document, the Markdown preview beside
//! it, and what goes with them: find, the palette, sessions and settings.
//!
//! An application is its [`names::Names`] and a [`Host`], given to [`run`].
//! `y-dit` is the editor alone ([`NoHost`]).

// `pub` is what an application uses: that, and nothing else, is documented.
#![warn(unreachable_pub)]
#![warn(missing_docs)]

pub mod commands;
pub mod config;
pub mod identity;
pub mod sample;
pub mod startup;

mod app;
#[cfg(feature = "bookmarks")]
mod bookmarks;
mod clipboard;
mod find;
mod host;
mod palette;
#[cfg_attr(not(feature = "preview"), path = "preview/off.rs")]
mod preview;
mod session;
mod table_picker;
mod tabs;
mod zoom;

pub use host::{Ask, Cx, Host, HostTab, Mouse, NoHost, Room, Side};
pub use identity::{HOST_MESSAGES, HOST_TIMERS, SHARED_MESSAGES};
pub use startup::run::run;
