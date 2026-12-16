//! Tabs of the last session whose file could not be opened: on a share or a
//! drive that is not there, or locked. They are not shown, but stay written
//! down, to come back at a later start.

use std::path::Path;

use crate::session::Tab;

/// Whether `tab`, which could not be opened, is kept: a pinned one, or one
/// whose file is not known to be gone.
pub(super) fn keeps(tab: &Tab) -> bool {
    let gone = |path: &Path| {
        matches!(path.try_exists(), Ok(false)) && path.parent().is_some_and(Path::is_dir)
    };
    tab.path
        .as_deref()
        .is_some_and(|path| tab.pinned || !gone(path))
}

/// Puts the tabs `away` among `tabs`, each at its former place, but those
/// whose file has a tab again. `active` goes on pointing at the same tab.
pub(super) fn put_back(tabs: &mut Vec<Tab>, active: &mut usize, away: &[(usize, Tab)]) {
    for (place, tab) in away {
        if tabs.iter().any(|open| open.path == tab.path) {
            continue;
        }
        let at = (*place).min(tabs.len());
        if at <= *active && !tabs.is_empty() {
            *active += 1;
        }
        // What was unsaved is put aside by the restore: no backup is named.
        let tab = Tab {
            backup: None,
            ..tab.clone()
        };
        tabs.insert(at, tab);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(path: &Path, pinned: bool) -> Tab {
        Tab {
            path: Some(path.to_path_buf()),
            pinned,
            ..Tab::default()
        }
    }

    #[test]
    fn a_deleted_file_is_forgotten_unless_pinned_and_one_out_of_reach_is_kept() {
        let folder = std::env::temp_dir();
        let deleted = folder.join("y-editor-away-no-such-file");
        let away = folder.join("y-editor-away-no-such-folder").join("file");
        assert!(!keeps(&tab(&deleted, false)));
        assert!(keeps(&tab(&deleted, true)));
        assert!(keeps(&tab(&away, false)));
        assert!(!keeps(&Tab::default()), "no file to come back to");
    }

    #[test]
    fn a_kept_tab_goes_back_to_its_place_until_its_file_is_open_again() {
        let [a, b, c] = ["a", "b", "c"].map(|name| tab(Path::new(name), false));
        let mut tabs = vec![a.clone(), c.clone()];
        let mut active = 1;
        let away = [(1, b.clone()), (9, a.clone())];
        put_back(&mut tabs, &mut active, &away);
        assert_eq!((tabs, active), (vec![a, b, c], 2));
    }
}
