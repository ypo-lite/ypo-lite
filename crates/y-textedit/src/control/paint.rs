//! Painting: the text a row at a time, the caret, the scrollbars.

use windows::Win32::Graphics::Gdi::HDC;
use y_core::paint::{Align, Font, Gdi, Rect, Rgba, fill_dc};

use super::changes::{ChangeKind, kind_of};
use super::style::mono;
use super::{Area, Face, MARGIN, Style, TextEdit, Theme};
use crate::document::Row;
use crate::document::width::{cells, clusters, is_own_cell};

/// Where a line's text goes: the grid of cells it is drawn on.
struct Grid {
    left: f32,
    char_w: f32,
    width: f32,
    height: f32,
    size: f32,
}

/// What a run is drawn with.
#[derive(Clone, Copy)]
struct Pen {
    font: Font,
    /// What holds that font to the cells.
    spacing: i32,
    color: Rgba,
}

/// Draws `text` with its first character in cell `first`. A wide character
/// (an emoji) or one of a script the system would reorder or reshape is drawn
/// alone in its cell, and what follows is placed by the grid, not by the
/// width the font gave it: so the caret, which counts cells, stays on the
/// text.
fn draw_run(lines: &mut Gdi, grid: &Grid, text: &str, first: usize, pen: Pen) {
    lines.set_spacing(pen.spacing);
    let mut put = |piece: &str, col: usize| {
        if !piece.trim().is_empty() {
            let x = grid.left + col as f32 * grid.char_w;
            let at = Rect::new(x, 0.0, grid.width, grid.height);
            lines.text(at, piece, pen.font, grid.size, pen.color, Align::Left);
        }
    };
    let (mut col, mut plain, mut plain_col) = (first, 0, first);
    for (start, end, cells) in clusters(text) {
        if is_own_cell(&text[start..end], cells) {
            put(&text[plain..start], plain_col);
            put(&text[start..end], col);
            col += cells;
            plain = end;
            plain_col = col;
        } else {
            col += cells;
        }
    }
    put(&text[plain..], plain_col);
    lines.set_spacing(0);
}

/// The weight of a bold run in a face of weight `base`.
fn weight_of(base: u16, bold: bool) -> u16 {
    if bold {
        (base + 300).clamp(700, 900)
    } else {
        base
    }
}

/// What the rows are painted with, the same for all of them.
struct Page<'a> {
    theme: &'a Theme,
    scale: f32,
    /// Where cell 0 is, in the row's buffer.
    left: f32,
    /// The width of the numbers' margin.
    gutter: i32,
    text_w: i32,
    line_h: i32,
    size: f32,
    /// The face's weight, and the spacing of its upright and bold letters.
    weight: u16,
    spacing: [i32; 2],
    /// Where the line to mark starts.
    caret_line: Option<u64>,
    /// The bracket by the caret and its pair.
    brackets: Option<(u64, u64)>,
}

impl TextEdit {
    /// Paints the text, the caret and the scrollbars in `area`.
    pub fn paint(&mut self, hdc: HDC, area: Area, scale: f32, theme: &Theme) {
        if self.view.shows_bytes() {
            return self.paint_hex(hdc, area, scale, theme);
        }
        let line_h = self.line_height(scale);
        let bar_left = Self::bar_left(area, scale);
        let face = self.face_in_use();
        let size = face.size * scale;
        let spacing = self.measure(&face, scale);
        let gutter = self.gutter(scale);
        // Where the text starts, in the row's buffer.
        let left = gutter as f32 + MARGIN * scale;
        let fit = ((bar_left - area.left) as f32 - left) / self.char_w;
        self.view.set_width(fit.max(1.0) as usize);
        let rows = self.rows_to_paint(area, scale);
        let caret_line = self.current_line.then(|| self.view.caret_line()).flatten();
        let page = Page {
            weight: face.weight,
            spacing,
            caret_line,
            brackets: self.view.bracket_pair(),
            theme,
            scale,
            left,
            gutter,
            text_w: bar_left - area.left,
            line_h,
            size,
        };
        self.caret_at = None;
        let numbers = if gutter > 0 {
            self.view.row_numbers()
        } else {
            Vec::new()
        };
        let marked = self.view.row_bookmarks();
        // What the host marks, else what is not saved, in its one colour.
        let mut changed = self.changed_rows(rows.len());
        let unsaved = changed.is_empty() && self.changed_lines;
        if unsaved {
            changed = self.view.row_unsaved();
        }
        let caret = self.view.caret_cell();
        let drop = self.view.drop_cell();
        for (i, row) in rows.iter().enumerate() {
            self.paint_row(&page, i, row, numbers.get(i).copied().flatten());
            if marked.get(i) == Some(&true) {
                // A short bar at the left edge, over the margin.
                let (wide, inset) = ((3.0 * scale).round(), (2.0 * scale).round());
                let bar = Rect::new(inset, inset, wide, line_h as f32 - 2.0 * inset);
                self.lines.fill(bar, wide / 2.0, theme.bookmark);
            }
            if let Some(&Some(kind)) = changed.get(i) {
                // Between the numbers and the text; what is gone is marked
                // under the line it followed.
                let (wide, high) = ((3.0 * scale).round(), line_h as f32);
                let (top, long) = match kind {
                    ChangeKind::Removed => (high - wide, wide),
                    _ => (0.0, high),
                };
                let x = gutter as f32 + scale.round();
                let color = if unsaved { theme.unsaved } else { kind.color() };
                self.lines.fill(Rect::new(x, top, wide, long), 0.0, color);
            }
            let y = area.top + i as i32 * line_h;
            self.lines.end_at(hdc, area.left, y);
            let x_of = |col: usize| area.left + (left + col as f32 * self.char_w) as i32;
            let thick = (scale * 1.5).round().max(1.0) as i32;
            if let Some((row, col)) = caret
                && row == i
                && x_of(col) < bar_left
            {
                let x = x_of(col);
                self.caret_at = Some((x, y, line_h));
                if self.caret_visible {
                    fill_dc(
                        hdc,
                        x,
                        y,
                        (x + thick).min(bar_left),
                        y + line_h,
                        theme.caret,
                    );
                }
            }
            // Where a dragged selection would land: a thicker caret.
            if let Some((row, col)) = drop
                && row == i
                && x_of(col) < bar_left
            {
                let x = x_of(col);
                fill_dc(
                    hdc,
                    x,
                    y,
                    (x + 2 * thick).min(bar_left),
                    y + line_h,
                    theme.caret,
                );
            }
        }
        let below = area.top + rows.len() as i32 * line_h;
        fill_dc(hdc, area.left, below, bar_left, area.bottom, theme.body);
        self.paint_bars(hdc, area, scale, theme);
    }

    /// What each of the `count` rows is marked with.
    fn changed_rows(&mut self, count: usize) -> Vec<Option<ChangeKind>> {
        if self.changes.is_empty() {
            return Vec::new();
        }
        let numbers = self.view.row_numbers();
        // A wrapped line's other rows have no number: they go with it.
        let mut line = None;
        (0..count)
            .map(|row| {
                line = numbers.get(row).copied().flatten().or(line);
                let next = numbers.get(row + 1).copied().flatten();
                let ends_line = next.is_some() || row + 1 == count;
                kind_of(&self.changes, line?, ends_line)
            })
            .collect()
    }

    /// Sets the width of a cell for `face`, and tells what holds its upright
    /// and bold letters to it.
    pub(super) fn measure(&mut self, face: &Face, scale: f32) -> [i32; 2] {
        self.lines.set_mono_face(&face.font);
        let size = face.size * scale;
        let advance = |lines: &mut Gdi, bold| {
            lines.text_width("0", mono(weight_of(face.weight, bold), false), size)
        };
        let upright = advance(&mut self.lines, false);
        self.char_w = (upright + (face.letter_spacing * scale).round()).max(1.0);
        let bold = advance(&mut self.lines, true);
        [upright, bold].map(|width| (self.char_w - width) as i32)
    }

    /// The rows that fit, with the scrollbar across if some line needs it
    /// (which only the rows themselves tell).
    fn rows_to_paint(&mut self, area: Area, scale: f32) -> Vec<Row> {
        let line_h = self.line_height(scale).max(1);
        let count = |bar: bool| {
            let bottom = if bar {
                Self::bar_top(area, scale)
            } else {
                area.bottom
            };
            ((bottom - area.top) / line_h).max(1) as usize
        };
        let guess = self.view.wider_than_shown();
        let mut rows = self.view.rows(count(guess));
        self.across_bar = self.view.wider_than_shown();
        if self.across_bar != guess {
            rows = self.view.rows(count(self.across_bar));
        }
        rows
    }

    /// Draws row `i` in the buffer of a line.
    fn paint_row(&mut self, page: &Page, i: usize, row: &Row, number: Option<u64>) {
        let (theme, left, line_h) = (page.theme, page.left, page.line_h);
        self.lines.begin(page.text_w, line_h, theme.body);
        // `begin` keeps the buffer when its size is the same: clear it, or
        // the lines pile up over each other.
        self.lines.clear(theme.body);
        for (from, to) in self.view.highlight_columns(i) {
            let x = left + from as f32 * self.char_w;
            let width = (to - from) as f32 * self.char_w;
            self.lines
                .fill(Rect::new(x, 0.0, width, line_h as f32), 0.0, theme.found);
        }
        if page
            .caret_line
            .is_some_and(|line| self.view.row_is_of(i, line))
        {
            self.lines.fill(
                Rect::new(0.0, 0.0, page.text_w as f32, line_h as f32),
                0.0,
                theme.line,
            );
        }
        let pair = page.brackets.into_iter().flat_map(|(a, b)| [a, b]);
        for at in pair {
            if let Some((from, to)) = self.view.cells_of_byte(i, at) {
                let x = left + from as f32 * self.char_w;
                let width = (to - from) as f32 * self.char_w;
                let back = Rect::new(x, 0.0, width, line_h as f32);
                self.lines.fill(back, 2.0 * page.scale, theme.bracket);
            }
        }
        let others = self.view.carets_on(i);
        for (from, to) in self
            .view
            .selection_columns(i)
            .into_iter()
            .chain(others.selected)
        {
            let x = left + from as f32 * self.char_w;
            let width = (to - from) as f32 * self.char_w;
            self.lines.fill(
                Rect::new(x, 0.0, width, line_h as f32),
                0.0,
                theme.selection,
            );
        }
        self.paint_text(page, row);
        if self.caret_visible {
            let thick = (page.scale * 1.5).round().max(1.0);
            for col in others.carets {
                let x = left + col as f32 * self.char_w;
                self.lines
                    .fill(Rect::new(x, 0.0, thick, line_h as f32), 0.0, theme.caret);
            }
        }
        // The margin goes over what is scrolled or cut off to the left.
        self.lines
            .fill(Rect::new(0.0, 0.0, left, line_h as f32), 0.0, theme.body);
        if let Some(number) = number {
            let margin = Rect::new(0.0, 0.0, page.gutter as f32, line_h as f32);
            let color = theme.line_numbers;
            self.lines.text(
                margin,
                &number.to_string(),
                Font::Mono,
                page.size,
                color,
                Align::Right,
            );
        }
    }

    /// The text of a row and its marks. Plain runs and coloured ones are
    /// drawn each at its column (the font is monospaced).
    fn paint_text(&mut self, page: &Page, row: &Row) {
        let (theme, scale, line_h) = (page.theme, page.scale, page.line_h);
        let start_x = page.left + row.x as f32 * self.char_w;
        let text = row.text.as_str();
        let grid = Grid {
            left: start_x,
            char_w: self.char_w,
            width: page.text_w as f32,
            height: line_h as f32,
            size: page.size,
        };
        let mut at = 0;
        let runs = row.spans.iter().map(|s| (s.start, s.end, Some(s.kind)));
        for (start, end, kind) in runs.chain([(text.len(), text.len(), None)]) {
            for (from, to, kind) in [(at, start, None), (start, end, kind)] {
                if to <= from || text[from..to].trim().is_empty() {
                    continue;
                }
                let style = kind.map_or_else(Style::default, |k| theme.syntax.of_kind(k));
                let pen = Pen {
                    font: mono(weight_of(page.weight, style.bold), style.italic),
                    spacing: page.spacing[usize::from(style.bold)],
                    color: style.color.unwrap_or(theme.text),
                };
                let first = cells(&text[..from]);
                let run = &text[from..to];
                draw_run(&mut self.lines, &grid, run, first, pen);
                if style.underline {
                    let x = start_x + first as f32 * self.char_w;
                    let width = cells(run) as f32 * self.char_w;
                    let thick = scale.round().max(1.0);
                    let under = ((line_h as f32 + page.size) / 2.0).min(line_h as f32 - thick);
                    self.lines
                        .fill(Rect::new(x, under.round(), width, thick), 0.0, pen.color);
                }
            }
            at = at.max(end);
        }
        for mark in &row.marks {
            let x = start_x + mark.col as f32 * self.char_w;
            if mark.boxed {
                let width = mark.label.len() as f32 * self.char_w;
                let inset = scale.round().max(1.0);
                let frame = Rect::new(x, inset, width - inset, line_h as f32 - 2.0 * inset);
                let back = Rgba(128, 128, 128, 45);
                self.lines.fill(frame, 2.0 * scale, back);
            }
            let at = Rect::new(x, 0.0, page.text_w as f32, line_h as f32);
            let font = mono(page.weight, false);
            self.lines.set_spacing(page.spacing[0]);
            self.lines.text(
                at,
                mark.label,
                font,
                page.size,
                theme.whitespace,
                Align::Left,
            );
            self.lines.set_spacing(0);
        }
    }

    /// The scrollbars: the one down goes by bytes, the one across by cells.
    pub(super) fn paint_bars(&self, hdc: HDC, area: Area, scale: f32, theme: &Theme) {
        let bar_left = Self::bar_left(area, scale);
        fill_dc(
            hdc,
            bar_left,
            area.top,
            area.right,
            area.bottom,
            theme.track,
        );
        let (at, length) = self.thumb(area, scale);
        let inset = (3.0 * scale) as i32;
        let top = area.top + at;
        fill_dc(
            hdc,
            bar_left + inset,
            top,
            area.right - inset,
            top + length,
            theme.thumb,
        );
        if !self.across_bar {
            return;
        }
        let top = Self::bar_top(area, scale);
        fill_dc(hdc, area.left, top, bar_left, area.bottom, theme.track);
        let (at, length) = self.across_thumb(area, scale);
        let left = area.left + at;
        fill_dc(
            hdc,
            left,
            top + inset,
            left + length,
            area.bottom - inset,
            theme.thumb,
        );
    }
}
