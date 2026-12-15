//! The tab's display (`docs/design/display-views.md`): the status bar's View
//! button, the view menu it opens, and what a choice there changes in the tab
//! and the list.

use windows::Win32::Foundation::{HWND, POINT, RECT};
use y_core::window::{self, client_size};

use crate::ui::navbar::NavBar;
use crate::ui::statusbar::StatusBar;
use crate::ui::viewmenu::{self, Shown};

use super::App;
use super::pane::Side;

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
        window::invalidate(hwnd, Some(&area));
    }

    /// Whether the client point (`x`, `y`) is on the View button.
    fn on_view_button(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        let area = self.status_area(hwnd);
        y >= area.top && y < area.bottom && self.status.on_button(x)
    }

    /// The View button's area and tip when (`x`, `y`) is on it.
    pub(super) fn view_button_tip(&self, hwnd: HWND, x: i32, y: i32) -> Option<(RECT, String)> {
        let side = self.focus_side();
        if !self.on_view_button(hwnd, x, y) || self.view_of(side).is_none() {
            return None;
        }
        let (left, right) = self.status.button_span();
        let area = RECT {
            left,
            right,
            ..self.status_area(hwnd)
        };
        let tab = self.tab_of(side)?;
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

    /// What the menu shows for the focus pane's tab now.
    fn view_shown(&self) -> Option<Shown> {
        let side = self.focus_side();
        let view = self.view_of(side)?;
        let tab = self.tab_of(side)?;
        Some(Shown {
            display: tab.display(),
            sort: tab.sort(),
            hidden_shown: !view.hides_hidden(),
            folders_first: tab.folders_first(),
            git_shown: self.git_switch(self.focus_side()),
            git: view.can_sort_by_git(),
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
        let corner = window::to_screen(
            hwnd,
            POINT {
                x: right,
                y: area.top,
            },
        );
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

    /// A choice in the view menu: the focus pane's tab takes what differs.
    pub(super) fn on_view_chosen(&mut self, hwnd: HWND, chosen: Shown) {
        let Some(before) = self.view_shown() else {
            return;
        };
        let side = self.focus_side();
        if chosen.display != before.display
            && let Some(tab) = self.tab_of_mut(side)
        {
            tab.set_display(chosen.display);
            self.sync_display(hwnd);
            self.session_changed(hwnd);
        }
        if chosen.sort != before.sort
            && let Some(tab) = self.tab_of_mut(side)
        {
            let (key, descending) = chosen.sort;
            tab.set_sort(key, descending);
            if let Some(view) = self.view_of_mut(side) {
                view.set_sort(chosen.sort);
            }
            self.session_changed(hwnd);
        }
        if chosen.folders_first != before.folders_first
            && let Some(tab) = self.tab_of_mut(side)
        {
            tab.set_folders_first(chosen.folders_first);
            if let Some(view) = self.view_of_mut(side) {
                view.set_folders_first(chosen.folders_first);
            }
            self.session_changed(hwnd);
        }
        if chosen.hidden_shown != before.hidden_shown
            && let Some(view) = self.view_of_mut(side)
        {
            view.toggle_hidden();
            self.update_status(hwnd);
        }
        // As `Ctrl+G`: an untrusted repository is asked about first.
        if chosen.git_shown != before.git_shown {
            self.git_toggle(hwnd, self.focus_side());
        }
    }

    /// `Ctrl` + wheel or `Ctrl` `+` / `-` in the list: the tab's pictures one
    /// size larger or smaller, within its layout. The wheel never changes the
    /// layout.
    pub(super) fn zoom(&mut self, hwnd: HWND, side: Side, up: bool) {
        if self.view_of(side).is_none() {
            return;
        }
        let Some(tab) = self.tab_of_mut(side) else {
            return;
        };
        let mut display = tab.display();
        display.step_size(up);
        if display != tab.display() {
            tab.set_display(display);
            self.sync_display(hwnd);
            self.session_changed(hwnd);
        }
    }

    /// Each list shows its tab's display; the View button, the focus pane's.
    pub(super) fn sync_display(&mut self, hwnd: HWND) {
        for side in [Side::Main, Side::Second] {
            let display = self.tab_of(side).map(|tab| tab.display());
            if let (Some(display), Some(view)) = (display, self.view_of_mut(side)) {
                view.set_display(display);
            }
        }
        let Some(display) = self.tab_of(self.focus_side()).map(|tab| tab.display()) else {
            return;
        };
        let (picture, word) = viewmenu::button_face(display.layout);
        if self.status.set_button(picture, word) {
            self.repaint_status(hwnd);
        }
    }
}
