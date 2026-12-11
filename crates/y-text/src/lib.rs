//! Text of any size, without loading it: what an editor, a viewer or a
//! preview needs from a text and that has no window.
//!
//! A file is read through a small cache of pages ([`source`]), its lines are
//! counted on a worker ([`lineindex`]), the text being edited is a piece table
//! over the file ([`buffer`]) and is written out safely ([`save`]); a line
//! lexer colours code without a tree ([`lexer`]); text is looked for a window
//! at a time ([`search`]). [`text`] is the trait that
//! lets a reader take the file or the edited text alike. Nothing here reads a
//! file whole.

pub mod buffer;
pub mod encoding;
pub mod lexer;
pub mod lineindex;
pub mod save;
pub mod search;
pub mod source;
pub mod text;

pub use text::TextSource;
