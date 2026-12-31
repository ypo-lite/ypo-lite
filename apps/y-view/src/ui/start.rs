//! The start page: y-explorer's page of places, where the pictures go while
//! the tab is on no folder. Made when first shown, so that opening a picture
//! does not read the places.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use y_core::window;
use y_explorer::process_window;
use y_explorer::sidebar;
use y_explorer::startpage::{StartPage, current_groups};
use y_view::pages::Page;

use super::browser::Browser;
use super::paint;
use super::probe::Then;
use super::window::App;

#[derive(Default)]
pub(super) struct Start {
    page: Option<StartPage>,
    shown: bool,
    /// The scale the page was last given.
    scale: f32,
    /// The window is about to be given what it was started for.
    waiting: bool,
}

impl Start {
    pub fn waiting(waiting: bool) -> Start {
        Start {
            waiting,
            ..Start::default()
        }
    }

    pub fn arrived(&mut self) {
        self.waiting = false;
    }
}

impl Browser {
    /// Gives the start page the keys, unless the sidebar has them.
    pub(super) fn focus_start(&self) {
        let side = self.side_has_keys();
        if let Some(page) = self.start.page.as_ref().filter(|_| self.start.shown)
            && !side
        {
            window::focus(page.hwnd());
        }
    }

    /// The places have been read.
    pub(super) fn fill_start(&self) {
        if let Some(page) = self.start.page.as_ref().filter(|_| self.start.shown) {
            page.set_groups(current_groups(&[]));
        }
    }

    pub(super) fn repaint_start(&self) {
        if let Some(page) = self.start.page.as_ref().filter(|_| self.start.shown) {
            page.repaint();
        }
    }
}

impl App {
    /// Whether the tab shown has the start page.
    pub(super) fn start_wanted(&self) -> bool {
        !self.browser.start.waiting && self.tab.walk.is_blank()
    }

    pub(super) fn sync_start(&mut self, hwnd: HWND) {
        if !self.start_wanted() {
            self.hide_start(hwnd);
            return;
        }
        let scale = window::dpi_scale(hwnd);
        if self.browser.start.page.is_none() {
            // What is read for the whole process comes to this window.
            process_window::set_receiver(hwnd);
            let page = StartPage::create(hwnd, scale, self.frame.palette(), false);
            self.browser.start.page = page.ok().inspect(StartPage::hand_back);
            self.browser.start.scale = scale;
        }
        let left = self.side_width(hwnd);
        let top = self.top();
        let (width, height) = window::client_size(hwnd);
        let height = height - top - paint::status_height(hwnd, self.bar());
        let Some(page) = &self.browser.start.page else {
            return;
        };
        if scale != self.browser.start.scale {
            self.browser.start.scale = scale;
            page.set_scale(scale);
        }
        page.place(left, top, width - left, height);
        if !self.browser.start.shown {
            self.browser.start.shown = true;
            page.reset();
            page.set_groups(current_groups(&[]));
            page.show(true);
            // Read again if old: a drive may have come or gone.
            sidebar::refresh_if_stale(hwnd);
            self.browser.focus_start();
        }
    }

    fn hide_start(&mut self, hwnd: HWND) {
        let Some(page) = &self.browser.start.page else {
            return;
        };
        if !std::mem::take(&mut self.browser.start.shown) {
            return;
        }
        // SAFETY: a plain query.
        let focused = unsafe { GetFocus() } == page.hwnd();
        page.show(false);
        if focused {
            window::focus(hwnd);
        }
    }

    pub(super) fn recolour_start(&mut self) {
        if let Some(page) = &self.browser.start.page {
            page.set_colors(self.frame.palette());
        }
    }

    /// Takes the tab shown back to the start page.
    pub(super) fn go_start(&mut self, hwnd: HWND) {
        if self.one_browser() && !self.tab.on_browser() {
            self.show_browser(hwnd, None);
        }
        if self.tab.walk.unsaved().is_some() {
            self.add_tab(hwnd, Page::default(), true);
            return;
        }
        self.tab.clear();
        self.browser.gallery.rewind();
        self.tab.browsing = false;
        self.look_afresh();
        self.shown.ahead.picture = None;
        self.shown.ahead.error = None;
        self.reading.forget();
        self.warnings.clear();
        self.record();
        self.arrive(hwnd);
        window::invalidate(hwnd, None);
    }

    /// A folder of the places: some are not there to be browsed.
    pub(super) fn open_place(&mut self, hwnd: HWND, path: &str) {
        self.ask_disk(hwnd, path.into(), Then::Browse);
    }
}
