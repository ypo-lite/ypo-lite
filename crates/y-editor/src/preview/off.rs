//! What stands for `preview.rs` in a build without the `preview` feature: no
//! preview, and nothing of `y-markdown` linked.

pub(crate) mod split;

use crate::config::theme::Chosen;
use std::path::PathBuf;

use windows::Win32::Graphics::Gdi::HDC;
use y_textedit::{Area, TextEdit};

use crate::config::Renderer;

/// Whether this build has a preview.
pub(crate) const BUILT: bool = false;

#[derive(Default)]
pub(crate) struct Page(());

impl Page {
    pub(crate) fn release(&mut self) {}
}

/// Where the preview is painted, and how.
#[allow(dead_code)] // the preview build reads them
pub(crate) struct Pane<'a> {
    pub area: Area,
    pub scale: f32,
    pub dark: bool,
    /// The theme's colours of code.
    pub chosen: &'a Chosen,
    /// Its top is where the editor's is.
    pub follow: bool,
}

/// Never made: there is no preview to click in.
#[allow(dead_code)] // the preview build makes them
pub(crate) enum Link {
    Address(String),
    Document(PathBuf),
    Refused(String),
}

pub(crate) struct Preview;

impl Preview {
    pub(crate) fn new(_: Renderer) -> Self {
        Self
    }

    pub(crate) fn refresh(&mut self, _: &mut Page, _: &mut TextEdit) -> bool {
        false
    }

    pub(crate) fn paint(&mut self, _: &mut Page, _: &mut TextEdit, _: HDC, _: Pane) {}

    pub(crate) fn mouse_down(&mut self, _: &mut Page, _: &mut TextEdit, _: i32, _: i32, _: bool) {}

    pub(crate) fn dragging(&self, _: &Page) -> bool {
        false
    }

    pub(crate) fn drag_to(&mut self, _: &mut Page, _: &mut TextEdit, _: i32, _: i32) {}

    pub(crate) fn mouse_up(&mut self, _: &mut Page, _: &mut TextEdit) -> Option<Link> {
        None
    }

    pub(crate) fn let_go(&mut self, _: &mut Page) {}

    pub(crate) fn set_cursor(&mut self, _: &mut Page, _: &mut TextEdit, _: i32, _: i32) {}

    pub(crate) fn hover(&mut self, _: &mut Page, _: &mut TextEdit, _: i32, _: i32) -> bool {
        false
    }

    pub(crate) fn leave(&mut self, _: &mut Page) -> bool {
        false
    }

    pub(crate) fn link_at(
        &mut self,
        _: &mut Page,
        _: &mut TextEdit,
        _: i32,
        _: i32,
    ) -> Option<String> {
        None
    }

    pub(crate) fn enlarged(&self, _: &Page) -> bool {
        false
    }

    pub(crate) fn enlarged_picture(&self, _: &Page) -> Option<String> {
        None
    }

    pub(crate) fn picture_at(
        &mut self,
        _: &mut Page,
        _: &mut TextEdit,
        _: i32,
        _: i32,
    ) -> Option<String> {
        None
    }

    pub(crate) fn enlarge(&mut self, _: &mut Page, _: &str) {}

    pub(crate) fn close_picture(&mut self, _: &mut Page) -> bool {
        false
    }

    pub(crate) fn paint_picture(&mut self, _: &mut Page, _: &mut TextEdit, _: HDC, _: Area) {}

    pub(crate) fn picture_pixels(&mut self, _: &mut Page, _: &str) -> Option<(u32, u32, Vec<u8>)> {
        None
    }

    pub(crate) fn picture_png(&self, _: &Page, _: &str) -> Option<Vec<u8>> {
        None
    }

    pub(crate) fn wheel(&mut self, _: &mut Page, _: &mut TextEdit, _: i16) -> bool {
        false
    }

    pub(crate) fn key(&mut self, _: &mut Page, _: &mut TextEdit, _: u16, _: bool) -> bool {
        false
    }

    pub(crate) fn has_selection(&self, _: &Page) -> bool {
        false
    }

    pub(crate) fn select_all(&mut self, _: &mut Page) {}

    pub(crate) fn selected(&mut self, _: &mut Page, _: &mut TextEdit, _: bool) -> Option<String> {
        None
    }

    pub(crate) fn idle_after_ms(&self) -> Option<u32> {
        None
    }

    pub(crate) fn idle(&mut self) {}
}
