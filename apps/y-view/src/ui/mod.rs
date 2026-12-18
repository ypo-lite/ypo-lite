//! The window of the viewer: `window` holds its state and answers its
//! messages, `browse` moves through the folder, `looking` zooms, pans and
//! turns, `fullscreen` covers the monitor, `shown` is the way to the decoder,
//! `menu` the commands and their menu, `paint` what is drawn.

mod browse;
mod fullscreen;
mod looking;
mod menu;
mod paint;
mod shown;
mod window;

pub use window::run;
