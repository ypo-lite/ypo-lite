//! What the popup and the button that opens it look like.

use std::borrow::Cow;

use y_core::frame::Palette;

use super::grid::{Face, Grid, Item, KNOB, PAD, Track, WIDTH};
use crate::controls::paint::{Align, Font, Gdi, Rect, Rgba, glyph};

/// Paints the menu's parts, with what it reads of the menu borrowed beside
/// the painter.
pub(super) struct ItemPainter<'a> {
    pub(super) p: &'a mut Gdi,
    pub(super) scale: f32,
    pub(super) colors: Palette,
    pub(super) hover: Option<u32>,
    /// The keyboard's item, when the keyboard is in use.
    pub(super) focus: Option<u32>,
}

impl ItemPainter<'_> {
    fn s(&self, v: f32) -> f32 {
        v * self.scale
    }

    fn to_px(&self, (x, y, w, h): (f32, f32, f32, f32)) -> Rect {
        let scale = self.scale;
        Rect::new(x * scale, y * scale, w * scale, h * scale)
    }

    /// The titles, the rows' labels and the lines.
    pub(super) fn labels(&mut self, grid: &Grid) {
        let colors = self.colors;
        for (text, area, size) in &grid.texts {
            let (area, size) = (self.to_px(*area), *size);
            self.p
                .text(area, text, Font::Ui, self.s(size), colors.dim, Align::Left);
        }
        for &y in &grid.lines {
            let line = self.to_px((PAD, y, WIDTH - 2.0 * PAD, 1.0 / self.scale));
            self.p.fill(line, 0.0, colors.border);
        }
    }

    /// A slider: its line, filled up to the knob, its marks and its knob.
    pub(super) fn track(&mut self, track: &Track) {
        let colors = self.colors;
        let (x, y, w, h) = track.area;
        let (from, length, middle) = (x + KNOB / 2.0, w - KNOB, y + h / 2.0);
        let line = self.to_px((from, middle - 1.5, length, 3.0));
        self.p.fill(line, self.s(1.5), colors.border);
        let done = self.to_px((from, middle - 1.5, length * track.at, 3.0));
        self.p.fill(done, self.s(1.5), colors.accent);
        for &mark in &track.marks {
            let tick = self.to_px((from + length * mark - 0.5, middle + 4.0, 1.0, 5.0));
            self.p.fill(tick, 0.0, colors.dim);
        }
        let knob = (from + length * track.at - KNOB / 2.0, middle - KNOB / 2.0);
        let knob = self.to_px((knob.0, knob.1, KNOB, KNOB));
        self.p.fill(knob, self.s(KNOB / 2.0), colors.accent);
    }

    /// One item: its background, then its face.
    pub(super) fn item(&mut self, item: &Item) {
        let colors = self.colors;
        let area = self.to_px(item.area);
        let lit = item.on && !matches!(item.face, Face::Check(..));
        let face = Rect::new(
            area.x + self.s(1.0),
            area.y + self.s(1.0),
            area.w - self.s(2.0),
            area.h - self.s(2.0),
        );
        let (round, ring) = (self.s(5.0), self.s(6.0));
        if self.focus == Some(item.id) {
            // The focus: a ring of the accent colour.
            self.p.fill(area, ring, colors.accent);
            self.p.fill(face, round, colors.body);
        }
        if lit {
            self.p.fill(face, round, colors.selection);
        } else if self.hover == Some(item.id) {
            self.p.fill(face, round, colors.hover);
        }
        let text = if lit {
            Rgba::rgb(0xFFFFFF)
        } else {
            colors.text
        };
        match &item.face {
            Face::Tile(picture, word) => {
                let (y6, y30) = (area.y + self.s(6.0), area.y + self.s(30.0));
                let (h24, h18, big, ui) = (self.s(24.0), self.s(18.0), self.s(18.0), self.s(12.0));
                self.p.text(
                    Rect::new(area.x, y6, area.w, h24),
                    picture,
                    Font::Icon,
                    big,
                    text,
                    Align::Center,
                );
                self.p.text(
                    Rect::new(area.x, y30, area.w, h18),
                    word,
                    Font::Ui,
                    ui,
                    text,
                    Align::Center,
                );
            }
            Face::Word(word) => self.word(area, word, text),
            Face::Arrow(down) => {
                let arrow = if *down {
                    glyph::ARROW_DOWN
                } else {
                    glyph::ARROW_UP
                };
                let size = self.s(12.0);
                self.p
                    .text(area, arrow, Font::Icon, size, text, Align::Center);
            }
            Face::Check(label, keys) => self.check_row(area, item.on, label, keys),
        }
    }

    /// A button's word, in its middle.
    fn word(&mut self, area: Rect, word: &str, color: Rgba) {
        let size = self.s(12.0);
        self.p
            .text(area, word, Font::Ui, size, color, Align::Center);
    }

    /// A check row: its box, its label and its keys.
    fn check_row(&mut self, area: Rect, on: bool, label: &str, keys: &str) {
        let colors = self.colors;
        let check = if on {
            glyph::CHECKBOX_ON
        } else {
            glyph::CHECKBOX
        };
        let (s4, box_w) = (self.s(4.0), self.s(28.0));
        let (s14, s12, s11) = (self.s(14.0), self.s(12.0), self.s(11.0));
        let (label_w, keys_x, keys_w) = (self.s(160.0), self.s(60.0), self.s(52.0));
        self.p.text(
            Rect::new(area.x + s4, area.y, box_w, area.h),
            check,
            Font::Icon,
            s14,
            colors.text,
            Align::Center,
        );
        self.p.text(
            Rect::new(area.x + s4 + box_w + s4, area.y, label_w, area.h),
            label,
            Font::Ui,
            s12,
            colors.text,
            Align::Left,
        );
        self.p.text(
            Rect::new(area.x + area.w - keys_x, area.y, keys_w, area.h),
            keys,
            Font::Ui,
            s11,
            colors.dim,
            Align::Left,
        );
    }
}

// --- The button that opens it -----------------------------------------------------

/// The View button's face.
pub struct Button {
    /// A glyph of the icon font, and a word.
    pub picture: &'static str,
    pub word: Cow<'static, str>,
    pub hover: bool,
    /// The popup is open: the button shows it.
    pub open: bool,
}

/// Space at each side of the button's content, at 96 DPI.
const INNER: f32 = 8.0;
const BETWEEN: f32 = 6.0;
const ICON: f32 = 13.0;
const LETTERS: f32 = 12.0;
const CHEVRON: f32 = 8.0;

impl Button {
    /// How wide it is, in physical pixels.
    pub fn width(&self, p: &mut Gdi, scale: f32) -> f32 {
        let word = p.text_width(&self.word, Font::Ui, LETTERS * scale);
        ((INNER + ICON + BETWEEN + BETWEEN + CHEVRON + INNER) * scale + word).ceil()
    }

    /// Paints picture, word and chevron from `left`, in a bar `height` tall
    /// whose top is at 0.
    pub fn paint(&self, p: &mut Gdi, left: f32, height: f32, scale: f32, colors: &Palette) {
        let width = self.width(p, scale);
        let face = Rect::new(left, 3.0 * scale, width, height - 6.0 * scale);
        if self.open {
            p.fill(face, 4.0 * scale, colors.selection.with_alpha(120));
        } else if self.hover {
            p.fill(face, 4.0 * scale, colors.hover);
        }
        let (icon, letters, chevron) = (ICON * scale, LETTERS * scale, CHEVRON * scale);
        let gap = BETWEEN * scale;
        let row = |x: f32, w: f32| Rect::new(x, 1.0, w, height - 1.0);
        let mut x = left + INNER * scale;
        p.text(
            row(x, icon),
            self.picture,
            Font::Icon,
            icon,
            colors.text,
            Align::Center,
        );
        x += icon + gap;
        let word = p.text_width(&self.word, Font::Ui, letters);
        p.text(
            row(x, word + 1.0),
            &self.word,
            Font::Ui,
            letters,
            colors.text,
            Align::Left,
        );
        x += word + gap;
        p.text(
            row(x, chevron),
            glyph::CHEVRON_DOWN,
            Font::Icon,
            chevron,
            colors.dim,
            Align::Center,
        );
    }
}
