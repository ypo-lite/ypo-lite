//! The files of the pictures pasted and not saved: PNG files with random
//! names, all in one folder of y-view's own. The name shown for a picture is
//! its tab's (`pages`), not the file's.
//!
//! They are ordinary files, so that a session can bring them back. A window
//! holds those of its tabs open ([`Held`]) and removes one it lets go; what no
//! window holds and no session names (`session`), the next paste removes.

use std::collections::HashSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use windows::core::GUID;

use crate::pages::{Page, Place};

/// A pasted picture's file, kept from [`sweep`] while this lives.
pub struct Held {
    path: PathBuf,
    open: File,
}

impl Held {
    /// The file at `path`, one of `folder`'s pasted pictures.
    ///
    /// # Errors
    ///
    /// `path` is not such a file's, or it cannot be opened.
    pub fn open(folder: &Path, path: &Path) -> io::Result<Held> {
        // The path comes from a command line, another window or a file: only a
        // pasted picture is read or removed on its word.
        if path.parent() != Some(folder) || !path.file_name().is_some_and(is_ours) {
            let why = "not a pasted picture's file";
            return Err(io::Error::new(io::ErrorKind::InvalidInput, why));
        }
        Ok(Held {
            path: path.to_path_buf(),
            open: File::open(path)?,
        })
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Removes the file: its picture is not wanted any more.
    pub fn discard(self) {
        drop(self.open);
        // One that stays is swept by a later paste.
        let _ = fs::remove_file(&self.path);
    }
}

/// Whether `name` is one [`create`] gives: 32 hexadecimal digits and `.png`.
fn is_ours(name: &OsStr) -> bool {
    name.to_str()
        .and_then(|name| name.strip_suffix(".png"))
        .is_some_and(|id| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// A new empty file in `folder` for a pasted picture, to be written by its
/// path.
///
/// # Errors
///
/// The file or its folder cannot be made.
pub fn create(folder: &Path) -> io::Result<Held> {
    fs::create_dir_all(folder)?;
    let path = folder.join(format!("{:032x}.png", GUID::new()?.to_u128()));
    // Open until the other handle is: a sweep finds it held all along.
    let _made = File::create_new(&path)?;
    Held::open(folder, &path)
}

/// Gives the unsaved picture of a tab from another window a file of our own in
/// `folder`, which `page` then names: that window lets its own go once the tab
/// has moved. `None` if it has no unsaved picture.
///
/// # Errors
///
/// `page` names no pasted picture's file, or it cannot be copied; `page` is
/// then as it was.
pub fn copy_for(folder: &Path, page: &mut Page) -> io::Result<Option<Held>> {
    let Place::Unsaved { file, .. } = &mut page.place else {
        return Ok(None);
    };
    let theirs = Held::open(folder, file)?;
    let ours = create(folder)?;
    let mut to = OpenOptions::new().write(true).open(ours.path())?;
    if let Err(error) = io::copy(&mut &theirs.open, &mut to) {
        ours.discard();
        return Err(error);
    }
    *file = ours.path().to_path_buf();
    Ok(Some(ours))
}

/// Removes the pasted pictures' files of `folder` that no window holds and that
/// `named` does not give; none while it gives nothing. Nothing is removed if
/// `folder` is a junction or a link.
pub fn sweep(folder: &Path, named: impl Fn() -> Option<HashSet<OsString>>) {
    // A junction in the folder's place would lead the removal elsewhere.
    if !fs::symlink_metadata(folder).is_ok_and(|found| found.is_dir()) {
        return;
    }
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let file = entry.file_type().is_ok_and(|kind| kind.is_file());
        let name = entry.file_name();
        let free = || named().is_some_and(|named| !named.contains(&name));
        // A named one is not even opened: a window restoring it must get it.
        if !file || !is_ours(&name) || !free() {
            continue;
        }
        // Opens only if no window has it.
        let alone = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(entry.path());
        // Asked again while nobody else can take the file: a window writes its
        // session before letting one go.
        let unwanted = alone.is_ok() && free();
        drop(alone);
        if unwanted {
            // One that stays is swept by a later paste.
            let _ = fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::{self, Depth};
    use crate::encode::Png;
    use crate::orientation::Orientation;
    use y_core::clipboard::PictureSink;

    /// A name [`create`] could have given.
    const LEFT: &str = "0123456789abcdef0123456789abcdef.png";

    fn scratch(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("y-view-pasted-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("folder");
        folder
    }

    fn unsaved(file: &Path) -> Page {
        Page {
            place: Place::Unsaved {
                file: file.to_path_buf(),
                name: "Pasted.png".to_string(),
            },
            ..Page::default()
        }
    }

    fn nothing_named() -> Option<HashSet<OsString>> {
        Some(HashSet::new())
    }

    #[test]
    fn the_file_is_written_read_copied_and_removed_when_discarded() {
        let folder = scratch("written");
        let held = create(&folder).expect("created");
        let path = held.path().to_path_buf();
        assert!(path.file_name().is_some_and(is_ours));

        let mut png = Png::new(&path);
        png.start(1, 1, false).expect("the encoder opens it");
        png.row(&[1, 2, 3]).expect("row");
        png.finish().expect("written");

        let read = decode::whole(&path, Orientation::default(), Depth::Bits32);
        assert_eq!(read.expect("the decoder reads it").size, (1, 1));

        let mut page = unsaved(&path);
        let copy = copy_for(&folder, &mut page)
            .expect("copied")
            .expect("a file");
        assert_eq!(page.unsaved(), Some(copy.path()));
        assert_eq!(page.title(), "Pasted.png");
        assert!(
            copy_for(&folder, &mut Page::default())
                .expect("none")
                .is_none()
        );
        sweep(&folder, nothing_named);
        assert!(path.exists() && copy.path().exists(), "held files stay");

        held.discard();
        assert!(!path.exists());
        let kept = fs::read(copy.path()).expect("the copy lives on");
        assert!(!kept.is_empty());
        fs::remove_dir_all(folder).expect("removed");
    }

    #[test]
    fn only_a_pasted_pictures_file_is_taken() {
        let folder = scratch("only");
        let elsewhere = scratch("elsewhere").join(LEFT);
        fs::write(&elsewhere, b"private").expect("written");
        // The right name in another folder, and a file that is not there.
        for source in [elsewhere.clone(), folder.join(LEFT), folder.join("a.png")] {
            let mut page = unsaved(&source);
            assert!(
                copy_for(&folder, &mut page).is_err(),
                "{}",
                source.display()
            );
            assert_eq!(page.unsaved(), Some(source.as_path()));
        }
        fs::remove_dir_all(folder).expect("removed");
        fs::remove_dir_all(elsewhere.parent().expect("folder")).expect("removed");
    }

    #[test]
    fn a_sweep_removes_only_pasted_pictures_nobody_holds_or_names() {
        let folder = scratch("swept");
        let held = create(&folder).expect("created");
        let (left, other) = (folder.join(LEFT), folder.join("notes.png"));
        fs::write(&left, b"left").expect("written");
        fs::write(&other, b"other").expect("written");
        sweep(&folder, || None);
        assert!(left.exists(), "nothing is known to be unwanted");
        sweep(&folder, || Some([OsString::from(LEFT)].into()));
        assert!(left.exists());
        sweep(&folder, nothing_named);
        assert!(!left.exists() && other.exists() && held.path().exists());
        drop(held);
        fs::remove_dir_all(folder).expect("removed");
    }
}
