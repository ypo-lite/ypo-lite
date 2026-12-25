//! A popup of choices that stays open: rows of tiles, of segments, of check
//! boxes and sliders, drawn with the GDI painter, shown over a status bar's View button.
//! **Each choice applies at once** and the popup stays, so choices can be
//! tried; Enter chooses and closes; Esc, a click elsewhere or the button again
//! close it. Keys: arrows move between the choices (up and down by rows), Tab
//! too, Space or Enter chooses.
//!
//! What the rows say, and what a choice does, is the application's
//! ([`Choices`]). The button's face is painted here too ([`Button`]).
//!
//! Not done yet: screen readers do not see the choices.

use std::cell::Cell as Flag;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetClientRect, HWND_TOP, SWP_SHOWWINDOW, SetWindowPos, WA_INACTIVE,
    WINDOW_EX_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WS_BORDER,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use y_core::frame::Palette;
use y_core::keyboard::is_down;
use y_core::monitor::Monitor;
use y_core::window::{
    self, WindowHandler, WindowSpec, hiword, loword, lparam_point, track_mouse_leave,
};

use crate::controls::paint::Gdi;

mod grid;
mod paint;

use grid::Grid;
pub use paint::Button;
use paint::ItemPainter;

/// A tile: a picture over a word.
pub struct Tile {
    pub id: u32,
    pub picture: &'static str,
    pub word: &'static str,
    pub on: bool,
}

pub struct Segment {
    pub id: u32,
    pub word: String,
    pub on: bool,
}

/// One row of the popup.
pub enum Row {
    /// Tiles under a title.
    Tiles(&'static str, Vec<Tile>),
    /// A label, then segments; `arrow` is a small button at the right, the
    /// direction of a sort (true: down).
    Segments {
        label: &'static str,
        segments: Vec<Segment>,
        arrow: Option<(u32, bool)>,
    },
    Check {
        id: u32,
        label: &'static str,
        /// The keys that switch it, if any.
        keys: String,
        on: bool,
    },
    /// `value` written over a slider, with a button at each end. The buttons
    /// are choices like the others; the slider between them is the mouse's
    /// ([`Choices::slide`]). One in a popup.
    Slider {
        value: String,
        less: u32,
        more: u32,
        /// The knob and the marks, from 0 to 1.
        at: f32,
        marks: Vec<f32>,
    },
    /// A line across, taking no room.
    Line,
    Gap,
}

/// What the popup offers. After each choice the rows are asked for again; they
/// keep the same total height.
pub trait Choices {
    fn rows(&self) -> Vec<Row>;
    /// `id` was chosen: apply it, and tell the owner of the popup.
    fn choose(&mut self, owner: HWND, id: u32);
    /// The choice a key with Ctrl stands for.
    fn shortcut(&self, _key: u16) -> Option<u32> {
        None
    }
    /// The choice Ctrl and a notch of the wheel stands for.
    fn wheel(&self, _up: bool) -> Option<u32> {
        None
    }
    /// Whether the wheel does so only with Ctrl.
    fn wheel_needs_ctrl(&self) -> bool {
        true
    }
    /// The slider was pressed or dragged to `at`, from 0 to 1.
    fn slide(&mut self, _owner: HWND, _at: f32) {}
}

// --- The window --------------------------------------------------------------------

thread_local! {
    /// The menu that is open, if one is: one at a time.
    static OPEN: Flag<isize> = const { Flag::new(0) };
    /// When a menu was last closed because another window came to the front,
    /// and whose button it was: a click on that button that closed it must
    /// not open it again at once.
    static CLOSED: Flag<Option<(isize, Instant)>> = const { Flag::new(None) };
}

/// Whether a click on `owner`'s View button now would only close the menu
/// (it was open when the click began).
pub fn just_closed(owner: HWND) -> bool {
    CLOSED.get().is_some_and(|(window, when)| {
        window == owner.0 as isize && when.elapsed() < Duration::from_millis(400)
    })
}

/// Closes the open menu, if any.
pub fn close() {
    let open = OPEN.get();
    if open != 0 {
        // SAFETY: a window of ours, or one already gone (then this fails).
        let _ = unsafe { DestroyWindow(HWND(open as _)) };
    }
}

struct Menu<C> {
    owner: HWND,
    choices: C,
    grid: Grid,
    colors: Palette,
    painter: Gdi,
    /// Posted to the owner when the popup is gone.
    closed: u32,
    hover: Option<u32>,
    /// Where the keys are; drawn only once a key was used.
    focus: u32,
    keyboard: bool,
    scale: f32,
    tracking: bool,
    /// The slider's knob is held.
    sliding: bool,
}

/// Shows `choices` for `owner`, the popup's bottom right corner at the screen
/// point `corner` (over the button), the focus on the first choice that is on.
/// `keyboard`: opened by a key, so the focus shows. `closed` is posted to
/// `owner` when the popup is gone.
pub fn show<C: Choices + 'static>(
    owner: HWND,
    corner: POINT,
    choices: C,
    colors: Palette,
    keyboard: bool,
    closed: u32,
) {
    close();
    let dpi = y_core::window::dpi(owner);
    let scale = dpi as f32 / 96.0;
    let grid = Grid::new(choices.rows());
    let first = grid.items.iter().find(|item| item.on);
    let focus = first.or(grid.items.first()).map_or(0, |item| item.id);
    let (w, h) = grid.size;
    let menu = Menu {
        owner,
        choices,
        grid,
        colors,
        painter: Gdi::new(),
        closed,
        hover: None,
        focus,
        keyboard,
        scale,
        tracking: false,
        sliding: false,
    };
    let spec = WindowSpec::new("YpoLite.ViewPopup", "View")
        .with_style(WS_POPUP | WS_BORDER, WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0))
        .with_owner(owner);
    let Ok(hwnd) = window::create(&spec, Box::new(menu)) else {
        return;
    };
    let (w, h) = (
        (w * scale).round() as i32 + 2,
        (h * scale).round() as i32 + 2,
    );
    let wanted = POINT {
        x: corner.x - w,
        y: corner.y - h - (2.0 * scale) as i32,
    };
    let spot = Monitor::from_point(corner).keep_inside(wanted, (w, h));
    OPEN.set(hwnd.0 as isize);
    // SAFETY: our own new window.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), spot.x, spot.y, w, h, SWP_SHOWWINDOW);
        y_core::window::set_foreground(hwnd);
    }
}

impl<C: Choices> Menu<C> {
    fn item_at(&self, x: i32, y: i32) -> Option<u32> {
        self.grid
            .item_at(x as f32 / self.scale, y as f32 / self.scale)
    }

    fn invalidate(hwnd: HWND) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }

    /// The slider is held at the window's `x`.
    fn slide(&mut self, hwnd: HWND, x: i32) {
        let Some(track) = &self.grid.track else {
            return;
        };
        let at = track.at(x as f32 / self.scale);
        self.choices.slide(self.owner, at);
        self.grid = Grid::new(self.choices.rows());
        Self::invalidate(hwnd);
    }

    fn choose(&mut self, hwnd: HWND, id: u32) {
        self.choices.choose(self.owner, id);
        // What is chosen may have changed the other rows' choices.
        self.grid = Grid::new(self.choices.rows());
        Self::invalidate(hwnd);
    }

    fn close(&self, hwnd: HWND) {
        let window = hwnd.0 as isize;
        // Not inside the handler: the window's handler is dropped with it.
        window::defer(move || {
            // SAFETY: our own window (if it is gone already, this fails).
            let _ = unsafe { DestroyWindow(HWND(window as _)) };
        });
    }

    fn key(&mut self, hwnd: HWND, key: u16) -> bool {
        let ctrl = is_down(VK_CONTROL);
        self.keyboard = true;
        if ctrl && let Some(id) = self.choices.shortcut(key) {
            self.choose(hwnd, id);
            return true;
        }
        match key {
            k if k == VK_ESCAPE.0 => self.close(hwnd),
            k if k == VK_RETURN.0 => {
                self.choose(hwnd, self.focus);
                self.close(hwnd);
            }
            k if k == VK_SPACE.0 => self.choose(hwnd, self.focus),
            k if k == VK_TAB.0 => {
                self.focus = self.grid.cycle(self.focus, is_down(VK_SHIFT));
                Self::invalidate(hwnd);
            }
            k if [
                VK_LEFT.0, VK_RIGHT.0, VK_UP.0, VK_DOWN.0, VK_HOME.0, VK_END.0,
            ]
            .contains(&k) =>
            {
                self.focus = self.grid.step(self.focus, k);
                Self::invalidate(hwnd);
            }
            _ => return false,
        }
        true
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let mut client = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut client) };
        let (w, h) = (client.right, client.bottom);
        let colors = self.colors;
        let mut painter = ItemPainter {
            p: &mut self.painter,
            scale: self.scale,
            colors,
            hover: self.hover,
            focus: self.keyboard.then_some(self.focus),
        };
        painter.p.begin(w, h, colors.body);
        painter.p.clear(colors.body);
        painter.labels(&self.grid);
        for item in &self.grid.items {
            painter.item(item);
        }
        if let Some(track) = &self.grid.track {
            painter.track(track);
        }
        painter.p.end(hdc);
        // SAFETY: paired with BeginPaint.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }
}

impl<C: Choices> WindowHandler for Menu<C> {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let (x, y) = lparam_point(lparam);
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking {
                    self.tracking = track_mouse_leave(hwnd);
                }
                if self.sliding {
                    self.slide(hwnd, x);
                }
                let over = self.item_at(x, y);
                if over != self.hover {
                    self.hover = over;
                    Self::invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                if self.hover.take().is_some() {
                    Self::invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL if wparam.0 & 0x8 != 0 || !self.choices.wheel_needs_ctrl() => {
                let up = (hiword(wparam.0) as i16) > 0;
                if let Some(id) = self.choices.wheel(up) {
                    self.choose(hwnd, id);
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                if let Some(id) = self.item_at(x, y) {
                    self.focus = id;
                    self.choose(hwnd, id);
                }
                let (px, py) = (x as f32 / self.scale, y as f32 / self.scale);
                if self.grid.track.as_ref().is_some_and(|t| t.holds(px, py)) {
                    self.sliding = true;
                    // SAFETY: our own window.
                    unsafe { SetCapture(hwnd) };
                    self.slide(hwnd, x);
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP if self.sliding => {
                self.sliding = false;
                // SAFETY: releases this thread's capture.
                let _ = unsafe { ReleaseCapture() };
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                self.sliding = false;
                Some(LRESULT(0))
            }
            // Tab and the arrows are ours, not the dialog manager's.
            WM_GETDLGCODE => Some(LRESULT(0x0004 | 0x0001)),
            WM_KEYDOWN if self.key(hwnd, wparam.0 as u16) => Some(LRESULT(0)),
            // Another window came to the front: the menu has done its job.
            WM_ACTIVATE if u32::from(loword(wparam.0)) == WA_INACTIVE => {
                CLOSED.set(Some((self.owner.0 as isize, Instant::now())));
                self.close(hwnd);
                None
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_NCDESTROY => {
                if OPEN.get() == hwnd.0 as isize {
                    OPEN.set(0);
                }
                y_core::window::post(self.owner, self.closed, WPARAM(0), LPARAM(0));
                None
            }
            _ => None,
        }
    }
}
