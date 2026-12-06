//! The action menu of a result, and the actions it offers.

use super::{ActionMenu, Chord, Key, Mods, Outcome, Row, State};
use crate::model::ActionId;
use crate::search::actions::{self, Available};
use crate::search::index::{Index, Kind};

impl State {
    /// The actions that apply to the selected result, in the configured
    /// order, each with its shortcut: the lines of the action menu.
    pub fn available_actions(&self, index: &Index) -> Vec<Available> {
        self.selected_hit()
            .map(|hit| {
                actions::available(
                    &self.actions,
                    &index.entries()[hit.entry as usize],
                    self.is_recent(hit),
                )
            })
            .unwrap_or_default()
    }

    /// What the action menu calls `id` on the selected result.
    pub fn action_label(&self, index: &Index, id: ActionId) -> &'static str {
        self.selected_hit().map_or(id.label(), |hit| {
            actions::label(id, &index.entries()[hit.entry as usize])
        })
    }

    /// What a row button calls `id` on the selected result.
    pub fn action_short_label(&self, index: &Index, id: ActionId) -> &'static str {
        self.selected_hit().map_or(id.short_label(), |hit| {
            actions::short_label(id, &index.entries()[hit.entry as usize])
        })
    }

    /// The action menu's key, to be recognised by the window.
    pub fn menu_key(&self) -> Chord {
        self.actions.menu_key
    }

    /// Does `action` to the selected result, if it applies to it. Open on a
    /// group enters it (it becomes a chip and the box searches inside it).
    pub(super) fn perform(&mut self, index: &Index, action: ActionId) -> Outcome {
        let Some(hit) = self.selected_hit() else {
            return Outcome::Nothing;
        };
        let entry = &index.entries()[hit.entry as usize];
        if action == ActionId::Forget {
            return if self.is_recent(hit) {
                Outcome::Activate(hit, action)
            } else {
                Outcome::Nothing
            };
        }
        if !actions::applies(action, entry) {
            return Outcome::Nothing;
        }
        if action == ActionId::Open && entry.kind == Kind::Group {
            return self.enter_selected(index);
        }
        Outcome::Activate(hit, action)
    }

    /// `Alt+n`: opens the `n`th result (counting from 1), whichever group it
    /// is listed under.
    pub(super) fn pick(&mut self, index: &Index, n: usize) -> Outcome {
        let row = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, Row::Result(_)))
            .nth(n.saturating_sub(1))
            .map(|(row, _)| row);
        match row {
            Some(row) => {
                self.selected = Some(row);
                self.perform(index, ActionId::Open)
            }
            None => Outcome::Nothing,
        }
    }

    /// The open action menu, if any.
    pub fn menu(&self) -> Option<&ActionMenu> {
        self.menu.as_ref()
    }

    /// Opens the action menu on the selected result. Nothing happens if there
    /// is no result, or no action applies to it.
    pub fn open_menu(&mut self, index: &Index) -> Outcome {
        let (Some(row), items) = (self.selected, self.available_actions(index)) else {
            return Outcome::Nothing;
        };
        if items.is_empty() {
            return Outcome::Nothing;
        }
        self.menu = Some(ActionMenu {
            row,
            items,
            selected: 0,
        });
        Outcome::Redraw
    }

    /// A right click on `row`: selects it and opens its menu.
    pub fn open_menu_at(&mut self, index: &Index, row: usize) -> Outcome {
        if !matches!(self.rows.get(row), Some(Row::Result(_))) {
            return Outcome::Nothing;
        }
        self.selected = Some(row);
        self.open_menu(index)
    }

    /// Closes the menu without doing anything. `false` if none was open.
    pub fn close_menu(&mut self) -> bool {
        self.menu.take().is_some()
    }

    /// Hover: lights line `item` of the menu. `false` if nothing changed.
    pub fn menu_select(&mut self, item: usize) -> bool {
        match self.menu.as_mut() {
            Some(menu) if item < menu.items.len() && menu.selected != item => {
                menu.selected = item;
                true
            }
            _ => false,
        }
    }

    /// A click on line `item` of the menu: does that action.
    pub fn menu_click(&mut self, index: &Index, item: usize) -> Outcome {
        let id = self
            .menu
            .as_ref()
            .and_then(|menu| menu.items.get(item))
            .map(|a| a.id);
        match id {
            Some(id) => self.choose(index, id),
            None => Outcome::Nothing,
        }
    }

    /// What the keys do while the menu is open: move in it, choose from it,
    /// or close it. An action's own shortcut works too, if the action is in
    /// the menu.
    pub(super) fn menu_keypress(&mut self, index: &Index, key: Key, mods: Mods) -> Outcome {
        let Some(menu) = self.menu.as_mut() else {
            return Outcome::Nothing;
        };
        let last = menu.items.len().saturating_sub(1);
        let chord = Chord::new(key, mods);

        match key {
            Key::Escape => {
                self.menu = None;
                Outcome::Redraw
            }
            Key::Up => {
                menu.selected = menu.selected.checked_sub(1).unwrap_or(last);
                Outcome::Redraw
            }
            Key::Down => {
                menu.selected = if menu.selected >= last {
                    0
                } else {
                    menu.selected + 1
                };
                Outcome::Redraw
            }
            Key::Home => {
                menu.selected = 0;
                Outcome::Redraw
            }
            Key::End => {
                menu.selected = last;
                Outcome::Redraw
            }
            // The lit line, whatever Enter does outside the menu.
            Key::Enter if mods == Mods::default() => {
                let id = menu.items[menu.selected].id;
                self.choose(index, id)
            }
            _ if key == Key::ContextMenu || chord == self.actions.menu_key => {
                self.menu = None;
                Outcome::Redraw
            }
            _ => {
                let bound = menu
                    .items
                    .iter()
                    .find(|item| item.key == Some(chord))
                    .map(|item| item.id);
                match bound {
                    Some(id) => self.choose(index, id),
                    None => Outcome::Nothing,
                }
            }
        }
    }

    /// Closes the menu and does `id` to the result it was opened on.
    pub(super) fn choose(&mut self, index: &Index, id: ActionId) -> Outcome {
        self.menu = None;
        match self.perform(index, id) {
            Outcome::Nothing => Outcome::Redraw,
            outcome => outcome,
        }
    }
}
