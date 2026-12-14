//! The editor as a control: a host (a window with tabs, a git panel…) gives
//! it a rectangle and the keys and mouse, it paints the text there.
//!
//! [`TextView`] is the windowless part (the document, the top line, the caret,
//! the edits, the save). [`TextEdit`] adds what the screen needs: painting a
//! line at a time, the scrollbar, the keys and the mouse. The host owns the
//! window, the tabs and the status bar; it asks the editor for the text of
//! the status (`view().status()`), its top (`view().top_byte()`) and its
//! [`y_text::TextSource`] (`view_mut().buffer_mut()`), which a preview can
//! read.

pub mod control;
pub mod document;

pub use control::changes::{ChangeKind, LineChange};

pub use control::{
    Area, Command, Face, Held, LanguageFont, Options, Ran, Style, SyntaxStyles, TextEdit, Theme,
    WrapIndent,
};
pub use document::language::Language;

#[cfg(feature = "bookmarks")]
pub use document::Bookmark;
pub use document::Restored;
pub use document::marks::Mark;
pub use document::{
    BinaryView, COPY_MAX, CellEdit, Direction, Markup, Outside, REWRITE_MAX, Status, TextView,
};
