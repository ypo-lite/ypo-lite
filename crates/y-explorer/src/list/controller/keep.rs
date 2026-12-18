//! What the list keeps and gives back: free names, the selection and
//! place of a folder (its memory), what to select once a listing ends.

use super::*;

impl View {
    /// Whether another item of the folder than `except_row`'s is called
    /// `name` (case ignored; hidden items count). Asked of the entries read,
    /// never of the disk.
    pub(super) fn name_taken(&self, name: &str, except_row: Option<usize>) -> bool {
        let listing = &self.model.borrow().listing;
        let own = except_row
            .and_then(|row| listing.row(row))
            .map(|(index, _)| index);
        listing
            .find_name(name)
            .is_some_and(|index| Some(index) != own)
    }

    /// `base`, or `base (2)`… when the folder has that name already.
    pub fn unused_name(&self, base: &str) -> String {
        names::unused_name(base, &|name| self.name_taken(name, None))
    }

    /// Selects `name` (and opens its name for editing if `rename`) once the
    /// listing has it: a folder just created, an item just renamed.
    pub fn select_when_listed(&mut self, name: &str, rename: bool) {
        self.pending = Some(Pending {
            names: vec![name.to_string()],
            rename,
            top: None,
            focus: true,
        });
    }

    /// Selects what a copy or a move put here (`made`, whole paths), once the
    /// listing has it; what went elsewhere (a drop on a folder row) is left
    /// out. The keyboard focus stays where it is. Whether anything is waited
    /// for.
    pub fn select_arrived(&mut self, made: &[String]) -> bool {
        let names = arrived_here(&self.dir(), made);
        if names.is_empty() {
            return false;
        }
        self.pending = Some(Pending {
            names,
            rename: false,
            top: None,
            focus: false,
        });
        true
    }

    /// What is selected and where the list is scrolled to, to be put back
    /// later (a quiet refresh, or coming back to a tab).
    pub fn capture(&self) -> ViewMemory {
        let rows = self.model.borrow();
        let selected = self
            .selected_rows()
            .filter_map(|row| rows.listing.row(row))
            .map(|(index, _)| rows.name(index))
            .collect();
        let top = Some(self.list.top_row());
        ViewMemory {
            selected,
            top,
            filter: self.filter.clone(),
        }
    }

    /// What the list will show once listed, for the session's state: what is
    /// still to be put back if the folder is being read (a tab just shown, a
    /// restored window), else what it shows now.
    pub fn memory(&self) -> ViewMemory {
        match &self.pending {
            Some(pending) => ViewMemory {
                selected: pending.names.clone(),
                top: pending.top,
                filter: self
                    .pending_filter
                    .clone()
                    .unwrap_or_else(|| self.filter.clone()),
            },
            None => self.capture(),
        }
    }

    /// Puts `memory` back once the folder is listed (after the next
    /// [`show`](Self::show)); the list takes the focus if `focus`.
    pub fn restore(&mut self, memory: &ViewMemory, focus: bool) {
        self.pending_filter = Some(memory.filter.clone());
        self.pending = Some(Pending {
            names: memory.selected.clone(),
            rename: false,
            top: memory.top,
            focus,
        });
    }

    /// Before reading the same folder again quietly (something changed on
    /// disk): the selection and the place in the list are put back after.
    pub fn remember_selection(&mut self) {
        let memory = self.capture();
        // SAFETY: asks which window has the focus.
        let focus = unsafe { GetFocus() } == self.hwnd();
        self.restore(&memory, focus);
    }

    /// Whether a name is being edited.
    pub fn is_editing(&self) -> bool {
        // A box a list took away itself (its row scrolled out of sight) is no
        // edit: the window says it is gone, whatever was told.
        self.editing
            // SAFETY: a plain query about a window that may be gone.
            .is_some_and(|(_, edit)| unsafe { IsWindow(Some(edit)) }.as_bool())
    }

    /// When the folder shown was last asked for.
    pub fn requested(&self) -> Instant {
        self.requested
    }

    /// Drops the wish above (the operation was cancelled or failed).
    pub fn forget_pending(&mut self) {
        self.pending = None;
    }

    /// Whether rows are waited for (to be selected once listed).
    pub fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// If the items waited for are listed: selects them, brings the first into
    /// view (or puts the view back where it was), gives the list the focus
    /// when asked to, and starts the rename when that was asked for.
    pub fn apply_pending(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let (found, count) = {
            let listing = &self.model.borrow().listing;
            let found: Vec<usize> = pending
                .names
                .iter()
                .filter_map(|name| listing.find_shown_name(name))
                .filter_map(|index| listing.row_of(index))
                .collect();
            (found, listing.rows())
        };
        let Some(&first) = found.first() else {
            // Nothing to select (nothing was, or it is hidden or gone), but a
            // list read again quietly still goes back where it was scrolled:
            // reading starts it at the top, and a folder that changes often
            // (a home folder) would throw the user back there mid-scroll.
            if let Some(top) = pending.top {
                self.list.scroll_to_top(top, count);
            }
            return;
        };
        self.list.clear_selection();
        for &row in &found {
            self.list.select(row);
        }
        self.list.focus_row(first);
        match pending.top {
            // The row that was at the top goes back to the top.
            Some(top) => self.list.scroll_to_top(top, count),
            None => self.list.ensure_visible(first),
        }
        if pending.focus {
            y_core::window::focus(self.hwnd());
        }
        if pending.rename && found.len() == 1 {
            self.start_edit(first);
        }
    }
}
