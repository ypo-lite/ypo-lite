//! The "Filter" box of a toolbar: an edit control with a cue, in a field with
//! a magnifier. The owner window is told of its text by `WM_COMMAND`
//! (`EN_CHANGE`, with the box's id), and of Esc, Enter, Down and Tab, which
//! are never typed, by [`WM_FILTER_KEY`]. What the text does is the owner's
//! (`list::read::filter_matches` is the suite's way of matching it).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_ESCAPE, VK_RETURN, VK_TAB};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{ES_AUTOHSCROLL, WINDOW_STYLE, WM_CHAR, WM_KEYDOWN};
use windows::core::Result;
use y_core::frame::Palette;

use crate::controls::dark::UxDark;
use crate::controls::edit::EditBox;
use crate::controls::paint::{Align, Font, Gdi, Rect};
use crate::pathbar::field;
pub use crate::win_msgs::WM_FILTER_KEY;

pub struct FilterBox {
    edit: EditBox,
}

impl FilterBox {
    /// A hidden box, child of `parent`: [`place`](Self::place) shows it.
    ///
    /// # Errors
    ///
    /// The control cannot be made.
    pub fn new(parent: HWND, id: i32, dpi: u32, colors: Palette) -> Result<Self> {
        let style = WINDOW_STYLE(ES_AUTOHSCROLL as u32);
        let edit = EditBox::new(parent, id, style, dpi, colors)?;
        // SAFETY: our own child and a procedure that outlives it.
        // It fails only for another thread's window; this one was just made here.
        let _ = unsafe { SetWindowSubclass(edit.hwnd(), Some(subclass), 2, parent.0 as usize) };
        edit.set_cue("Filter");
        Ok(Self { edit })
    }

    /// Puts the edit inside the field `area` (the owner's client pixels), or
    /// hides it.
    pub fn place(&self, area: Option<Rect>) {
        let Some(area) = area.filter(|area| area.w > 0.0) else {
            self.edit.show(false);
            return;
        };
        let height = self.edit.scale(18.0).round();
        self.edit.move_to(
            (area.x + self.edit.scale(28.0)) as i32,
            (area.y + (area.h - height) / 2.0) as i32,
            (area.w - self.edit.scale(36.0)) as i32,
            height as i32,
        );
        self.edit.show(true);
    }

    /// The field and its magnifier, at `area` of what `p` paints; the edit is
    /// lit while `focused`.
    pub fn paint(p: &mut Gdi, area: Rect, focused: bool, scale: f32, colors: &Palette) {
        let edge = if focused {
            colors.accent
        } else {
            colors.border
        };
        field(p, area, 5.0 * scale, edge, colors.field);
        let icon = Rect::new(area.x + 6.0 * scale, area.y, 20.0 * scale, area.h);
        p.text(
            icon,
            "\u{E71C}",
            Font::Icon,
            10.0 * scale,
            colors.dim,
            Align::Center,
        );
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        self.edit.set_dpi(dpi);
    }

    /// The dark or light look.
    pub fn set_theme(&mut self, ux: &UxDark, dark: bool, colors: Palette) {
        self.edit.set_theme(ux, dark, colors);
    }

    /// `WM_CTLCOLOREDIT` for the box: our colours, whatever the theme does.
    pub fn ctl_color(&self, hdc: HDC) -> LRESULT {
        self.edit.ctl_color(hdc)
    }

    /// The keys to the box, its text selected.
    pub fn focus(&self) {
        self.edit.focus();
        self.edit.select(0, -1);
    }

    pub fn has_focus(&self) -> bool {
        self.edit.has_focus()
    }

    pub fn text(&self) -> String {
        self.edit.text()
    }

    /// Shows `text`; nothing happens if it already does.
    pub fn set_text(&self, text: &str) {
        if self.text() != text {
            self.edit.set_text(text);
            // Painted while the owner was busy: once more, in its colours.
            y_core::window::invalidate(self.edit.hwnd(), None);
        }
    }
}

/// Hands the keys the owner decides on to it.
unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    parent: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN {
        let key = wparam.0 as u16;
        if key == VK_ESCAPE.0 || key == VK_RETURN.0 || key == VK_DOWN.0 || key == VK_TAB.0 {
            y_core::window::post(HWND(parent as _), WM_FILTER_KEY, wparam, LPARAM(0));
            return LRESULT(0);
        }
    }
    if msg == WM_CHAR && matches!(wparam.0, 0x09 | 0x0D | 0x1B) {
        return LRESULT(0);
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
