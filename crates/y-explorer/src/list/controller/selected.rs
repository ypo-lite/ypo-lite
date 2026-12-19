//! What is selected, what is under a point, and the drag's scrolling at
//! the list's edges.

use super::*;

impl View {
    /// The paths of the selected rows **on disk**, and whether each is a
    /// folder is left to the shell: what delete, copy, cut and drag act on.
    pub fn selected_paths(&self) -> Vec<String> {
        self.selected_rows()
            .filter_map(|row| self.path_of_row(row))
            .map(|(path, _)| path)
            .collect()
    }

    /// Whether more than one of the selected rows is **on disk**, without
    /// building their paths.
    pub fn has_several_selected(&self) -> bool {
        let rows = self.model.borrow();
        self.selected_rows()
            .filter(|&row| rows.listing.disk_row(row).is_some())
            .nth(1)
            .is_some()
    }

    /// Whether a folder is among the selected rows, without building their
    /// paths.
    pub fn has_selected_folder(&self) -> bool {
        let rows = self.model.borrow();
        self.selected_rows()
            .filter_map(|row| rows.listing.disk_row(row))
            .any(|(_, entry)| entry.is_dir())
    }

    /// The paths of all the selected rows, deleted ones included: **to be
    /// copied as text, and for nothing else.**
    pub fn selected_path_texts(&self) -> Vec<String> {
        let rows = self.model.borrow();
        self.selected_rows()
            .filter_map(|row| rows.listing.row(row))
            .map(|(index, _)| tab::join(&rows.dir, &rows.name(index)))
            .collect()
    }

    /// Whether the selection is of deleted rows only.
    pub fn only_deleted_selected(&self) -> bool {
        let rows = self.model.borrow();
        let mut selected = self.selected_rows().peekable();
        selected.peek().is_some() && selected.all(|row| rows.listing.disk_row(row).is_none())
    }

    /// Whether `row` is of something deleted.
    pub fn is_deleted_row(&self, row: usize) -> bool {
        self.model.borrow().is_deleted_row(row)
    }

    /// The row under a screen point, if there is an item there.
    pub fn row_at(&self, screen: POINT) -> Option<usize> {
        let mut client = screen;
        // SAFETY: converts for our own list window.
        let _ = unsafe { ScreenToClient(self.hwnd(), &mut client) };
        self.list.row_at(client)
    }

    /// Nothing selected (a right-click on the empty part of the list).
    pub fn clear_selection(&mut self) {
        self.list.clear_selection();
    }

    /// Whether the first selected item **on disk** is a folder: the one the
    /// first of [`selected_paths`](Self::selected_paths) is.
    pub fn first_selected_is_dir(&self) -> bool {
        let rows = self.model.borrow();
        self.selected_rows()
            .find_map(|row| rows.listing.disk_row(row))
            .is_some_and(|(_, entry)| entry.is_dir())
    }

    /// Where a menu opened from the keyboard goes: under the focused item,
    /// in screen coordinates.
    pub fn focused_point(&self) -> Option<POINT> {
        let rect = self.list.name_rect(self.list.focused()?)?;
        let mut point = POINT {
            x: rect.left,
            y: rect.bottom,
        };
        // SAFETY: converts for our own list window.
        let _ = unsafe { ClientToScreen(self.hwnd(), &mut point) };
        Some(point)
    }

    /// The paths of the selected folders (what opens in tabs).
    pub fn selected_folders(&self) -> Vec<String> {
        self.selected_rows()
            .filter_map(|row| self.path_of_row(row))
            .filter_map(|(path, is_dir)| is_dir.then_some(path))
            .collect()
    }

    /// The path of a row **on disk** and whether it is a folder; `None` for a
    /// deleted one. Every action on a file gets its paths here.
    pub fn path_of_row(&self, row: usize) -> Option<(String, bool)> {
        self.model.borrow().path_of_row(row)
    }

    /// The folder row under a screen point, and its path: where files dropped
    /// there would go. `None` over a file, a deleted row or no row: those
    /// drops go into the folder shown.
    pub fn folder_at(&self, screen: POINT) -> Option<(usize, String)> {
        let row = self.row_at(screen)?;
        let (path, is_dir) = self.path_of_row(row)?;
        is_dir.then_some((row, path))
    }

    /// Files dragged over the list at `screen` (`None`: they left, or were
    /// dropped): held near the top or the bottom, the rows scroll
    /// ([`edgescroll`]). Called at each `DragOver`, before the row under the
    /// pointer is looked for.
    pub fn drag_scroll(&mut self, screen: Option<POINT>) {
        self.drag_scroll_at(screen, Instant::now());
    }

    pub(super) fn drag_scroll_at(&mut self, screen: Option<POINT>, now: Instant) {
        let Some(mut client) = screen else {
            self.edge.stop();
            return;
        };
        // SAFETY: converts for our own list window.
        let _ = unsafe { ScreenToClient(self.hwnd(), &mut client) };
        let area = self.list.rows_area();
        let along = if area.sideways { client.x } else { client.y };
        let by = self.edge.step(along, area, now);
        if by != 0 {
            self.list.scroll_pixels(by);
        }
    }
}
