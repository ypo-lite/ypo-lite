//! The tab's display (`docs/design/display-plan.md`): the status bar's View
//! button, the view menu it opens, and what a choice there changes in the tab
//! and the list.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{ClientToScreen, InvalidateRect};
use y_core::window::client_size;

use crate::ui::navbar::NavBar;
use crate::ui::statusbar::StatusBar;
use crate::ui::viewmenu::{self, Shown};

use super::App;

impl App {
    /// The status bar's rectangle, as `paint` places it.
    fn status_area(&self, hwnd: HWND) -> RECT {
        let (width, height) = client_size(hwnd);
        let scale = self.frame.scale();
        let bar_bottom = self.frame.strip_height() + NavBar::height(scale);
        RECT {
            left: 0,
            top: (height - StatusBar::height(scale)).max(bar_bottom),
            right: width,
            bottom: height,
        }
    }

    fn repaint_status(&self, hwnd: HWND) {
        let area = self.status_area(hwnd);
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), Some(&area), false) };
    }

    /// Whether the client point (`x`, `y`) is on the View button.
    fn on_view_button(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        let area = self.status_area(hwnd);
        y >= area.top && y < area.bottom && self.status.on_button(x)
    }

    /// The View button's area and tip when (`x`, `y`) is on it.
    pub(super) fn view_button_tip(&self, hwnd: HWND, x: i32, y: i32) -> Option<(RECT, String)> {
        if !self.on_view_button(hwnd, x, y) || self.view.is_none() {
            return None;
        }
        let (left, right) = self.status.button_span();
        let area = RECT {
            left,
            right,
            ..self.status_area(hwnd)
        };
        let tab = self.tabs.active();
        Some((area, viewmenu::button_tip(tab.display(), tab.sort())))
    }

    /// The pointer moved, or left (`None`): the button's hover follows it.
    pub(super) fn view_button_hover(&mut self, hwnd: HWND, at: Option<(i32, i32)>) {
        let over = at.is_some_and(|(x, y)| self.on_view_button(hwnd, x, y));
        if self.status.set_hover(over) {
            self.repaint_status(hwnd);
        }
    }

    /// A press at (`x`, `y`): whether it was on the View button (which opens
    /// the menu, or closes it if it was open).
    pub(super) fn view_button_down(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        if !self.on_view_button(hwnd, x, y) {
            return false;
        }
        // The press took the focus from the open menu, which closed: that
        // is all the click asked for.
        if !viewmenu::just_closed(hwnd) {
            self.open_view_menu(hwnd, false);
        }
        true
    }

    /// What the menu shows for the tab now.
    fn view_shown(&self) -> Option<Shown> {
        let view = self.view.as_ref()?;
        let tab = self.tabs.active();
        Some(Shown {
            display: tab.display(),
            sort: tab.sort(),
            hidden_shown: !view.hides_hidden(),
            git_shown: self.git_switch(),
            git: view.can_sort_by_git(),
            displays: view.has_displays(),
        })
    }

    /// Opens the view menu over the View button. `keyboard`: by its key, so
    /// the focus shows.
    pub(super) fn open_view_menu(&mut self, hwnd: HWND, keyboard: bool) {
        let Some(shown) = self.view_shown() else {
            return;
        };
        let area = self.status_area(hwnd);
        let (_, right) = self.status.button_span();
        let mut corner = POINT {
            x: right,
            y: area.top,
        };
        // SAFETY: converts for our own window.
        let _ = unsafe { ClientToScreen(hwnd, &mut corner) };
        viewmenu::show(hwnd, corner, shown, self.frame.palette(), keyboard);
        if self.status.set_open(true) {
            self.repaint_status(hwnd);
        }
    }

    pub(super) fn on_view_menu_closed(&mut self, hwnd: HWND) {
        if self.status.set_open(false) {
            self.repaint_status(hwnd);
        }
    }

    /// A choice in the view menu: the tab takes what differs.
    pub(super) fn on_view_chosen(&mut self, hwnd: HWND, chosen: Shown) {
        let Some(before) = self.view_shown() else {
            return;
        };
        if chosen.display != before.display {
            self.tabs.active_mut().set_display(chosen.display);
            self.sync_display(hwnd);
            self.session_changed(hwnd);
        }
        if chosen.sort != before.sort {
            let (key, descending) = chosen.sort;
            self.tabs.active_mut().set_sort(key, descending);
            if let Some(view) = &mut self.view {
                view.set_sort(chosen.sort);
            }
            self.session_changed(hwnd);
        }
        if chosen.hidden_shown != before.hidden_shown
            && let Some(view) = &mut self.view
        {
            view.toggle_hidden();
            self.update_status(hwnd);
        }
        // As `Ctrl+G`: an untrusted repository is asked about first.
        if chosen.git_shown != before.git_shown {
            self.git_toggle(hwnd);
        }
    }

    /// `Ctrl` + wheel or `Ctrl` `+` / `-` in the list: the tab's pictures one
    /// size larger or smaller, within its layout. The wheel never changes the
    /// layout.
    pub(super) fn zoom(&mut self, hwnd: HWND, up: bool) {
        if !self.view.as_ref().is_some_and(|v| v.has_displays()) {
            return;
        }
        let mut display = self.tabs.active().display();
        display.step_size(up);
        if display != self.tabs.active().display() {
            self.tabs.active_mut().set_display(display);
            self.sync_display(hwnd);
            self.session_changed(hwnd);
        }
    }

    /// The list and the View button show the tab's display.
    pub(super) fn sync_display(&mut self, hwnd: HWND) {
        let display = self.tabs.active().display();
        if let Some(view) = &mut self.view {
            view.set_display(display);
        }
        let (picture, word) = viewmenu::button_face(display.layout);
        if self.status.set_button(picture, word) {
            self.repaint_status(hwnd);
        }
    }
}
