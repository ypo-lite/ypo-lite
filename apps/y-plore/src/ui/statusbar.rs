//! Our own status bar (a decision of the phase 1 plan: the common control
//! stays light in dark mode). One line of text at the bottom of the client
//! area, in the strip's colours, in a back buffer of its own size, and at its
//! right the **View button** (`docs/design/display-views.md`, step 1): the
//! tab's layout, a click opens the view menu.
//!
//! With two panes (`docs/design/dual-pane.md`, DP11) the text is in two
//! sections, split where the panes are, the other pane's dimmed; a section
//! too narrow for its text gives up pieces of it (`fit`).

use windows::Win32::Graphics::Gdi::HDC;

use crate::ui::frame::Palette;
use y_plore::controls::paint::{Align, Font, Gdi, Rect, glyph};

/// Height in device-independent pixels.
const HEIGHT: f32 = 26.0;
/// Room at the bar's ends, and between the text and the button.
const PAD: f32 = 12.0;

/// A piece of a section's text.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub text: String,
    /// What goes between it and the piece before it.
    pub before: &'static str,
    /// When it gives up its room in a narrow section: the highest first;
    /// 0 never.
    pub gives_up: u8,
}

impl Piece {
    pub fn new(text: impl Into<String>, before: &'static str, gives_up: u8) -> Self {
        Self {
            text: text.into(),
            before,
            gives_up,
        }
    }
}

/// The text of one pane.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Section {
    pub pieces: Vec<Piece>,
    /// Not the focus pane's: in the dim colour.
    pub dim: bool,
}

/// The pieces joined, as many given up (highest `gives_up` first) as it
/// takes for the text to be at most `room` wide as `width` measures it.
pub fn fit(pieces: &[Piece], room: f32, mut width: impl FnMut(&str) -> f32) -> String {
    let mut kept: Vec<&Piece> = pieces.iter().collect();
    loop {
        let mut text = String::new();
        for (index, piece) in kept.iter().enumerate() {
            if index > 0 {
                text += piece.before;
            }
            text += &piece.text;
        }
        let worst = kept
            .iter()
            .enumerate()
            .filter(|(_, piece)| piece.gives_up > 0)
            .max_by_key(|(index, piece)| (piece.gives_up, *index))
            .map(|(index, _)| index);
        match worst {
            Some(index) if width(&text) > room => {
                kept.remove(index);
            }
            _ => return text,
        }
    }
}

pub struct StatusBar {
    painter: Gdi,
    /// One section per pane shown.
    sections: Vec<Section>,
    /// Where the second section begins (the window's x), with two.
    split: Option<i32>,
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
            sections: Vec::new(),
            split: None,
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

    /// The sections, and where the second one begins; whether that changed.
    pub fn set_sections(&mut self, sections: Vec<Section>, split: Option<i32>) -> bool {
        if self.sections == sections && self.split == split {
            return false;
        }
        self.sections = sections;
        self.split = split;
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
        // The texts, each in its section, the last cut before the button,
        // never under it.
        let end = button_x - pad;
        let spans: Vec<(f32, f32)> = match self.split {
            Some(split) if self.sections.len() > 1 => {
                let split = (split as f32).min(end);
                // A hairline where the panes meet.
                p.fill(
                    Rect::new(split, 6.0 * scale, 1.0, height as f32 - 12.0 * scale),
                    0.0,
                    colors.dim.with_alpha(80),
                );
                vec![(pad, split - pad), (split + pad, end)]
            }
            _ => vec![(pad, end)],
        };
        for (section, (left, right)) in self.sections.iter().zip(spans) {
            let room = (right - left).max(0.0);
            let text = fit(&section.pieces, room, |t| {
                p.text_width(t, Font::Ui, text_size)
            });
            let color = if section.dim { colors.dim } else { colors.text };
            p.text(
                Rect::new(left, 1.0, room, height as f32 - 1.0),
                &text,
                Font::Ui,
                text_size,
                color,
                Align::Left,
            );
        }
        p.end_at(hdc, 0, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One unit per character.
    fn width(text: &str) -> f32 {
        text.chars().count() as f32
    }

    fn pieces() -> Vec<Piece> {
        vec![
            Piece::new("12 items", "", 0),
            Piece::new("3 selected", " · ", 1),
            Piece::new("4 KB", " ", 3),
            Piece::new("git: main", " · ", 2),
        ]
    }

    #[test]
    fn a_narrow_section_gives_up_the_size_then_git_then_the_selection() {
        let all = "12 items · 3 selected 4 KB · git: main";
        assert_eq!(fit(&pieces(), 100.0, width), all);
        assert_eq!(
            fit(&pieces(), 35.0, width),
            "12 items · 3 selected · git: main"
        );
        assert_eq!(fit(&pieces(), 25.0, width), "12 items · 3 selected");
        assert_eq!(fit(&pieces(), 15.0, width), "12 items");
        // What never gives up stays, cut by the painting.
        assert_eq!(fit(&pieces(), 3.0, width), "12 items");
    }
}
