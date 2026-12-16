//! Where a window other than the first keeps its unsaved text: a folder of its
//! own, with a `lock` file it holds for as long as it lives. A folder whose
//! lock can be taken is that of a window that is gone: the first window takes
//! its tabs in. No window.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const LOCK: &str = "lock";

/// A window's folder, held.
pub(crate) struct Home {
    folder: PathBuf,
    lock: File,
}

/// The folder of the windows' own.
pub(crate) fn root() -> PathBuf {
    super::workspace::get().map_or_else(
        || crate::config::state_path("windows"),
        |ours| ours.state.join("windows"),
    )
}

impl Home {
    /// A new folder under `root`.
    ///
    /// # Errors
    ///
    /// It cannot be made.
    pub(crate) fn new(root: &Path) -> io::Result<Self> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let name = format!("{}-{}", std::process::id(), now.map_or(0, |t| t.as_nanos()));
        let folder = root.join(name);
        fs::create_dir_all(&folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(folder.join(LOCK))?;
        Ok(Self { folder, lock })
    }

    pub(crate) fn sessions_file(&self) -> PathBuf {
        self.folder.join("sessions.xml")
    }

    pub(crate) fn backup_folder(&self) -> PathBuf {
        self.folder.join("backup")
    }

    /// Takes the folder away: its text is elsewhere, or not wanted.
    pub(crate) fn remove(self) {
        drop(self.lock);
        // One that stays is taken in again at the next start.
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// The folders under `root` whose window is gone, each now held.
pub(crate) fn abandoned(root: &Path) -> Vec<Home> {
    let entries = fs::read_dir(root).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let folder = entry.path();
            // A living window's is shared with nobody: this fails.
            let lock = OpenOptions::new()
                .write(true)
                .share_mode(0)
                .open(folder.join(LOCK));
            Some(Home {
                lock: lock.ok()?,
                folder,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_abandoned_only_once_its_window_is_gone() {
        let root = std::env::temp_dir().join(format!("y-dit-home-{}", std::process::id()));
        let home = Home::new(&root).unwrap();
        assert!(abandoned(&root).is_empty(), "its window holds it");
        drop(home);
        let mut found = abandoned(&root);
        assert_eq!(found.len(), 1);
        found.remove(0).remove();
        assert!(abandoned(&root).is_empty());
        fs::remove_dir_all(root).ok();
    }
}
