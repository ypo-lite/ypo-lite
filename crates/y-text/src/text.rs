//! The text as something to read: a length, a byte range, a revision.
//!
//! Two things hold text here: a file read through a small cache of pages
//! ([`Source`]) and the text being edited, a piece table over such a file
//! ([`Buffer`]). A reader that only wants to *look* at the text (the
//! Markdown preview, a search, a minimap) should not care which, so that it
//! can be given the editor's buffer, unsaved changes included, or the file as
//! it is on disk, and switched from one to the other keeping its place: the
//! byte offset means the same in both while the text is unedited.
//!
//! Nothing here reads a whole text: a reader asks for a range and gets that.

use crate::buffer::Buffer;
use crate::source::Source;

/// A text that can be read a range at a time: the file, or the text being
/// edited.
pub trait TextSource {
    /// The text's length in bytes.
    fn len(&self) -> u64;

    /// The text has no byte.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The bytes of `[offset, offset + len)`, fewer at the end of the text
    /// (none past it).
    fn read(&mut self, offset: u64, len: usize) -> Vec<u8>;

    /// A number that changes whenever the text does, for a reader to know
    /// that what it kept is out of date. A file's is always 0: it is not
    /// watched here (the application looks at the file's time and size, and
    /// reopens it).
    fn revision(&self) -> u64 {
        0
    }
}

impl TextSource for Source {
    fn len(&self) -> u64 {
        self.size()
    }

    fn read(&mut self, offset: u64, len: usize) -> Vec<u8> {
        Source::read(self, offset, len)
    }
}

impl TextSource for Buffer {
    fn len(&self) -> u64 {
        Buffer::len(self)
    }

    fn read(&mut self, offset: u64, len: usize) -> Vec<u8> {
        Buffer::read(self, offset, len)
    }

    fn revision(&self) -> u64 {
        Buffer::revision(self)
    }
}

#[cfg(test)]
mod tests;
