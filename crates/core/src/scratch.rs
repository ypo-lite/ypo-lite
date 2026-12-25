//! Temporary files that do not stay behind: each is opened to be deleted with
//! its last handle, which the system closes however the process ends. Only a
//! power cut or a system crash leaves one, for [`sweep`] to remove.
//!
//! Another reader must allow the deletion to open such a file, as Rust's
//! `File::open` does.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::{DELETE, FILE_FLAG_DELETE_ON_CLOSE};

/// A temporary file that is deleted when this is dropped, or the process ends.
pub struct ScratchFile {
    path: PathBuf,
    /// Its closing is what deletes the file (once no reader has it open).
    _held: File,
}

impl ScratchFile {
    /// An empty file at `path`, to be written and read by that path. A file
    /// left there is taken over.
    ///
    /// # Errors
    ///
    /// The file cannot be made: its folder must exist.
    pub fn create(path: PathBuf) -> io::Result<ScratchFile> {
        let held = OpenOptions::new()
            // Asked by `create`; `access_mode` then says what is really asked.
            .write(true)
            .create(true)
            .truncate(true)
            .access_mode(GENERIC_READ.0 | GENERIC_WRITE.0 | DELETE.0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
            .open(&path)?;
        Ok(ScratchFile { path, _held: held })
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Removes the files of `folder` whose name `is_ours` accepts and that no
/// process holds. Nothing is removed if `folder` is a junction or a link.
pub fn sweep(folder: &Path, is_ours: impl Fn(&OsStr) -> bool) {
    // A junction in the folder's place would lead the removal elsewhere.
    if !fs::symlink_metadata(folder).is_ok_and(|found| found.is_dir()) {
        return;
    }
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if file && is_ours(&entry.file_name()) {
            // Opens only if nobody has it, and it goes as this is closed.
            let _ = OpenOptions::new()
                .access_mode(GENERIC_READ.0 | DELETE.0)
                .share_mode(0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
                .open(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("y-core-scratch-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("folder");
        folder
    }

    fn ours(name: &OsStr) -> bool {
        name.to_string_lossy().ends_with(".tmp")
    }

    #[test]
    fn a_file_is_written_read_and_goes_with_its_last_handle() {
        let folder = folder("held");
        let scratch = ScratchFile::create(folder.join("a.tmp")).expect("made");
        let path = scratch.path().to_path_buf();
        fs::write(&path, b"text").expect("written");
        let mut reader = File::open(&path).expect("opened");
        drop(scratch);
        let mut read = String::new();
        reader.read_to_string(&mut read).expect("read");
        assert_eq!(read, "text");
        drop(reader);
        assert!(!path.exists());
        fs::remove_dir_all(folder).expect("removed");
    }

    #[test]
    fn a_sweep_takes_what_was_left_and_leaves_what_is_held_or_not_ours() {
        let folder = folder("sweep");
        let (left, other) = (folder.join("left.tmp"), folder.join("notes.txt"));
        fs::write(&left, b"left").expect("written");
        fs::write(&other, b"other").expect("written");
        let held = ScratchFile::create(folder.join("held.tmp")).expect("made");
        sweep(&folder, ours);
        assert!(!left.exists() && other.exists() && held.path().exists());
        drop(held);
        fs::remove_dir_all(folder).expect("removed");
    }

    #[test]
    fn a_sweep_does_not_go_through_a_junction() {
        let target = folder("target");
        let left = target.join("left.tmp");
        fs::write(&left, b"left").expect("written");
        let holder = folder("junction");
        let junction = holder.join("in");
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([&junction, &target])
            .output()
            .expect("mklink");
        assert!(made.status.success(), "junction");
        sweep(&junction, ours);
        assert!(left.exists());
        fs::remove_dir(&junction).expect("junction removed");
        fs::remove_dir_all(holder).expect("removed");
        fs::remove_dir_all(target).expect("removed");
    }
}
