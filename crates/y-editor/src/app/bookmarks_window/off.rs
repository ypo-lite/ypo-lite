//! In place of `bookmarks.rs` without the `bookmarks` feature.

use windows::Win32::Foundation::HWND;
use y_textedit::TextView;

use super::App;
use crate::commands::BookmarkStep;

pub(super) fn marks_of(_: &mut TextView) -> Vec<u64> {
    Vec::new()
}

pub(super) fn set_marks(_: &mut TextView, _: &[u64]) {}

impl App {
    pub(super) fn keep_bookmarks(&mut self, _: usize) {}

    pub(super) fn restore_bookmarks(&mut self, _: usize) {}

    pub(super) fn open_bookmark_list(&mut self, _: HWND) {}

    pub(super) fn jump(&mut self, _: HWND, _: u32) {}

    pub(super) fn after_bookmark(&mut self, _: BookmarkStep) {}
}
