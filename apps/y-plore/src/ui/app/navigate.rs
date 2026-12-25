//! Navigation: showing the tab's folder (or the start page), going to a
//! folder, back, forward and up, the bar's events, and what happens when
//! a folder has been read (or could not be).

use super::*;
use crate::ui::settings_app::Screen;

impl App {
    /// Reads the tab's folder again (or for the first time) and says so.
    pub(super) fn show(&mut self, hwnd: HWND) {
        self.show_folder(hwnd, false);
    }

    /// [`App::show`]. `changed`: because the folder changed on disk.
    pub(super) fn show_folder(&mut self, hwnd: HWND, changed: bool) {
        if self.on_start() {
            self.show_start(hwnd);
            return;
        }
        self.hide_start();
        self.sync_display(hwnd);
        let Some(view) = &mut self.main.view else {
            return;
        };
        view.set_folders_first(self.tabs.active().folders_first());
        view.show(self.tabs.active().location(), self.tabs.active().sort());
        // The same folder read again keeps its watcher.
        let location = self.tabs.active().location().to_string();
        self.main.watch(&location);
        self.sync_strip(hwnd);
        self.sync_bar();
        self.sync_filter_box();
        // A watched repository sees the change itself, and paces its reads: a
        // build writing here must not start one each time.
        if !(changed && self.git.watching(Side::Main)) {
            self.git_look(hwnd, Side::Main);
        }
        self.update_status(hwnd);
        // While it reads, the status line counts the seconds.
        window::set_timer(hwnd, LOADING_TIMER, 500);
    }

    /// A navigation by the user starts: remember where we were (once, until
    /// a folder is read without error) and drop the last notice.
    pub(super) fn begin_navigation(&mut self, before: Tab) {
        if self.settled.is_none() {
            self.settled = Some(before);
        }
        self.notice = None;
    }

    /// The listing ended or went on. If a folder could not be read, and we
    /// got there by navigating, go back to where we were and say why: an empty
    /// list in a place you cannot open is a trap, and the history should not
    /// keep it.
    pub(super) fn after_listing(&mut self, hwnd: HWND) {
        // The first rows reaching the list, measured from the start of `main`.
        if let (Some(stats), Some(view)) = (&self.stats, &self.main.view)
            && !self.first_rows_logged
            && view.rows() > 0
        {
            self.first_rows_logged = true;
            stats.log(format!(
                "startup: first rows in the list {:.1} ms after main began",
                stats.since_start().as_secs_f64() * 1000.0
            ));
        }
        let Some(view) = &self.main.view else { return };
        if self.on_start() {
            // The folder left for the page ended reading: nothing to say.
            return;
        }
        if view.is_loading() {
            self.update_status(hwnd);
            return;
        }
        if let Some(stats) = &self.stats
            && let Some(report) = self.main.view.as_mut().and_then(|v| v.take_report())
        {
            stats.log(listing_line(&report));
            stats.log(stats.memory_line("after listing"));
            stats.log(sidebar::tree_cache_text());
        }
        let Some(view) = &self.main.view else { return };
        window::kill_timer(hwnd, LOADING_TIMER);
        match view.failure().map(str::to_string) {
            Some(error) => {
                // Not a recent folder any more (D6: dropped when it fails).
                let failed = self.tabs.active().location().to_string();
                toplevel::unreachable(&failed);
                if let Some(previous) = self.settled.take() {
                    *self.tabs.active_mut() = previous;
                    self.notice = Some(format!("Cannot open {failed}: {error}"));
                    self.show(hwnd);
                    return;
                }
            }
            None => {
                self.settled = None;
                // A folder shown (not the same one read again): the latest
                // recent folder.
                let location = self.tabs.active().location();
                if !self.last_shown.eq_ignore_ascii_case(location) {
                    self.last_shown = location.to_string();
                    toplevel::visited(location);
                }
            }
        }
        if let Some(view) = &mut self.main.view {
            view.apply_pending();
        }
        self.update_status(hwnd);
        // The selection and the place in the list are put back now.
        self.session_changed(hwnd);
    }

    /// The tab is on the start page: it takes the list's place, with what
    /// the places and the recent folders are now. Nothing is listed, watched
    /// or asked of git.
    pub(super) fn show_start(&mut self, hwnd: HWND) {
        // Nothing to come back to if the page "failed": it cannot.
        self.settled = None;
        if self.main.start.is_none() {
            match StartPage::create(hwnd, self.frame.scale(), self.frame.palette(), false) {
                Ok(start) => self.main.start = Some(start),
                Err(error) => {
                    self.notice = Some(format!("The start page failed: {}", error.message()));
                    self.update_status(hwnd);
                    return;
                }
            }
            self.layout(hwnd);
        }
        sidebar::refresh_if_stale(hwnd);
        let list_had_focus = self.main.view.as_ref().is_some_and(|v| {
            // SAFETY: a plain query.
            (unsafe { GetFocus() }) == v.hwnd()
        });
        if let Some(start) = &self.main.start {
            if !start.is_shown() {
                start.reset();
            }
            start.set_groups(y_plore::startpage::current_groups(
                &crate::ui::toplevel::recent(),
            ));
            start.show(true);
            if list_had_focus {
                window::focus(start.hwnd());
            }
        }
        if let Some(view) = &self.main.view {
            window::show(view.hwnd(), SW_HIDE);
        }
        window::kill_timer(hwnd, LOADING_TIMER);
        self.sync_strip(hwnd);
        self.sync_bar();
        self.sync_filter_box();
        self.git_look(hwnd, Side::Main);
        self.update_status(hwnd);
    }

    /// The tab shows a folder: the list is back in its place.
    pub(super) fn hide_start(&mut self) {
        let Some(start) = self.main.start.as_ref().filter(|s| s.is_shown()) else {
            return;
        };
        // SAFETY: a plain query.
        let page_had_focus = unsafe { GetFocus() } == start.hwnd();
        start.show(false);
        if let Some(view) = &self.main.view {
            window::show(view.hwnd(), SW_SHOWNA);
            if page_had_focus {
                window::focus(view.hwnd());
            }
        }
    }

    /// The pane the address bar, the buttons and the sidebar act on:
    /// the focus pane if `<second-pane address-bar>` says so and there are
    /// two panes, else the main one.
    pub(super) fn acting_side(&self) -> Side {
        if self.settings.second_pane_address != AddressBar::Main {
            self.focus_side()
        } else {
            Side::Main
        }
    }

    /// The acting pane goes to `path`.
    pub(super) fn navigate(&mut self, hwnd: HWND, path: &str) {
        match self.acting_side() {
            Side::Main => self.navigate_main(hwnd, path),
            Side::Second => self.navigate_second(hwnd, path),
        }
    }

    /// The acting pane goes back or forward.
    pub(super) fn history(&mut self, hwnd: HWND, back: bool) {
        match self.acting_side() {
            Side::Main => self.history_main(hwnd, back),
            Side::Second if back => self.second_moves(hwnd, Tab::go_back),
            Side::Second => self.second_moves(hwnd, Tab::go_forward),
        }
    }

    /// The acting pane goes up.
    pub(super) fn go_up(&mut self, hwnd: HWND) {
        match self.acting_side() {
            Side::Main => self.go_up_main(hwnd),
            Side::Second => self.second_moves(hwnd, Tab::up),
        }
    }

    /// The main pane's tab goes to `path`, for what is about that pane.
    pub(super) fn navigate_main(&mut self, hwnd: HWND, path: &str) {
        let before = self.tabs.active().clone();
        if self.tabs.active_mut().go_to(path) {
            self.begin_navigation(before);
            self.show(hwnd);
        }
    }

    pub(super) fn history_main(&mut self, hwnd: HWND, back: bool) {
        let before = self.tabs.active().clone();
        let moved = if back {
            self.tabs.active_mut().go_back()
        } else {
            self.tabs.active_mut().go_forward()
        };
        if moved {
            self.begin_navigation(before);
            self.show(hwnd);
        }
    }

    pub(super) fn go_up_main(&mut self, hwnd: HWND) {
        let before = self.tabs.active().clone();
        if self.tabs.active_mut().up() {
            self.begin_navigation(before);
            self.show(hwnd);
        }
    }

    pub(super) fn on_nav_event(&mut self, hwnd: HWND, event: NavEvent) {
        match event {
            NavEvent::Sidebar => self.toggle_sidebar(hwnd),
            NavEvent::SecondPane => self.toggle_second(hwnd),
            NavEvent::More((x, y)) => self.more_menu(hwnd, POINT { x, y }),
            NavEvent::Settings => self.open_settings(hwnd, Screen::General, ""),
            NavEvent::Back => self.history(hwnd, true),
            NavEvent::Forward => self.history(hwnd, false),
            NavEvent::Up => self.go_up(hwnd),
            NavEvent::GoTo(path) => {
                // What the go-to box listed on the way, for the tree.
                if let Some(sidebar) = &mut self.sidebar
                    && let Some(navbar) = &mut self.navbar
                {
                    sidebar.go_to_listed(navbar.take_listings());
                }
                self.navigate(hwnd, &path);
            }
            NavEvent::OtherPane => {
                self.focus_pane_keyboard(hwnd, self.focus.other());
                if let Some(navbar) = &mut self.navbar {
                    navbar.open_from_location();
                }
            }
            NavEvent::OpenInTab(path) => self.open_in_tab(hwnd, &path, false),
            NavEvent::Menu(path, (x, y)) => self.crumb_menu(hwnd, path, POINT { x, y }),
        }
    }

    /// `WM_START_OPEN`: a start page's tile opened (in a tab, in the second
    /// pane, or here).
    pub(super) fn on_start_open(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        // SAFETY: posted by the start page for this message, taken once.
        let path = unsafe { take_box::<String>(lparam) };
        if wparam.0 & 1 != 0 {
            self.open_in_tab(hwnd, &path, false);
        } else if wparam.0 & 2 != 0 {
            // The second pane's page: its own tab goes there.
            self.navigate_second(hwnd, &path);
        } else {
            self.navigate(hwnd, &path);
        }
    }

    /// `WM_LISTED`: the main list read more of its folder.
    pub(super) fn on_listed(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        if let Some(view) = &mut self.main.view
            && view.on_listed(wparam, lparam)
        {
            // The tree takes the folders of a listing that ended.
            if let Some(sidebar) = &mut self.sidebar
                && let Some((path, folders)) = view
                    .take_subfolders(self.settings.tree_max_folders, self.settings.tree_hide_dots)
            {
                sidebar.list_read(&path, folders);
            }
            self.after_listing(hwnd);
        }
    }

    /// `WM_COMMAND` from the go-to box.
    pub(super) fn on_go_box_command(&mut self, hwnd: HWND, wparam: WPARAM) {
        let code = u32::from(hiword(wparam.0));
        if code == EN_CHANGE {
            // Read later: this arrives while we set the text too.
            y_core::window::post(hwnd, WM_NAV_CHANGED, WPARAM(0), LPARAM(0));
        } else if code == EN_KILLFOCUS
            && let Some(navbar) = &mut self.navbar
        {
            navbar.close_box(false);
        }
    }

    /// `WM_COMMAND` from the filter box.
    pub(super) fn on_filter_box_command(&mut self, hwnd: HWND, wparam: WPARAM) {
        let code = u32::from(hiword(wparam.0));
        if code == EN_CHANGE {
            // Read later, as the go-to box's: it also fires when we set
            // the text ourselves.
            y_core::window::post(hwnd, WM_FILTER_CHANGED, WPARAM(0), LPARAM(0));
        } else if (code == EN_SETFOCUS || code == EN_KILLFOCUS)
            && let Some(navbar) = &mut self.navbar
        {
            navbar.set_filter_focus(code == EN_SETFOCUS);
        }
    }
}
