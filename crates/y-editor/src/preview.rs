//! The Markdown preview of a document, from `y-markdown`: it reads the
//! editor's buffer, follows the editor's top line, and is built only when the
//! `preview` feature is on (`preview/off.rs` stands in when it is not).

pub(crate) mod split;

use std::path::PathBuf;

use crate::config::theme::Chosen;
use windows::Win32::Graphics::Gdi::HDC;
use y_core::window;
use y_markdown::dw::Dw;
use y_markdown::{AutoSurface, Ctx, GdiSurface, Place, Pointer, Surface, Theme, View};
use y_textedit::{Area, TextEdit};

use crate::config::Renderer;

/// Whether this build has a preview.
pub(crate) const BUILT: bool = true;

/// Where the preview is painted, and how.
pub(crate) struct Pane<'a> {
    pub area: Area,
    pub scale: f32,
    pub dark: bool,
    /// The theme's colours of code.
    pub chosen: &'a Chosen,
    /// Its top is where the editor's is.
    pub follow: bool,
}

/// The preview's state for one document.
#[derive(Default)]
pub(crate) struct Page {
    view: Option<View>,
    /// The editor's top byte the preview was last put at: it is moved again
    /// only when the editor moves, so that it can be scrolled on its own.
    followed: Option<u64>,
}

impl Page {
    /// Gives back the layouts and the pictures; the place is kept.
    pub(crate) fn release(&mut self) {
        if let Some(view) = &mut self.view {
            view.release();
        }
    }
}

/// What a link that was clicked leads to.
pub(crate) enum Link {
    /// A web or mail address, for the system.
    Address(String),
    /// A Markdown file next to the document, for a tab.
    Document(PathBuf),
    /// Anything else is not followed.
    Refused(String),
}

/// What the windows share: the renderer (it gives back its memory when idle).
pub(crate) struct Preview {
    surface: Box<dyn Surface>,
}

/// Runs `$body` with the page's view and what it needs for one call; `$none`
/// for a page whose preview was never shown.
macro_rules! with_view {
    ($self:ident, $page:ident, $editor:ident, $none:expr, |$view:ident, $ctx:ident| $body:expr) => {
        match $page.view.as_mut() {
            Some($view) => {
                let $ctx = &mut Ctx {
                    surface: &mut *$self.surface,
                    source: $editor.view_mut().buffer_mut(),
                };
                $body
            }
            None => $none,
        }
    };
}

impl Preview {
    /// Nothing of the renderer is loaded until something is drawn.
    pub(crate) fn new(renderer: Renderer) -> Self {
        let surface: Box<dyn Surface> = match renderer {
            Renderer::Auto => Box::new(AutoSurface::new()),
            Renderer::Gdi => Box::new(GdiSurface(y_core::paint::Gdi::new())),
            Renderer::DirectWrite => Box::new(Dw::lazy(false)),
        };
        Self { surface }
    }

    /// Cuts the text again if it changed since (the cut is not done at each
    /// key: the caller waits for a pause). Says whether the page needs a
    /// repaint.
    pub(crate) fn refresh(&mut self, page: &mut Page, editor: &mut TextEdit) -> bool {
        with_view!(self, page, editor, false, |view, ctx| view.sync(ctx))
    }

    /// Paints the preview of the editor's text in `pane`.
    pub(crate) fn paint(&mut self, page: &mut Page, editor: &mut TextEdit, hdc: HDC, pane: Pane) {
        let Pane {
            area,
            scale,
            dark,
            chosen,
            follow,
        } = pane;
        let place = Place {
            x: area.left,
            y: area.top,
            w: area.right - area.left,
            h: area.bottom - area.top,
        };
        let top = editor.view().top_byte();
        let folder = editor
            .view()
            .path()
            .and_then(|p| std::path::absolute(p).ok())
            .and_then(|p| p.parent().map(PathBuf::from));
        let buffer = editor.view_mut().buffer_mut();
        let view = page.view.get_or_insert_with(|| {
            let mut view = View::new(buffer);
            view.doc_mut().set_base(folder);
            view
        });
        let mut theme = if dark { Theme::dark() } else { Theme::light() };
        theme.syntax = chosen.over_preview(theme.syntax);
        view.doc_mut().set_theme(theme);
        view.set_place(place, scale);
        let ctx = &mut Ctx {
            surface: &mut *self.surface,
            source: buffer,
        };
        if page.followed != Some(top) && (follow || page.followed.is_none()) {
            view.seek_byte(ctx, top);
            page.followed = Some(top);
        }
        view.paint(ctx, hdc, place, scale);
    }

    pub(crate) fn mouse_down(
        &mut self,
        page: &mut Page,
        editor: &mut TextEdit,
        x: i32,
        y: i32,
        shift: bool,
    ) {
        with_view!(self, page, editor, (), |view, ctx| view
            .mouse_down(ctx, x, y, shift))
    }

    pub(crate) fn dragging(&self, page: &Page) -> bool {
        page.view.as_ref().is_some_and(View::dragging)
    }

    pub(crate) fn drag_to(&mut self, page: &mut Page, editor: &mut TextEdit, x: i32, y: i32) {
        with_view!(self, page, editor, (), |view, ctx| view.drag_to(ctx, x, y))
    }

    /// The button went up: the link that was clicked, if one was.
    pub(crate) fn mouse_up(&mut self, page: &mut Page, editor: &mut TextEdit) -> Option<Link> {
        let folder = editor
            .view()
            .path()
            .and_then(|p| std::path::absolute(p).ok())
            .and_then(|p| p.parent().map(PathBuf::from));
        let url = with_view!(self, page, editor, None, |view, ctx| view.mouse_up(ctx))?;
        let lower = url.to_ascii_lowercase();
        if ["http://", "https://", "mailto:"]
            .iter()
            .any(|s| lower.starts_with(s))
        {
            return Some(Link::Address(url));
        }
        let file = folder
            .and_then(|f| y_markdown::local_path(&f, &url))
            .filter(|file| {
                let markdown = file.extension().is_some_and(|e| {
                    e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown")
                });
                markdown && file.is_file()
            });
        Some(file.map_or(Link::Refused(url), Link::Document))
    }

    pub(crate) fn let_go(&mut self, page: &mut Page) {
        if let Some(view) = page.view.as_mut() {
            view.let_go();
        }
    }

    /// Sets the mouse pointer for (`x`, `y`) of the window.
    pub(crate) fn set_cursor(&mut self, page: &mut Page, editor: &mut TextEdit, x: i32, y: i32) {
        let pointer = with_view!(self, page, editor, Pointer::Arrow, |view, ctx| {
            view.pointer(ctx, x, y)
        });
        match pointer {
            Pointer::Arrow => window::set_arrow_cursor(),
            Pointer::Text => window::set_text_cursor(),
            Pointer::Hand => window::set_hand_cursor(),
        }
    }

    /// The pointer moved over the preview, nothing held; `true` if the
    /// link's tooltip changed.
    pub(crate) fn hover(&mut self, page: &mut Page, editor: &mut TextEdit, x: i32, y: i32) -> bool {
        with_view!(self, page, editor, false, |view, ctx| view.hover(ctx, x, y))
    }

    /// The pointer is elsewhere; `true` if a tooltip was taken away.
    pub(crate) fn leave(&mut self, page: &mut Page) -> bool {
        page.view.as_mut().is_some_and(View::leave)
    }

    pub(crate) fn link_at(
        &mut self,
        page: &mut Page,
        editor: &mut TextEdit,
        x: i32,
        y: i32,
    ) -> Option<String> {
        with_view!(self, page, editor, None, |view, ctx| view
            .link_at(ctx, x, y))
    }

    /// Whether a picture is shown larger, over the window.
    pub(crate) fn enlarged(&self, page: &Page) -> bool {
        page.view.as_ref().is_some_and(|v| v.enlarged().is_some())
    }

    /// The picture shown larger, as the text names it.
    pub(crate) fn enlarged_picture(&self, page: &Page) -> Option<String> {
        page.view.as_ref()?.enlarged().map(str::to_string)
    }

    pub(crate) fn picture_at(
        &mut self,
        page: &mut Page,
        editor: &mut TextEdit,
        x: i32,
        y: i32,
    ) -> Option<String> {
        with_view!(self, page, editor, None, |view, ctx| view
            .picture_at(ctx, x, y))
    }

    pub(crate) fn enlarge(&mut self, page: &mut Page, src: &str) {
        if let Some(view) = page.view.as_mut() {
            view.enlarge(src);
        }
    }

    pub(crate) fn close_picture(&mut self, page: &mut Page) -> bool {
        page.view.as_mut().is_some_and(View::close_picture)
    }

    /// Paints the enlarged picture over `area`, which `hdc` already shows.
    pub(crate) fn paint_picture(
        &mut self,
        page: &mut Page,
        editor: &mut TextEdit,
        hdc: HDC,
        area: Area,
    ) {
        let place = Place {
            x: area.left,
            y: area.top,
            w: area.right - area.left,
            h: area.bottom - area.top,
        };
        with_view!(self, page, editor, (), |view, ctx| view
            .paint_picture(ctx, hdc, place))
    }

    pub(crate) fn picture_pixels(
        &mut self,
        page: &mut Page,
        src: &str,
    ) -> Option<(u32, u32, Vec<u8>)> {
        page.view.as_mut()?.picture_pixels(src)
    }

    pub(crate) fn picture_png(&self, page: &Page, src: &str) -> Option<Vec<u8>> {
        page.view.as_ref()?.picture_png(src)
    }

    /// The wheel turned; `true` if the preview moved.
    pub(crate) fn wheel(&mut self, page: &mut Page, editor: &mut TextEdit, delta: i16) -> bool {
        with_view!(self, page, editor, false, |view, ctx| view
            .wheel(ctx, delta))
    }

    /// A key, the preview having the focus; `true` if it was used.
    pub(crate) fn key(
        &mut self,
        page: &mut Page,
        editor: &mut TextEdit,
        vk: u16,
        ctrl: bool,
    ) -> bool {
        with_view!(self, page, editor, false, |view, ctx| view
            .key(ctx, vk, ctrl))
    }

    pub(crate) fn has_selection(&self, page: &Page) -> bool {
        page.view
            .as_ref()
            .is_some_and(|v| v.doc().selection().is_some())
    }

    pub(crate) fn select_all(&mut self, page: &mut Page) {
        if let Some(view) = page.view.as_mut() {
            view.doc_mut().select_all();
        }
    }

    /// The selection as shown, or as Markdown with `source`.
    pub(crate) fn selected(
        &mut self,
        page: &mut Page,
        editor: &mut TextEdit,
        source: bool,
    ) -> Option<String> {
        with_view!(self, page, editor, None, |view, ctx| {
            if source {
                view.selected_source(ctx)
            } else {
                view.selected_text(ctx)
            }
        })
    }

    /// After how many milliseconds of rest the renderer is worth giving back.
    pub(crate) fn idle_after_ms(&self) -> Option<u32> {
        self.surface.idle_after_ms()
    }

    pub(crate) fn idle(&mut self) {
        self.surface.idle();
    }
}
