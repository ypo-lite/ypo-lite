//! The preview pane as something to read: which pane has the keys, its mouse,
//! its keys, copying from it and following its links.

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use y_core::popmenu::{self, Close, Outcome};
use y_core::window;
use y_editor::{Area, TextView};

use super::App;
use crate::contextmenu::{self, OnPicture, Plain};
use crate::identity::WM_MENU_DONE;
use crate::preview::Link;
use crate::split::Mode;

/// Whether the preview has something to show of a document: Markdown, in a
/// build that has it.
pub(super) fn previewable(view: &TextView) -> bool {
    crate::preview::BUILT && view.is_markdown() && !view.is_binary()
}

impl App {
    /// How the active document is looked at: the text alone for one that has
    /// no preview.
    pub(super) fn mode(&self) -> Mode {
        self.documents
            .get(self.active)
            .filter(|d| previewable(d.view.view()))
            .map_or(Mode::Edit, |d| d.viewing.mode)
    }

    /// Opens the document a link of the preview leads to, looked at as the
    /// one with the link is.
    fn follow_document(&mut self, hwnd: HWND, path: &Path) {
        let mode = self.mode();
        self.show_file(hwnd, path);
        if let Some(document) = self.documents.get_mut(self.active)
            && previewable(document.view.view())
        {
            document.viewing.show(mode);
            self.close_hidden_find(hwnd);
        }
    }

    /// The keys go to the preview: it is alone, or was clicked last.
    pub(super) fn preview_focused(&self) -> bool {
        match self.mode() {
            Mode::Edit => false,
            Mode::Split => self.preview_focus,
            Mode::Preview => true,
        }
    }

    /// Where the preview is, while it is shown.
    pub(super) fn preview_area(&self, hwnd: HWND) -> Option<Area> {
        self.split.places(self.mode(), self.area(hwnd), self.frame.scale()).preview
    }

    pub(super) fn over_preview(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        self.preview_area(hwnd)
            .is_some_and(|a| x >= a.left && x < a.right && y >= a.top && y < a.bottom)
    }

    /// The preview is being selected in, or its thumb is held.
    pub(super) fn preview_dragging(&self) -> bool {
        self.documents
            .get(self.active)
            .is_some_and(|d| self.preview.dragging(&d.page))
    }

    /// The pointer moved, nothing held: the preview says where the link
    /// under it goes.
    pub(super) fn hover_preview(&mut self, hwnd: HWND, x: i32, y: i32) {
        if !self.over_preview(hwnd, x, y) {
            self.leave_preview(hwnd);
            return;
        }
        let Some(document) = self.documents.get_mut(self.active) else {
            return;
        };
        // So that the tooltip goes when the pointer leaves the window.
        window::track_mouse_leave(hwnd);
        if self
            .preview
            .hover(&mut document.page, &mut document.view, x, y)
        {
            window::invalidate(hwnd, None);
        }
    }

    pub(super) fn leave_preview(&mut self, hwnd: HWND) {
        if let Some(document) = self.documents.get_mut(self.active)
            && self.preview.leave(&mut document.page)
        {
            window::invalidate(hwnd, None);
        }
    }

    /// A picture of the preview is shown larger: the mouse and the keys are
    /// its until it closes.
    pub(super) fn enlarged(&self) -> bool {
        self.documents
            .get(self.active)
            .is_some_and(|d| self.preview.enlarged(&d.page))
    }

    /// Where the enlarged picture goes: the window under the tab strip.
    pub(super) fn overlay_area(&self, hwnd: HWND) -> Area {
        let (width, height) = window::client_size(hwnd);
        Area { left: 0, top: self.frame.strip_height(), right: width, bottom: height }
    }

    pub(super) fn close_picture(&mut self, hwnd: HWND) {
        if let Some(document) = self.documents.get_mut(self.active)
            && self.preview.close_picture(&mut document.page)
        {
            window::invalidate(hwnd, None);
        }
    }

    fn copy_picture(&mut self, hwnd: HWND, src: &str) {
        let Some(document) = self.documents.get_mut(self.active) else {
            return;
        };
        let png = self.preview.picture_png(&document.page, src);
        let copied = self
            .preview
            .picture_pixels(&mut document.page, src)
            .is_some_and(|(w, h, pixels)| {
                y_core::clipboard::set_image(hwnd, w, h, &pixels, png.as_deref())
            });
        if !copied {
            self.notice = Some("Could not copy the image".to_string());
            window::invalidate(hwnd, None);
        }
    }

    /// A key for the preview. `true` if it was used.
    pub(super) fn on_preview_key(&mut self, hwnd: HWND, key: u16, ctrl: bool, shift: bool) -> bool {
        if ctrl && key == u16::from(b'C') {
            let picture = self
                .documents
                .get(self.active)
                .and_then(|d| self.preview.enlarged_picture(&d.page));
            match picture {
                Some(src) => self.copy_picture(hwnd, &src),
                None => self.copy_preview(hwnd, shift),
            }
            return true;
        }
        let Some(document) = self.documents.get_mut(self.active) else {
            return false;
        };
        let used = self.preview.key(&mut document.page, &mut document.view, key, ctrl);
        if used {
            window::invalidate(hwnd, None);
        }
        used
    }

    /// Copies the preview's selection, as shown or as Markdown.
    pub(super) fn copy_preview(&mut self, hwnd: HWND, source: bool) {
        let Some(document) = self.documents.get_mut(self.active) else {
            return;
        };
        if !self.preview.has_selection(&document.page) {
            return;
        }
        let text = self.preview.selected(&mut document.page, &mut document.view, source);
        let copied = match text {
            Some(text) if self.internal_clipboard() => {
                self.remember(text);
                window::invalidate(hwnd, None);
                true
            }
            Some(text) => y_core::clipboard::set_text(hwnd, &text),
            None => false,
        };
        if !copied {
            self.notice =
                Some("Could not copy: the clipboard is busy, or the selection is too long".to_string());
            window::invalidate(hwnd, None);
        }
    }

    /// The left button went up after a press in the preview.
    pub(super) fn preview_released(&mut self, hwnd: HWND) {
        let Some(document) = self.documents.get_mut(self.active) else {
            return;
        };
        // Before the capture is released: losing it forgets the press.
        let link = self.preview.mouse_up(&mut document.page, &mut document.view);
        self.preview.let_go(&mut document.page);
        window::release_capture();
        match link {
            Some(Link::Address(url)) => y_core::shell::open(Path::new(&url)),
            Some(Link::Document(path)) => self.follow_document(hwnd, &path),
            Some(Link::Refused(url)) => self.notice = Some(format!("Link not followed: {url}")),
            None => {}
        }
        window::invalidate(hwnd, None);
    }

    /// The preview's right-click menu at `at` (on the screen); `on` is the
    /// point of the window that was clicked, none from the keyboard.
    pub(super) fn open_preview_menu(&mut self, hwnd: HWND, at: POINT, on: Option<POINT>) {
        self.leave_preview(hwnd);
        let Some(document) = self.documents.get_mut(self.active) else {
            return;
        };
        let enlarged = self.preview.enlarged_picture(&document.page);
        let (page, view) = (&mut document.page, &mut document.view);
        let (picture, kind) = match enlarged {
            Some(src) => (Some(src), OnPicture::Enlarged),
            None => {
                let src = on.and_then(|p| self.preview.picture_at(page, view, p.x, p.y));
                let kind = if src.is_some() { OnPicture::Page } else { OnPicture::No };
                (src, kind)
            }
        };
        self.menu_link = on
            .filter(|_| kind != OnPicture::Enlarged)
            .and_then(|p| self.preview.link_at(page, view, p.x, p.y));
        self.menu_picture = picture;
        let items = contextmenu::preview_items(
            self.preview.has_selection(page),
            self.menu_link.is_some(),
            kind,
            &self.config.keys,
        );
        let dark = self.frame.is_dark();
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let id = match popmenu::track(hwnd, &items, at, dark, &mut Plain) {
                Ok(Outcome { close: Close::Chose(id), .. }) => id,
                _ => 0,
            };
            window::post(hwnd, WM_MENU_DONE, WPARAM(id as usize), LPARAM(0));
        });
    }

    /// A row of the preview's menu. `false` if `id` is not one.
    pub(super) fn on_preview_choice(&mut self, hwnd: HWND, id: u32) -> bool {
        match id {
            contextmenu::ID_COPY_SHOWN => self.copy_preview(hwnd, false),
            contextmenu::ID_COPY_SOURCE => self.copy_preview(hwnd, true),
            contextmenu::ID_COPY_LINK => {
                if let Some(link) = self.menu_link.take()
                    && !y_core::clipboard::set_text(hwnd, &link)
                {
                    self.notice = Some("Could not copy: the clipboard is busy".to_string());
                }
            }
            contextmenu::ID_COPY_PICTURE => {
                if let Some(src) = self.menu_picture.take() {
                    self.copy_picture(hwnd, &src);
                }
            }
            contextmenu::ID_VIEW_PICTURE => {
                if let Some(src) = self.menu_picture.take()
                    && let Some(document) = self.documents.get_mut(self.active)
                {
                    self.preview.enlarge(&mut document.page, &src);
                }
            }
            contextmenu::ID_CLOSE_PICTURE => self.close_picture(hwnd),
            contextmenu::ID_SELECT_PAGE => {
                if let Some(document) = self.documents.get_mut(self.active) {
                    self.preview.select_all(&mut document.page);
                }
            }
            _ => return false,
        }
        window::invalidate(hwnd, None);
        true
    }
}
