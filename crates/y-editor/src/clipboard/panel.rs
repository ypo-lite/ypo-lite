//! The clipboard's panel, at the right of the text: where its parts are and
//! how they are painted, unfolded (a list) or folded (a strip of numbers).
//! Painted by the window itself, like the status bar.

use windows::Win32::Graphics::Gdi::HDC;
use y_core::frame::Palette;
use y_core::paint::{Align, Font, Gdi, Rect};
use y_textedit::Area;

/// Sizes in device-independent pixels: the panel as it opens, the least it can
/// be dragged to, and the strip.
pub(crate) const WIDTH: f32 = 280.0;
pub(crate) const MIN_WIDTH: f32 = 180.0;
/// The widest a width kept from the last run is read as.
pub(crate) const MAX_KEPT_WIDTH: f32 = 2000.0;
pub(crate) const STRIP: f32 = 34.0;
const HEADER: f32 = 34.0;
const ROW: f32 = 46.0;
const STRIP_ROW: f32 = 30.0;
/// The left edge, dragged to set the width.
const EDGE: f32 = 5.0;
const PAD: f32 = 10.0;
const BUTTON: f32 = 28.0;
const TEXT: f32 = 13.0;
const DETAIL: f32 = 11.0;
const GLYPH: f32 = 13.0;
/// What is kept of an entry to show it.
const SHOWN: usize = 160;

/// What a row is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    /// What Windows' clipboard holds, apart from the list.
    System,
    /// An entry of the list, by its place in it.
    Entry(usize),
}

/// What is under a point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hit {
    /// The panel closed, and the internal clipboard off with it.
    Close,
    Fold,
    Unfold,
    Clear,
    /// The left edge.
    Edge,
    /// The row itself: what `paste` is to paste from now on.
    Pick(Row),
    /// Into the text, now.
    Paste(Row),
    /// An entry, to Windows' clipboard.
    Copy(usize),
    Delete(usize),
    /// Windows' text, into the list.
    Keep,
}

/// What a row says.
pub(crate) struct Entry {
    pub row: Row,
    pub text: String,
    pub detail: String,
}

impl Entry {
    pub(crate) fn of(row: Row, whole: &str) -> Self {
        let line = whole.lines().map(str::trim).find(|line| !line.is_empty());
        let text = match line {
            Some(line) => line
                .chars()
                .take(SHOWN)
                .map(|c| if c == '\t' { ' ' } else { c })
                .collect(),
            None => "(blank)".to_string(),
        };
        let lines = whole.lines().count();
        let size = match whole.len() {
            n if n < 1024 => format!("{n} bytes"),
            n if n < 1024 * 1024 => format!("{:.1} KB", n as f32 / 1024.0),
            n => format!("{:.1} MB", n as f32 / (1024.0 * 1024.0)),
        };
        let size = if lines > 1 {
            format!("{lines} lines, {size}")
        } else {
            size
        };
        let detail = match row {
            Row::System => format!("Windows clipboard, {size}"),
            Row::Entry(_) => size,
        };
        Self { row, text, detail }
    }
}

/// The panel while the program runs. Whether it is there at all is whether the
/// internal clipboard is on.
pub(crate) struct Panel {
    gdi: Gdi,
    pub folded: bool,
    /// Unfolded, in device-independent pixels.
    pub width: f32,
    /// The row the keys are on, and the first one shown.
    pub selected: usize,
    pub first: usize,
    pub hover: Option<Hit>,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            gdi: Gdi::default(),
            folded: false,
            width: WIDTH,
            selected: 0,
            first: 0,
            hover: None,
        }
    }
}

/// What the rows are painted with besides their words.
pub(crate) struct Marks<'a> {
    /// The entry `paste` takes.
    pub current: usize,
    /// The keys of `paste`.
    pub key: &'a str,
    /// The keys go to the list, not to the text.
    pub keys: bool,
    /// And the window has the focus: the list says so.
    pub focused: bool,
    /// The left edge is held.
    pub edge_held: bool,
}

/// The panel's place and what it holds, for the mouse and the painting.
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    pub area: Area,
    pub scale: f32,
    pub folded: bool,
}

/// The buttons of a row from the right; the first is always shown.
fn buttons(row: Row) -> &'static [(Hit, &'static str)] {
    const PASTE: &str = "\u{E77F}";
    match row {
        Row::System => &[(Hit::Paste(Row::System), PASTE), (Hit::Keep, "\u{E710}")],
        Row::Entry(_) => &[
            (Hit::Paste(Row::Entry(0)), PASTE),
            (Hit::Copy(0), "\u{E8C8}"),
            (Hit::Delete(0), "\u{E74D}"),
        ],
    }
}

/// `hit`, a button of the row kind, as the one of `row`.
fn of_row(hit: Hit, row: Row) -> Hit {
    match (hit, row) {
        (Hit::Paste(_), row) => Hit::Paste(row),
        (Hit::Copy(_), Row::Entry(i)) => Hit::Copy(i),
        (Hit::Delete(_), Row::Entry(i)) => Hit::Delete(i),
        (hit, _) => hit,
    }
}

/// The row a part is on.
fn row_of(hit: Hit) -> Option<Row> {
    match hit {
        Hit::Pick(row) | Hit::Paste(row) => Some(row),
        Hit::Copy(i) | Hit::Delete(i) => Some(Row::Entry(i)),
        Hit::Keep => Some(Row::System),
        _ => None,
    }
}

impl Layout {
    fn px(self, size: f32) -> i32 {
        (size * self.scale).round() as i32
    }

    pub(crate) fn holds(self, x: i32, y: i32) -> bool {
        let area = self.area;
        area.holds(x, y)
    }

    fn row_height(self) -> i32 {
        self.px(if self.folded { STRIP_ROW } else { ROW }).max(1)
    }

    /// The whole rows the panel has room for.
    pub(crate) fn visible(self) -> usize {
        let room = self.area.bottom - self.area.top - self.px(HEADER);
        (room / self.row_height()).max(1) as usize
    }

    /// The part at (`x`, `y`), `rows` being all of them and `first` the top
    /// one.
    pub(crate) fn hit(self, rows: &[Row], first: usize, x: i32, y: i32) -> Option<Hit> {
        if !self.holds(x, y) {
            return None;
        }
        let top = self.area.top + self.px(HEADER);
        if self.folded {
            if y < top {
                return Some(Hit::Unfold);
            }
            let row = rows.get(first + ((y - top) / self.row_height()) as usize)?;
            return Some(Hit::Pick(*row));
        }
        if x < self.area.left + self.px(EDGE) {
            return Some(Hit::Edge);
        }
        let from_right = (self.area.right - x) / self.px(BUTTON).max(1);
        if y < top {
            return match from_right {
                0 => Some(Hit::Close),
                1 => Some(Hit::Fold),
                2 | 3 => Some(Hit::Clear),
                _ => None,
            };
        }
        let row = *rows.get(first + ((y - top) / self.row_height()) as usize)?;
        let pressed = buttons(row).get(from_right as usize);
        Some(pressed.map_or(Hit::Pick(row), |&(hit, _)| of_row(hit, row)))
    }
}

impl Panel {
    /// Keeps the selected row among the `count` and in sight.
    pub(crate) fn follow(&mut self, count: usize, visible: usize) {
        self.selected = self.selected.min(count.saturating_sub(1));
        self.first = self.first.min(self.selected);
        self.first = self.first.max((self.selected + 1).saturating_sub(visible));
    }

    /// Moves the top row by `by`, the last page staying full.
    pub(crate) fn scroll(&mut self, by: isize, count: usize, visible: usize) {
        let last = count.saturating_sub(visible);
        self.first = self.first.saturating_add_signed(by).min(last);
    }

    /// Paints the panel; `entries` are all the rows.
    pub(crate) fn paint(
        &mut self,
        hdc: HDC,
        layout: Layout,
        colors: Palette,
        entries: &[Entry],
        marks: &Marks,
    ) {
        let area = layout.area;
        let (wide, high) = (area.right - area.left, area.bottom - area.top);
        self.gdi.begin(wide, high, colors.strip);
        self.gdi.clear(colors.strip);
        if layout.folded {
            self.paint_strip(layout, colors, entries, marks);
        } else {
            self.paint_list(layout, colors, entries, marks);
        }
        // The line that parts it from the text.
        let edge = Rect::new(0.0, 0.0, layout.scale.round().max(1.0), high as f32);
        let held = marks.edge_held || self.hover == Some(Hit::Edge);
        self.gdi
            .fill(edge, 0.0, if held { colors.accent } else { colors.border });
        if marks.focused {
            let line = (2.0 * layout.scale).round();
            let (wide, high) = (wide as f32, high as f32);
            for side in [
                Rect::new(0.0, 0.0, wide, line),
                Rect::new(0.0, high - line, wide, line),
                Rect::new(0.0, 0.0, line, high),
                Rect::new(wide - line, 0.0, line, high),
            ] {
                self.gdi.fill(side, 0.0, colors.accent);
            }
        }
        self.gdi.end_at(hdc, area.left, area.top);
        // As tall as the window: not kept.
        self.gdi.discard();
    }

    /// A button's place, lit while the pointer is on it.
    fn button(&mut self, at: Rect, hit: Hit, glyph: &str, size: f32, colors: Palette) {
        if self.hover == Some(hit) {
            let inside = Rect::new(
                at.x + 2.0,
                at.y + (at.h - at.w) / 2.0 + 2.0,
                at.w - 4.0,
                at.w - 4.0,
            );
            self.gdi.fill(inside, 4.0, colors.border);
        }
        self.gdi
            .text(at, glyph, Font::Icon, size, colors.text, Align::Center);
    }

    fn paint_header(&mut self, layout: Layout, colors: Palette, focused: bool) {
        let scale = layout.scale;
        let wide = (layout.area.right - layout.area.left) as f32;
        let button = (BUTTON * scale).round();
        let header = (HEADER * scale).round();
        let pad = PAD * scale;
        let title = Rect::new(pad, 0.0, wide - 4.0 * button - pad, header);
        let ink = if focused { colors.accent } else { colors.text };
        self.gdi.text(
            title,
            "Clipboard",
            Font::UiBold,
            TEXT * scale,
            ink,
            Align::Left,
        );
        let clear = Rect::new(wide - 4.0 * button, 0.0, 2.0 * button, header);
        if self.hover == Some(Hit::Clear) {
            self.gdi.fill(clear, 4.0 * scale, colors.hover);
        }
        self.gdi.text(
            clear,
            "Clear",
            Font::Ui,
            TEXT * scale,
            colors.dim,
            Align::Center,
        );
        let fold = Rect::new(wide - 2.0 * button, 0.0, button, header);
        self.button(fold, Hit::Fold, "\u{E76C}", GLYPH * scale * 0.8, colors);
        let close = Rect::new(wide - button, 0.0, button, header);
        self.button(close, Hit::Close, "\u{E8BB}", GLYPH * scale * 0.8, colors);
    }

    fn paint_list(&mut self, layout: Layout, colors: Palette, entries: &[Entry], marks: &Marks) {
        self.paint_header(layout, colors, marks.focused);
        let scale = layout.scale;
        let wide = (layout.area.right - layout.area.left) as f32;
        let header = (HEADER * scale).round();
        let row_high = layout.row_height() as f32;
        let shown = entries
            .iter()
            .enumerate()
            .skip(self.first)
            .take(layout.visible() + 1);
        for (index, entry) in shown {
            let y = header + (index - self.first) as f32 * row_high;
            let at = Rect::new(0.0, y, wide, row_high);
            let hovered = self.hover.and_then(row_of) == Some(entry.row);
            let selected = marks.keys && index == self.selected;
            if hovered || selected {
                self.gdi.fill(at, 0.0, colors.hover);
            }
            let current = entry.row == Row::Entry(marks.current);
            if current {
                self.gdi
                    .fill(Rect::new(0.0, y, 4.0 * scale, row_high), 0.0, colors.accent);
            }
            self.paint_row(
                layout,
                colors,
                entry,
                y,
                hovered || selected,
                current.then_some(marks.key),
            );
        }
        if entries.iter().all(|e| e.row == Row::System) {
            let pad = PAD * scale;
            let y = header + entries.len() as f32 * row_high + pad;
            let at = Rect::new(pad, y, wide - 2.0 * pad, 20.0 * scale);
            self.gdi.text(
                at,
                "Nothing copied yet",
                Font::Ui,
                TEXT * scale,
                colors.dim,
                Align::Left,
            );
        }
    }

    /// The words and the buttons of the row at `y`; `key` is said on the one
    /// `paste` takes.
    fn paint_row(
        &mut self,
        layout: Layout,
        colors: Palette,
        entry: &Entry,
        y: f32,
        lit: bool,
        key: Option<&str>,
    ) {
        let scale = layout.scale;
        let wide = (layout.area.right - layout.area.left) as f32;
        let (pad, button) = (PAD * scale, (BUTTON * scale).round());
        let row_high = layout.row_height() as f32;
        let all = buttons(entry.row);
        // Paste is always there; the others on the row under the hand.
        let count = if lit { all.len() } else { 1 };
        let room = wide - 2.0 * pad - count as f32 * button;
        let line = Rect::new(pad, y + 5.0 * scale, room, 20.0 * scale);
        self.gdi.text(
            line,
            &entry.text,
            Font::Ui,
            TEXT * scale,
            colors.text,
            Align::Left,
        );
        let detail = Rect::new(pad, y + 25.0 * scale, room, 16.0 * scale);
        match key {
            Some(key) => {
                let said = format!("{key}  \u{B7}  {}", entry.detail);
                self.gdi.text(
                    detail,
                    &said,
                    Font::UiBold,
                    DETAIL * scale,
                    colors.accent,
                    Align::Left,
                );
            }
            None => {
                self.gdi.text(
                    detail,
                    &entry.detail,
                    Font::Ui,
                    DETAIL * scale,
                    colors.dim,
                    Align::Left,
                );
            }
        }
        for (i, &(hit, glyph)) in all.iter().take(count).enumerate() {
            let place = Rect::new(wide - (i + 1) as f32 * button, y, button, row_high);
            self.button(place, of_row(hit, entry.row), glyph, GLYPH * scale, colors);
        }
        // What parts Windows' own from the list.
        if entry.row == Row::System {
            let under = Rect::new(0.0, y + row_high - 1.0, wide, scale.max(1.0));
            self.gdi.fill(under, 0.0, colors.border);
        }
    }

    /// Folded: the button that unfolds, then a number an entry.
    fn paint_strip(&mut self, layout: Layout, colors: Palette, entries: &[Entry], marks: &Marks) {
        let scale = layout.scale;
        let wide = (layout.area.right - layout.area.left) as f32;
        let header = (HEADER * scale).round();
        let top = Rect::new(0.0, 0.0, wide, header);
        self.button(top, Hit::Unfold, "\u{E76B}", GLYPH * scale * 0.8, colors);
        let row_high = layout.row_height() as f32;
        let shown = entries.iter().skip(self.first).take(layout.visible() + 1);
        for (place, entry) in shown.enumerate() {
            let Row::Entry(number) = entry.row else {
                continue;
            };
            let y = header + place as f32 * row_high;
            let cell = Rect::new(
                5.0 * scale,
                y + 3.0 * scale,
                wide - 10.0 * scale,
                row_high - 6.0 * scale,
            );
            let current = number == marks.current;
            if current {
                self.gdi.fill(cell, 4.0 * scale, colors.accent);
            } else if self.hover == Some(Hit::Pick(entry.row)) {
                self.gdi.fill(cell, 4.0 * scale, colors.hover);
            }
            let ink = if current { colors.body } else { colors.text };
            let label = (number + 1).to_string();
            self.gdi
                .text(cell, &label, Font::Ui, DETAIL * scale, ink, Align::Center);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: Layout = Layout {
        area: Area {
            left: 700,
            top: 30,
            right: 980,
            bottom: 530,
        },
        scale: 1.0,
        folded: false,
    };

    #[test]
    fn a_row_picks_and_its_buttons_do_the_rest() {
        let rows = [Row::System, Row::Entry(0), Row::Entry(1)];
        let hit = |x, y| LAYOUT.hit(&rows, 0, x, y);
        assert_eq!(hit(970, 40), Some(Hit::Close));
        assert_eq!(hit(940, 40), Some(Hit::Fold));
        assert_eq!(hit(900, 40), Some(Hit::Clear));
        assert_eq!(hit(720, 40), None);
        assert_eq!(hit(702, 200), Some(Hit::Edge));
        assert_eq!(hit(720, 70), Some(Hit::Pick(Row::System)));
        assert_eq!(hit(970, 70), Some(Hit::Paste(Row::System)));
        assert_eq!(hit(940, 70), Some(Hit::Keep));
        assert_eq!(hit(720, 120), Some(Hit::Pick(Row::Entry(0))));
        assert_eq!(hit(970, 120), Some(Hit::Paste(Row::Entry(0))));
        assert_eq!(hit(940, 120), Some(Hit::Copy(0)));
        assert_eq!(hit(910, 160), Some(Hit::Delete(1)));
        assert_eq!(hit(720, 400), None, "under the last row");
        assert_eq!(hit(600, 120), None, "the text's side");
        assert_eq!(
            LAYOUT.hit(&rows, 1, 720, 70),
            Some(Hit::Pick(Row::Entry(0))),
            "scrolled"
        );
    }

    #[test]
    fn folded_a_number_picks_and_the_top_unfolds() {
        let strip = Layout {
            area: Area {
                left: 946,
                ..LAYOUT.area
            },
            folded: true,
            ..LAYOUT
        };
        let rows = [Row::Entry(0), Row::Entry(1)];
        assert_eq!(strip.hit(&rows, 0, 960, 40), Some(Hit::Unfold));
        assert_eq!(strip.hit(&rows, 0, 960, 70), Some(Hit::Pick(Row::Entry(0))));
        assert_eq!(
            strip.hit(&rows, 0, 960, 100),
            Some(Hit::Pick(Row::Entry(1)))
        );
        assert_eq!(strip.hit(&rows, 0, 960, 140), None);
        assert_eq!(strip.visible(), 15);
    }

    #[test]
    fn the_selected_row_stays_in_sight() {
        let mut panel = Panel::default();
        assert_eq!(LAYOUT.visible(), 10);
        panel.selected = 25;
        panel.follow(20, 10);
        assert_eq!((panel.selected, panel.first), (19, 10));
        panel.selected = 2;
        panel.follow(20, 10);
        assert_eq!(panel.first, 2);
        panel.scroll(100, 20, 10);
        assert_eq!(panel.first, 10);
    }

    #[test]
    fn an_entry_shows_its_first_words_and_its_size() {
        let entry = Entry::of(Row::Entry(0), "\n\n\tfn main() {\n}\n");
        assert_eq!(
            (entry.text.as_str(), entry.detail.as_str()),
            ("fn main() {", "4 lines, 17 bytes")
        );
        assert_eq!(
            Entry::of(Row::System, " ").detail,
            "Windows clipboard, 1 bytes"
        );
    }
}
