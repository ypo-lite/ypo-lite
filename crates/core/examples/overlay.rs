//! A simple overlay: a rounded, translucent message in the middle of the
//! screen, gone after three seconds.
//!
//! ```text
//! cargo run -p y-core --example overlay
//! ```

#![windows_subsystem = "windows"]

use windows::Win32::UI::WindowsAndMessaging::WM_TIMER;
use y_core::app::TrayApp;
use y_core::monitor::Monitor;
use y_core::overlay::{Color, Font, Overlay, OverlaySpec, TextAlign};
use y_core::prelude::*;
use y_core::window;

const APP: AppInfo = AppInfo::new("Overlay example", "YpoLite.Example.Overlay");

const TIMER: usize = 1;

#[derive(Default)]
struct Example {
    overlay: Option<Overlay>,
}

/// Draws the message and shows it on the monitor the mouse is on.
fn message() -> Result<Overlay> {
    let spec = OverlaySpec::new("YpoLite.Example.Overlay.Window", (360, 90));
    let mut overlay = Overlay::new(&spec)?;

    let area = overlay.bounds();
    let font = Font::new("Segoe UI", 28, false)?;
    let canvas = overlay.canvas_mut();
    // In this order: the panel, the text, then the corners.
    canvas.clear(Color::rgba(24, 24, 28, 235));
    canvas.draw_text(
        "Hello from y-core",
        area,
        &font,
        Color::WHITE,
        TextAlign::Centre,
    )?;
    canvas.round_corners(12);

    let monitor = Monitor::from_cursor()?;
    overlay.show_at(monitor.centre(overlay.size()))?;
    Ok(overlay)
}

impl TrayApp for Example {
    fn on_create(&mut self, hwnd: HWND) -> Result<()> {
        self.overlay = Some(message()?);
        window::set_timer(hwnd, TIMER, 3000);
        Ok(())
    }

    fn on_message(
        &mut self,
        _hwnd: HWND,
        msg: u32,
        _wparam: WPARAM,
        _lparam: LPARAM,
    ) -> Option<LRESULT> {
        if msg != WM_TIMER {
            return None;
        }
        window::quit(0);
        Some(LRESULT(0))
    }
}

fn main() -> ! {
    y_core::app::start(&APP, || Example::default().into_handler(&APP))
}
