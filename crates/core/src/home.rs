//! A folder a window keeps what it must not lose in, with a `lock` file it
//! holds for as long as it lives. A folder whose lock can be taken is that of a
//! window that is gone: another one may take in what it left. No window.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::ERROR_SHARING_VIOLATION;

const LOCK: &str = "lock";

/// A window's folder, held.
pub struct Home {
    folder: PathBuf,
    lock: File,
}

/// The lock of `folder`, shared with nobody: a second one fails.
fn lock(folder: &Path, create: bool) -> io::Result<File> {
    OpenOptions::new()
        .write(true)
        .create(create)
        .truncate(false)
        .share_mode(0)
        .open(folder.join(LOCK))
}

impl Home {
    /// A new folder of its own under `root`.
    ///
    /// # Errors
    ///
    /// It cannot be made.
    pub fn new(root: &Path) -> io::Result<Self> {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let name = format!("{}-{}", std::process::id(), now.map_or(0, |t| t.as_nanos()));
        let folder = root.join(name);
        fs::create_dir_all(&folder)?;
        let lock = lock(&folder, true)?;
        Ok(Self { folder, lock })
    }

    /// The folder of this name, made if need be, unless a living window holds
    /// it.
    ///
    /// # Errors
    ///
    /// It cannot be made.
    pub fn take(folder: PathBuf) -> io::Result<Option<Self>> {
        fs::create_dir_all(&folder)?;
        match lock(&folder, true) {
            Ok(lock) => Ok(Some(Self { folder, lock })),
            Err(error) if error.raw_os_error() == Some(ERROR_SHARING_VIOLATION.0 as i32) => {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }

    /// Where it is.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Takes the folder away: what it held is elsewhere, or not wanted.
    pub fn remove(self) {
        drop(self.lock);
        // One that stays is taken in again at the next start.
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// The folders under `root` whose window is gone, each now held.
pub fn abandoned(root: &Path) -> Vec<Home> {
    let entries = fs::read_dir(root).into_iter().flatten().flatten();
    entries
        .filter_map(|entry| {
            let folder = entry.path();
            // A living window's is shared with nobody: this fails.
            Some(Home {
                lock: lock(&folder, false).ok()?,
                folder,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("y-core-home-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        root
    }

    #[test]
    fn a_folder_is_abandoned_only_once_its_window_is_gone() {
        let root = root("abandoned");
        let home = Home::new(&root).expect("made");
        assert!(abandoned(&root).is_empty(), "its window holds it");
        drop(home);
        let mut found = abandoned(&root);
        assert_eq!(found.len(), 1);
        found.remove(0).remove();
        assert!(abandoned(&root).is_empty());
        fs::remove_dir_all(root).ok();
    }

    #[test]
    fn a_named_folder_is_held_by_one_at_a_time() {
        let root = root("take");
        let first = Home::take(root.join("one")).expect("made").expect("free");
        assert!(Home::take(root.join("one")).expect("asked").is_none());
        drop(first);
        assert!(Home::take(root.join("one")).expect("asked").is_some());
        fs::remove_dir_all(root).ok();
    }
}
