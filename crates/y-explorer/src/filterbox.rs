//! The "Filter" box of a toolbar: an edit control with a cue, in a field with
//! a magnifier. The owner window is told of its text by `WM_COMMAND`
//! (`EN_CHANGE`, with the box's id), and of Esc, Enter, Down and Tab, which
//! are never typed, by [`WM_FILTER_KEY`]. What the text does is the owner's
//! (`list::read::filter_matches` is the suite's way of matching it).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, HBRUSH, HDC, HFONT, SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETSEL, SetWindowTheme};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_TAB,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    ES_AUTOHSCROLL, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowPos,
    WINDOW_STYLE, WM_CHAR, WM_KEYDOWN, WM_SETFONT, WM_THEMECHANGED,
};
use windows::core::{PCWSTR, Result, w};
use y_core::frame::Palette;

use crate::controls::dark::UxDark;
use crate::controls::paint::{Align, Font, Gdi, Rect, colorref};
use crate::controls::text::{message_font, wide};
use crate::pathbar::field;
pub use crate::win_msgs::WM_FILTER_KEY;

pub struct FilterBox {
    edit: HWND,
    font: HFONT,
    brush: HBRUSH,
    colors: Palette,
    dpi: u32,
}

impl FilterBox {
    /// A hidden box, child of `parent`: [`place`](Self::place) shows it.
    ///
    /// # Errors
    ///
    /// The control cannot be made.
    pub fn new(parent: HWND, id: i32, dpi: u32, colors: Palette) -> Result<Self> {
        let edit = y_core::window::Control::child(w!("EDIT"), parent)
            .style(WINDOW_STYLE(ES_AUTOHSCROLL as u32))
            .id(id as isize)
            .create()?;
        // SAFETY: our own child and a procedure that outlives it.
        let _ = unsafe { SetWindowSubclass(edit, Some(subclass), 2, parent.0 as usize) };
        let filter = Self {
            edit,
            font: message_font(dpi),
            // SAFETY: a brush of ours, deleted on drop.
            brush: unsafe { CreateSolidBrush(colorref(colors.field)) },
            colors,
            dpi,
        };
        filter.send_font();
        let cue = wide("Filter");
        // SAFETY: our own child; the cue outlives the call.
        unsafe {
            SendMessageW(
                edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(cue.as_ptr() as isize)),
            );
        }
        Ok(filter)
    }

    fn send_font(&self) {
        // SAFETY: our own child; the font outlives its use.
        unsafe {
            SendMessageW(
                self.edit,
                WM_SETFONT,
                Some(WPARAM(self.font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }

    fn s(&self, value: f32) -> f32 {
        value * self.dpi as f32 / 96.0
    }

    /// Puts the edit inside the field `area` (the owner's client pixels), or
    /// hides it.
    pub fn place(&self, area: Option<Rect>) {
        let Some(area) = area.filter(|area| area.w > 0.0) else {
            y_core::window::show(self.edit, SW_HIDE);
            return;
        };
        let height = self.s(18.0).round();
        // SAFETY: our own child.
        let _ = unsafe {
            SetWindowPos(
                self.edit,
                None,
                (area.x + self.s(28.0)) as i32,
                (area.y + (area.h - height) / 2.0) as i32,
                (area.w - self.s(36.0)) as i32,
                height as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        y_core::window::show(self.edit, SW_SHOW);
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
        if dpi == self.dpi {
            return;
        }
        self.dpi = dpi;
        let old = std::mem::replace(&mut self.font, message_font(dpi));
        self.send_font();
        // SAFETY: a font of ours, no longer selected anywhere.
        let _ = unsafe { DeleteObject(old.into()) };
    }

    /// The dark or light look.
    pub fn set_theme(&mut self, ux: &UxDark, dark: bool, colors: Palette) {
        self.colors = colors;
        ux.allow_for_window(self.edit, dark);
        let name = wide("DarkMode_CFD");
        let name = if dark {
            PCWSTR(name.as_ptr())
        } else {
            PCWSTR::null()
        };
        // SAFETY: our own child and objects; the name is NUL-terminated.
        unsafe {
            let _ = SetWindowTheme(self.edit, name, PCWSTR::null());
            SendMessageW(self.edit, WM_THEMECHANGED, None, None);
            let _ = DeleteObject(self.brush.into());
            self.brush = CreateSolidBrush(colorref(colors.field));
        }
    }

    /// `WM_CTLCOLOREDIT` for the box: our colours, whatever the theme does.
    pub fn ctl_color(&self, hdc: HDC) -> LRESULT {
        // SAFETY: the DC the edit control is painting with.
        unsafe {
            SetTextColor(hdc, colorref(self.colors.text));
            SetBkColor(hdc, colorref(self.colors.field));
        }
        LRESULT(self.brush.0 as isize)
    }

    /// The keys to the box, its text selected.
    pub fn focus(&self) {
        y_core::window::focus(self.edit);
        // SAFETY: our own child.
        unsafe { SendMessageW(self.edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
    }

    pub fn has_focus(&self) -> bool {
        // SAFETY: a plain query.
        unsafe { GetFocus() == self.edit }
    }

    pub fn text(&self) -> String {
        y_core::window::text(self.edit)
    }

    /// Shows `text`; nothing happens if it already does.
    pub fn set_text(&self, text: &str) {
        if self.text() != text {
            y_core::window::set_text(self.edit, text);
            // Painted while the owner was busy: once more, in its colours.
            y_core::window::invalidate(self.edit, None);
        }
    }
}

impl Drop for FilterBox {
    fn drop(&mut self) {
        // SAFETY: GDI objects of ours; the edit goes with its parent.
        unsafe {
            let _ = DeleteObject(self.font.into());
            let _ = DeleteObject(self.brush.into());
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
