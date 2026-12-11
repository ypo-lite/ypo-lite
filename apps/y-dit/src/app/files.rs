//! Files from outside the tabs: the Open and Save As dialogs, what is dropped
//! on the window, reading a file again, and noticing that it changed.
//!
//! A dialog runs its own message loop, so it is shown once the handler has
//! returned ([`window::defer`]) and its answer comes back as a message.

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use y_core::dialog::{self, OpenOptions};
use y_core::window;
use y_text::encoding::Encoding;

use super::settings::same_file;
use super::{App, SAVE_MS, SAVE_TIMER};
use crate::commands::Command;
use crate::identity::{WM_IMAGE_PICKED, WM_OPEN_PICKED, WM_RELOAD_CONFIRMED, WM_SAVE_PICKED};
use crate::preview::Page;

impl App {
    pub(super) fn open_dialog(&mut self, hwnd: HWND) {
        let folder = self
            .documents
            .get(self.active)
            .and_then(|d| d.view.view().path())
            .and_then(Path::parent)
            .map(Path::to_path_buf);
        let (picked, window) = (self.picked.clone(), hwnd.0 as isize);
        window::defer(move || {
            let hwnd = HWND(window as _);
            let options = OpenOptions {
                start_folder: folder.as_deref(),
                multiple: true,
                ..OpenOptions::default()
            };
            if let Ok(files) = dialog::open_files(Some(hwnd), &options) {
                *picked.borrow_mut() = files;
                window::post(hwnd, WM_OPEN_PICKED, WPARAM(0), LPARAM(0));
            }
        });
    }

    pub(super) fn on_open_picked(&mut self, hwnd: HWND) {
        let files = self.picked.take();
        for file in &files {
            self.show_file(hwnd, file);
        }
        window::invalidate(hwnd, None);
    }

    /// Files dropped on the window (`handle` is the message's `wparam`).
    pub(super) fn on_drop(&mut self, hwnd: HWND, handle: usize) {
        for file in &y_core::clipboard::dropped_files(handle) {
            self.show_file(hwnd, file);
        }
        window::invalidate(hwnd, None);
    }

    /// Asks for the image to put in a Markdown document.
    pub(super) fn pick_image(&mut self, hwnd: HWND) {
        let Some(view) = self.editor().map(|e| e.view()) else {
            return;
        };
        if !view.is_markdown() || !view.can_edit() {
            return;
        }
        let folder = view.path().and_then(Path::parent).map(Path::to_path_buf);
        let (picked, window) = (self.picked.clone(), hwnd.0 as isize);
        window::defer(move || {
            let hwnd = HWND(window as _);
            let options = OpenOptions {
                start_folder: folder.as_deref(),
                ..OpenOptions::default()
            };
            if let Ok(files) = dialog::open_files(Some(hwnd), &options) {
                *picked.borrow_mut() = files;
                window::post(hwnd, WM_IMAGE_PICKED, WPARAM(0), LPARAM(0));
            }
        });
    }

    /// Writes the image chosen, by its path from the document's folder when
    /// it is under it.
    pub(super) fn on_image_picked(&mut self, hwnd: HWND) {
        let Some(file) = self.picked.take().into_iter().next() else {
            return;
        };
        let Some(view) = self.editor().map(|e| e.view_mut()) else {
            return;
        };
        let near = view
            .path()
            .and_then(Path::parent)
            .and_then(|folder| file.strip_prefix(folder).ok());
        let path = near.unwrap_or(&file).to_string_lossy().into_owned();
        if view.insert_image(&path) {
            self.changed(hwnd);
        }
        window::invalidate(hwnd, None);
    }

    /// Asks where to write the document of tab `index`.
    pub(super) fn save_as(&mut self, hwnd: HWND, index: usize) {
        let Some(document) = self.documents.get(index) else {
            return;
        };
        let path = document.view.view().path();
        let folder = path.and_then(Path::parent).map(Path::to_path_buf);
        let name = match path {
            Some(_) => document.title.clone(),
            None => format!("{}.txt", document.title),
        };
        let (picked, window) = (self.picked.clone(), hwnd.0 as isize);
        window::defer(move || {
            let hwnd = HWND(window as _);
            // Told of a cancel too: a close may be waiting for the save.
            let file = dialog::save_file(Some(hwnd), folder.as_deref(), &name);
            *picked.borrow_mut() = file.ok().flatten().into_iter().collect();
            window::post(hwnd, WM_SAVE_PICKED, WPARAM(index), LPARAM(0));
        });
    }

    pub(super) fn on_save_picked(&mut self, hwnd: HWND, index: usize) {
        let Some(target) = self.picked.take().pop() else {
            self.abort_close();
            return;
        };
        let open_elsewhere = self.documents.iter().enumerate().any(|(i, d)| {
            i != index && d.view.view().path().is_some_and(|p| same_file(p, &target))
        });
        if open_elsewhere {
            self.notice = Some("Not saved: that file is open in another tab".to_string());
            self.abort_close();
        } else if let Some(document) = self.documents.get_mut(index) {
            match document.view.view_mut().begin_save_as(&target) {
                Ok(()) => window::set_timer(hwnd, SAVE_TIMER, SAVE_MS),
                Err(message) => {
                    self.notice = Some(message);
                    self.abort_close();
                }
            }
        }
        window::invalidate(hwnd, None);
    }

    /// Reads the active document's file again, in `encoding`.
    pub(super) fn reopen(&mut self, hwnd: HWND, encoding: Encoding) {
        self.read_again(hwnd, self.active, Some(encoding));
    }

    /// Reads the file of tab `index` again, asking first if that loses
    /// changes.
    pub(super) fn read_again(&mut self, hwnd: HWND, index: usize, encoding: Option<Encoding>) {
        let Some(document) = self.documents.get(index) else {
            return;
        };
        let view = document.view.view();
        // What the message carries of the encoding: 0 for the one found.
        let code = encoding.map_or(0, |e| Command::Reopen(e).code());
        if view.path().is_none() || !view.is_modified() {
            self.reload_now(hwnd, index, code);
            return;
        }
        let question = format!(
            "{} has changes that are not saved. Reload anyway?",
            document.title
        );
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            if dialog::confirm_warning(hwnd, &question, "y-dit") {
                window::post(hwnd, WM_RELOAD_CONFIRMED, WPARAM(index), LPARAM(code as isize));
            }
        });
    }

    pub(super) fn reload_now(&mut self, hwnd: HWND, index: usize, code: usize) {
        let Some(document) = self.documents.get_mut(index) else {
            return;
        };
        let view = document.view.view_mut();
        let read = match Command::from_code(code) {
            Some(Command::Reopen(encoding)) => view.reopen(encoding),
            _ => view.reload(),
        };
        match read {
            Ok(()) => {
                // The new text may carry the revision of the old one: the
                // preview would not cut it again.
                document.page = Page::default();
                self.notice = Some(format!("Reloaded {}", document.title));
                self.restore_bookmarks(index);
            }
            Err(message) => self.notice = Some(format!("Not reloaded: {message}")),
        }
        self.start_counting_timer(hwnd);
        self.changed(hwnd);
    }

    /// Looks whether the active document's file was changed by another
    /// program: the status bar says so.
    pub(super) fn check_disk(&mut self, hwnd: HWND) {
        if self
            .documents
            .get_mut(self.active)
            .is_some_and(|d| d.view.view_mut().check_disk())
        {
            window::invalidate(hwnd, None);
        }
    }
}
