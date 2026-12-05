//! Our own status bar (a decision of the phase 1 plan: the common control
//! stays light in dark mode). One line of text at the bottom of the client
//! area, in the strip's colours, in a back buffer of its own size, and at its
//! right the **View button** (`docs/design/display-plan.md`, step 1): the
//! tab's layout, a click opens the view menu.

use windows::Win32::Graphics::Gdi::HDC;

use crate::ui::frame::Palette;
use y_plore::controls::paint::{Align, Font, Gdi, Rect, glyph};

/// Height in device-independent pixels.
const HEIGHT: f32 = 26.0;
/// Room at the bar's ends, and between the text and the button.
const PAD: f32 = 12.0;

pub struct StatusBar {
    painter: Gdi,
    text: String,
    /// The button's picture (a glyph of the icon font) and word.
    button: (&'static str, &'static str),
    /// The button's place in the bar, as last painted: x and width in
    /// physical pixels (it fills the bar's height).
    button_at: (i32, i32),
    hover: bool,
    /// The menu is open: the button shows it.
    open: bool,
}

impl StatusBar {
    pub fn new() -> Self {
        Self {
            painter: Gdi::new(),
            text: String::new(),
            button: (glyph::VIEW_DETAILS, "Details"),
            button_at: (0, 0),
            hover: false,
            open: false,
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

    /// What the View button shows; whether it changed.
    pub fn set_button(&mut self, picture: &'static str, word: &'static str) -> bool {
        let changed = self.button != (picture, word);
        self.button = (picture, word);
        changed
    }

    /// Whether `x` (the window's) is on the button. The caller knows the
    /// point is in the bar.
    pub fn on_button(&self, x: i32) -> bool {
        let (left, width) = self.button_at;
        width > 0 && x >= left && x < left + width
    }

    /// The button's left and right edges, in the window's x.
    pub fn button_span(&self) -> (i32, i32) {
        (self.button_at.0, self.button_at.0 + self.button_at.1)
    }

    /// The pointer is over the button or not; whether that changed.
    pub fn set_hover(&mut self, hover: bool) -> bool {
        std::mem::replace(&mut self.hover, hover) != hover
    }

    /// The view menu opened or closed; whether that changed.
    pub fn set_open(&mut self, open: bool) -> bool {
        std::mem::replace(&mut self.open, open) != open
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
        let pad = PAD * scale;
        // The button, measured: picture, word, chevron.
        let (picture, word) = self.button;
        let icon_size = 13.0 * scale;
        let text_size = 12.0 * scale;
        let chevron_size = 8.0 * scale;
        let gap = 6.0 * scale;
        let inner = 8.0 * scale;
        let word_width = p.text_width(word, Font::Ui, text_size);
        let button_w = (inner + icon_size + gap + word_width + gap + chevron_size + inner).ceil();
        let button_x = (width as f32 - pad / 2.0 - button_w).max(0.0);
        self.button_at = (button_x as i32, button_w as i32);
        let face = Rect::new(button_x, 3.0 * scale, button_w, height as f32 - 6.0 * scale);
        if self.open {
            p.fill(face, 4.0 * scale, colors.selection.with_alpha(120));
        } else if self.hover {
            p.fill(face, 4.0 * scale, colors.hover);
        }
        let mut x = button_x + inner;
        let row = |x: f32, w: f32| Rect::new(x, 1.0, w, height as f32 - 1.0);
        p.text(
            row(x, icon_size),
            picture,
            Font::Icon,
            icon_size,
            colors.text,
            Align::Center,
        );
        x += icon_size + gap;
        p.text(
            row(x, word_width + 1.0),
            word,
            Font::Ui,
            text_size,
            colors.text,
            Align::Left,
        );
        x += word_width + gap;
        p.text(
            row(x, chevron_size),
            glyph::CHEVRON_DOWN,
            Font::Icon,
            chevron_size,
            colors.dim,
            Align::Center,
        );
        // The text, cut before the button, never under it.
        p.text(
            Rect::new(
                pad,
                1.0,
                (button_x - 2.0 * pad).max(0.0),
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
