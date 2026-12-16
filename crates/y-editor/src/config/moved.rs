//! The state files of earlier versions, beside the settings file as
//! `<name>-<suffix>`, moved once into the state folder.

use std::fs;
use std::io;
use std::path::Path;

/// What was kept beside the settings. A tab on its way (`move`) is not worth
/// moving.
const SUFFIXES: [&str; 7] = [
    "sessions.xml",
    "backup",
    "bookmarks.txt",
    "recent.txt",
    "clipboard.bin",
    "clipboard-panel.txt",
    "projects",
];

/// Moves into `folder` what is beside `settings` and not there yet.
///
/// # Errors
///
/// Something could not be moved: it is left where it was.
pub(super) fn move_from(settings: &Path, name: &str, folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut failed = None;
    for suffix in SUFFIXES {
        let old = settings.with_file_name(format!("{name}-{suffix}"));
        let new = folder.join(suffix);
        if !old.exists() || new.exists() {
            continue;
        }
        // Another volume (a roaming folder redirected) takes a copy, the old
        // one then staying.
        if fs::rename(&old, &new).is_err()
            && let Err(error) = copy(&old, &new)
        {
            failed = Some(error);
        }
    }
    failed.map_or(Ok(()), Err)
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    if !from.is_dir() {
        return fs::copy(from, to).map(drop);
    }
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        copy(&entry.path(), &to.join(entry.file_name()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_old_files_are_moved_once() {
        let root = std::env::temp_dir().join(format!("y-dit-moved-{}", std::process::id()));
        let settings = root.join("y-dit.xml");
        let folder = root.join("state");
        fs::create_dir_all(root.join("y-dit-backup")).unwrap();
        fs::write(root.join("y-dit-backup/1.changes"), "a").unwrap();
        fs::write(root.join("y-dit-recent.txt"), "old").unwrap();
        move_from(&settings, "y-dit", &folder).unwrap();
        assert_eq!(fs::read(folder.join("backup/1.changes")).unwrap(), b"a");
        assert!(!root.join("y-dit-backup").exists());

        // What is there already is not written over.
        fs::write(root.join("y-dit-recent.txt"), "older").unwrap();
        move_from(&settings, "y-dit", &folder).unwrap();
        assert_eq!(fs::read(folder.join("recent.txt")).unwrap(), b"old");
        fs::remove_dir_all(root).ok();
    }
}
