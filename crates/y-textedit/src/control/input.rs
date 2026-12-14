//! Input: the keys, the clipboard, the characters typed, the mouse.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_DELETE, VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT,
    VK_TAB, VK_UP,
};

use super::{Area, CLICK_SLOP, Drag, Held, TextEdit, WHEEL_COLUMNS, WHEEL_LINES};
use crate::document::{Direction, TextView};

impl TextEdit {
    /// A key went down. `true` if the editor used it (the host repaints).
    /// The shortcuts are the host's: it runs them as [`super::Command`]s.
    pub fn key(&mut self, vk: u16, ctrl: bool, shift: bool) -> bool {
        self.tab_used = false;
        // Its character makes the break: only Shift is noted here.
        self.shift_enter = vk == VK_RETURN.0 && shift;
        if self.view.shows_bytes() {
            return self.hex_key(vk, ctrl, shift);
        }
        let view = &mut self.view;
        // Up and down, the pages and the ends of the text: one caret.
        let leaves = [VK_UP.0, VK_DOWN.0, VK_PRIOR.0, VK_NEXT.0].contains(&vk)
            || ctrl && (vk == VK_HOME.0 || vk == VK_END.0);
        if leaves {
            view.single();
        }
        match vk {
            k if k == VK_LEFT.0 && !shift && !ctrl && view.collapse(true) => {}
            k if k == VK_RIGHT.0 && !shift && !ctrl && view.collapse(false) => {}
            k if k == VK_LEFT.0 && ctrl => view.moving(shift, TextView::move_word_left),
            k if k == VK_RIGHT.0 && ctrl => view.moving(shift, TextView::move_word_right),
            k if k == VK_BACK.0 && ctrl => view.delete_word_left(),
            k if k == VK_DELETE.0 && ctrl => view.delete_word_right(),
            k if k == VK_TAB.0 && (shift || view.selection_spans_lines()) => {
                self.tab_used = true;
                if !view.indent(shift) {
                    return false;
                }
            }
            k if k == VK_LEFT.0 => view.moving(shift, TextView::move_left),
            k if k == VK_RIGHT.0 => view.moving(shift, TextView::move_right),
            k if k == VK_UP.0 => view.moving(shift, TextView::move_up),
            k if k == VK_DOWN.0 => view.moving(shift, TextView::move_down),
            k if k == VK_PRIOR.0 => view.moving(shift, |v| v.move_page(true)),
            k if k == VK_NEXT.0 => view.moving(shift, |v| v.move_page(false)),
            k if k == VK_HOME.0 && ctrl => view.moving(shift, TextView::move_doc_start),
            k if k == VK_END.0 && ctrl => view.moving(shift, TextView::move_doc_end),
            k if k == VK_HOME.0 => view.moving(shift, TextView::move_line_start),
            k if k == VK_END.0 => view.moving(shift, TextView::move_line_end),
            k if k == VK_BACK.0 => view.backspace(),
            k if k == VK_DELETE.0 => view.delete_forward(),
            _ => return false,
        }
        true
    }

    /// Alt+Shift+arrow: the column grows. `false` for another key.
    pub fn column_key(&mut self, vk: u16) -> bool {
        if self.view.shows_bytes() {
            return false;
        }
        let way = match vk {
            k if k == VK_LEFT.0 => Direction::Left,
            k if k == VK_RIGHT.0 => Direction::Right,
            k if k == VK_UP.0 => Direction::Up,
            k if k == VK_DOWN.0 => Direction::Down,
            _ => return false,
        };
        self.view.grow_column(way);
        true
    }

    /// Escape: back to one caret. `false` if there was only one.
    pub fn leave_carets(&mut self) -> bool {
        let several = self.view.is_multi();
        self.view.single();
        several
    }

    /// Copies the selection to the clipboard (`owner` is the host's window).
    /// `false` if nothing was copied: no selection, one too long, or the
    /// clipboard busy.
    pub fn copy(&mut self, owner: HWND) -> bool {
        self.selected_text()
            .is_some_and(|text| y_core::clipboard::set_text(owner, &text))
    }

    /// What a copy takes, for a host with a clipboard of its own. `None`
    /// with no selection, or one of more than 64 MB.
    pub fn selected_text(&mut self) -> Option<String> {
        self.view.selected_text()
    }

    /// Types the clipboard's text, in place of the selection. `true` if the
    /// text changed.
    pub fn paste(&mut self) -> bool {
        y_core::clipboard::text().is_some_and(|text| self.paste_text(&text))
    }

    /// Pastes `text`, as [`TextEdit::paste`] does the clipboard's.
    pub fn paste_text(&mut self, text: &str) -> bool {
        if !self.view.can_edit() || text.is_empty() {
            return false;
        }
        if !self.view.paste_link(text) {
            self.view.type_pasted(text);
        }
        true
    }

    /// A character typed (a UTF-16 unit): Enter and Tab are text, other
    /// control codes (what Ctrl+letter makes) are not. `true` if the text
    /// changed.
    pub fn character(&mut self, unit: u16, ctrl: bool) -> bool {
        if ctrl {
            return false;
        }
        let character = match unit {
            13 => {
                let other = std::mem::take(&mut self.shift_enter);
                self.view.type_break(self.auto_indent != other);
                return true;
            }
            9 if std::mem::take(&mut self.tab_used) => return false,
            9 => {
                self.view.type_tab();
                return true;
            }
            0..=31 | 127 => None,
            0xD800..=0xDBFF => {
                self.high_surrogate = Some(unit);
                None
            }
            0xDC00..=0xDFFF => self
                .high_surrogate
                .take()
                .and_then(|high| char::decode_utf16([high, unit]).next().and_then(Result::ok)),
            _ => char::from_u32(u32::from(unit)),
        };
        let Some(character) = character else {
            return false;
        };
        self.view.type_char(character);
        true
    }

    /// Whether (`x`, `y`) is over the text, not the scrollbar: the host shows
    /// the I-beam there.
    pub fn is_over_text(area: Area, scale: f32, x: i32, y: i32) -> bool {
        x >= area.left && x < Self::bar_left(area, scale) && y >= area.top && y < area.bottom
    }

    /// Whether the pointer at (`x`, `y`) is the text I-beam: over the text,
    /// but not over the selection (the plain arrow there, as in Notepad: a
    /// press on it will not start another), unless a selection is being
    /// dragged.
    pub fn wants_text_cursor(&mut self, area: Area, scale: f32, x: i32, y: i32) -> bool {
        if !Self::is_over_text(area, scale, x, y) || self.on_across_bar(area, scale, y) {
            return false;
        }
        match self.drag {
            Drag::Selecting | Drag::Column => return true,
            Drag::Text { .. } => return false,
            _ => {}
        }
        // The arrow over the numbers, which select lines.
        if x < area.left + self.gutter(scale) {
            return false;
        }
        !self.over_selection(area, scale, x, y)
    }

    fn over_selection(&mut self, area: Area, scale: f32, x: i32, y: i32) -> bool {
        if self.view.selection().is_none() {
            return false;
        }
        let row = ((y - area.top) / self.line_height(scale).max(1)) as usize;
        let cell = x as f32 - self.text_left(area, scale);
        if cell < 0.0 {
            return false;
        }
        let col = (cell / self.char_w) as usize;
        self.view
            .selection_columns(row)
            .is_some_and(|(from, to)| from <= col && col < to)
    }

    /// A right click at (`x`, `y`): the caret goes there unless it is in the
    /// selection. `false` if the point is not over the text.
    pub fn context_click(&mut self, area: Area, scale: f32, x: i32, y: i32) -> bool {
        if !Self::is_over_text(area, scale, x, y) || self.on_across_bar(area, scale, y) {
            return false;
        }
        if self.view.shows_bytes() {
            self.hex_context_click(area, scale, x, y);
            return true;
        }
        let (row, col) = self.cell_at(area, scale, x, y);
        self.view.click_for_menu(row, col);
        true
    }

    /// The left button went down at (`x`, `y`). Returns `true` when it took
    /// a scrollbar: the host captures the mouse, and sends the moves to
    /// [`TextEdit::drag_to`]. A click in the text places the caret.
    pub fn mouse_down(
        &mut self,
        area: Area,
        scale: f32,
        x: i32,
        y: i32,
        held: impl Into<Held>,
    ) -> bool {
        let held = held.into();
        let shift = held.shift;
        if !area.holds(x, y) {
            return false;
        }
        if x >= Self::bar_left(area, scale) {
            self.drag = Drag::Thumb;
            self.drag_to(area, scale, x, y);
            return true;
        }
        if self.on_across_bar(area, scale, y) {
            self.drag = Drag::Across;
            self.drag_to(area, scale, x, y);
            return true;
        }
        if self.view.shows_bytes() {
            self.hex_mouse_down(area, scale, x, y, shift);
            return true;
        }
        let (row, col) = self.cell_at(area, scale, x, y);
        if x < area.left + self.gutter(scale) {
            self.press_number(row, shift);
            return true;
        }
        if held.alt {
            if shift {
                self.view.extend_column(row, col);
            } else {
                self.view.start_column(row, col);
            }
            self.drag = Drag::Column;
            self.last_click = None;
            return true;
        }
        // On the selection, Ctrl is for dragging a copy of it.
        if held.ctrl && !shift && !self.over_selection(area, scale, x, y) {
            self.view.add_caret(row, col);
            self.drag = Drag::Selecting;
            self.last_click = None;
            return true;
        }
        let now = Instant::now();
        let slop = (CLICK_SLOP * scale) as i32;
        let again = self.last_click.is_some_and(|(then, at_x, at_y)| {
            now.duration_since(then)
                <= Duration::from_millis(u64::from(y_core::window::double_click_ms()))
                && (x - at_x).abs() <= slop
                && (y - at_y).abs() <= slop
        });
        self.clicks = if again { self.clicks % 3 + 1 } else { 1 };
        self.last_click = Some((now, x, y));
        let on_selection = self.clicks == 1 && !shift && self.over_selection(area, scale, x, y);
        match self.clicks {
            2 => self.view.select_word_at(row, col),
            3 => self.view.select_line_at(row),
            _ if shift => self.view.extend_selection_to(row, col),
            _ if on_selection => {
                self.drag = Drag::Text { x, y, moved: false };
                return true;
            }
            _ => self.view.start_selection(row, col),
        }
        self.drag = Drag::Selecting;
        true
    }

    /// The left button went up at (`x`, `y`): a selection being dragged lands
    /// there, a copy of it with `copy` (Ctrl). A press on the selection that
    /// went nowhere is a click. `true` if the text changed.
    pub fn mouse_up(&mut self, area: Area, scale: f32, x: i32, y: i32, copy: bool) -> bool {
        let held = std::mem::replace(&mut self.drag, Drag::None);
        match held {
            // Let go outside the text: nothing is dropped.
            Drag::Text { moved: true, .. } if !area.holds(x, y) => self.view.end_drag(false, false),
            Drag::Text { moved: true, .. } => {
                let (row, col) = self.cell_at(area, scale, x, y);
                self.view.drag_drop_to(row, col);
                self.view.end_drag(true, copy)
            }
            Drag::Text { x, y, .. } => {
                let (row, col) = self.cell_at(area, scale, x, y);
                self.view.place_caret(row, col);
                false
            }
            _ => false,
        }
    }

    /// The left button went down on the numbers: the line is selected, or
    /// with Shift the lines up to it.
    fn press_number(&mut self, row: usize, shift: bool) {
        let first = if shift {
            Some(self.view.selection_anchor_line())
        } else {
            self.view.line_of_row(row)
        };
        if let Some(first) = first {
            self.view.select_lines(first, row);
            self.drag = Drag::Lines(first);
        }
        self.last_click = None;
    }

    /// The row and column of the cell under (`x`, `y`), the nearest if the
    /// point is outside the text.
    fn cell_at(&self, area: Area, scale: f32, x: i32, y: i32) -> (usize, usize) {
        let row = ((y - area.top).max(0) / self.line_height(scale).max(1)) as usize;
        let col = ((x as f32 - self.text_left(area, scale)) / self.char_w)
            .round()
            .max(0.0) as usize;
        (row, col)
    }

    /// The mouse moved with the button down: the thumb follows the pointer,
    /// centred on it, or the selection grows to it (and the text scrolls
    /// when the pointer is above or below it).
    pub fn drag_to(&mut self, area: Area, scale: f32, x: i32, y: i32) {
        match self.drag {
            Drag::None => {}
            Drag::Bytes(from) => {
                self.scroll_towards(area, scale, x, y);
                self.hex_drag_to(area, scale, x, y, from);
            }
            Drag::Selecting | Drag::Column | Drag::Lines(_) => {
                self.scroll_towards(area, scale, x, y);
                let (row, col) = self.cell_at(area, scale, x, y.min(area.bottom - 1));
                match self.drag {
                    Drag::Lines(first) => self.view.select_lines(first, row),
                    Drag::Column => self.view.drag_column(row, col),
                    _ => self.view.drag_caret(row, col),
                }
            }
            Drag::Text {
                x: at_x,
                y: at_y,
                moved,
            } => {
                let slop = (CLICK_SLOP * scale) as i32;
                if !moved && (x - at_x).abs() <= slop && (y - at_y).abs() <= slop {
                    return;
                }
                self.drag = Drag::Text {
                    x: at_x,
                    y: at_y,
                    moved: true,
                };
                self.scroll_towards(area, scale, x, y);
                let (row, col) = self.cell_at(area, scale, x, y.min(area.bottom - 1));
                self.view.drag_drop_to(row, col);
            }
            Drag::Thumb => {
                let (_, length) = self.thumb(area, scale);
                let room = ((area.bottom - area.top) - length).max(1);
                let f = f64::from(y - area.top - length / 2) / f64::from(room);
                self.view.scroll_to_fraction(f);
            }
            Drag::Across => {
                let (_, length) = self.across_thumb(area, scale);
                let room = (Self::bar_left(area, scale) - area.left - length).max(1);
                let f = f64::from(x - area.left - length / 2) / f64::from(room);
                self.view.scroll_across_to(f);
            }
        }
    }

    /// The text scrolls when a drag goes past an edge of it.
    fn scroll_towards(&mut self, area: Area, scale: f32, x: i32, y: i32) {
        if y < area.top {
            self.view.scroll_lines(-1);
        } else if y >= area.bottom {
            self.view.scroll_lines(1);
        }
        // Not for the lines: their drag is in the margin, left of the text.
        if matches!(self.drag, Drag::Lines(_)) {
            return;
        }
        if (x as f32) < self.text_left(area, scale) {
            self.view.scroll_columns(-1);
        } else if x >= Self::bar_left(area, scale) {
            self.view.scroll_columns(1);
        }
    }

    /// The wheel turned by `delta` (a multiple of 120 per notch).
    pub fn wheel(&mut self, delta: i16) {
        self.view
            .scroll_lines(-i64::from(delta) / 120 * WHEEL_LINES);
    }

    /// The wheel was turned or tilted to scroll across by `delta` (120 a
    /// notch, positive to the right). Nothing when the words are wrapped.
    pub fn wheel_across(&mut self, delta: i16) {
        self.view
            .scroll_columns(i64::from(delta) * WHEEL_COLUMNS / 120);
    }
}
