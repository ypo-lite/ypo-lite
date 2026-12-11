//! What stands for `preview.rs` in a build without the `preview` feature: no
//! preview, and nothing of `y-markdown` linked.

use crate::config::theme::Chosen;
use std::path::PathBuf;

use windows::Win32::Graphics::Gdi::HDC;
use y_editor::{Area, Editor};

use crate::config::Renderer;

/// Whether this build has a preview.
pub const BUILT: bool = false;

#[derive(Default)]
pub struct Page(());

/// Never made: there is no preview to click in.
#[allow(dead_code)] // the preview build makes them
pub enum Link {
    Address(String),
    Document(PathBuf),
    Refused(String),
}

pub struct Preview;

impl Preview {
    pub fn new(_: Renderer) -> Self {
        Self
    }

    pub fn refresh(&mut self, _: &mut Page, _: &mut Editor) -> bool {
        false
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, _: &mut Page, _: &mut Editor, _: HDC, _: Area, _: f32, _: bool, _: &Chosen, _: bool) {}

    pub fn mouse_down(&mut self, _: &mut Page, _: &mut Editor, _: i32, _: i32, _: bool) {}

    pub fn dragging(&self, _: &Page) -> bool {
        false
    }

    pub fn drag_to(&mut self, _: &mut Page, _: &mut Editor, _: i32, _: i32) {}

    pub fn mouse_up(&mut self, _: &mut Page, _: &mut Editor) -> Option<Link> {
        None
    }

    pub fn let_go(&mut self, _: &mut Page) {}

    pub fn set_cursor(&mut self, _: &mut Page, _: &mut Editor, _: i32, _: i32) {}

    pub fn hover(&mut self, _: &mut Page, _: &mut Editor, _: i32, _: i32) -> bool {
        false
    }

    pub fn leave(&mut self, _: &mut Page) -> bool {
        false
    }

    pub fn link_at(&mut self, _: &mut Page, _: &mut Editor, _: i32, _: i32) -> Option<String> {
        None
    }

    pub fn enlarged(&self, _: &Page) -> bool {
        false
    }

    pub fn enlarged_picture(&self, _: &Page) -> Option<String> {
        None
    }

    pub fn picture_at(&mut self, _: &mut Page, _: &mut Editor, _: i32, _: i32) -> Option<String> {
        None
    }

    pub fn enlarge(&mut self, _: &mut Page, _: &str) {}

    pub fn close_picture(&mut self, _: &mut Page) -> bool {
        false
    }

    pub fn paint_picture(&mut self, _: &mut Page, _: &mut Editor, _: HDC, _: Area) {}

    pub fn picture_pixels(&mut self, _: &mut Page, _: &str) -> Option<(u32, u32, Vec<u8>)> {
        None
    }

    pub fn picture_png(&self, _: &Page, _: &str) -> Option<Vec<u8>> {
        None
    }

    pub fn wheel(&mut self, _: &mut Page, _: &mut Editor, _: i16) -> bool {
        false
    }

    pub fn key(&mut self, _: &mut Page, _: &mut Editor, _: u16, _: bool) -> bool {
        false
    }

    pub fn has_selection(&self, _: &Page) -> bool {
        false
    }

    pub fn select_all(&mut self, _: &mut Page) {}

    pub fn selected(&mut self, _: &mut Page, _: &mut Editor, _: bool) -> Option<String> {
        None
    }

    pub fn idle_after_ms(&self) -> Option<u32> {
        None
    }

    pub fn idle(&mut self) {}
}
