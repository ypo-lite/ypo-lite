//! What the state works out without a window: the metrics of the layout
//! shown, the places of names and pictures, the rubber band, the row under
//! a point, the keys that move the focus, type-ahead.

use super::*;

impl State {
    /// Lets go of the visual style: it is opened again when painting, as the
    /// theme, the dark mode or the DPI changed.
    pub(super) fn close_theme(&mut self) {
        if !self.theme.is_invalid() {
            // SAFETY: a theme this list opened, closed once.
            let _ = unsafe { CloseThemeData(self.theme) };
            self.theme = HTHEME::default();
        }
    }

    pub(super) fn metrics(&self) -> Metrics {
        let picture = self.picture;
        let px = |value| scale(value, self.dpi);
        let roomy = |tight, wide| {
            px(match self.spacing {
                Spacing::Compact => tight,
                Spacing::Normal => wide,
            })
        };
        if self.layout == Layout::List {
            // As details' rows, in columns as wide as the widest name (the
            // list view's own way: one width for all), within limits.
            let room = match self.spacing {
                Spacing::Compact => COMPACT_ROOM,
                Spacing::Normal => NORMAL_ROOM,
            };
            let name = self.widest.clamp(px(60), px(320));
            return Metrics {
                row: (picture + px(room)).max(self.font_height + 2),
                picture,
                indent: px(6),
                cell: px(6) + picture + px(6) + name + px(14),
            };
        }
        if self.layout == Layout::Content {
            // S18's content: the picture, the name and a line under it.
            return Metrics {
                row: picture.max(self.large.height + self.font_height + px(2)) + roomy(6, 16),
                picture,
                indent: px(30),
                cell: 0,
            };
        }
        if self.layout == Layout::Grid {
            // S18's grid: the picture, then two lines of name.
            let indent = roomy(3, 6);
            return Metrics {
                row: indent + picture + px(GRID_GAP) + 2 * self.font_height + roomy(4, 8),
                picture,
                indent,
                cell: (picture + roomy(16, 28)).max(roomy(72, 76)),
            };
        }
        // Around the picture: S18's compact details, or the room of normal
        // spacing (set by eye beside Explorer's).
        let room = match self.spacing {
            Spacing::Compact => COMPACT_ROOM,
            Spacing::Normal => NORMAL_ROOM,
        };
        Metrics {
            // Never less than the text.
            row: (picture + scale(room, self.dpi)).max(self.font_height + 2),
            picture,
            indent: px(6),
            cell: 0,
        }
    }

    pub(super) fn grid(&self) -> bool {
        self.layout == Layout::Grid
    }

    /// Whether the rows have columns under a header: details only.
    pub(super) fn has_columns(&self) -> bool {
        self.layout.has_columns()
    }

    pub(super) fn content(&self) -> bool {
        self.layout == Layout::Content
    }

    pub(super) fn list(&self) -> bool {
        self.layout == Layout::List
    }

    /// The list layout: the widest name measured, from where it was left
    /// (the listing grows as it is read); again from the start for another
    /// listing, another font, or fewer entries. Nothing in other layouts.
    pub(super) fn measure_names(&mut self) {
        if !self.list() {
            return;
        }
        let Ok(rows) = self.rows.try_borrow() else {
            return;
        };
        let entries = rows.listing.len();
        let (generation, done) = self.measured;
        let start = if generation == self.generation && done <= entries {
            done
        } else {
            self.widest = 0;
            0
        };
        if start < entries {
            let mut widest = self.widest;
            // SAFETY: our own window's DC, given back at once with its font
            // put back; each name is read where the listing keeps it.
            unsafe {
                let dc = GetDC(Some(self.hwnd));
                let old = SelectObject(dc, rows.font.into());
                let mut size = SIZE::default();
                for index in start..entries {
                    let _ = GetTextExtentPoint32W(dc, rows.listing.name(index), &mut size);
                    widest = widest.max(size.cx);
                }
                SelectObject(dc, old);
                ReleaseDC(Some(self.hwnd), dc);
            }
            self.widest = widest;
        }
        self.measured = (self.generation, entries);
    }

    /// The font a name is written in, for the box and the tip too.
    pub(super) fn name_font(&self, list_font: HFONT) -> HFONT {
        if self.content() {
            self.large.plain
        } else {
            list_font
        }
    }

    /// Where a content row's texts go, its row being `area` (full width).
    /// The right column starts at the same place in every row: about two
    /// thirds across (S18), never on the name's minimum room.
    pub(super) fn content_places(&self, area: RECT) -> ContentPlaces {
        let metrics = self.metrics();
        let px = |value| scale(value, self.dpi);
        let right_edge = area.right - px(18);
        let picture = area.left + metrics.indent;
        let name_left = picture + metrics.picture + px(8);
        let column = (area.left + (area.right - area.left) * 63 / 100).max(name_left + px(120));
        let (large, plain) = (self.large.height, self.font_height);
        let top = area.top + (area.bottom - area.top - large - plain) / 2;
        let line = |left, right, top, height| RECT {
            left,
            top,
            right,
            bottom: top + height,
        };
        ContentPlaces {
            highlight: (area.left + px(5), right_edge),
            picture,
            name: line(name_left, column - px(8), top, large),
            second: line(name_left, column - px(8), top + large, plain),
            right_first: line(column, right_edge - px(8), top, large),
            right_second: line(column, right_edge - px(8), top + large, plain),
        }
    }

    pub(super) fn geometry(&self) -> Geometry {
        let (width, height) = window::client_size(self.hwnd);
        let metrics = self.metrics();
        let grid = self.grid().then(|| Cells {
            width: metrics.cell,
            left: scale(5, self.dpi),
            inset: scale(18, self.dpi),
        });
        let columns = self.has_columns();
        let list = self.list().then_some(metrics.cell);
        let mut g = Geometry {
            row: metrics.row,
            // Without columns, no header, and nothing to scroll sideways.
            top: if columns { scale(26, self.dpi) } else { 0 },
            width,
            height,
            scroll: self.scroll,
            // The list scrolls sideways along its columns.
            scroll_x: if columns || list.is_some() {
                self.scroll_x
            } else {
                0
            },
            content: if columns { self.columns.total() } else { width },
            rows: self.count,
            grid,
            list,
        };
        if list.is_some() {
            // How far the columns go: what scrolls sideways.
            g.content = g.length();
        }
        g
    }

    /// The grid: the picture's rectangle in a cell.
    pub(super) fn grid_picture(&self, cell: RECT) -> RECT {
        let metrics = self.metrics();
        let left = (cell.left + cell.right - metrics.picture) / 2;
        let top = cell.top + metrics.indent;
        RECT {
            left,
            top,
            right: left + metrics.picture,
            bottom: top + metrics.picture,
        }
    }

    /// The grid: where a cell's name is written, its two lines.
    pub(super) fn grid_label(&self, cell: RECT) -> RECT {
        let (pad, picture) = (scale(GRID_GAP, self.dpi), self.grid_picture(cell));
        RECT {
            left: cell.left + pad,
            top: picture.bottom + pad,
            right: cell.right - pad,
            bottom: picture.bottom + pad + 2 * self.font_height,
        }
    }

    /// Where `row`'s name is written, in the client area: details, its cell
    /// of the name's column, one line high as the row; grid, its two lines.
    pub(super) fn name_area(&self, row: usize) -> Option<RECT> {
        if row >= self.count {
            return None;
        }
        let g = self.geometry();
        if self.grid() {
            return g.cell(row).map(|cell| self.grid_label(cell));
        }
        if self.content() {
            return g.cell(row).map(|cell| self.content_places(cell).name);
        }
        if self.list() {
            let (metrics, pad) = (self.metrics(), scale(6, self.dpi));
            return g.cell(row).map(|cell| RECT {
                left: cell.left + metrics.indent + metrics.picture + pad,
                right: cell.right - pad,
                ..cell
            });
        }
        let (metrics, pad) = (self.metrics(), scale(6, self.dpi));
        let top = g.row_top(row);
        Some(RECT {
            left: metrics.indent + metrics.picture + pad - self.scroll_x,
            top,
            right: self.columns.width(Column::Name) - pad - self.scroll_x,
            bottom: top + g.row,
        })
    }

    /// The grid: the part of `row`'s name its text covers (its width, on one
    /// line, or the two lines when it needs more).
    pub(super) fn grid_text(&self, row: usize) -> Option<RECT> {
        let area = self.name_area(row)?;
        let rows = self.rows.try_borrow().ok()?;
        let (entry, _) = rows.listing.row(row)?;
        let wide = rename::width_of(self.hwnd, rows.font, &rows.name(entry));
        let room = area.right - area.left;
        if wide >= room {
            return Some(area);
        }
        let left = area.left + (room - wide) / 2;
        Some(RECT {
            left,
            top: area.top,
            right: left + wide,
            bottom: area.top + self.font_height,
        })
    }

    /// The grid's focused item when it is selected and its name needs more
    /// than its cell's two lines: the row, and the client area its whole name
    /// takes from the cell's label down (over the cells below, to the
    /// window's bottom at most), Explorer's way. Measured on `dc`, whose font
    /// it changes. Not while the name is being edited.
    pub(super) fn opening(
        &self,
        rows: &crate::list::controller::rows::Rows,
        dc: windows::Win32::Graphics::Gdi::HDC,
    ) -> Option<(usize, RECT)> {
        use windows::Win32::Graphics::Gdi::{
            DT_CALCRECT, DT_CENTER, DT_EDITCONTROL, DT_NOPREFIX, DT_WORDBREAK, DrawTextW,
        };
        if !self.grid() || self.edit.is_some() {
            return None;
        }
        let row = self.picker.focus?;
        let (index, _) = rows.listing.row(row)?;
        if !self.picker.selection.has(index) {
            return None;
        }
        let label = self.name_area(row)?;
        let mut name = rows.listing.name(index).to_vec();
        if name.is_empty() {
            return None;
        }
        let mut whole = label;
        // SAFETY: a DC of the caller's, given our font; a text not empty.
        let high = unsafe {
            SelectObject(dc, rows.font.into());
            DrawTextW(
                dc,
                &mut name,
                &mut whole,
                DT_CALCRECT | DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX,
            )
        };
        if high <= 2 * self.font_height {
            return None;
        }
        let pad = scale(GRID_GAP, self.dpi);
        let g = self.geometry();
        Some((
            row,
            RECT {
                left: label.left - pad,
                top: label.top - pad,
                right: label.right + pad,
                bottom: (label.top + high + pad).min(g.height),
            },
        ))
    }

    /// The rows the rectangle from `from` (a client x, a height among the
    /// rows) to the client point `to` touches.
    pub(super) fn rubber_rows(&self, from: (i32, i32), to: (i32, i32)) -> Vec<usize> {
        let g = self.geometry();
        let (left, top, right, bottom) = between(from, (to.0 + g.scroll_x, g.content_y(to.1)));
        if self.grid() || self.list() {
            return g.cells_touched(left, top, right, bottom);
        }
        let across = g.content;
        if right < 0 || left >= across {
            return Vec::new();
        }
        g.rows_touched(top, bottom).into_iter().flatten().collect()
    }

    /// The rectangle being drawn, in the client area, kept under the header
    /// and inside the window; none if there is none.
    pub(super) fn rubber_client(&self) -> Option<RECT> {
        let Gesture::Rubber { from, to, .. } = &self.gesture else {
            return None;
        };
        let g = self.geometry();
        let (left, top, right, bottom) =
            between((from.0 - g.scroll_x, from.1 - g.scroll + g.top), *to);
        Some(RECT {
            left,
            top: top.max(g.top),
            right: right + 1,
            bottom: (bottom + 1).min(g.height),
        })
        .filter(|band| band.right > band.left && band.bottom > band.top)
    }

    /// The pointer is at `point` while a rectangle is drawn: what it touches
    /// is the selection (with what was before, if Ctrl was held).
    pub(super) fn update_rubber(&mut self, point: (i32, i32)) {
        let Gesture::Rubber { from, base, .. } = std::mem::take(&mut self.gesture) else {
            return;
        };
        let rows = self.rubber_rows(from, point);
        self.pick(|picker, order| picker.rubber(base.as_ref(), rows, order));
        self.gesture = Gesture::Rubber {
            from,
            to: point,
            base,
        };
    }

    /// Whether the point (`x`, `y`) is on `row`'s name's text (not on the
    /// rest of the row): where a second click starts a rename.
    pub(super) fn on_label(&self, row: usize, x: i32, y: i32) -> bool {
        if self.grid() {
            return self.grid_text(row).is_some_and(|text| inside(text, x, y));
        }
        if self.content() || self.list() {
            let Some(area) = self.name_area(row) else {
                return false;
            };
            let Ok(rows) = self.rows.try_borrow() else {
                return false;
            };
            let Some((entry, _)) = rows.listing.row(row) else {
                return false;
            };
            let font = self.name_font(rows.font);
            let wide = rename::width_of(self.hwnd, font, &rows.name(entry));
            let text = RECT {
                right: (area.left + wide).min(area.right),
                ..area
            };
            return inside(text, x, y);
        }
        let Ok(rows) = self.rows.try_borrow() else {
            return false;
        };
        let Some((entry, _)) = rows.listing.row(row) else {
            return false;
        };
        let metrics = self.metrics();
        let left = metrics.indent + metrics.picture + scale(6, self.dpi);
        let wide = rename::width_of(self.hwnd, rows.font, &rows.name(entry));
        (left..left + wide.min(self.columns.width(Column::Name) - left))
            .contains(&(x + self.scroll_x))
    }

    /// The item at a point of the client area. In the grid, only on its
    /// picture or its name's text: the rest of a cell is empty space, where a
    /// rectangle starts.
    pub(super) fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        // A name opened over the cells below is its item's.
        if let Some((row, area)) = self.opened
            && self.grid()
            && inside(area, x, y)
        {
            return Some(row);
        }
        let g = self.geometry();
        let row = g.row_at(x + g.scroll_x, y, g.content)?;
        if !self.grid() {
            return Some(row);
        }
        let on_picture = g
            .cell(row)
            .is_some_and(|cell| inside(self.grid_picture(cell), x, y));
        (on_picture || self.on_label(row, x, y)).then_some(row)
    }

    /// Runs `work` on the picker, with the rows mapped to entries.
    pub(super) fn pick<T>(&mut self, work: impl FnOnce(&mut Picker, &Order) -> T) -> T {
        ordered(&self.rows, self.count, |order| {
            work(&mut self.picker, order)
        })
    }

    pub(super) fn on_key(&mut self, code: u16, keys: Keys) -> Key {
        if code == VK_SPACE.0 && keys.control {
            return Key::Moved(self.pick(|picker, order| picker.toggle_focused(order)));
        }
        if code == u16::from(b'A') && keys.control && !keys.shift {
            self.pick(|picker, order| picker.select_all(order));
            return Key::Moved(self.picker.focus);
        }
        if code == VK_RETURN.0 {
            return match (keys.control, self.picker.focus) {
                (false, Some(row)) => Key::Open(row),
                (false, None) => Key::Ignore,
                // Ctrl+Enter opens tabs: the view decides.
                (true, _) => Key::Forward,
            };
        }
        if self.grid() || self.list() {
            return self.grid_key(code, keys);
        }
        let page = self.geometry().rows_per_page();
        match key_target(code, self.picker.focus, self.count, page) {
            Some(row) => {
                self.pick(|picker, order| picker.go(row, keys, order));
                Key::Moved(Some(row))
            }
            None => Key::Forward,
        }
    }

    /// A key of movement in the grid or the list: the arrows go both ways
    /// (the list's up and down go through the items in order), a page is a
    /// view's height (the list's: its width).
    pub(super) fn grid_key(&mut self, code: u16, keys: Keys) -> Key {
        let last = match self.count.checked_sub(1) {
            Some(last) => last,
            None => return Key::Forward,
        };
        let g = self.geometry();
        let arrow = match code {
            c if c == VK_UP.0 => Some(Arrow::Up),
            c if c == VK_DOWN.0 => Some(Arrow::Down),
            c if c == VK_LEFT.0 => Some(Arrow::Left),
            c if c == VK_RIGHT.0 => Some(Arrow::Right),
            _ => None,
        };
        let focus = self.picker.focus;
        let wanted = match (arrow, focus) {
            // At an edge the focus stays.
            (Some(arrow), Some(at)) => g.step(at, arrow, self.slot).unwrap_or(at),
            (Some(_), None) => 0,
            _ if code == VK_HOME.0 => 0,
            _ if code == VK_END.0 => last,
            _ if code == VK_PRIOR.0 || code == VK_NEXT.0 => {
                g.page(focus.unwrap_or(0), code == VK_NEXT.0, self.slot)
            }
            _ => return Key::Forward,
        };
        // Up and down keep the column, to come back to it past a short lane.
        if !matches!(arrow, Some(Arrow::Up | Arrow::Down)) {
            self.slot = g.slot_of(wanted);
        }
        self.pick(|picker, order| picker.go(wanted, keys, order));
        Key::Moved(Some(wanted))
    }

    /// A character typed: the next item whose name starts with what was typed.
    pub(super) fn type_ahead(&mut self, character: char) -> Option<usize> {
        if character.is_control() || !self.typed.add(character, std::time::Instant::now()) {
            return None;
        }
        let start = self
            .picker
            .focus
            .map_or(0, |at| at + usize::from(self.typed.is_first()));
        let found = self
            .rows
            .try_borrow()
            .ok()?
            .listing
            .find_prefix(start, self.typed.text())?;
        self.pick(|picker, order| picker.go(found, Keys::default(), order));
        Some(found)
    }
}
