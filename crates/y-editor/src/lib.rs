//! The editor as a control: a host (a window with tabs, a git panel…) gives
//! it a rectangle and the keys and mouse, it paints the text there.
//!
//! [`TextView`] is the windowless part (the document, the top line, the caret,
//! the edits, the save). [`Editor`] adds what the screen needs: painting a
//! line at a time, the scrollbar, the keys and the mouse. The host owns the
//! window, the tabs and the status bar; it asks the editor for the text of
//! the status (`view().status()`), its top (`view().top_byte()`) and its
//! [`y_text::TextSource`] (`view_mut().buffer_mut()`), which a preview can
//! read.

pub mod editor;
pub mod view;
mod language;
mod marks;
mod width;

pub use editor::{Area, Command, Editor, Face, Held, LanguageFont, Options, Ran, Style, SyntaxStyles, Theme, WrapIndent};
pub use language::Language;

pub use marks::Mark;
#[cfg(feature = "bookmarks")]
pub use view::Bookmark;
pub use view::Restored;
pub use view::{
    BinaryView, CellEdit, Direction, Markup, Outside, REWRITE_MAX, Status, TextView,
};
