//! The window of the viewer: `window` holds its state and answers its
//! messages, `browse` moves through the folder, `looking` zooms, pans and
//! turns, `gallery` is the thumbnails, `side` the sidebar beside them, `fullscreen` covers the monitor,
//! `tabs` are the tabs, `chrome` the title bar's messages and what other
//! processes hand over, `shown` is the way to the decoder, `menu` the
//! commands and their menu, `paint` what is drawn.

mod browse;
mod chrome;
mod fullscreen;
mod gallery;
mod looking;
mod menu;
mod paint;
mod shown;
mod side;
mod tabs;
mod window;

pub use window::{Start, run};
