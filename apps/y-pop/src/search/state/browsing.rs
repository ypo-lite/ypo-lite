//! The Miller columns of the tray menus section, and the details pane.

use super::{Key, Mods, Outcome, State};
use crate::model::ActionId;
use crate::search::columns::{Columns, PaneView, Preview};
use crate::search::index::Index;

impl State {
    /// Whether the rows are the focused column of the tray menus.
    pub(super) fn showing_columns(&self) -> bool {
        self.column_depth().is_some()
    }

    /// How many columns are left of the focused one, while the columns are
    /// what is shown: nothing typed, and no group entered from a search.
    pub fn column_depth(&self) -> Option<usize> {
        let columns = self.columns.as_ref().filter(|columns| columns.showing)?;
        Some(columns.depth())
    }

    /// The columns to draw, left to right: all of them, then the preview of the
    /// selected row. `None` unless the columns are shown.
    pub fn column_panes(&self, index: &Index) -> Option<Vec<PaneView>> {
        let columns = self.columns.as_ref().filter(|columns| columns.showing)?;
        let (focused, left) = columns.panes().split_last()?;
        let mut panes: Vec<PaneView> = left
            .iter()
            .map(|pane| PaneView {
                items: pane.items.clone(),
                selected: Some(pane.selected),
                ..PaneView::default()
            })
            .collect();
        panes.push(PaneView {
            items: focused.items.clone(),
            selected: self.selected,
            waiting: focused.waiting.is_some(),
            details: None,
        });
        let selected = self.selected_hit().map(|hit| hit.entry);
        panes.push(match Columns::preview(index, selected) {
            Preview::Items(items) => PaneView {
                items,
                ..PaneView::default()
            },
            Preview::Details(entry) => PaneView {
                details: Some(entry),
                ..PaneView::default()
            },
            Preview::Nothing => PaneView::default(),
        });
        Some(panes)
    }

    /// The entries the focused column was reached through: the breadcrumb.
    pub fn column_crumbs(&self) -> Vec<u32> {
        self.columns.as_ref().map_or_else(Vec::new, Columns::crumbs)
    }

    /// `→`: the column of the selected group or browsed folder opens, focused.
    pub(super) fn column_in(&mut self, index: &Index) -> Outcome {
        let Some(hit) = self.selected_hit() else {
            return Outcome::Nothing;
        };
        let selected = self.selected.unwrap_or(0);
        let Some(columns) = self.columns.as_mut() else {
            return Outcome::Nothing;
        };
        columns.focused_mut().selected = selected;
        let Some(pane) = columns.open(index, hit.entry) else {
            return Outcome::Nothing;
        };
        let waiting = pane.waiting;
        self.show_column(index);
        waiting.map_or(Outcome::Redraw, Outcome::ListFolder)
    }

    /// `←`: back to the column before, its selection where it was.
    pub(super) fn column_back(&mut self, index: &Index) -> Outcome {
        if !self.columns.as_mut().is_some_and(Columns::back) {
            return Outcome::Nothing;
        }
        self.show_column(index);
        Outcome::Redraw
    }

    /// Makes the last column the rows, at its own selection.
    pub(super) fn show_column(&mut self, index: &Index) {
        self.selected = self
            .columns
            .as_ref()
            .map(|columns| columns.focused().selected);
        self.refresh(index);
    }

    /// A folder's listing is here: `items` are its files, as index entries. The
    /// column may be gone by now, and then nothing happens.
    pub fn column_listed(&mut self, index: &Index, folder: u32, items: Vec<u32>) {
        let Some(columns) = self.columns.as_mut() else {
            return;
        };
        if columns.listed(folder, items) && columns.showing {
            self.show_column(index);
        }
    }

    /// Row `row` of column `pane` becomes the selection, closing the columns
    /// right of it. `pane` one past the last is the preview, which opens first.
    pub fn column_select(&mut self, index: &Index, pane: usize, row: usize) -> Outcome {
        let Some(depth) = self.column_depth() else {
            return Outcome::Nothing;
        };
        if pane == depth + 1 && self.column_in(index) == Outcome::Nothing {
            return Outcome::Nothing;
        }
        let Some(columns) = self.columns.as_mut() else {
            return Outcome::Nothing;
        };
        let holds = |pane: &crate::search::columns::Pane| row < pane.items.len();
        if !columns.panes().get(pane).is_some_and(holds) {
            return Outcome::Nothing;
        }
        columns.focus(pane);
        columns.focused_mut().selected = row;
        self.show_column(index);
        Outcome::Redraw
    }

    /// A click on a row of a column: selects it, and goes in if something opens
    /// from it. An app is opened from the details, whose buttons say so.
    pub fn column_click(&mut self, index: &Index, pane: usize, row: usize) -> Outcome {
        let selected = self.column_select(index, pane, row);
        match self.selected_hit() {
            Some(hit)
                if selected != Outcome::Nothing
                    && Columns::opens(&index.entries()[hit.entry as usize]) =>
            {
                match self.column_in(index) {
                    Outcome::Nothing => selected,
                    outcome => outcome,
                }
            }
            _ => selected,
        }
    }

    /// The keys that mean something else in the columns. `None`: the box's
    /// usual meaning, which is what moves the selection and runs the actions.
    pub(super) fn column_key(&mut self, index: &Index, key: Key, mods: Mods) -> Option<Outcome> {
        let plain = mods == Mods::default();
        let back_key = (plain && matches!(key, Key::Left | Key::Backspace))
            || (key == Key::Tab && mods.shift && !mods.ctrl && !mods.alt);
        let opens = self
            .selected_hit()
            .is_some_and(|hit| Columns::opens(&index.entries()[hit.entry as usize]));
        match key {
            Key::Right | Key::Tab if plain => Some(self.column_in(index)),
            Key::Enter if plain && opens => Some(self.column_in(index)),
            // From the first column these leave the section, as anywhere.
            _ if back_key && self.column_depth().is_some_and(|depth| depth > 0) => {
                Some(self.column_back(index))
            }
            Key::Home if plain => Some(self.step(isize::MIN)),
            Key::End if plain => Some(self.step(isize::MAX)),
            _ => None,
        }
    }

    /// The actions the details of the selected row show as buttons.
    pub fn details_buttons(&self, index: &Index) -> Vec<ActionId> {
        self.available_actions(index)
            .into_iter()
            .map(|action| action.id)
            .filter(|id| matches!(id, ActionId::Open | ActionId::Reveal | ActionId::Edit))
            .collect()
    }

    /// A click on the `n`th of [`Self::details_buttons`].
    pub fn details_click(&mut self, index: &Index, n: usize) -> Outcome {
        match self.details_buttons(index).get(n) {
            Some(&id) => self.perform(index, id),
            None => Outcome::Nothing,
        }
    }
}
