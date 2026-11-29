//! The window's caption in the theme chosen.

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::core::BOOL;

pub fn set_dark(window: HWND, dark: bool) {
    let value = BOOL::from(dark);
    // SAFETY: our own window; the attribute takes a BOOL of that size.
    let _ = unsafe {
        DwmSetWindowAttribute(
            window,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const value).cast(),
            size_of_val(&value) as u32,
        )
    };
}
