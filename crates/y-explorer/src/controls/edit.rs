//! An edit control with a font and colours of its own: what the filter box,
//! the go-to box and a rename box have in common. Which keys the owner hears of
//! is each one's subclass, on [`EditBox::hwnd`].

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, HBRUSH, HDC, HFONT, SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETSEL, SetWindowTheme};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetWindowTextLengthW, HWND_TOP, SW_HIDE, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SendMessageW, SetWindowPos, WINDOW_STYLE, WM_SETFONT, WM_THEMECHANGED,
};
use windows::core::{Owned, PCWSTR, Result, w};
use y_core::frame::Palette;
use y_core::window;

use super::dark::UxDark;
use super::paint::colorref;
use super::text::{message_font, wide};

pub struct EditBox {
    edit: HWND,
    font: Owned<HFONT>,
    brush: Owned<HBRUSH>,
    colors: Palette,
    dpi: u32,
}

fn font(dpi: u32) -> Owned<HFONT> {
    // SAFETY: a new font, ours alone.
    unsafe { Owned::new(message_font(dpi)) }
}

fn brush(colors: &Palette) -> Owned<HBRUSH> {
    // SAFETY: a new brush, ours alone.
    unsafe { Owned::new(CreateSolidBrush(colorref(colors.field))) }
}

impl EditBox {
    /// A hidden edit control, child of `parent`, whose notifications carry
    /// `id`; it scrolls sideways, `style` adding to that.
    ///
    /// # Errors
    ///
    /// The control cannot be made.
    pub fn new(
        parent: HWND,
        id: i32,
        style: WINDOW_STYLE,
        dpi: u32,
        colors: Palette,
    ) -> Result<Self> {
        let edit = window::Control::child(w!("EDIT"), parent)
            .style(style)
            .id(id as isize)
            .create()?;
        let made = Self {
            edit,
            font: font(dpi),
            brush: brush(&colors),
            colors,
            dpi,
        };
        made.send_font();
        Ok(made)
    }

    /// The control, to subclass it or to tell its notifications from
    /// another's.
    #[must_use]
    pub fn hwnd(&self) -> HWND {
        self.edit
    }

    #[must_use]
    pub fn dpi(&self) -> u32 {
        self.dpi
    }

    #[must_use]
    pub fn colors(&self) -> Palette {
        self.colors
    }

    /// `value` pixels at 96 DPI, at the box's.
    #[must_use]
    pub fn scale(&self, value: f32) -> f32 {
        value * self.dpi as f32 / 96.0
    }

    fn send_font(&self) {
        // SAFETY: our own child; the font lives as long as the box.
        unsafe {
            SendMessageW(
                self.edit,
                WM_SETFONT,
                Some(WPARAM(self.font.0 as usize)),
                Some(LPARAM(1)),
            );
        }
    }

    pub fn set_dpi(&mut self, dpi: u32) {
        if dpi == self.dpi {
            return;
        }
        self.dpi = dpi;
        // The old one goes once the control has the new one.
        let _old = std::mem::replace(&mut self.font, font(dpi));
        self.send_font();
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
        // SAFETY: our own child; the name is NUL-terminated.
        unsafe {
            // A control left unthemed still has our colours.
            let _ = SetWindowTheme(self.edit, name, PCWSTR::null());
            SendMessageW(self.edit, WM_THEMECHANGED, None, None);
        }
        self.brush = brush(&colors);
    }

    /// `WM_CTLCOLOREDIT` for the box: our colours, whatever the theme does.
    #[must_use]
    pub fn ctl_color(&self, hdc: HDC) -> LRESULT {
        // SAFETY: the DC the edit control is painting with.
        unsafe {
            SetTextColor(hdc, colorref(self.colors.text));
            SetBkColor(hdc, colorref(self.colors.field));
        }
        LRESULT(self.brush.0 as isize)
    }

    /// The grey text shown while it is empty.
    pub fn set_cue(&self, cue: &str) {
        let cue = wide(cue);
        // SAFETY: our own child; a NUL-terminated text that outlives the call.
        unsafe {
            SendMessageW(
                self.edit,
                EM_SETCUEBANNER,
                Some(WPARAM(1)),
                Some(LPARAM(cue.as_ptr() as isize)),
            );
        }
    }

    pub fn show(&self, shown: bool) {
        window::show(self.edit, if shown { SW_SHOW } else { SW_HIDE });
    }

    /// Moves it, in the owner's client pixels; shown or hidden, it stays so.
    pub fn move_to(&self, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: our own child. A failure leaves it where it was.
        let _ = unsafe {
            SetWindowPos(
                self.edit,
                None,
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }

    /// Shows it there, over its siblings.
    pub fn show_over(&self, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: our own child. A failure leaves it hidden.
        let _ = unsafe {
            SetWindowPos(
                self.edit,
                Some(HWND_TOP),
                x,
                y,
                width,
                height,
                SWP_SHOWWINDOW,
            )
        };
    }

    #[must_use]
    pub fn text(&self) -> String {
        window::text(self.edit)
    }

    pub fn set_text(&self, text: &str) {
        window::set_text(self.edit, text);
    }

    /// Selects from `start` to `end`, in UTF-16 units; `0, -1` is all of it.
    pub fn select(&self, start: usize, end: isize) {
        // SAFETY: our own child.
        unsafe {
            SendMessageW(self.edit, EM_SETSEL, Some(WPARAM(start)), Some(LPARAM(end)));
        }
    }

    pub fn caret_to_end(&self) {
        // SAFETY: our own child.
        let length = unsafe { GetWindowTextLengthW(self.edit) };
        self.select(length as usize, length as isize);
    }

    /// The keys to the box.
    pub fn focus(&self) {
        window::focus(self.edit);
    }

    #[must_use]
    pub fn has_focus(&self) -> bool {
        // SAFETY: a plain query.
        unsafe { GetFocus() == self.edit }
    }

    /// Takes the control away, for a box made for one use: gone from sight
    /// now, destroyed with its font once this message is over, as it may be
    /// the box's own. A box merely dropped leaves its control to its parent.
    pub fn destroy(self) {
        self.show(false);
        window::defer(move || {
            // All of the box: a closure takes only the fields it names, and
            // the font must outlive the control.
            let held = self;
            // SAFETY: our own child. One that stays goes with its parent.
            let _ = unsafe { DestroyWindow(held.edit) };
        });
    }
}
