//! Going from picture to picture: opening a file, the folder around it, and
//! asking the decoder for what is to be seen.

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{HWND, WPARAM};
use y_core::window;
use y_view::config::{self, ReadAhead, Underlay};
use y_view::decode::{Depth, Setting};
use y_view::folder::{Entry, Sort};
use y_view::lister::Lister;
use y_view::walk::Step;

use super::window::{App, TITLE, WM_DECODED, WM_LISTED};

impl App {
    pub(super) fn open(&mut self, hwnd: HWND, file: &Path) {
        self.warnings.clear();
        let file = std::path::absolute(file).unwrap_or_else(|_| file.into());
        // A folder is browsed; a file is shown.
        self.gallery.browsing = file.is_dir();
        if self.gallery.browsing {
            self.walk.open_dir(file);
        } else {
            self.walk.open(file);
        }
        self.record();
        self.look_afresh();
        self.list_folder(hwnd);
        self.arrive(hwnd);
    }

    /// Follows the folder of the current file, unless it is followed already.
    pub(super) fn list_folder(&mut self, hwnd: HWND) {
        let Some(dir) = self.walk.dir() else {
            self.lister = None;
            return;
        };
        if self.lister.as_ref().is_some_and(|l| l.dir() == dir) {
            return;
        }
        let window = hwnd.0 as isize;
        self.lister = Lister::start(dir, self.config.show, move |dir, entries| {
            // Undelivered, it is dropped: the window is gone.
            let listing = (dir, entries);
            let _ = window::post_box(HWND(window as _), WM_LISTED, WPARAM(0), listing);
        });
    }

    pub(super) fn listed(&mut self, hwnd: HWND, (dir, entries): (PathBuf, Vec<Entry>)) {
        // Of a folder that has been left meanwhile.
        if self.walk.dir() != Some(dir.as_path()) {
            return;
        }
        let before = self.walk.current().map(Path::to_path_buf);
        for file in self.walk.list(entries) {
            self.shown.ahead.forget(&file);
            self.forget_thumb(&file);
        }
        if self.walk.current() != before.as_deref() {
            self.look_afresh();
        }
        self.arrive(hwnd);
    }

    pub(super) fn go(&mut self, hwnd: HWND, step: Step) {
        if self.walk.step(step) {
            self.warnings.clear();
            self.look_afresh();
            self.arrive(hwnd);
        }
    }

    pub(super) fn resort(&mut self, hwnd: HWND, sort: Sort) {
        self.walk.resort(sort);
        self.config.sort = sort;
        let order = if sort.descending {
            "descending"
        } else {
            "ascending"
        };
        self.warnings.clear();
        self.save(hwnd, "folder", "sort", sort.key.name());
        self.save(hwnd, "folder", "order", order);
        self.arrive(hwnd);
    }

    pub(super) fn set_read_ahead(&mut self, hwnd: HWND, ahead: ReadAhead) {
        self.config.ahead = ahead;
        self.remember(hwnd, "folder", "ahead", ahead.name());
    }

    pub(super) fn set_depth(&mut self, hwnd: HWND, depth: Depth) {
        self.config.depth = depth;
        self.remember(hwnd, "picture", "bits", &depth.bits().to_string());
    }

    /// Writes a memory setting and applies it at once.
    pub(super) fn remember(&mut self, hwnd: HWND, element: &str, name: &str, value: &str) {
        self.warnings.clear();
        self.save(hwnd, element, name, value);
        self.request(hwnd);
        window::invalidate(hwnd, None);
    }

    /// Writes a choice made in the window.
    pub(super) fn save(&mut self, hwnd: HWND, element: &str, name: &str, value: &str) {
        if let Err(error) = config::save(element, name, value) {
            self.warnings.push(format!("Settings not written: {error}"));
            window::invalidate(hwnd, None);
        }
    }

    /// The current file has changed, or what surrounds it.
    pub(super) fn arrive(&mut self, hwnd: HWND) {
        let title = match self.walk.current().and_then(Path::file_name) {
            Some(name) => format!("{} \u{2014} {TITLE}", name.to_string_lossy()),
            None => TITLE.to_string(),
        };
        window::set_text(hwnd, &title);
        self.follow(hwnd);
        self.request(hwnd);
    }

    /// Asks for what is to be seen at the window's present size; what is
    /// there already is not decoded again.
    pub(super) fn request(&mut self, hwnd: HWND) {
        self.sync_tabs(hwnd);
        // Before the thumbnails: it takes its width from the grid.
        self.sync_panes(hwnd);
        self.request_thumbs(hwnd);
        // Browsing, no picture is held.
        if self.gallery.browsing {
            let none = Vec::new();
            self.shown.want(hwnd, WM_DECODED, none);
            window::invalidate(hwnd, None);
            return;
        }
        let fitted = self.setting(hwnd);
        // Minimized: there is nothing to fit it to.
        if fitted.room.0 == 0 || fitted.room.1 == 0 {
            return;
        }
        let current = Setting {
            turn: self.turn,
            part: self.plan(fitted.room),
            ..fitted
        };
        self.want(hwnd, current, fitted);
        // A picture read ahead is on screen at once, and only now is its
        // size known: a zoom kept for it asks for its part.
        let part = self.plan(fitted.room);
        if part != current.part {
            self.want(hwnd, Setting { part, ..current }, fitted);
        }
        window::invalidate(hwnd, None);
    }

    /// The copy of the whole picture kept under a zoomed one, if asked for.
    pub(super) fn under(&self, fitted: Setting) -> Option<Setting> {
        let room = self.config.underlay.room(fitted.room)?;
        Some(Setting {
            room,
            turn: self.turn,
            ..fitted
        })
    }

    pub(super) fn set_underlay(&mut self, hwnd: HWND, underlay: Underlay) {
        self.config.underlay = underlay;
        self.remember(hwnd, "picture", "underlay", underlay.name());
    }

    /// The current file as `current` says, the neighbours `fitted`.
    fn want(&mut self, hwnd: HWND, current: Setting, fitted: Setting) {
        let neighbours = self.walk.neighbours().into_iter();
        let ahead = neighbours.take(self.config.ahead.count());
        let under = current.part.and_then(|_| self.under(fitted));
        let file = self.walk.picture().map(Path::to_path_buf);
        let wanted = file
            .iter()
            .flat_map(|file| {
                let under = under.map(|under| (file.clone(), under));
                std::iter::once((file.clone(), current)).chain(under)
            })
            .chain(ahead.map(|file| (file, fitted)))
            .collect();
        self.shown.want(hwnd, WM_DECODED, wanted);
    }
}
