//! The mouse and Escape, between the editor and the host's panel and tabs.

use crate::host::{Host, Mouse, Room};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use y_core::window;

use super::App;
use super::focus::{Focus, Grab};

/// Which of the host's was pressed on and holds the mouse.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Holds {
    Panel,
    Tab,
}

/// The application around the editor, and what it takes of the window.
pub(super) struct Hosting {
    pub(super) app: Box<dyn Host>,
    pub(super) room: Room,
    /// Which of the host's the pointer is over.
    pub(super) under: Option<Holds>,
}

impl Hosting {
    pub(super) fn new(app: Box<dyn Host>) -> Self {
        Self {
            app,
            room: Room::default(),
            under: None,
        }
    }
}

impl App {
    /// Which of the host's is at (`x`, `y`) of the window.
    fn host_at(&self, hwnd: HWND, x: i32, y: i32) -> Option<Holds> {
        if self.over_host_panel(hwnd, x, y) {
            Some(Holds::Panel)
        } else if self.on_host_tab() && self.area(hwnd).holds(x, y) {
            Some(Holds::Tab)
        } else {
            None
        }
    }

    pub(super) fn over_host(&self, hwnd: HWND, x: i32, y: i32) -> bool {
        self.host_at(hwnd, x, y).is_some()
    }

    pub(super) fn send(&mut self, hwnd: HWND, to: Holds, mouse: Mouse) {
        match to {
            Holds::Panel => self.with_host(hwnd, |host, cx| host.panel_mouse(cx, mouse)),
            Holds::Tab => {
                let area = self.area(hwnd);
                self.with_host_tab(hwnd, |tab, cx| tab.mouse(cx, area, mouse));
            }
        }
    }

    /// The pointer moved with nothing held.
    pub(super) fn hover_host(&mut self, hwnd: HWND, x: i32, y: i32) {
        let over = self.host_at(hwnd, x, y);
        if self.host.under != over {
            if let Some(left) = self.host.under {
                self.send(hwnd, left, Mouse::Leave);
            }
            self.host.under = over;
        }
        if let Some(to) = over {
            self.send(hwnd, to, Mouse::Move { x, y });
        }
    }

    /// The pointer left the window.
    pub(super) fn leave_host(&mut self, hwnd: HWND) {
        if let Some(left) = self.host.under.take() {
            self.send(hwnd, left, Mouse::Leave);
        }
    }

    /// The left button went down. `false` if not on one of the host's; then
    /// the keys leave its panel.
    pub(super) fn press_host(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        let at = self.host_at(hwnd, x, y);
        match at {
            Some(Holds::Panel) => {
                self.focus = Focus::HostPanel;
                // From a child window of a tab, if it has the keyboard.
                // SAFETY: our own window.
                let _ = unsafe { SetFocus(Some(hwnd)) };
            }
            // A tab's keys are the document's: the list gives them up.
            Some(Holds::Tab) => self.focus = Focus::Document,
            None => {
                self.leave_focus(Focus::HostPanel);
            }
        }
        let Some(to) = at else {
            return false;
        };
        self.hold(hwnd, Grab::Host(to));
        self.send(hwnd, to, Mouse::Down { x, y });
        window::invalidate(hwnd, None);
        true
    }

    /// The right button went up. `false` if not on one of the host's.
    pub(super) fn right_up_on_host(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        let at = self.host_at(hwnd, x, y);
        if let Some(to) = at {
            self.send(hwnd, to, Mouse::RightUp { x, y });
        }
        at.is_some()
    }

    pub(super) fn wheel_on_host(&mut self, hwnd: HWND, delta: i16, x: i32, y: i32) -> bool {
        let at = self.host_at(hwnd, x, y);
        if let Some(to) = at {
            self.send(hwnd, to, Mouse::Wheel { x, y, delta });
        }
        at.is_some()
    }

    /// Escape while the host's panel has the keys: it may use it, else the
    /// text has them again. `false` if the panel had not the keys.
    pub(super) fn host_escape(&mut self, hwnd: HWND) -> bool {
        if self.focus != Focus::HostPanel {
            return false;
        }
        let escape = windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE.0;
        if !self.with_host(hwnd, |host, cx| host.panel_key(cx, escape)) {
            self.focus = Focus::Document;
            window::invalidate(hwnd, None);
        }
        true
    }
}
