//! The zoom panel, over the right end of the status bar: a slider between a
//! minus and a plus, and the usual values under it. It is made when it opens
//! and destroyed when it closes. It only shows and chooses: each value is
//! posted to the window ([`WM_ZOOM_SET`]), which applies it
//! (`app/zoom_window.rs`).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_ADD, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_OEM_MINUS, VK_OEM_PLUS, VK_RETURN, VK_RIGHT,
    VK_SUBTRACT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOP, SW_SHOWNA, SWP_NOACTIVATE, SetWindowPos, WM_APP, WM_CONTEXTMENU, WM_KEYDOWN,
    WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_RBUTTONUP, WM_SETCURSOR, WS_CHILD, WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY,
};
use y_core::frame::Palette;
use y_core::paint::{Align, Font, Gdi, Rect, Rgba};
use y_core::window::{self, WindowHandler, WindowSpec, hiword, lparam_point};

use crate::identity::{WM_ZOOM_CLOSE, WM_ZOOM_SET};

/// The zoom was changed by something else: `wparam` is the value now.
const WM_SHOW_VALUE: u32 = WM_APP;

/// The smallest and largest zoom, in percent of the settings' text size.
pub(crate) const MIN: u32 = 50;
pub(crate) const MAX: u32 = 400;
/// The values under the slider.
pub(crate) const PRESETS: [u32; 6] = [50, 75, 100, 125, 150, 200];
/// What a step of the keys, the wheel or a button changes.
const STEP: u32 = 10;
/// A dragged value is a multiple of this.
const DRAG_STEP: f32 = 5.0;
/// How near the middle of the track (of its length) a drag holds at 100 %.
const DETENT: f32 = 0.03;

/// Sizes in device-independent pixels.
const WIDTH: f32 = 300.0;
const PAD: f32 = 10.0;
const ROW: f32 = 28.0;
const GAP: f32 = 6.0;
const PRESET_H: f32 = 26.0;
const HEIGHT: f32 = 2.0 * PAD + ROW + GAP + PRESET_H;
const LABEL: f32 = 46.0;

/// The zoom `steps` away from `percent`, on the multiples of [`STEP`].
pub(crate) fn step(percent: u32, steps: i32) -> u32 {
    let from = if steps > 0 {
        percent / STEP
    } else {
        percent.div_ceil(STEP)
    };
    (from.saturating_add_signed(steps) * STEP).clamp(MIN, MAX)
}

/// The value at `at` (0 to 1) of the track: 100 % is in the middle, each half
/// even.
fn value_at(at: f32) -> u32 {
    let at = at.clamp(0.0, 1.0);
    if (at - 0.5).abs() <= DETENT {
        return 100;
    }
    let value = if at < 0.5 {
        MIN as f32 + at * 2.0 * (100 - MIN) as f32
    } else {
        100.0 + (at - 0.5) * 2.0 * (MAX - 100) as f32
    };
    ((value / DRAG_STEP).round() * DRAG_STEP) as u32
}

/// Where `percent` is on the track, from 0 to 1.
fn place_of(percent: u32) -> f32 {
    let percent = percent.clamp(MIN, MAX) as f32;
    if percent < 100.0 {
        (percent - MIN as f32) / (100 - MIN) as f32 / 2.0
    } else {
        0.5 + (percent - 100.0) / (MAX - 100) as f32 / 2.0
    }
}

/// What is under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Minus,
    Track,
    Plus,
    /// One of [`PRESETS`].
    Preset(usize),
}

/// Each part's left, top, width and height, in pixels.
fn parts(scale: f32) -> Vec<(Part, (i32, i32, i32, i32))> {
    let px = |v: f32| (v * scale).round() as i32;
    let button = px(ROW);
    let right = px(WIDTH - PAD);
    let plus = right - px(LABEL) - button;
    let track = px(PAD) + button + px(GAP);
    let mut parts = vec![
        (Part::Minus, (px(PAD), px(PAD), button, px(ROW))),
        (
            Part::Track,
            (track, px(PAD), plus - px(GAP) - track, px(ROW)),
        ),
        (Part::Plus, (plus, px(PAD), button, px(ROW))),
    ];
    let each = (WIDTH - 2.0 * PAD) / PRESETS.len() as f32;
    for n in 0..PRESETS.len() {
        let left = px(PAD + n as f32 * each);
        let next = px(PAD + (n + 1) as f32 * each);
        parts.push((
            Part::Preset(n),
            (left, px(PAD + ROW + GAP), next - left, px(PRESET_H)),
        ));
    }
    parts
}

/// Where the panel goes, and how it looks.
pub(crate) struct Look {
    /// The right edge and the bottom of the room it sits in.
    pub right: i32,
    pub bottom: i32,
    pub dpi: u32,
    pub colors: Palette,
}

/// Makes the panel in `main`, showing `percent`, and gives it the keyboard.
///
/// # Errors
/// If the window cannot be made.
pub(crate) fn open(main: HWND, percent: u32, look: Look) -> windows::core::Result<HWND> {
    let scale = look.dpi as f32 / 96.0;
    let (width, height) = (
        (WIDTH * scale).round() as i32,
        (HEIGHT * scale).round() as i32,
    );
    let margin = (GAP * scale).round() as i32;
    let class = crate::identity::names::get().class("Zoom");
    let spec = WindowSpec::new(&class, "")
        .with_style(WS_CHILD | WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY)
        .with_owner(main);
    let panel = Panel {
        main,
        percent,
        scale,
        colors: look.colors,
        gdi: Gdi::new(),
        hover: None,
        dragging: false,
    };
    let hwnd = window::create(&spec, Box::new(panel))?;
    let (x, y) = (look.right - width - margin, look.bottom - height - margin);
    // SAFETY: our own child window.
    // Placing our own child: there is nothing to do if it is refused.
    let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOP), x, y, width, height, SWP_NOACTIVATE) };
    window::show(hwnd, SW_SHOWNA);
    let panel = hwnd.0 as isize;
    window::defer(move || window::focus(HWND(panel as _)));
    Ok(hwnd)
}

/// Tells the panel the zoom is now `percent`.
pub(crate) fn show_value(panel: HWND, percent: u32) {
    window::post(panel, WM_SHOW_VALUE, WPARAM(percent as usize), LPARAM(0));
}

struct Panel {
    main: HWND,
    percent: u32,
    scale: f32,
    colors: Palette,
    gdi: Gdi,
    hover: Option<Part>,
    /// The slider's knob is held.
    dragging: bool,
}

impl Panel {
    fn part_at(&self, x: i32, y: i32) -> Option<Part> {
        parts(self.scale)
            .into_iter()
            .find(|&(_, (l, t, w, h))| x >= l && x < l + w && y >= t && y < t + h)
            .map(|(part, _)| part)
    }

    fn set(&mut self, hwnd: HWND, percent: u32) {
        if percent != self.percent {
            self.percent = percent;
            window::post(self.main, WM_ZOOM_SET, WPARAM(percent as usize), LPARAM(0));
            window::invalidate(hwnd, None);
        }
    }

    /// The value under the pointer at `x`, the knob held.
    fn drag(&mut self, hwnd: HWND, x: i32) {
        let Some((_, (left, _, width, _))) = parts(self.scale)
            .into_iter()
            .find(|(part, _)| *part == Part::Track)
        else {
            return;
        };
        self.set(hwnd, value_at((x - left) as f32 / width.max(1) as f32));
    }

    fn press(&mut self, hwnd: HWND, x: i32, y: i32) {
        match self.part_at(x, y) {
            Some(Part::Minus) => self.set(hwnd, step(self.percent, -1)),
            Some(Part::Plus) => self.set(hwnd, step(self.percent, 1)),
            Some(Part::Preset(n)) => self.set(hwnd, PRESETS[n]),
            Some(Part::Track) => {
                self.dragging = true;
                window::capture_mouse(hwnd);
                self.drag(hwnd, x);
            }
            None => {}
        }
    }

    fn close(&self, hwnd: HWND) {
        window::post(self.main, WM_ZOOM_CLOSE, WPARAM(hwnd.0 as usize), LPARAM(0));
    }

    fn key(&mut self, hwnd: HWND, key: u16) {
        match key {
            k if k == VK_ESCAPE.0 || k == VK_RETURN.0 => self.close(hwnd),
            k if [VK_LEFT.0, VK_DOWN.0, VK_OEM_MINUS.0, VK_SUBTRACT.0].contains(&k) => {
                self.set(hwnd, step(self.percent, -1));
            }
            k if [VK_RIGHT.0, VK_UP.0, VK_OEM_PLUS.0, VK_ADD.0].contains(&k) => {
                self.set(hwnd, step(self.percent, 1));
            }
            k if k == u16::from(b'0') => self.set(hwnd, 100),
            _ => {}
        }
    }

    fn paint(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, height) = window::client_size(hwnd);
        let colors = self.colors;
        let scale = self.scale;
        let edge = scale.round().max(1.0);
        let text = Rgba(colors.text.0, colors.text.1, colors.text.2, 255);
        let size = 12.0 * scale;
        let gdi = &mut self.gdi;
        gdi.begin(width, height, colors.body);
        gdi.clear(colors.border);
        let inside = Rect::new(
            edge,
            edge,
            width as f32 - 2.0 * edge,
            height as f32 - 2.0 * edge,
        );
        gdi.fill(inside, 0.0, colors.body);
        for (part, (l, t, w, h)) in parts(scale) {
            let area = Rect::new(l as f32, t as f32, w as f32, h as f32);
            let current = matches!(part, Part::Preset(n) if PRESETS[n] == self.percent);
            if current {
                gdi.fill(area, 4.0 * scale, colors.selection);
            } else if self.hover == Some(part) && part != Part::Track {
                gdi.fill(area, 4.0 * scale, colors.hover);
            }
            match part {
                Part::Minus => gdi.text(area, "\u{E738}", Font::Icon, size, text, Align::Center),
                Part::Plus => gdi.text(area, "\u{E710}", Font::Icon, size, text, Align::Center),
                Part::Preset(n) => {
                    let label = format!("{}%", PRESETS[n]);
                    gdi.text(area, &label, Font::Ui, size, text, Align::Center);
                }
                Part::Track => {
                    let middle = (area.y + area.h / 2.0).floor();
                    let line = Rect::new(area.x, middle - edge, area.w, 2.0 * edge);
                    gdi.fill(line, edge, colors.border);
                    // The mark of 100 %.
                    let mark = Rect::new(
                        area.x + area.w / 2.0,
                        middle - 5.0 * scale,
                        edge,
                        10.0 * scale,
                    );
                    gdi.fill(mark, 0.0, colors.dim);
                    let knob = 14.0 * scale;
                    let at = area.x + place_of(self.percent) * area.w - knob / 2.0;
                    let knob_area = Rect::new(at, middle - knob / 2.0, knob, knob);
                    gdi.fill(knob_area, knob / 2.0, colors.accent);
                }
            }
        }
        let label = Rect::new(
            width as f32 - (PAD + LABEL) * scale,
            PAD * scale,
            LABEL * scale,
            ROW * scale,
        );
        gdi.text(
            label,
            &format!("{}%", self.percent),
            Font::Ui,
            size,
            text,
            Align::Right,
        );
        gdi.end_at(hdc, 0, 0);
    }
}

impl WindowHandler for Panel {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_PAINT => {
                window::paint(hwnd, |hdc| self.paint(hwnd, hdc));
                Some(LRESULT(0))
            }
            WM_SHOW_VALUE => {
                self.percent = wparam.0 as u32;
                window::invalidate(hwnd, None);
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_point(lparam);
                self.press(hwnd, x, y);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                if std::mem::take(&mut self.dragging) {
                    window::release_capture();
                }
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_point(lparam);
                if self.dragging && window::has_capture(hwnd) {
                    self.drag(hwnd, x);
                } else {
                    self.dragging = false;
                    let over = self.part_at(x, y);
                    if over != self.hover {
                        self.hover = over;
                        window::invalidate(hwnd, None);
                    }
                    window::track_mouse_leave(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.hover = None;
                window::invalidate(hwnd, None);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let notches = i32::from(hiword(wparam.0) as i16) / 120;
                self.set(hwnd, step(self.percent, notches));
                Some(LRESULT(0))
            }
            WM_KEYDOWN => {
                self.key(hwnd, wparam.0 as u16);
                Some(LRESULT(0))
            }
            WM_KILLFOCUS => {
                self.close(hwnd);
                Some(LRESULT(0))
            }
            // Not the editor's menu under the panel.
            WM_RBUTTONUP | WM_CONTEXTMENU => Some(LRESULT(0)),
            WM_SETCURSOR => {
                window::set_arrow_cursor();
                Some(LRESULT(1))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_go_to_the_next_ten_and_stop_at_the_ends() {
        assert_eq!(step(100, 1), 110);
        assert_eq!(step(125, 1), 130);
        assert_eq!(step(125, -1), 120);
        assert_eq!(step(50, -1), MIN);
        assert_eq!(step(400, 2), MAX);
    }

    #[test]
    fn the_slider_has_a_hundred_in_its_middle() {
        assert_eq!(
            (value_at(0.0), value_at(0.5), value_at(1.0)),
            (MIN, 100, MAX)
        );
        assert_eq!(value_at(0.52), 100, "it holds there");
        for percent in PRESETS {
            assert_eq!(value_at(place_of(percent)), percent);
        }
    }

    #[test]
    fn the_parts_fit_the_panel() {
        let (width, height) = (WIDTH as i32, HEIGHT as i32);
        for (part, (l, t, w, h)) in parts(1.0) {
            assert!(
                l >= 0 && w > 0 && l + w <= width && t + h <= height,
                "{part:?}"
            );
        }
    }
}
