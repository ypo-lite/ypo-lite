//! The bytes of a binary file on the screen: painting its rows, three runs of
//! plain ASCII each, and the keys and the mouse on them. The rows are
//! `document/hex.rs`'s.

use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RIGHT, VK_TAB, VK_UP,
};
use y_core::paint::{Align, Rect, Rgba, fill_dc};

use super::style::mono;
use super::{Area, Drag, MARGIN, TextEdit, Theme};
use crate::document::hex::{HexRow, Layout, ascii_text, hex_text};

/// What the rows are painted with, the same for all of them.
struct Page<'a> {
    theme: &'a Theme,
    layout: Layout,
    /// Where cell 0 of a row is (negative when scrolled across).
    origin: f32,
    text_w: i32,
    line_h: i32,
    size: f32,
    weight: u16,
    spacing: i32,
    scale: f32,
    /// The row of the caret, and its column (16: after the last byte).
    caret: (u64, usize),
}

impl TextEdit {
    pub(super) fn paint_hex(&mut self, hdc: HDC, area: Area, scale: f32, theme: &Theme) {
        let line_h = self.line_height(scale).max(1);
        let bar_left = Self::bar_left(area, scale);
        let face = self.face_in_use();
        let spacing = self.measure(&face, scale)[0];
        let margin = MARGIN * scale;
        let fit = ((bar_left - area.left) as f32 - margin) / self.char_w;
        self.view.set_width(fit.max(1.0) as usize);
        let (layout, left) = self.view.hex_measure();
        self.across_bar = self.view.wider_than_shown();
        let bottom = if self.across_bar {
            Self::bar_top(area, scale)
        } else {
            area.bottom
        };
        let rows = self
            .view
            .hex_rows(((bottom - area.top) / line_h).max(1) as usize);
        let at = self.view.caret_offset();
        let caret_row = self.view.hex_row_of(at);
        let per_row = layout.per_row();
        let page = Page {
            theme,
            layout,
            origin: margin - left as f32 * self.char_w,
            text_w: bar_left - area.left,
            line_h,
            size: face.size * scale,
            weight: face.weight,
            spacing,
            scale,
            caret: (caret_row, (at - caret_row * per_row) as usize),
        };
        self.caret_at = None;
        for (i, row) in rows.iter().enumerate() {
            self.paint_hex_row(&page, row);
            let y = area.top + i as i32 * line_h;
            self.lines.end_at(hdc, area.left, y);
            if row.at / per_row == page.caret.0 {
                self.paint_hex_caret(hdc, &page, area, y);
            }
        }
        let below = area.top + rows.len() as i32 * line_h;
        fill_dc(hdc, area.left, below, bar_left, area.bottom, theme.body);
        self.paint_bars(hdc, area, scale, theme);
    }

    /// Draws a row in the buffer of a line.
    fn paint_hex_row(&mut self, page: &Page, row: &HexRow) {
        let theme = page.theme;
        self.lines.begin(page.text_w, page.line_h, theme.body);
        self.lines.clear(theme.body);
        for &(from, to) in &row.found {
            self.fill_columns(page, from, to, theme.found);
        }
        let index = row.at / page.layout.per_row();
        let selected = self.view.hex_selected(row.at);
        if self.current_line && self.view.selection().is_none() && index == page.caret.0 {
            let whole = Rect::new(0.0, 0.0, page.text_w as f32, page.line_h as f32);
            self.lines.fill(whole, 0.0, theme.line);
        }
        if let Some((from, to)) = selected {
            self.fill_columns(page, from, to, theme.selection);
        }
        // The caret's byte in the other column than the caret's: it does not
        // blink, the caret does (the host repaints only that for it).
        let two_columns = !page.layout.plain;
        if two_columns && index == page.caret.0 && page.caret.1 < row.bytes.len() {
            let (cell, wide) = if self.view.hex_in_ascii() {
                (page.layout.hex_cell(page.caret.1), 2)
            } else {
                (page.layout.ascii_cell(page.caret.1), 1)
            };
            let at = self.cell_rect(page, cell, wide);
            self.lines.fill(at, 2.0 * page.scale, theme.bracket);
        }
        let digits = page.layout.digits;
        let offset = format!("{:0digits$X}", row.at);
        self.put_run(page, 0, &offset, theme.line_numbers);
        if two_columns {
            self.put_run(
                page,
                page.layout.hex_cell(0),
                &hex_text(&row.bytes),
                theme.text,
            );
        }
        self.put_run(
            page,
            page.layout.ascii_cell(0),
            &ascii_text(&row.bytes),
            theme.text,
        );
    }

    /// The rectangle of `cells` cells from cell `first`, in a row's buffer.
    fn cell_rect(&self, page: &Page, first: usize, cells: usize) -> Rect {
        let x = page.origin + first as f32 * self.char_w;
        Rect::new(x, 0.0, cells as f32 * self.char_w, page.line_h as f32)
    }

    /// The background of the bytes `[from, to)` of a row, over the digits and
    /// over the characters.
    fn fill_columns(&mut self, page: &Page, from: usize, to: usize, color: Rgba) {
        let layout = page.layout;
        if !layout.plain {
            let first = layout.hex_cell(from);
            let digits = self.cell_rect(page, first, layout.hex_cell(to - 1) + 2 - first);
            self.lines.fill(digits, 0.0, color);
        }
        let characters = self.cell_rect(page, layout.ascii_cell(from), to - from);
        self.lines.fill(characters, 0.0, color);
    }

    fn put_run(&mut self, page: &Page, cell: usize, text: &str, color: Rgba) {
        // Room to spare: a run that fits is not cut with an ellipsis.
        let at = self.cell_rect(page, cell, text.chars().count() + 2);
        self.lines.set_spacing(page.spacing);
        let font = mono(page.weight, false);
        self.lines
            .text(at, text, font, page.size, color, Align::Left);
        self.lines.set_spacing(0);
    }

    /// The caret, before its byte in the column it is in; after the last one
    /// when it is at the end.
    fn paint_hex_caret(&mut self, hdc: HDC, page: &Page, area: Area, y: i32) {
        let col = page.caret.1;
        let cell = if self.view.hex_in_ascii() {
            page.layout.ascii_cell(col)
        } else if col < page.layout.per_row() as usize {
            page.layout.hex_cell(col)
        } else {
            page.layout.hex_cell(page.layout.per_row() as usize - 1) + 2
        };
        let x = area.left + (page.origin + cell as f32 * self.char_w) as i32;
        let bar_left = area.left + page.text_w;
        if x < area.left || x >= bar_left {
            return;
        }
        self.caret_at = Some((x, y, page.line_h));
        if self.caret_visible {
            let thick = (page.scale * 1.5).round().max(1.0) as i32;
            fill_dc(
                hdc,
                x,
                y,
                (x + thick).min(bar_left),
                y + page.line_h,
                page.theme.caret,
            );
        }
    }

    /// The byte under (`x`, `y`), the nearest if the point is outside, and
    /// whether that is on the characters.
    fn hex_byte_at(&mut self, area: Area, scale: f32, x: i32, y: i32) -> (u64, bool) {
        let row = ((y - area.top).max(0) / self.line_height(scale).max(1)) as u64;
        let cell = ((x as f32 - self.text_left(area, scale)) / self.char_w).max(0.0) as usize;
        let (layout, left) = self.view.hex_measure();
        let top = self.view.hex_row_of(self.view.top_byte());
        let last = self.view.hex_row_of(u64::MAX);
        let at = (top + row).min(last) * layout.per_row() + layout.column_at(cell + left) as u64;
        let at = at.min(self.view.len().saturating_sub(1));
        (at, layout.is_ascii(cell + left))
    }

    /// A press on the bytes: the caret goes to one, a drag selects.
    pub(super) fn hex_mouse_down(&mut self, area: Area, scale: f32, x: i32, y: i32, shift: bool) {
        let (at, ascii) = self.hex_byte_at(area, scale, x, y);
        let from = self.view.hex_press(at, ascii, shift);
        self.drag = Drag::Bytes(from);
    }

    /// The pointer moved with the button down on the bytes.
    pub(super) fn hex_drag_to(&mut self, area: Area, scale: f32, x: i32, y: i32, from: u64) {
        let (at, _) = self.hex_byte_at(area, scale, x, y.min(area.bottom - 1));
        self.view.hex_drag(from, at);
    }

    pub(super) fn hex_context_click(&mut self, area: Area, scale: f32, x: i32, y: i32) {
        let (at, ascii) = self.hex_byte_at(area, scale, x, y);
        self.view.hex_click_for_menu(at, ascii);
    }

    /// A key on the bytes: the caret moves. `false` for any other.
    pub(super) fn hex_key(&mut self, vk: u16, ctrl: bool, shift: bool) -> bool {
        let view = &mut self.view;
        // Tab goes from the digits to the characters, and back.
        if vk == VK_TAB.0 && !ctrl && !view.hex_layout().plain {
            view.hex_switch_column();
            return true;
        }
        // As in a text: an arrow goes to an end of the selection.
        let sideways = vk == VK_LEFT.0 || vk == VK_RIGHT.0;
        if sideways && !shift && view.collapse(vk == VK_LEFT.0) {
            return true;
        }
        let (at, size) = (view.caret_offset(), view.len());
        let per_row = view.per_row();
        let row = view.hex_row_of(at) * per_row;
        let page = view.page_rows() * per_row;
        let to = match vk {
            k if k == VK_LEFT.0 => at.saturating_sub(1),
            k if k == VK_RIGHT.0 => at + 1,
            k if k == VK_UP.0 => at.checked_sub(per_row).unwrap_or(at),
            k if k == VK_DOWN.0 => (at + per_row).min(size),
            k if k == VK_PRIOR.0 => at.checked_sub(page).unwrap_or(at % per_row),
            k if k == VK_NEXT.0 => (at + page).min(size),
            k if k == VK_HOME.0 && ctrl => 0,
            k if k == VK_END.0 && ctrl => size,
            k if k == VK_HOME.0 => row,
            // With Shift, the last byte is taken in.
            k if k == VK_END.0 => row + per_row - u64::from(!shift),
            _ => return false,
        };
        view.moving(shift, |v| v.hex_to(to));
        true
    }
}
