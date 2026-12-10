//! Noticing that `y-plore.xml` or `y-plore-folders.xml` changed on disk
//! (plan 3.5): y-plore writes the folders file at any time (`Ctrl+D`, a
//! folder's look, its git dialog), and a person may edit either by hand.
//!
//! A file's [`Stamp`] is its size and last write time; [`wait`] compares the
//! two files' stamps with the ones it was given, twice a second, on the thread
//! pool (`ComponentContext::spawn_background`), and returns the new ones when
//! either differs. What changed is then decided from the bytes, by the app: a
//! stamp only says *look again*. Polling rather than a change notification, as
//! `y-pop-config` waits for its requests: it is one `stat` per file per half
//! second while the window is open, and nothing to close.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// How often the files are looked at.
const EVERY: Duration = Duration::from_millis(500);

/// A file's size and last write time; `None`: no such file (or unreadable).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp(Option<(u64, SystemTime)>);

impl Stamp {
    pub fn of(path: &Path) -> Stamp {
        let meta = std::fs::metadata(path).ok();
        Stamp(meta.and_then(|meta| Some((meta.len(), meta.modified().ok()?))))
    }
}

/// The stamps of both files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamps {
    pub settings: Stamp,
    pub folders: Stamp,
}

/// The two files the editor works on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Files {
    pub settings: PathBuf,
    pub folders: PathBuf,
}

impl Files {
    pub fn stamps(&self) -> Stamps {
        Stamps {
            settings: Stamp::of(&self.settings),
            folders: Stamp::of(&self.folders),
        }
    }
}

/// Blocks until a stamp differs from `seen`, and returns the new ones; `None`
/// once `cancelled` says so (the window closing).
pub fn wait(files: &Files, seen: Stamps, cancelled: impl Fn() -> bool) -> Option<Stamps> {
    loop {
        if cancelled() {
            return None;
        }
        let now = files.stamps();
        if now != seen {
            return Some(now);
        }
        std::thread::sleep(EVERY);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_file_changes_its_stamp_and_wait_sees_it() {
        let directory =
            std::env::temp_dir().join(format!("y-plore-config-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let files = Files {
            settings: directory.join("y-plore.xml"),
            folders: directory.join("y-plore-folders.xml"),
        };
        let before = files.stamps();
        assert_eq!(before, Stamps::default(), "no files: no stamps");

        std::fs::write(&files.folders, "<folders/>").unwrap();
        let after = wait(&files, before, || false).expect("not cancelled");
        assert_ne!(after.folders, before.folders);
        assert_eq!(after.settings, before.settings);

        // Cancelled: returns at once, whatever the files do.
        assert_eq!(wait(&files, after, || true), None);
        let _ = std::fs::remove_dir_all(&directory);
    }
}
