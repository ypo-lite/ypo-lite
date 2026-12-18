//! The mouse over the window itself (the strip, the bar, the sidebar,
//! the divider, the View button): moves, presses, the wheel, the cursor,
//! back and forward.

use super::*;
use y_plore::model::START;

impl App {
    /// `WM_APPCOMMAND`: the mouse's back and forward buttons (and a keyboard's
    /// browser keys); `None` for another command.
    pub(super) fn on_app_command(&mut self, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
        let command = ((lparam.0 >> 16) & 0x0FFF) as u32;
        let back = if command == APPCOMMAND_BROWSER_BACKWARD.0 {
            true
        } else if command == APPCOMMAND_BROWSER_FORWARD.0 {
            false
        } else {
            return None;
        };
        // The mouse's buttons act on the pane under the pointer; a
        // keyboard's keys, and the mouse anywhere else, on the main one.
        let mouse = (lparam.0 >> 16) & 0xF000 == 0x8000;
        if mouse && self.pane_under_pointer(hwnd) == Some(Side::Second) {
            if back {
                self.second_moves(hwnd, Tab::go_back);
            } else {
                self.second_moves(hwnd, Tab::go_forward);
            }
        } else {
            self.history(hwnd, back);
        }
        Some(LRESULT(1))
    }

    /// `WM_MOUSEMOVE`: the divider or the sidebar being dragged, else the
    /// hover of the strip, the bar and the View button, and the tooltip.
    pub(super) fn on_mouse_move(&mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        if self.divider_move(hwnd, x) {
            return;
        }
        if self.sidebar.as_mut().is_some_and(|s| s.mouse_move(x, y)) {
            // Being resized: the list follows.
            self.layout(hwnd);
            return;
        }
        if self.sidebar.as_ref().is_some_and(Sidebar::is_reordering) {
            return;
        }
        self.update_drive_tip(hwnd);
        self.frame.mouse_move(hwnd, x, y);
        self.take_strip_event(hwnd);
        let button = self.view_button_tip(hwnd, x, y);
        let other_path = self
            .navbar
            .as_mut()
            .and_then(|bar| bar.other_path_tip(x, y));
        if let Some(tip) = &mut self.tip {
            let (area, tab, text) = match (button, other_path, self.frame.hovered_tab()) {
                (Some((area, text)), _, _) => (area, Some(VIEW_BUTTON), text),
                (None, Some((area, text)), _) => (area, Some(OTHER_PATH), text),
                (None, None, Some((tab, tip))) => {
                    (self.frame.tabs_area(hwnd), Some(tab), named_start(&tip))
                }
                (None, None, None) => (self.frame.tabs_area(hwnd), None, String::new()),
            };
            tip.set_area(area);
            tip.hover(tab, &text);
            tip.relay(msg, wparam, lparam);
        }
        if let Some(navbar) = &mut self.navbar {
            navbar.mouse_move(x, y);
        }
        self.view_button_hover(hwnd, Some((x, y)));
    }

    /// `WM_MOUSELEAVE`: nothing is hovered any more.
    pub(super) fn on_mouse_leave(&mut self, hwnd: HWND) {
        self.frame.mouse_leave(hwnd);
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.mouse_leave();
        }
        self.update_drive_tip(hwnd);
        if let Some(navbar) = &mut self.navbar {
            navbar.mouse_leave();
        }
        self.view_button_hover(hwnd, None);
    }

    /// `WM_LBUTTONDOWN`: the strip, the divider, the sidebar or the View
    /// button; `true` if one took it.
    pub(super) fn on_left_down(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> bool {
        let (x, y) = lparam_point(lparam);
        self.hide_drive_tip(hwnd);
        if let Some(tip) = &self.tip {
            tip.relay(msg, wparam, lparam);
        }
        if self.frame.button_down(hwnd, x, y) {
            self.take_strip_event(hwnd);
            return true;
        }
        if self.divider_down(hwnd, x, y) {
            return true;
        }
        if self.sidebar.as_mut().is_some_and(|s| s.button_down(x, y)) {
            if !self.sidebar.as_ref().is_some_and(Sidebar::takes_no_focus) {
                self.focus_sidebar(hwnd);
            }
            return true;
        }
        if self.view_button_down(hwnd, x, y) {
            return true;
        }
        false
    }

    /// `WM_MBUTTONUP`: the sidebar, the bar or a tab.
    pub(super) fn on_middle_up(&mut self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        if let Some(event) = self.sidebar.as_mut().and_then(|s| s.middle_up(x, y)) {
            self.on_side_event(hwnd, event);
            return;
        }
        if let Some(event) = self.navbar.as_mut().and_then(|n| n.middle_up(x, y)) {
            self.on_nav_event(hwnd, event);
            return;
        }
        self.frame.middle_up(hwnd, x, y);
        self.take_strip_event(hwnd);
    }

    /// `WM_LBUTTONUP`: the divider, the sidebar, the strip or the bar.
    pub(super) fn on_left_up(&mut self, hwnd: HWND, lparam: LPARAM) {
        let (x, y) = lparam_point(lparam);
        if self.divider_up(hwnd) {
            return;
        }
        // A release of the sidebar's edge or scroll bar is nobody else's.
        let held = self.sidebar.as_ref().is_some_and(Sidebar::takes_no_focus);
        if let Some(event) = self.sidebar.as_mut().and_then(|s| s.button_up(x, y)) {
            self.on_side_event(hwnd, event);
            return;
        }
        if held {
            return;
        }
        self.frame.button_up(hwnd, x, y);
        self.take_strip_event(hwnd);
        let event = self.navbar.as_mut().and_then(|n| n.click(x, y));
        if let Some(event) = event {
            self.on_nav_event(hwnd, event);
        }
    }

    /// `WM_RBUTTONUP`: the sidebar, the bar or a tab; `true` if one took it.
    pub(super) fn on_right_up(&mut self, hwnd: HWND, lparam: LPARAM) -> bool {
        let (x, y) = lparam_point(lparam);
        if let Some(event) = self.sidebar.as_mut().and_then(|s| s.right_up(x, y)) {
            self.on_side_event(hwnd, event);
            return true;
        }
        if let Some(event) = self.navbar.as_mut().and_then(|n| n.right_up(x, y)) {
            self.on_nav_event(hwnd, event);
            return true;
        }
        if self.frame.right_up(hwnd, x, y) {
            self.take_strip_event(hwnd);
            return true;
        }
        false
    }

    /// `WM_PARENTNOTIFY`: a press in one of our children: in a pane, it
    /// becomes the focus pane (its list, its header, its start page).
    pub(super) fn on_parent_notify(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        // A press in one of our children: in a pane, it becomes the
        // focus pane (its list, its header, its start page).
        let what = u32::from(loword(wparam.0));
        if [
            WM_LBUTTONDOWN,
            WM_RBUTTONDOWN,
            WM_MBUTTONDOWN,
            WM_XBUTTONDOWN,
        ]
        .contains(&what)
        {
            let (x, y) = lparam_point(lparam);
            if let Some(side) = self.pane_at(x, y) {
                self.set_focus_pane(hwnd, side);
            }
        }
    }

    /// `WM_MOUSEWHEEL`: with the go-to box open, it scrolls the suggestions
    /// (over the popup itself, the popup does it); else the sidebar or the
    /// row of tabs under the pointer. `true` if one took it.
    pub(super) fn on_wheel(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> bool {
        let delta = hiword(wparam.0) as i16;
        if let Some(navbar) = self.navbar.as_ref().filter(|n| n.is_open()) {
            navbar.scroll(delta);
            return true;
        }
        let (x, y) = lparam_point(lparam);
        let at = window::to_client(hwnd, POINT { x, y });
        self.sidebar
            .as_mut()
            .is_some_and(|s| s.wheel(delta, at.x, at.y))
            // The wheel over the strip scrolls the row of tabs.
            || self.frame.wheel(hwnd, delta, at.x, at.y)
    }

    /// `WM_SETCURSOR` in the client area: over the sidebar's edge or the
    /// divider, the resize cursor (`true`).
    pub(super) fn size_cursor(&self, hwnd: HWND) -> bool {
        let at = window::to_client(hwnd, cursor_position().unwrap_or_default());
        if !(self.sidebar.as_ref().is_some_and(|s| s.on_edge(at.x, at.y))
            || self.on_divider(at.x, at.y))
        {
            return false;
        }
        // SAFETY: a system cursor.
        unsafe {
            if let Ok(size) = LoadCursorW(None, IDC_SIZEWE) {
                SetCursor(Some(size));
            }
        }
        true
    }
}

/// A tab's tooltip with the start page called by its name, not its location,
/// and said once.
fn named_start(tip: &str) -> String {
    if !tip.contains(START) {
        return tip.to_string();
    }
    let tip = tip.replace(START, &toplevel::start_title());
    let mut lines: Vec<&str> = tip.lines().collect();
    lines.dedup();
    lines.join("\n")
}
