//! A tab on its way to another window: a folder of its own beside the
//! settings, holding the tab as a session writes one and, with unsaved text,
//! its backup. The window that takes it removes the folder, which is how the
//! one that gave it knows. No window.

use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::session::{self, Session, Store, Tab};

/// The key of the one backup in the folder.
pub(crate) const KEY: u64 = 1;
const TAB_FILE: &str = "tab.xml";
/// A folder no window took is removed once this old.
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) fn root() -> PathBuf {
    crate::config::state_path("move")
}

/// A new folder under `root`, those long left behind going first.
///
/// # Errors
///
/// It cannot be made.
pub(crate) fn new_folder(root: &Path) -> io::Result<PathBuf> {
    for old in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let age = old.metadata().and_then(|m| m.modified());
        if age.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT)) {
            // One that stays is tried again at the next move.
            let _ = std::fs::remove_dir_all(old.path());
        }
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let name = format!("{}-{}", std::process::id(), now.map_or(0, |t| t.as_nanos()));
    let folder = root.join(name);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// # Errors
///
/// The folder cannot be written.
pub(crate) fn write_tab(folder: &Path, tab: Tab) -> io::Result<()> {
    let store = Store {
        last: Session {
            tabs: vec![tab],
            ..Session::default()
        },
        named: Vec::new(),
    };
    store.save(&folder.join(TAB_FILE))
}

/// The tab in `folder`, if it is one of ours: another program may name any
/// folder, and this one is removed afterwards.
pub(crate) fn read_tab(root: &Path, folder: &Path) -> Option<Tab> {
    let ours = folder.parent() == Some(root) && folder.file_name().is_some();
    let file = folder.join(TAB_FILE);
    if !ours || !file.is_file() {
        return None;
    }
    Store::load(&file).ok()?.last.tabs.into_iter().next()
}

pub(crate) fn remove(folder: &Path) {
    // One that stays is removed once old, by `new_folder`.
    let _ = std::fs::remove_dir_all(folder);
}

/// Writes a backup's parts where [`session::changes_file`] and
/// [`session::copy_file`] find them.
///
/// # Errors
///
/// A file cannot be read or written.
pub(crate) fn write_backup(
    folder: &Path,
    record: &[u8],
    original: Option<(&Path, (u64, u64))>,
    compress: bool,
) -> io::Result<()> {
    session::put_backup(&session::changes_file(folder, KEY), record, compress)?;
    if let Some((content, of)) = original {
        session::put_backup(
            &session::copy_file(folder, KEY, of),
            &std::fs::read(content)?,
            compress,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_is_read_back_only_from_a_folder_of_ours() {
        let root = std::env::temp_dir().join(format!("y-dit-move-{}", std::process::id()));
        let folder = new_folder(&root).unwrap();
        let tab = Tab {
            title: "Untitled 3".into(),
            backup: Some(KEY),
            ..Tab::default()
        };
        write_tab(&folder, tab.clone()).unwrap();
        assert_eq!(read_tab(&root, &folder), Some(tab));
        assert_eq!(read_tab(&folder, &folder), None, "not a child of the root");
        assert_eq!(read_tab(&root, &root), None);
        remove(&folder);
        assert!(!folder.exists());
        std::fs::remove_dir_all(root).ok();
    }
}
