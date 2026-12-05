//! The git look of the rows: the badges, the deleted files shown faded,
//! the states; the rows re-sorted and re-filtered with the selection kept.

use super::*;

impl View {
    /// The badges to put on the icons of rows that have a git state, or none.
    pub fn set_badges(&mut self, badges: Option<BadgeLook>) {
        let old = std::mem::replace(&mut self.model.borrow_mut().badges, badges);
        if old != badges {
            self.list.repaint();
        }
    }

    /// The rows of deleted files and folders to add, faded so; or none.
    pub fn set_deleted(&mut self, deleted: Option<DeletedFade>) {
        let old = std::mem::replace(&mut self.model.borrow_mut().deleted, deleted);
        if old != deleted {
            self.list.repaint();
        }
    }

    /// The git states of the rows, or none: the git column comes and goes
    /// with them, a list sorted on it follows them, and so do the rows of
    /// what was deleted.
    pub fn set_git(&mut self, git: Option<RowStates>) {
        let changed = self.model.borrow().git != git;
        let mut sorted_by_git = false;
        if changed {
            let before = self.effective_sort();
            self.model.borrow_mut().git = git;
            self.sync_column();
            self.show_sort_arrow();
            sorted_by_git = [before, self.effective_sort()]
                .iter()
                .any(|sort| sort.0 == SortKey::Git);
        }
        // A listing under way gets its deleted rows and is sorted when it
        // ends. A name being edited is known by its row, which must not move:
        // asked again later (every look at git asks).
        let may_move = self.may_move();
        let deleted = may_move.then(|| self.deleted_to_change()).flatten();
        let moved = deleted.is_some() || (may_move && sorted_by_git);
        if moved {
            self.rearrange(deleted);
        }
        if changed || moved {
            self.list.repaint();
        }
    }

    /// The rows of deleted files and folders there should be: what git says
    /// was deleted in the folder and its listing does not have. None while it
    /// is read, or if it could not be.
    pub(super) fn deleted_wanted(&self) -> Vec<(String, bool)> {
        let rows = self.model.borrow();
        let (Some(git), Some(_)) = (&rows.git, rows.deleted) else {
            return Vec::new();
        };
        if !matches!(self.state, State::Done) {
            return Vec::new();
        }
        let mut wanted = git.deleted();
        if !wanted.is_empty() {
            let on_disk: HashSet<String> = (0..rows.listing.len())
                .filter(|&index| !rows.listing.entry(index).ghost)
                .map(|index| rows.name(index).to_lowercase())
                .collect();
            wanted.retain(|(name, _)| !on_disk.contains(&name.to_lowercase()));
        }
        wanted
    }

    /// The deleted rows to put in the listing, with their types' icons, if
    /// they are not the ones there.
    pub(super) fn deleted_to_change(&mut self) -> Option<Vec<(String, bool, i32)>> {
        let wanted = self.deleted_wanted();
        if self
            .model
            .borrow()
            .listing
            .ghosts()
            .eq(wanted.iter().cloned())
        {
            return None;
        }
        Some(
            wanted
                .into_iter()
                .map(|(name, is_dir)| {
                    let attributes = if is_dir {
                        FILE_ATTRIBUTE_DIRECTORY.0
                    } else {
                        FILE_ATTRIBUTE_NORMAL.0
                    };
                    let units: Vec<u16> = name.encode_utf16().collect();
                    let icon = self.deleted_icons.index(&[], &units, attributes);
                    (name, is_dir, icon)
                })
                .collect(),
        )
    }

    /// What names a row's entry through a change of the rows: its place among
    /// those on disk, which does not change, or a deleted one's name.
    pub(super) fn held(&self, row: usize) -> Option<Held> {
        let rows = self.model.borrow();
        let (index, entry) = rows.listing.row(row)?;
        Some(if entry.ghost {
            Held::Deleted(rows.name(index))
        } else {
            Held::OnDisk(index)
        })
    }

    /// The selected rows.
    pub(super) fn selected_rows(&self) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.list.next_selected(None), |&row| {
            self.list.next_selected(Some(row))
        })
    }

    /// Changes the deleted rows (if `deleted`) and sorts again.
    pub(super) fn rearrange(&mut self, deleted: Option<Vec<(String, bool, i32)>>) {
        self.keeping_items(|view| {
            if let Some(deleted) = &deleted {
                view.model.borrow_mut().listing.set_ghosts(deleted);
            }
            view.sort_rows();
        });
    }

    /// Runs `change`, which may move, add or take away rows, and **keeps the
    /// selection, the focus and the start of a Shift+click on the same
    /// items**: the list knows them by row, so what was selected would
    /// otherwise be other files, for `Delete` to take. An item no longer shown
    /// leaves the selection. **Every change of the rows goes through here**,
    /// but for those that only add at the end.
    pub(super) fn keeping_items(&mut self, change: impl FnOnce(&mut Self)) {
        let selected: Vec<Held> = self
            .selected_rows()
            .filter_map(|row| self.held(row))
            .collect();
        let focused = self.list.focused().and_then(|row| self.held(row));
        let anchor = self.list.anchor().and_then(|row| self.held(row));
        let edited = self
            .editing
            .and_then(|(row, _)| Some((row, self.held(row)?)));
        let (order, ghosts) = {
            let rows = self.model.borrow();
            let ghosts: Vec<(String, bool)> = rows.listing.ghosts().collect();
            (rows.listing.order.clone(), ghosts)
        };
        change(self);
        // The borrow ends before the list is told: it reads the rows.
        let (count, selected, focused, anchor, moved) = {
            let rows = self.model.borrow();
            let listing = &rows.listing;
            if listing.order == order && listing.ghosts().eq(ghosts) {
                return;
            }
            // Where each entry is now.
            let mut places = vec![None; listing.len()];
            for (row, &index) in listing.order.iter().enumerate() {
                places[index as usize] = Some(row);
            }
            // **Never a row that is not there.**
            let row_of = |held: &Held| {
                let index = match held {
                    Held::OnDisk(index) => Some(*index),
                    Held::Deleted(name) => listing
                        .find_shown_name(name)
                        .filter(|&index| listing.entry(index).ghost),
                };
                index.and_then(|index| places.get(index).copied().flatten())
            };
            // A name being edited is known by its row too: if another item is
            // to be there, the edit ends first, and nothing is renamed.
            let moved = edited.is_some_and(|(row, held)| row_of(&held) != Some(row));
            let selected: Vec<usize> = selected.iter().filter_map(row_of).collect();
            (
                listing.rows(),
                selected,
                focused.as_ref().and_then(row_of),
                anchor.as_ref().and_then(row_of),
                moved,
            )
        };
        if moved {
            self.editing = None;
            self.list.cancel_edit();
        }
        self.list.reset(count, &selected, focused, anchor);
    }
}
