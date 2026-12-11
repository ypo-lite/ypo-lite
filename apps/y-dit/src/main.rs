//! Y-Dit — a small text editor with a very small memory footprint.
//!
//! Plan: `docs/design/plan.md`. For now: a window with the shared title bar
//! and tabs of `y_core::frame`, and empty documents.

#![windows_subsystem = "windows"]

mod app;
mod identity;
mod view;

use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, DispatchMessageW, GetMessageW, MSG, TranslateMessage, WINDOW_EX_STYLE,
    WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};
use y_core::window::{self, WindowSpec};

/// The class of a y-dit window.
pub const CLASS: &str = "YpoLite.YDit.Main";

fn main() -> windows::core::Result<()> {
    identity::init();
    let spec = WindowSpec::new(CLASS, "y-dit")
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
        .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (1100, 720));
    let hwnd = window::create(&spec, Box::new(app::App::new()))?;
    window::show(hwnd, windows::Win32::UI::WindowsAndMessaging::SW_SHOW);

    let mut msg = MSG::default();
    // SAFETY: the standard message loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
