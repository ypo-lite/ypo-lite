//! A window with our own title bar and tabs: `+` adds a tab, a tab is closed
//! with its button or a middle click, and dragged to reorder.
//!
//! ```text
//! cargo run -p y-core --example tabbed_window
//! ```
//!
//! Left out: dragging a tab to another window, and the tab menus.

#![windows_subsystem = "windows"]

use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::WindowsAndMessaging::{
    SW_SHOW, WM_APP, WM_CAPTURECHANGED, WM_CREATE, WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_TIMER,
};
use y_core::frame::{self, Frame, FrameIdentity, StripEvent, TabIcon, TabLabel};
use y_core::paint::Gdi;
use y_core::prelude::*;
use y_core::window::{self, WindowSpec, client_size, lparam_point};

/// Not in the `windows` features the workspace enables here.
const WM_MOUSELEAVE: u32 = 0x02A3;

const CLASS: &str = "YpoLite.Example.Tabs";
const ANIMATION_TIMER: usize = 1;

fn tab_icon(_path: &str, _key: u64, _dark: bool, _size: i32) -> TabIcon {
    TabIcon {
        glyph: '\u{E8A5}'.to_string(), // a page
        color: None,
        image: None,
    }
}

fn label(number: usize) -> TabLabel {
    TabLabel {
        title: format!("Tab {number}"),
        path: format!("The tooltip of tab {number}"),
        pinned: false,
        full: false,
        modified: false,
        icon_key: 0,
        second: None,
        second_front: false,
        paired: false,
    }
}

struct Example {
    frame: Frame,
    body: Gdi,
    tabs: Vec<TabLabel>,
    active: usize,
    /// The number of the next tab.
    next: usize,
}

impl Example {
    fn new() -> Self {
        Self {
            frame: Frame::new(),
            body: Gdi::new(),
            tabs: vec![label(1)],
            active: 0,
            next: 2,
        }
    }

    fn update_tabs(&mut self, hwnd: HWND) {
        self.frame.set_tabs(hwnd, self.tabs.clone(), self.active);
        window::invalidate(hwnd, None);
    }

    /// Does what the title bar asks for.
    fn take_event(&mut self, hwnd: HWND) {
        let Some(event) = self.frame.take_event() else {
            return;
        };
        match event {
            StripEvent::Activate(index) => self.active = index,
            StripEvent::NewTab => {
                self.tabs.push(label(self.next));
                self.next += 1;
                self.active = self.tabs.len() - 1;
            }
            StripEvent::Close(index) => {
                self.tabs.remove(index);
                if self.tabs.is_empty() {
                    window::quit(0);
                    return;
                }
                if self.active > index || self.active == self.tabs.len() {
                    self.active -= 1;
                }
            }
            StripEvent::Moved(from, to) => {
                let tab = self.tabs.remove(from);
                self.tabs.insert(to, tab);
                self.active = to;
            }
            _ => return,
        }
        self.update_tabs(hwnd);
    }

    fn paint(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, height) = client_size(hwnd);
        let top = self.frame.paint_strip(hwnd, hdc, width);
        let colors = self.frame.palette();
        self.body.begin(width, height - top, colors.body);
        self.body.clear(colors.body);
        self.body.end_at(hdc, 0, top);
    }
}

impl WindowHandler for Example {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        // The title bar's own messages come first.
        if let Some(result) = self.frame.handle(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        let (x, y) = lparam_point(lparam);
        match msg {
            WM_CREATE => {
                self.frame.attach(hwnd);
                self.update_tabs(hwnd);
            }
            WM_PAINT => window::paint(hwnd, |hdc| self.paint(hwnd, hdc)),
            WM_MOUSEMOVE => self.frame.mouse_move(hwnd, x, y),
            WM_MOUSELEAVE => self.frame.mouse_leave(hwnd),
            WM_LBUTTONDOWN => {
                self.frame.button_down(hwnd, x, y);
            }
            WM_LBUTTONUP => self.frame.button_up(hwnd, x, y),
            WM_MBUTTONUP => self.frame.middle_up(hwnd, x, y),
            WM_CAPTURECHANGED => self.frame.capture_lost(hwnd, lparam.0),
            WM_MOUSEWHEEL => {
                // The wheel gives screen coordinates.
                let at = window::to_client(hwnd, POINT { x, y });
                let delta = (wparam.0 >> 16) as i16;
                self.frame.wheel(hwnd, delta, at.x, at.y);
            }
            WM_TIMER if wparam.0 == ANIMATION_TIMER => self.frame.animation_step(hwnd),
            WM_DESTROY => window::quit(0),
            _ => return None,
        }
        self.take_event(hwnd);
        Some(LRESULT(0))
    }
}

fn main() -> Result<()> {
    frame::set_identity(FrameIdentity {
        window_class: CLASS,
        ghost_class: "YpoLite.Example.Tabs.Ghost",
        carry_magic: 0x5950_4558,
        hover_message: WM_APP + 1,
        anim_timer: ANIMATION_TIMER,
        quick_jump: false,
        menu_button: false,
        system_items: Vec::new,
        tab_icon,
    });
    let spec = WindowSpec::new(CLASS, "Tabs").with_bounds((200, 200), (800, 500));
    let hwnd = window::create(&spec, Box::new(Example::new()))?;
    window::show(hwnd, SW_SHOW);
    window::run_message_loop()
}
