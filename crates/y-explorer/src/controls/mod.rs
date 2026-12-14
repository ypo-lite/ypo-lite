//! Win32 helpers and widgets the app builds on: text as shown (`text`: wide
//! strings, fonts, times, sizes), the GDI painter of the parts we draw
//! (`paint`, now `y_core::paint`), our popup menu (`popmenu`), dark mode for controls (uxtheme) and the
//! messages sent to our own windows (`message`).

pub mod dark;
pub mod message;
pub mod paint;
pub mod popmenu;
pub mod text;
