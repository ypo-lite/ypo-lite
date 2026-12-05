//! [`ListControl`] for [`OwnList`]: what the view asks of the list.

use super::*;

impl ListControl for OwnList {
    fn hwnd(&self) -> HWND {
        self.hwnd
    }

    fn on_notify(&mut self, lparam: LPARAM) -> Option<(LRESULT, Option<Notice>)> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.hwndFrom != self.hwnd || header.code != NOTICE {
            return None;
        }
        // SAFETY: our own `notify` sent this code, with a `Message`.
        let message = unsafe { &*(lparam.0 as *const Message) };
        Some((LRESULT(0), message.notice.take()))
    }

    fn set_dpi(&mut self, dpi: u32, font: HFONT, git: Option<bool>) {
        let Some((header, columns, sort)) = with(&self.core, |s| {
            let before = s.dpi;
            s.dpi = dpi;
            s.close_theme();
            s.font_height = line_height(font);
            s.large = Large::new(font);
            // Another font: the names are measured again.
            s.measured = (u64::MAX, 0);
            s.measure_names();
            s.columns.rescale(before, dpi);
            s.columns.set_git(dpi, git);
            s.items = s.columns.shown().collect();
            (s.header, s.columns, s.sort)
        }) else {
            return;
        };
        // SAFETY: our own header.
        unsafe {
            SendMessageW(
                header,
                windows::Win32::UI::WindowsAndMessaging::WM_SETFONT,
                Some(WPARAM(font.0 as usize)),
                Some(LPARAM(0)),
            );
        }
        header::rebuild(header, &columns, sort);
        layout(&self.core);
    }

    fn apply_theme(&mut self, ux: &UxDark, dark: bool) {
        let (_, text) = colors(dark);
        let Some(header) = with(&self.core, |s| {
            s.dark = dark;
            s.header_text = Some(text.0);
            s.header
        }) else {
            return;
        };
        // The scroll bar takes the window's theme.
        ux.allow_for_window(self.hwnd, dark);
        let name = wide(if dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        // SAFETY: our own window; a NUL-terminated name.
        unsafe {
            let _ = SetWindowTheme(self.hwnd, PCWSTR(name.as_ptr()), PCWSTR::null());
            SendMessageW(self.hwnd, WM_THEMECHANGED, None, None);
            let _ = InvalidateRect(Some(self.hwnd), None, true);
        }
        header::apply_theme(header, ux, dark);
        tip::apply_theme(&self.core, ux, dark);
    }

    /// The git column comes and goes with the repository (`Some(words)` shows
    /// it, after the name).
    fn set_git_column(&mut self, git: Option<bool>, dpi: u32) {
        let Some((header, columns, sort)) = with(&self.core, |s| {
            s.columns.set_git(dpi, git);
            s.items = s.columns.shown().collect();
            (s.header, s.columns, s.sort)
        }) else {
            return;
        };
        header::rebuild(header, &columns, sort);
        layout(&self.core);
    }

    #[cfg(test)]
    fn has_git_column(&self) -> bool {
        with(&self.core, |s| s.columns.has_git()) == Some(true)
    }

    fn set_display(&mut self, display: Display) {
        let changed = with(&self.core, |s| {
            let picture = listimages::pixels(display.size());
            if s.layout == display.layout && s.spacing == display.spacing && s.picture == picture {
                return false;
            }
            // The item at the top stays at the top, at its new place.
            let before = s.geometry();
            let top = before.first_row();
            // How far the view starts into that item's lane.
            let into = (before.top - before.row_top(top)).max(0);
            s.layout = display.layout;
            s.spacing = display.spacing;
            s.picture = picture;
            s.slot = 0;
            s.measure_names();
            let after = s.geometry();
            if after.sideways() {
                // The list: that item's column at the left.
                s.scroll = 0;
                s.scroll_x = after.scroll_to_top(top);
            } else {
                if before.sideways() {
                    s.scroll_x = 0;
                }
                // The lane's place among the lanes, as the content counts.
                let at = after.content_y(after.row_top(top));
                s.scroll = after.clamp(at + into * after.row / before.row.max(1));
            }
            s.hover = None;
            true
        });
        if changed == Some(true) {
            rename::cancel(&self.core);
            layout(&self.core);
        }
    }

    fn set_sort_arrow(&mut self, key: SortKey, descending: bool) {
        let sort = (key, descending);
        if let Some((header, items)) = with(&self.core, |s| {
            s.sort = sort;
            (s.header, s.items.clone())
        }) {
            header::set_arrow(header, &items, sort);
        }
    }

    fn set_count(&mut self, rows: usize, growing: bool) {
        if !growing {
            // Another folder: a name being edited is not of it.
            rename::cancel(&self.core);
        }
        with(&self.core, |s| {
            s.count = rows;
            if !growing {
                s.picker = Picker::default();
                s.scroll = 0;
                s.hover = None;
                s.drop = None;
                s.clicks.forget();
                s.gesture = Gesture::None;
                s.generation += 1;
                // The list starts at its left; details keep their columns.
                if s.list() {
                    s.scroll_x = 0;
                }
            }
            s.measure_names();
        });
        update_scroll(&self.core);
        repaint(&self.core);
        if !growing {
            access::rows_changed(&self.core, false);
            access::announce(&self.core);
        }
    }

    fn reset(
        &mut self,
        rows: usize,
        selected: &[usize],
        focused: Option<usize>,
        anchor: Option<usize>,
    ) {
        with(&self.core, |s| {
            s.count = rows;
            s.hover = None;
            s.measure_names();
            s.pick(|picker, order| picker.reset(order, selected, focused, anchor));
        });
        update_scroll(&self.core);
        repaint(&self.core);
        access::rows_changed(&self.core, true);
        access::announce(&self.core);
    }

    fn next_selected(&self, after: Option<usize>) -> Option<usize> {
        with(&self.core, |s| {
            s.pick(|picker, order| picker.next_selected(after, order))
        })
        .flatten()
    }

    fn selected_count(&self) -> usize {
        with(&self.core, |s| s.picker.selection.count()).unwrap_or(0)
    }

    fn focused(&self) -> Option<usize> {
        with(&self.core, |s| s.picker.focus).flatten()
    }

    fn anchor(&self) -> Option<usize> {
        with(&self.core, |s| s.picker.anchor).flatten()
    }

    fn select(&mut self, row: usize) {
        with(&self.core, |s| {
            s.pick(|picker, order| picker.set(row, true, order))
        });
        repaint(&self.core);
        access::announce(&self.core);
    }

    fn clear_selection(&mut self) {
        with(&self.core, |s| s.picker.clear());
        repaint(&self.core);
        access::announce(&self.core);
    }

    fn focus_row(&mut self, row: usize) {
        with(&self.core, |s| {
            s.pick(|picker, order| picker.set(row, true, order));
            s.picker.focus = Some(row);
            s.picker.anchor = Some(row);
        });
        repaint(&self.core);
        access::announce(&self.core);
    }

    #[cfg(test)]
    fn set_anchor(&mut self, row: usize) {
        with(&self.core, |s| s.picker.anchor = Some(row));
    }

    fn top_row(&self) -> usize {
        with(&self.core, |s| s.geometry().first_row()).unwrap_or(0)
    }

    fn ensure_visible(&self, row: usize) {
        show_row(&self.core, row);
    }

    fn scroll_to_top(&self, row: usize, rows: usize) {
        let row = row.min(rows.saturating_sub(1));
        if let Some((wanted, sideways)) = with(&self.core, |s| {
            let g = s.geometry();
            (g.scroll_to_top(row), g.sideways())
        }) {
            if sideways {
                scroll_x_to(&self.core, wanted);
            } else {
                scroll_to(&self.core, wanted);
            }
        }
    }

    fn row_at(&self, client: POINT) -> Option<usize> {
        with(&self.core, |s| s.row_at(client.x, client.y)).flatten()
    }

    fn name_rect(&self, row: usize) -> Option<RECT> {
        with(&self.core, |s| s.name_area(row)).flatten()
    }

    fn set_emphasis(&mut self, emphasis: Option<bool>) {
        let changed = with(&self.core, |s| {
            std::mem::replace(&mut s.emphasis, emphasis) != emphasis
        });
        if changed == Some(true) {
            repaint(&self.core);
        }
    }

    fn set_drop_row(&mut self, row: Option<usize>) {
        let changed = with(&self.core, |s| std::mem::replace(&mut s.drop, row) != row);
        if changed == Some(true) {
            repaint(&self.core);
        }
    }

    #[cfg(test)]
    fn drop_row(&self) -> Option<usize> {
        with(&self.core, |s| s.drop).flatten()
    }

    fn rows_area(&self) -> Area {
        with(&self.core, |s| {
            let g = s.geometry();
            if g.sideways() {
                // The list: its left and right are the edges; the speed is
                // still counted in items' heights, a column being wide.
                return Area {
                    top: 0,
                    bottom: g.width,
                    row: g.row,
                    sideways: true,
                };
            }
            Area {
                top: g.top,
                bottom: g.height,
                row: g.row,
                sideways: false,
            }
        })
        .unwrap_or(Area {
            top: 0,
            bottom: 0,
            row: 1,
            sideways: false,
        })
    }

    fn scroll_pixels(&mut self, by: i32) {
        match with(&self.core, |s| {
            (s.geometry().sideways(), s.scroll, s.scroll_x)
        }) {
            Some((true, _, x)) => scroll_x_to(&self.core, x + by),
            Some((false, y, _)) => scroll_to(&self.core, y + by),
            None => {}
        }
    }

    fn optional_columns(&self) -> Vec<(Column, bool)> {
        with(&self.core, |s| {
            Column::OPTIONAL
                .into_iter()
                .filter(|&column| column != Column::Git || s.columns.has_git())
                .map(|column| (column, !s.columns.is_hidden(column)))
                .collect()
        })
        .unwrap_or_default()
    }

    fn set_hidden_columns(&mut self, hidden: &[Column]) {
        let changed = with(&self.core, |s| s.columns.set_hidden(hidden));
        if changed == Some(true) {
            columns_changed(&self.core);
        }
    }

    fn fit_column(&mut self, column: Column) {
        let item = with(&self.core, |s| s.items.iter().position(|&c| c == column)).flatten();
        if let Some(item) = item {
            fit::to_content(&self.core, item);
        }
    }

    fn reset_columns(&mut self) {
        with(&self.core, |s| s.columns.reset(s.dpi));
        columns_changed(&self.core);
    }

    fn edit_name(&mut self, row: usize) -> Option<HWND> {
        rename::start(&self.core, row)
    }

    fn cancel_edit(&mut self) {
        rename::cancel(&self.core);
    }
}
