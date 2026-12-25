//! Going from picture to picture: opening a file, the folder around it, and
//! asking the decoder for what is to be seen.

use std::path::Path;

use windows::Win32::Foundation::HWND;
use y_core::window;
use y_view::config::{self, Config, ReadAhead, Underlay};
use y_view::decode::{Depth, Setting};
use y_view::folder::Sort;
use y_view::pages::Page;
use y_view::walk::Step;

use super::messages::WM_DECODED;
use super::window::{App, TITLE};

impl App {
    pub(super) fn open_file(&mut self, hwnd: HWND, file: &Path) {
        self.open(hwnd, file, false);
    }

    /// Browses `dir`.
    pub(super) fn open_dir(&mut self, hwnd: HWND, dir: &Path) {
        self.open(hwnd, dir, true);
    }

    /// The disk is not asked what `file` is: whoever calls knows, or has had
    /// it asked (`probe`).
    fn open(&mut self, hwnd: HWND, file: &Path, folder: bool) {
        self.probe.overtake();
        self.warnings.clear();
        let file = std::path::absolute(file).unwrap_or_else(|_| file.into());
        if self.one_browser() {
            if folder {
                if !self.tab.on_browser() {
                    self.show_browser(hwnd, None);
                }
            } else if self.tab.browsing {
                self.show_picture(hwnd, file);
                return;
            }
        }
        // An unsaved picture's tab is not given anything else.
        if self.tab.walk.unsaved().is_some() {
            self.add_tab(hwnd, Page::default(), true);
        }
        // A folder is browsed; a file is shown.
        self.tab.browsing = folder;
        if self.tab.browsing {
            self.tab.walk.open_dir(file);
        } else {
            self.tab.walk.open(file);
        }
        self.record();
        self.look_afresh();
        self.list_folder(hwnd);
        self.arrive(hwnd);
    }

    pub(super) fn go(&mut self, hwnd: HWND, step: Step) {
        if self.tab.walk.step(step) {
            self.warnings.clear();
            self.look_afresh();
            self.arrive(hwnd);
        }
    }

    pub(super) fn resort(&mut self, hwnd: HWND, sort: Sort) {
        self.tab.walk.resort(sort);
        self.warnings.clear();
        self.keep(hwnd, |config| config.sort = sort);
        self.arrive(hwnd);
    }

    pub(super) fn set_read_ahead(&mut self, hwnd: HWND, ahead: ReadAhead) {
        self.remember(hwnd, |config| config.ahead = ahead);
    }

    pub(super) fn set_depth(&mut self, hwnd: HWND, depth: Depth) {
        self.remember(hwnd, |config| config.depth = depth);
    }

    /// Writes a setting and applies it at once.
    pub(super) fn remember(&mut self, hwnd: HWND, change: impl FnOnce(&mut Config)) {
        self.warnings.clear();
        self.keep(hwnd, change);
        self.request(hwnd);
        window::invalidate(hwnd, None);
    }

    /// Changes the settings as a choice made in the window says, and writes
    /// that to the file.
    pub(super) fn keep(&mut self, hwnd: HWND, change: impl FnOnce(&mut Config)) {
        let before = self.config.clone();
        change(&mut self.config);
        if let Err(error) = config::save(&before, &self.config) {
            self.warnings.push(format!("Settings not written: {error}"));
            window::invalidate(hwnd, None);
        }
    }

    /// The current file has changed, or what surrounds it. **Whatever changes
    /// the page of the tab shown ends here**: [`App::request`] does not tell
    /// the strip or the session.
    pub(super) fn arrive(&mut self, hwnd: HWND) {
        let title = match self.tab.walk.name() {
            name if name.is_empty() => TITLE.to_string(),
            name => format!("{name} \u{2014} {TITLE}"),
        };
        window::set_text(hwnd, &title);
        // First: the panes are laid out under the strip.
        self.sync_tabs(hwnd);
        self.follow(hwnd);
        self.request(hwnd);
    }

    /// Asks for what is to be seen at the window's present size; what is
    /// there already is not decoded again. Called on each step of a drag or a
    /// zoom: nothing of the tabs is read here.
    pub(super) fn request(&mut self, hwnd: HWND) {
        // Before the thumbnails: it takes its width from the grid.
        self.sync_panes(hwnd);
        self.request_thumbs(hwnd);
        // Browsing, no picture is held.
        if self.tab.browsing {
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
            turn: self.tab.turn,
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
            turn: self.tab.turn,
            ..fitted
        })
    }

    pub(super) fn set_underlay(&mut self, hwnd: HWND, underlay: Underlay) {
        self.remember(hwnd, |config| config.underlay = underlay);
    }

    /// The current file as `current` says, the neighbours `fitted`.
    fn want(&mut self, hwnd: HWND, current: Setting, fitted: Setting) {
        let neighbours = self.tab.walk.neighbours().into_iter();
        let ahead = neighbours.take(self.config.ahead.count());
        let under = current.part.and_then(|_| self.under(fitted));
        let file = self.tab.walk.picture().map(Path::to_path_buf);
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
