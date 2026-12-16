//! The table's size picker: a grid of squares, the pointer (or the arrows)
//! over one choosing that many columns and rows, the first row being the
//! titles'. Made when it opens and destroyed when it closes; what is chosen
//! is posted to the window ([`WM_TABLE_PICKED`]).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_TOP, SW_SHOWNA, SWP_NOACTIVATE, SetWindowPos, WM_CONTEXTMENU, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WS_CHILD, WS_CLIPSIBLINGS,
    WS_EX_NOPARENTNOTIFY,
};
use y_core::frame::Palette;
use y_core::paint::{Align, Font, Gdi, Rect, Rgba};
use y_core::window::{self, WindowHandler, WindowSpec, lparam_point};

use crate::identity::{WM_TABLE_CLOSE, WM_TABLE_PICKED};

/// The most columns and rows the grid offers.
const COLUMNS: usize = 8;
const ROWS: usize = 8;
/// Sizes in device-independent pixels.
const PAD: f32 = 8.0;
const CELL: f32 = 18.0;
const GAP: f32 = 3.0;
const LABEL: f32 = 22.0;

/// The panel's width and height.
fn size(scale: f32) -> (i32, i32) {
    let across = |n: usize| 2.0 * PAD + n as f32 * CELL + (n - 1) as f32 * GAP;
    (
        (across(COLUMNS) * scale).round() as i32,
        ((across(ROWS) + LABEL) * scale).round() as i32,
    )
}

/// The square at (`x`, `y`), as the columns and rows it chooses.
fn chosen_at(scale: f32, x: i32, y: i32) -> Option<(usize, usize)> {
    let one = |at: i32, most: usize| {
        let at = at as f32 / scale - PAD;
        // The gap after a square is that square's.
        let n = (at / (CELL + GAP)).floor() as usize + 1;
        (at >= 0.0 && n <= most).then_some(n)
    };
    one(x, COLUMNS).zip(one(y, ROWS))
}

/// The panel's place in `main` (client pixels) and how it looks.
pub(crate) struct Look {
    pub x: i32,
    pub y: i32,
    pub dpi: u32,
    pub colors: Palette,
}

/// The width and height of the panel at `dpi`, to place it.
pub(crate) fn measure(dpi: u32) -> (i32, i32) {
    size(dpi as f32 / 96.0)
}

/// Makes the panel in `main` and gives it the keyboard.
///
/// # Errors
/// If the window cannot be made.
pub(crate) fn open(main: HWND, look: Look) -> windows::core::Result<HWND> {
    let scale = look.dpi as f32 / 96.0;
    let (width, height) = size(scale);
    let class = crate::identity::names::get().class("TableSize");
    let spec = WindowSpec::new(&class, "")
        .with_style(WS_CHILD | WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY)
        .with_owner(main);
    let panel = Panel {
        main,
        chosen: (2, 2),
        scale,
        colors: look.colors,
        gdi: Gdi::new(),
    };
    let hwnd = window::create(&spec, Box::new(panel))?;
    // SAFETY: our own child window.
    // Placing our own child: there is nothing to do if it is refused.
    let _ = unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            look.x,
            look.y,
            width,
            height,
            SWP_NOACTIVATE,
        )
    };
    window::show(hwnd, SW_SHOWNA);
    let panel = hwnd.0 as isize;
    window::defer(move || window::focus(HWND(panel as _)));
    Ok(hwnd)
}

struct Panel {
    main: HWND,
    /// Columns and rows lit.
    chosen: (usize, usize),
    scale: f32,
    colors: Palette,
    gdi: Gdi,
}

impl Panel {
    fn choose(&mut self, hwnd: HWND, columns: usize, rows: usize) {
        let chosen = (columns.clamp(1, COLUMNS), rows.clamp(1, ROWS));
        if chosen != self.chosen {
            self.chosen = chosen;
            window::invalidate(hwnd, None);
        }
    }

    fn pick(&self, hwnd: HWND) {
        let (columns, rows) = self.chosen;
        window::post(
            self.main,
            WM_TABLE_PICKED,
            WPARAM(columns),
            LPARAM(rows as isize),
        );
        self.close(hwnd);
    }

    fn close(&self, hwnd: HWND) {
        window::post(
            self.main,
            WM_TABLE_CLOSE,
            WPARAM(hwnd.0 as usize),
            LPARAM(0),
        );
    }

    fn key(&mut self, hwnd: HWND, key: u16) {
        let (columns, rows) = self.chosen;
        match key {
            k if k == VK_ESCAPE.0 => self.close(hwnd),
            k if k == VK_RETURN.0 => self.pick(hwnd),
            k if k == VK_LEFT.0 => self.choose(hwnd, columns - 1, rows),
            k if k == VK_RIGHT.0 => self.choose(hwnd, columns + 1, rows),
            k if k == VK_UP.0 => self.choose(hwnd, columns, rows - 1),
            k if k == VK_DOWN.0 => self.choose(hwnd, columns, rows + 1),
            _ => {}
        }
    }

    fn paint(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, height) = window::client_size(hwnd);
        let (colors, scale) = (self.colors, self.scale);
        let edge = scale.round().max(1.0);
        let text = Rgba(colors.text.0, colors.text.1, colors.text.2, 255);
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
        let at = |n: usize| ((PAD + n as f32 * (CELL + GAP)) * scale).round();
        let side = (CELL * scale).round();
        for row in 0..ROWS {
            for column in 0..COLUMNS {
                let square = Rect::new(at(column), at(row), side, side);
                let lit = column < self.chosen.0 && row < self.chosen.1;
                // A rim, then what is inside it.
                let rim = if lit { colors.accent } else { colors.border };
                gdi.fill(square, 3.0 * scale, rim);
                let inner = Rect::new(
                    square.x + edge,
                    square.y + edge,
                    side - 2.0 * edge,
                    side - 2.0 * edge,
                );
                gdi.fill(inner, 2.0 * scale, colors.body);
                if lit {
                    // The titles' row is the stronger.
                    let alpha = if row == 0 { 170 } else { 70 };
                    gdi.fill(inner, 2.0 * scale, colors.accent.with_alpha(alpha));
                }
            }
        }
        let label = Rect::new(
            0.0,
            height as f32 - (LABEL + PAD / 2.0) * scale,
            width as f32,
            LABEL * scale,
        );
        let said = format!("{} \u{D7} {}", self.chosen.0, self.chosen.1);
        gdi.text(label, &said, Font::Ui, 12.0 * scale, text, Align::Center);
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
            WM_MOUSEMOVE => {
                let (x, y) = lparam_point(lparam);
                if let Some((columns, rows)) = chosen_at(self.scale, x, y) {
                    self.choose(hwnd, columns, rows);
                }
                window::track_mouse_leave(hwnd);
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => Some(LRESULT(0)),
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_point(lparam);
                if let Some((columns, rows)) = chosen_at(self.scale, x, y) {
                    self.choose(hwnd, columns, rows);
                    self.pick(hwnd);
                }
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
    fn a_square_chooses_its_column_and_row_and_the_edges_nothing() {
        assert_eq!(chosen_at(1.0, 9, 9), Some((1, 1)));
        assert_eq!(chosen_at(1.0, 9 + 21, 9 + 42), Some((2, 3)));
        assert_eq!(chosen_at(1.0, 2, 9), None);
        let (width, height) = size(1.0);
        assert_eq!(chosen_at(1.0, width - 9, 9), Some((COLUMNS, 1)));
        assert_eq!(chosen_at(1.0, 9, height - 2), None, "the label");
    }
}
