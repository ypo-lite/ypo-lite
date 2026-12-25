//! The unsaved text of windows that are gone without closing (a crash, a
//! shutdown): the first window takes it in at its start.

use super::App;
use crate::session::{Store, Tab, home};

impl App {
    /// Takes the tab `tab`, its backup in `folder`, under a key of this
    /// window's: whether it was opened with its unsaved text, `None` if it
    /// could not be opened.
    pub(super) fn adopt_tab(&mut self, tab: &Tab, folder: &std::path::Path) -> Option<bool> {
        let backed = self.restore_tab_from(tab, folder)?;
        let last = self.documents.len() - 1;
        self.next_id += 1;
        self.documents[last].id = self.next_id;
        if tab.path.is_none() && self.documents[..last].iter().any(|d| d.title == tab.title) {
            let title = format!("Untitled {}", self.next_number);
            self.next_number += 1;
            (self.documents[last].title, self.documents[last].path) = (title.clone(), title);
        }
        Some(backed)
    }

    pub(super) fn adopt_abandoned(&mut self) {
        let mut taken = Vec::new();
        for gone in home::abandoned(&home::root()) {
            let store = match Store::load(&home::sessions_file(&gone)) {
                Ok(store) => store,
                Err(error) => {
                    self.say(format!("Another window's text: {error}"));
                    continue;
                }
            };
            for tab in store.last.tabs.iter().filter(|t| t.backup.is_some()) {
                self.adopt_tab(tab, &home::backup_folder(&gone));
            }
            taken.push(gone);
        }
        // Only once it is in our own backup are theirs removed.
        if !taken.is_empty() && self.write_session() {
            for gone in taken {
                gone.remove();
            }
        }
    }
}
