//! Win32 helpers and widgets the app builds on: text as shown (`text`: wide
//! strings, fonts, times, sizes), the GDI painter of the parts we draw
//! (`paint`, now `y_core::paint`), our popup menu (`popmenu`), dark mode for controls (uxtheme), the
//! messages sent to our own windows (`message`) and the edit box of our own look (`edit`).

pub mod dark;
pub mod edit;
pub mod message;
pub mod paint;
pub mod popmenu;
pub mod text;
