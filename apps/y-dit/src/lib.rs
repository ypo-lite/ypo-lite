//! Y-Dit's parts that have no window: reading a file of any size through a
//! small cache of pages (`source`), counting its lines on a worker
//! (`lineindex`), the text being edited as a piece table over the file
//! (`buffer`) and writing it out (`save`). Nothing here reads a file whole.

pub mod buffer;
pub mod lexer;
pub mod lineindex;
pub mod save;
pub mod source;
