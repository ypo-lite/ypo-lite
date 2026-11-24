//! Our own status bar (a decision of the phase 1 plan: the common control
//! stays light in dark mode). One line of text at the bottom of the client
//! area, in the strip's colours, in a back buffer of its own size.

use windows::Win32::Graphics::Gdi::HDC;

use crate::ui::frame::Palette;
use crate::ui::paint::{Align, Font, Gdi, Rect};

/// Height in device-independent pixels.
const HEIGHT: f32 = 26.0;

pub struct StatusBar {
    painter: Gdi,
    text: String,
}

impl StatusBar {
    pub fn new() -> Self {
        Self {
            painter: Gdi::new(),
            text: String::new(),
        }
    }

    /// The height in physical pixels at `scale`.
    pub fn height(scale: f32) -> i32 {
        (HEIGHT * scale).round() as i32
    }

    /// Whether the text changed.
    pub fn set_text(&mut self, text: &str) -> bool {
        if self.text == text {
            return false;
        }
        self.text = text.to_string();
        true
    }

    /// Paints the bar at row `y` of `hdc`, `width` wide.
    pub fn paint(&mut self, hdc: HDC, y: i32, width: i32, scale: f32, colors: &Palette) {
        let height = Self::height(scale);
        let p = &mut self.painter;
        p.begin(width, height, colors.strip);
        p.clear(colors.strip);
        // A hairline between the body and the bar.
        p.fill(
            Rect::new(0.0, 0.0, width as f32, 1.0),
            0.0,
            colors.dim.with_alpha(50),
        );
        let pad = 12.0 * scale;
        p.text(
            Rect::new(
                pad,
                1.0,
                (width as f32 - 2.0 * pad).max(0.0),
                height as f32 - 1.0,
            ),
            &self.text,
            Font::Ui,
            12.0 * scale,
            colors.text,
            Align::Left,
        );
        p.end_at(hdc, 0, y);
    }
}
