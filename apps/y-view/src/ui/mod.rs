//! The window of the viewer: `window` holds its state and answers its
//! messages, `browse` moves through the folder, `looking` zooms, pans and
//! turns, `gallery` is the thumbnails, `side` the sidebar beside them,
//! `start` the page of places of a tab on no folder,
//! `toolbar` the bar over them, `navigate` the way between folders,
//! `reading` reads and follows the folder shown, `fullscreen` covers the monitor,
//! `pasting` makes a picture of the clipboard's and saves it,
//! `session` keeps the tabs for the next start,
//! `tabs` are the tabs, `chrome` the title bar's messages and what other
//! processes hand over, `shown` is the way to the decoder, `menu` the
//! commands and their menu, `paint` what is drawn, `messages` numbers the
//! window's private messages.

mod browse;
mod browser;
mod chrome;
mod files;
mod filtering;
mod fullscreen;
mod gallery;
mod looking;
mod menu;
mod messages;
mod navigate;
mod paint;
mod pasting;
mod probe;
mod reading;
mod renaming;
mod session;
mod settings;
mod shown;
mod side;
mod start;
mod tabs;
mod toolbar;
mod typing;
mod viewing;
mod window;
mod zooming;

pub use window::{Start, run};
