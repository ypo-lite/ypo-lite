//! In place of `document/bookmarks.rs` without the `bookmarks` feature: the editor's
//! commands are there and do nothing.

use super::TextView;

impl TextView {
    pub(crate) fn toggle_bookmark(&mut self) {}

    pub(crate) fn clear_bookmarks(&mut self) {}

    pub(crate) fn next_bookmark(&mut self, _: bool) {}

    pub(crate) fn row_bookmarks(&mut self) -> Vec<bool> {
        Vec::new()
    }
}
