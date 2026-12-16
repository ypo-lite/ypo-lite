//! Renaming in place: the box opened on a row, its keys.

use super::*;

impl View {
    /// F2: edit the name of the focused item.
    pub fn begin_rename(&mut self) {
        if let Some(row) = self.list.focused()
            && !self.is_deleted_row(row)
        {
            self.start_edit(row);
        }
    }

    /// Opens `row`'s name for editing, its box followed from here.
    pub(super) fn start_edit(&mut self, row: usize) {
        if let Some(edit) = self.list.edit_name(row) {
            self.edit_started(row, edit);
        }
    }

    /// A box is open on `row`: the app checks what is typed in it.
    pub(super) fn edit_started(&mut self, row: usize, edit: HWND) {
        name_box::install(edit, self.parent);
        self.editing = Some((row, edit));
    }

    /// A key typed in the rename box ([`rename::WM_RENAME_KEY`]); whether to
    /// swallow it. A character Windows refuses in a name is turned away with
    /// the tip, and Enter on a name that cannot be used shows why instead of
    /// ending the edit (an empty name ends it: nothing is renamed).
    pub fn on_edit_key(&self, key: usize, is_char: bool) -> bool {
        let Some((row, edit)) = self.editing else {
            return false;
        };
        let error = if is_char {
            match char::from_u32(key as u32) {
                Some(c) if names::is_invalid_char(c) => Some(NameError::InvalidChar),
                _ => None,
            }
        } else if key == usize::from(VK_RETURN.0) {
            match names::clean_name(&y_core::window::text(edit), &|n| {
                self.name_taken(n, Some(row))
            }) {
                Err(NameError::Empty) | Ok(_) => None,
                Err(error) => Some(error),
            }
        } else {
            None
        };
        match error {
            Some(error) => {
                name_box::show_tip(edit, "Can't use that name", &error.message());
                true
            }
            None => false,
        }
    }
}
