//! How git's states look in the list: `style` (symbols and colours, as
//! `<git>` says), `marks` (the states of the rows of a folder) and `badge`
//! (the pixels drawn on an icon). Git itself is `y_git`.

pub mod badge;
pub mod gitcolumn;
pub mod gitstyle;
pub mod marks;
pub mod style;
pub mod trustdialog;

pub(crate) use y_git::status;
pub(crate) use y_git::wsl;
