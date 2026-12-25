//! The temporary copies of a user's text: a converted file, a copy unpacked
//! from a backup. None is to stay behind: each is a
//! [`ScratchFile`], and what a power cut leaves is swept at the next start.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use y_core::scratch::ScratchFile;

/// Where the copies go, once the application has said.
static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// Keeps the copies in `folder`, not the temporary folder, and removes those
/// an earlier run left there. To be said once, at the start.
pub fn set_scratch_folder(folder: PathBuf) {
    sweep(&folder);
    let _ = FOLDER.set(folder);
}

/// Removes the copies of `folder` that no process holds.
fn sweep(folder: &Path) {
    y_core::scratch::sweep(folder, |name| {
        let name = name.to_string_lossy();
        name.starts_with("y-dit-") && name.ends_with(".tmp")
    });
}

/// A temporary file that is deleted when this is dropped, or the process ends.
pub struct Scratch(ScratchFile);

impl Scratch {
    /// An empty one.
    pub(super) fn new() -> io::Result<Self> {
        let folder = FOLDER
            .get()
            .filter(|folder| fs::create_dir_all(folder).is_ok())
            .cloned()
            .unwrap_or_else(std::env::temp_dir);
        Self::in_folder(&folder)
    }

    fn in_folder(folder: &Path) -> io::Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = folder.join(format!("y-dit-{}-{n}.tmp", std::process::id()));
        // Others open it sharing its deletion, as Rust's files and
        // `open_shared` do.
        ScratchFile::create(path).map(Self)
    }

    /// A temporary file holding `bytes`.
    ///
    /// # Errors
    ///
    /// It cannot be written.
    pub fn holding(bytes: &[u8]) -> io::Result<Self> {
        let scratch = Self::new()?;
        fs::write(scratch.path(), bytes)?;
        Ok(scratch)
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        self.0.path()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::open_shared;
    use std::io::Read;

    #[test]
    fn a_copy_can_be_read_and_goes_with_its_last_handle() {
        let scratch = Scratch::holding(b"text").unwrap();
        let path = scratch.path().to_path_buf();
        assert_eq!(fs::read(&path).unwrap(), b"text");
        let mut reader = open_shared(&path).unwrap();
        drop(scratch);
        let mut read = String::new();
        reader.read_to_string(&mut read).unwrap();
        assert_eq!(read, "text");
        drop(reader);
        assert!(!path.exists());
    }

    #[test]
    fn a_sweep_takes_what_was_left_and_leaves_what_is_held() {
        let folder = std::env::temp_dir().join(format!("y-text-sweep-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let (left, other) = (folder.join("y-dit-1-0.tmp"), folder.join("notes.tmp"));
        fs::write(&left, b"left").unwrap();
        fs::write(&other, b"other").unwrap();
        let held = Scratch::in_folder(&folder).unwrap();
        sweep(&folder);
        assert!(!left.exists() && other.exists() && held.path().exists());
        drop(held);
        fs::remove_dir_all(&folder).unwrap();
    }
}
