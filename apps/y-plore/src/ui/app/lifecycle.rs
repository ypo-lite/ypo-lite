//! The window's own life: created, sized, focused, activated, its DPI,
//! what every window hears (the places, the looks), destroyed; and
//! what another process or window sends it (`WM_COPYDATA`).

use super::*;
use y_explorer::threads;

impl App {
    /// Starts `job` on a worker named `name`. False if Windows refuses the
    /// thread, which the status bar then says.
    pub(super) fn worker(
        &mut self,
        hwnd: HWND,
        name: &str,
        job: impl FnOnce() + Send + 'static,
    ) -> bool {
        let started = threads::spawn(name, job);
        if !started {
            self.notice = Some("Not done: Windows could not start a thread".to_string());
            self.update_status(hwnd);
        }
        started
    }

    /// What is ours follows the DPI the frame is about to take.
    pub(super) fn children_dpi(&mut self, dpi: u32) {
        for pane in std::iter::once(&mut self.main).chain(&mut self.second) {
            if let Some(view) = &mut pane.view {
                view.set_dpi(dpi);
            }
            if let Some(start) = &pane.start {
                start.set_scale(dpi as f32 / 96.0);
            }
        }
        self.git_panel_dpi(dpi);
        if let Some(navbar) = &mut self.navbar {
            navbar.set_dpi(dpi);
        }
    }

    /// `WM_CREATE`: the panes, the bar, the sidebar, the tooltip, the drop
    /// target and the clipboard listener; the tab shown. `-1` if a part
    /// could not be made (the window is not created).
    pub(super) fn on_create(&mut self, hwnd: HWND) -> LRESULT {
        toplevel::opened(hwnd);
        settings_watch::set_receiver(hwnd);
        self.frame.attach(hwnd);
        self.frame.set_close_button(self.settings.close_button);
        self.frame.set_pinned_style(self.settings.pinned);
        self.ux.set_app_mode(AppMode::AllowDark);
        let dpi = self.frame.dpi();
        match ListPane::create(hwnd, dpi, Side::Main) {
            Ok(pane) => self.main = pane,
            Err(_) => return LRESULT(-1),
        }
        // The columns the user hid, the same in every window.
        self.apply_hidden_columns();
        match NavBar::new(hwnd, dpi, self.frame.palette()) {
            Ok(mut navbar) => {
                if let Some(view) = &self.main.view {
                    navbar.set_refocus(view.hwnd());
                }
                self.navbar = Some(navbar);
            }
            Err(_) => return LRESULT(-1),
        }
        sidebar::answers(sidebar::Answers {
            windows: toplevel::windows,
            shelf: toplevel::shelf,
            look_for: toplevel::look_for,
        });
        self.sidebar = Some(Sidebar::new(
            hwnd,
            self.pane,
            self.frame.palette(),
            tree_options(&self.settings),
        ));
        sidebar::refresh_if_stale(hwnd);
        self.tip = TabTip::new(hwnd);
        // The rest of the window (the strip; the list has its own).
        let strip = RoutedTarget::create(hwnd, WM_STRIP_DRAG);
        dragdrop::register(hwnd, &strip);
        self.strip_target = Some(strip);
        // Files cut or copied are marked in the list: told of each
        // change of the clipboard, and read once now.
        // SAFETY: our own window, taken off in WM_DESTROY.
        let _ = unsafe { AddClipboardFormatListener(hwnd) };
        self.on_clipboard(hwnd);
        self.apply_theme(hwnd);
        self.layout(hwnd);
        // A tab come with what it showed (restored, moved to a new
        // window) gets its selection and its place in the list back.
        if let (Some(view), Some(entry)) = (
            &mut self.main.view,
            self.tabs.entries().get(self.tabs.active_index()),
        ) && entry.memory != Default::default()
        {
            view.restore(&entry.memory, true);
        }
        self.show(hwnd);
        // A pair come with the tab (restored, moved to a new window).
        self.show_second(hwnd, true);
        if let Some(stats) = &self.stats {
            stats.log(format!(
                "startup: uxtheme dark-mode exports {}, window created {:.1} ms after main began",
                if self.ux.available() {
                    "found"
                } else {
                    "MISSING"
                },
                stats.since_start().as_secs_f64() * 1000.0
            ));
            stats.log(stats.memory_line("at start"));
            // The memory in the status line stays current.
            window::set_timer(hwnd, STATS_TIMER, 1000);
        }
        LRESULT(0)
    }

    /// `WM_SIZE`: the layout; the session hears of a window maximized or
    /// restored.
    pub(super) fn on_size(&mut self, hwnd: HWND, wparam: WPARAM) {
        self.layout(hwnd);
        // Maximized or restored (a drag ends with WM_EXITSIZEMOVE).
        let maximized = wparam.0 == SIZE_MAXIMIZED as usize;
        if wparam.0 != SIZE_MINIMIZED as usize && maximized != self.maximized {
            self.maximized = maximized;
            self.session_changed(hwnd);
        }
        if wparam.0 != SIZE_MINIMIZED as usize {
            self.git_schedule(hwnd);
        }
    }

    /// `WM_SETFOCUS`: to the sidebar if it has the keyboard, else to the list
    /// (or the start page).
    pub(super) fn on_set_focus(&mut self) {
        // The sidebar has the keyboard: the window keeps the focus.
        if let Some(sidebar) = &mut self.sidebar
            && sidebar.is_active()
        {
            sidebar.set_focused(true);
            return;
        }
        if let Some(list) = self.list_window() {
            window::focus(list);
        }
    }

    /// `WM_KILLFOCUS` (`wparam`: the window taking it).
    pub(super) fn on_kill_focus(&mut self, hwnd: HWND, wparam: WPARAM) {
        self.hide_drive_tip(hwnd);
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.set_focused(false);
            // To one of our controls (the list, the box): the
            // keyboard leaves the sidebar; to another window, it
            // comes back with the focus.
            let to = HWND(wparam.0 as _);
            // SAFETY: a plain query.
            if !to.is_invalid() && unsafe { IsChild(hwnd, to) }.as_bool() {
                sidebar.set_active(false);
            }
        }
    }

    /// `WM_PLACES`: the places read again (or their reading's box to take).
    pub(super) fn on_places(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by `sidebar::refresh` (a box) or by
        // `sidebar::received` (none), taken once.
        unsafe { sidebar::received(hwnd, lparam) };
        if lparam.0 == 0 {
            if let Some(sidebar) = &mut self.sidebar {
                sidebar.places_changed();
            }
            for pane in std::iter::once(&self.main).chain(&self.second) {
                if let Some(start) = pane.shown_start() {
                    start.set_groups(y_plore::startpage::current_groups(
                        &crate::ui::toplevel::recent(),
                    ));
                }
            }
            // What a folder is comes with the places: the tabs too.
            window::invalidate(hwnd, None);
            if let Some(navbar) = &self.navbar {
                navbar.repaint_popup();
            }
        }
    }

    /// `toplevel::WM_LOOKS`: a folder's look, or the hidden columns, changed.
    pub(super) fn on_looks(&mut self, hwnd: HWND) {
        self.git_panel_repaint();
        // A folder's look changed: the tabs, the sidebar and the
        // list show it.
        self.sync_strip(hwnd);
        if let Some(navbar) = &self.navbar {
            navbar.repaint_popup();
        }
        for pane in std::iter::once(&mut self.main).chain(&mut self.second) {
            if let Some(view) = &mut pane.view {
                view.looks_changed();
            }
            if let Some(start) = &pane.start {
                start.repaint();
            }
        }
        // Or a column was hidden or shown, in this window or another.
        self.apply_hidden_columns();
        // The labels may be the same and their drawing not (the
        // catalog changed, a file's icon arrived).
        window::invalidate(hwnd, None);
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.places_changed();
        }
    }

    /// `WM_ACTIVATE`: an activated window is the one the settings and the
    /// places report to.
    pub(super) fn on_activate(&mut self, hwnd: HWND, wparam: WPARAM) {
        if u32::from(loword(wparam.0)) != WA_INACTIVE {
            toplevel::activated(hwnd);
            settings_watch::set_receiver(hwnd);
            sidebar::refresh_if_stale(hwnd);
            if let Some(sidebar) = &mut self.sidebar {
                sidebar.recheck();
            }
            self.git_activated(hwnd);
        }
    }

    /// `WM_CLOSE` while file operations run or wait: the window goes from the
    /// screen but stays, with their thread and the shell's dialogs, and is
    /// closed by [`Self::close_if_done`]. Ending the process would stop a copy
    /// half way.
    pub(super) fn close_later(&mut self, hwnd: HWND) {
        self.closing = true;
        y_core::window::show(hwnd, SW_HIDE);
    }

    /// A job ended: a window closed meanwhile goes once none is left.
    pub(super) fn close_if_done(&mut self, hwnd: HWND) {
        if self.closing && !self.ops.as_ref().is_some_and(FileOps::busy) {
            y_core::window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// y-plore is asked for again while this window waits to close (it was the
    /// only one left): it comes back.
    pub(super) fn keep_open(&mut self, hwnd: HWND) {
        if std::mem::take(&mut self.closing) {
            toplevel::kept();
            y_core::window::show(hwnd, SW_SHOW);
        }
    }

    /// `WM_DESTROY`: the session keeps what the window holds; what was
    /// registered is taken off; the last window ends the process.
    pub(super) fn on_destroy(&mut self, hwnd: HWND) {
        // What it holds last (the last window's is the session's).
        self.session_changed(hwnd);
        for pane in std::iter::once(&self.main).chain(&self.second) {
            if let Some(view) = &pane.view {
                dragdrop::revoke(view.hwnd());
            }
        }
        dragdrop::revoke(hwnd);
        // SAFETY: our own window, put on in WM_CREATE.
        let _ = unsafe { RemoveClipboardFormatListener(hwnd) };
        // A tab still held (the window closed under it) lets go.
        self.frame.cancel_drag(hwnd);
        // The process ends with its last window.
        let last = toplevel::closed(hwnd, !self.carried_away);
        if let Some(next) = toplevel::most_recent() {
            settings_watch::set_receiver(next);
        }
        if last {
            window::quit(0);
        }
    }

    /// `WM_COPYDATA`: a folder from a second start, or tabs from another
    /// window.
    pub(super) fn on_copy_data(&mut self, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
        // A folder from a second start: for the most recently active
        // window, after the sender has its answer.
        // SAFETY: the lParam of the WM_COPYDATA being handled.
        if let Some(folder) = unsafe { instance::received(lparam) } {
            let target = toplevel::most_recent().unwrap_or(hwnd);
            // Taken back by WM_INSTANCE_OPEN; the answer 0 tells the
            // sender it could not go.
            let posted = post_box(target, WM_INSTANCE_OPEN, WPARAM(0), folder);
            return Some(LRESULT(posted.is_ok().into()));
        }
        // SAFETY: the lParam of the WM_COPYDATA being handled.
        let text = unsafe { carry::received(lparam) }?;
        let Some((x, entries)) = tabs_model::decode(&text) else {
            self.frame.set_incoming(hwnd, 0, 0);
            return Some(LRESULT(0));
        };
        self.receive(hwnd, x, entries);
        Some(LRESULT(1))
    }
}
