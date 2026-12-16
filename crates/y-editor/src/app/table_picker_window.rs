//! Markdown tables: the grid that chooses a new one's size, and what the
//! Table button does.

use super::Popup;
use windows::Win32::Foundation::{HWND, POINT};
use y_core::popmenu;
use y_core::window::{self, client_size};

use super::{App, toolbar};
use crate::app::contextmenu;
use crate::config::Toolbar;
use crate::table_picker::{self, Look};

impl App {
    /// The Table button, at `left` in the toolbar's row from `top`: the rows
    /// and columns of the table at the caret, or the size of a new one.
    pub(super) fn on_table_button(&mut self, hwnd: HWND, left: i32, top: i32, high: i32) {
        let context = self.command_context();
        let text = context.of_text();
        if !text.can_edit {
            return;
        }
        if !text.in_table {
            self.open_table_picker(hwnd);
            return;
        }
        let items = contextmenu::table_items(context, &self.config.keys);
        let at = if self.config.toolbar == Toolbar::Top {
            window::to_screen(
                hwnd,
                POINT {
                    x: left,
                    y: top + high,
                },
            )
        } else {
            let above = window::to_screen(hwnd, POINT { x: left, y: top });
            let tall = popmenu::size(&items, window::dpi(hwnd)).1;
            POINT {
                x: above.x,
                y: above.y - tall,
            }
        };
        self.show_menu(hwnd, items, at);
    }

    /// The grid, by the Table button when there is a toolbar, else by the
    /// caret.
    pub(super) fn open_table_picker(&mut self, hwnd: HWND) {
        self.close_table_picker(hwnd);
        if !self
            .editor()
            .is_some_and(|e| e.view().is_markdown() && e.view().can_edit())
        {
            return;
        }
        let dpi = window::dpi(hwnd);
        let (wide, tall) = table_picker::measure(dpi);
        let area = self.area(hwnd);
        let (x, y) = match self.toolbar_place(hwnd) {
            Some((top, high)) => {
                let left = area.left + toolbar::table_left(self.frame.scale());
                let under = self.config.toolbar == Toolbar::Top;
                (left, if under { top + high } else { top - tall })
            }
            None => self
                .editor()
                .and_then(|e| e.caret_point())
                .map_or((area.left, area.top), |(x, y, line)| (x, y + line)),
        };
        let (width, _) = client_size(hwnd);
        let look = Look {
            x: x.min(width - wide).max(0),
            y: y.min(self.status_top(hwnd) - tall)
                .max(self.frame.strip_height()),
            dpi,
            colors: self.frame.palette(),
        };
        match table_picker::open(hwnd, look) {
            Ok(panel) => {
                self.table = Some(Popup {
                    window: panel,
                    over: area,
                });
            }
            Err(error) => self.notice = Some(format!("Cannot open the table sizes: {error}")),
        }
    }

    /// `false` if it was not open.
    pub(super) fn close_table_picker(&mut self, hwnd: HWND) -> bool {
        let Some(Popup { window: panel, .. }) = self.table.take() else {
            return false;
        };
        self.dismiss_card(hwnd, panel);
        true
    }

    /// The grid asks to be closed: `panel` says which.
    pub(super) fn on_table_close(&mut self, hwnd: HWND, panel: usize) {
        if self.table.is_some_and(|p| p.window.0 as usize == panel) {
            self.close_table_picker(hwnd);
        }
    }

    /// A size was chosen on the grid.
    pub(super) fn on_table_picked(&mut self, hwnd: HWND, columns: usize, rows: usize) {
        if self
            .editor()
            .is_some_and(|e| e.view_mut().insert_table(columns, rows))
        {
            self.changed(hwnd);
        }
    }

    /// Closes the grid if the window is no longer what it was put over.
    pub(super) fn check_table_picker(&mut self, hwnd: HWND) {
        if self.table.is_some_and(|p| p.over != self.area(hwnd)) {
            self.close_table_picker(hwnd);
        }
    }
}
