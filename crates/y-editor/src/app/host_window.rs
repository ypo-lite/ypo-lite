//! The window's side of [`crate::host`]: calling the application around the
//! editor, doing what it asks, where its panel is, and showing the child
//! windows of its tabs.

use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{IsChild, WM_CLOSE};
use y_textedit::Area;

use super::focus::Focus;
use super::{App, Document};
use crate::commands::Command;
use crate::host::{Ask, Cx, Host, HostTab, Side};

/// The tab of the host's that is shown, and where its windows were put.
pub(super) struct ShownTab {
    id: usize,
    tab: Rc<dyn HostTab>,
    area: Area,
}

/// The pixels a panel `wanted` wide takes of a window `width` pixels wide:
/// half of it at most.
fn panel_pixels(wanted: f32, scale: f32, width: i32) -> i32 {
    ((wanted * scale).round() as i32).clamp(0, width / 2)
}

/// Where a panel is, across a window `width` pixels wide, and what is left to
/// the rest: each from its first pixel to the one after its last.
pub(super) fn split(wanted: f32, side: Side, scale: f32, width: i32) -> ((i32, i32), (i32, i32)) {
    let panel = panel_pixels(wanted, scale, width);
    match side {
        Side::Left => ((0, panel), (panel, width)),
        Side::Right => ((width - panel, width), (0, width - panel)),
    }
}

impl App {
    /// Calls the host, then does what it asked.
    pub(super) fn with_host<R>(
        &mut self,
        hwnd: HWND,
        call: impl FnOnce(&mut dyn Host, &mut Cx) -> R,
    ) -> R {
        let has_keys = self.focus == Focus::HostPanel;
        let mut cx = Cx::new(hwnd, &self.frame, &mut self.host.room, has_keys);
        let result = call(self.host.app.as_mut(), &mut cx);
        let asks = cx.into_asks();
        self.answer(hwnd, asks);
        result
    }

    /// Calls the active tab if it is one of the host's, then does what it
    /// asked. `None` if it is not.
    pub(super) fn with_host_tab<R>(
        &mut self,
        hwnd: HWND,
        call: impl FnOnce(&dyn HostTab, &mut Cx) -> R,
    ) -> Option<R> {
        let tab = self.documents.get(self.active)?.host_tab()?.clone();
        Some(self.call_tab(hwnd, &tab, call))
    }

    fn call_tab<R>(
        &mut self,
        hwnd: HWND,
        tab: &Rc<dyn HostTab>,
        call: impl FnOnce(&dyn HostTab, &mut Cx) -> R,
    ) -> R {
        let has_keys = self.focus == Focus::HostPanel;
        let mut cx = Cx::new(hwnd, &self.frame, &mut self.host.room, has_keys);
        let result = call(tab.as_ref(), &mut cx);
        let asks = cx.into_asks();
        self.answer(hwnd, asks);
        result
    }

    /// Tells the tabs of the host's which of them is shown, and where, and
    /// moves the keyboard with it. Called when the tabs or the active one
    /// change, and before painting: every change of the room is painted.
    pub(super) fn sync_host_tab(&mut self, hwnd: HWND) {
        let area = self.area(hwnd);
        let now = self.documents.get(self.active).and_then(|document| {
            let tab = document.host_tab()?.clone();
            Some(ShownTab {
                id: document.id,
                tab,
                area,
            })
        });
        let was = self.shown_tab.take();
        let (was_id, now_id) = (was.as_ref().map(|s| s.id), now.as_ref().map(|s| s.id));
        let changed = was_id != now_id;
        if !changed && was.as_ref().map(|s| s.area) == now.as_ref().map(|s| s.area) {
            self.shown_tab = was;
            return;
        }
        let tab = now.as_ref().map(|s| s.tab.clone());
        // Kept before the calls: what they send comes back here.
        self.shown_tab = now;
        if let Some(was) = was.filter(|_| changed) {
            self.call_tab(hwnd, &was.tab, |tab, cx| tab.hidden(cx));
        }
        if let Some(tab) = &tab {
            self.call_tab(hwnd, tab, |tab, cx| tab.shown(cx, area));
        }
        if !changed {
            return;
        }
        // SAFETY: plain queries and moves of the keyboard among our windows.
        unsafe {
            let holder = GetFocus();
            if holder == hwnd {
                if let Some(tab) = tab.as_ref().filter(|_| self.focus == Focus::Document) {
                    self.call_tab(hwnd, tab, |tab, cx| tab.focus(cx));
                }
            } else if IsChild(hwnd, holder).as_bool() {
                // Then `WM_SETFOCUS` gives it to the tab now shown.
                let _ = SetFocus(Some(hwnd));
            }
        }
    }

    /// The window has the keyboard: the tab shown may want it in a child.
    pub(super) fn focus_host_tab(&mut self, hwnd: HWND) {
        if self.shown_tab.is_some() && self.focus == Focus::Document {
            self.with_host_tab(hwnd, |tab, cx| tab.focus(cx));
        }
    }

    /// A `WM_NOTIFY` of a child window of one of the host's tabs.
    pub(super) fn notify_host_tabs(&mut self, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
        let tabs: Vec<Rc<dyn HostTab>> = self
            .documents
            .iter()
            .filter_map(|d| d.host_tab().cloned())
            .collect();
        tabs.iter().find_map(|tab| {
            self.call_tab(hwnd, tab, |tab, cx| tab.notify(cx, lparam.0))
                .map(LRESULT)
        })
    }

    /// A menu asked for on a child window. `false` if it was not on one, or
    /// no tab of the host's is shown.
    pub(super) fn child_menu(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> bool {
        if wparam.0 == hwnd.0 as usize {
            return false;
        }
        self.with_host_tab(hwnd, |tab, cx| tab.context_menu(cx, wparam.0, lparam.0))
            .is_some()
    }

    /// The active tab is one of the host's.
    pub(super) fn on_host_tab(&self) -> bool {
        self.documents
            .get(self.active)
            .and_then(Document::host_tab)
            .is_some()
    }

    fn answer(&mut self, hwnd: HWND, asks: Vec<Ask>) {
        for ask in asks {
            match ask {
                Ask::OpenFile(path) => self.show_file(hwnd, &path),
                Ask::OpenTab {
                    title,
                    path,
                    tab,
                    fixed,
                } => self.open_host_tab(hwnd, (title, path), tab, fixed),
                Ask::CloseIfIdle => self.close_if_idle(hwnd),
                Ask::ChooseFile { opener } => self.open_file_card(hwnd, opener),
                Ask::Files { root, files } => self.fill_file_card(&root, files),
                Ask::ShowFixedTab => self.show_fixed_tab(hwnd),
                Ask::Preview(path) => self.preview_file(hwnd, &path),
                Ask::ShowMatch { path, place, open } => {
                    self.show_match_of(hwnd, &path, place, open);
                }
                Ask::TitleFixedTab { title, path } => {
                    self.title_fixed_tab(hwnd, title, path);
                }
                Ask::Notice(text) => self.notice = Some(text),
                Ask::FocusPanel => self.focus = Focus::HostPanel,
                Ask::FocusText => {
                    self.leave_focus(Focus::HostPanel);
                }
            }
            y_core::window::invalidate(hwnd, None);
        }
    }

    /// Closes the window if nothing in it is the user's.
    fn close_if_idle(&self, hwnd: HWND) {
        let idle = self.documents.iter().all(|document| {
            document
                .view()
                .is_none_or(|view| view.path().is_none() && view.is_empty() && !view.is_modified())
        });
        if idle {
            y_core::window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// The window is going: the host writes what is its own.
    pub(super) fn close_host(&mut self) {
        let state = crate::session::workspace::get().map(|ours| ours.state.clone());
        self.host.app.closing(state.as_deref());
    }

    /// Runs the host's command `place`, if it can be.
    pub(super) fn run_host_command(&mut self, hwnd: HWND, place: u16) {
        self.with_host(hwnd, |host, cx| {
            if host.can_run(place) {
                host.run(cx, place);
            }
        });
    }

    /// The places of the host's commands that cannot be run now.
    pub(super) fn host_commands_off(&self) -> Vec<u16> {
        crate::commands::all()
            .filter_map(|command| match command {
                Command::Host(place) if !self.host.app.can_run(place) => Some(place),
                _ => None,
            })
            .collect()
    }

    /// Whether (`x`, `y`) of the window is on the host's panel.
    pub(super) fn over_host_panel(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        let (from, to) = self.panel_span(y_core::window::client_size(hwnd).0);
        x >= from && x < to && y >= self.frame.strip_height() && y < self.status_top(hwnd)
    }
}

#[cfg(test)]
mod tests {
    use super::{Side, split};

    #[test]
    fn the_panel_is_scaled_and_leaves_half_the_window() {
        assert_eq!(split(0.0, Side::Left, 1.5, 800), ((0, 0), (0, 800)));
        assert_eq!(split(200.0, Side::Left, 1.5, 800), ((0, 300), (300, 800)));
        assert_eq!(split(200.0, Side::Left, 1.5, 400), ((0, 200), (200, 400)));
    }

    #[test]
    fn a_panel_at_the_right_leaves_the_left_to_the_rest() {
        assert_eq!(split(200.0, Side::Right, 1.5, 800), ((500, 800), (0, 500)));
        assert_eq!(split(0.0, Side::Right, 1.5, 800), ((800, 800), (0, 800)));
    }
}
