//! Looking at the picture: zoom, pan, turn, full screen, and the mouse.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT};
use y_core::window;
use y_view::config::WheelAction;
use y_view::orientation::Orientation;
use y_view::view::{Mode, Part, View};
use y_view::walk::Step;
use y_view::zoom;

use super::fullscreen;
use super::window::App;

/// An arrow moves by this share of the window.
const ARROW: i32 = 8;
/// What the wheel counts for one notch.
const NOTCH: f64 = 120.0;

/// The pointer's doings.
#[derive(Default)]
pub(super) struct Pointer {
    /// Where the picture was last dragged from, while it is.
    drag: Option<(i32, i32)>,
    clicked: Option<(Instant, (i32, i32))>,
    /// Parts of a notch not yet acted on: a touchpad sends small ones.
    turned: f64,
}

impl App {
    /// Back to how a picture just opened is looked at.
    pub(super) fn look_afresh(&mut self) {
        let mode = if self.config.keep_zoom {
            self.view.mode
        } else {
            Mode::Fit
        };
        self.view = View::with(mode);
        self.turn = Orientation::default();
        self.part = None;
    }

    /// The size of the current picture as it is to be seen, once decoded.
    pub(super) fn natural(&self) -> Option<(u32, u32)> {
        let picture = self.shown.ahead.picture.as_ref()?;
        if self.walk.current() != Some(picture.file.as_path()) {
            return None;
        }
        let (w, h) = picture.natural;
        // Decoded before the last quarter turn: the sides change places.
        Some(if picture.turn.swaps() == self.turn.swaps() {
            (w, h)
        } else {
            (h, w)
        })
    }

    /// The part to decode for the way the picture is looked at.
    pub(super) fn plan(&mut self, room: (u32, u32)) -> Option<Part> {
        let natural = self.natural();
        self.part = natural.and_then(|natural| self.view.layout(natural, room).part(self.part));
        self.part
    }

    pub(super) fn set_mode(&mut self, hwnd: HWND, mode: Mode) {
        self.view.mode = mode;
        self.request(hwnd);
    }

    /// Looks in `mode` around `at`, the middle of the window if none.
    pub(super) fn zoom_to(&mut self, hwnd: HWND, mode: Mode, at: Option<POINT>) {
        let Some(natural) = self.natural() else {
            return;
        };
        let room = self.room(hwnd);
        let at = at.map_or((room.0 as i32 / 2, room.1 as i32 / 2), |p| (p.x, p.y));
        self.view.zoom_to(mode, at, natural, room);
        self.request(hwnd);
    }

    /// One stop closer or further: a notch of the wheel, a press of a key.
    pub(super) fn zoom_step(&mut self, hwnd: HWND, closer: bool, at: Option<POINT>) {
        let Some(natural) = self.natural() else {
            return;
        };
        let room = self.room(hwnd);
        let scale = self.view.layout(natural, room).scale;
        let stops = &self.config.zoom_stops;
        if let Some(mode) = zoom::next(stops, scale, closer, natural, room) {
            self.zoom_to(hwnd, mode, at);
        }
    }

    pub(super) fn wheel(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        let notches = f64::from(window::hiword(wparam.0) as i16) / NOTCH;
        let (x, y) = window::lparam_point(lparam);
        let mut at = window::to_client(hwnd, POINT { x, y });
        at.y -= self.top();
        at.x -= self.side_width(hwnd);
        if self.scroll_tiles(hwnd, (at.x, at.y), notches) {
            return;
        }
        // From here on, from the picture's own left.
        at.x -= self.strip_insets(hwnd).0;
        let held = window::loword(wparam.0) as u32;
        let wheel = self.config.wheel;
        let action = if held & MK_CONTROL.0 != 0 {
            wheel.ctrl
        } else if held & MK_SHIFT.0 != 0 {
            wheel.shift
        } else {
            wheel.plain
        };
        match action {
            WheelAction::Zoom => {
                for _ in 0..self.whole_notches(notches).abs() {
                    self.zoom_step(hwnd, notches > 0.0, Some(at));
                }
            }
            WheelAction::Rotate => {
                for _ in 0..self.whole_notches(notches).abs() {
                    let by = if notches < 0.0 {
                        Orientation::RIGHT
                    } else {
                        Orientation::LEFT
                    };
                    self.turn(hwnd, by);
                }
            }
            WheelAction::Picture => {
                let step = if notches < 0.0 {
                    Step::Next
                } else {
                    Step::Previous
                };
                for _ in 0..self.whole_notches(notches).abs() {
                    self.go(hwnd, step);
                }
            }
            WheelAction::None => {}
        }
    }

    /// The notches completed by `notches` more, for what goes by whole ones.
    fn whole_notches(&mut self, notches: f64) -> i32 {
        // Turned back: what was left does not count.
        if self.pointer.turned * notches < 0.0 {
            self.pointer.turned = 0.0;
        }
        self.pointer.turned += notches;
        let whole = self.pointer.turned.trunc();
        self.pointer.turned -= whole;
        whole as i32
    }

    fn pan(&mut self, hwnd: HWND, by: (i32, i32)) {
        let Some(natural) = self.natural() else {
            return;
        };
        let room = self.room(hwnd);
        self.view.pan(by, natural, room);
        self.request(hwnd);
    }

    /// An arrow key: moves over a picture that does not fit, else goes to
    /// the neighbour (left and right).
    pub(super) fn arrow(&mut self, hwnd: HWND, (dx, dy): (i32, i32)) {
        if self.gallery.browsing {
            self.select(hwnd, (dx, dy));
            return;
        }
        let room = self.room(hwnd);
        let over = self
            .natural()
            .map_or((false, false), |n| self.view.layout(n, room).overflows());
        if (dx != 0 && over.0) || (dy != 0 && over.1) {
            // Looking to the right moves the picture to the left.
            let by = (-dx * room.0 as i32 / ARROW, -dy * room.1 as i32 / ARROW);
            self.pan(hwnd, by);
        } else if dx != 0 {
            let step = if dx < 0 { Step::Previous } else { Step::Next };
            self.go(hwnd, step);
        }
    }

    pub(super) fn turn(&mut self, hwnd: HWND, by: Orientation) {
        self.turn = self.turn.then(by);
        self.view = View::with(self.view.mode);
        self.part = None;
        self.request(hwnd);
    }

    pub(super) fn toggle_full_screen(&mut self, hwnd: HWND) {
        match self.full.take() {
            Some(before) => fullscreen::leave(hwnd, before),
            None => self.full = fullscreen::enter(hwnd),
        }
        window::invalidate(hwnd, None);
    }

    pub(super) fn button_down(&mut self, hwnd: HWND, lparam: LPARAM) {
        let at = self.content_point(hwnd, lparam);
        let soon = Duration::from_millis(window::double_click_ms().into());
        let again = self.pointer.clicked.take().is_some_and(|(when, was)| {
            when.elapsed() <= soon && (was.0 - at.0).abs() < 4 && (was.1 - at.1).abs() < 4
        });
        if !again {
            self.pointer.clicked = Some((Instant::now(), at));
        }
        // Before the thumbnails: two clicks on the bar open nothing.
        if self.press_bar(hwnd, at) {
            self.pointer.clicked = None;
            return;
        }
        if self.click_tiles(hwnd, at, again) {
            return;
        }
        if again {
            self.toggle_full_screen(hwnd);
        } else {
            self.pointer.drag = Some(at);
            window::capture_mouse(hwnd);
        }
    }

    pub(super) fn mouse_move(&mut self, hwnd: HWND, lparam: LPARAM) {
        if self.move_bar(hwnd, self.content_point(hwnd, lparam)) {
            return;
        }
        let Some(from) = self.pointer.drag else {
            return;
        };
        let at = self.content_point(hwnd, lparam);
        if at != from {
            self.pointer.drag = Some(at);
            self.pan(hwnd, (at.0 - from.0, at.1 - from.1));
        }
    }

    pub(super) fn button_up(&mut self, hwnd: HWND) {
        let bar = self.release_bar(hwnd);
        if self.pointer.drag.take().is_some() || bar {
            // It tells the window at once: not from inside this message.
            window::defer(window::release_capture);
        }
    }

    pub(super) fn capture_lost(&mut self, hwnd: HWND) {
        self.release_bar(hwnd);
        self.pointer.drag = None;
    }
}
