//! Putting a finished temporary file in the target's place without losing
//! what was on the target: a link stays a link (what it leads to is written),
//! the attributes, permissions, named streams and creation time stay, and a
//! file with several names (hard links) keeps them all.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_FLAGS_AND_ATTRIBUTES, GetFileInformationByHandle,
    REPLACE_FILE_FLAGS, ReplaceFileW, SetFileAttributesW,
};
use windows::core::PCWSTR;

/// The file a save of `target` is to write: where a link leads.
pub(super) fn resolved(target: &Path) -> PathBuf {
    // Not there yet, or a drive that cannot say: the path as given.
    std::fs::canonicalize(target).unwrap_or_else(|_| target.to_path_buf())
}

/// Puts `temp`'s text in `target`'s place; `temp` is gone on success.
///
/// # Errors
///
/// It cannot be done. `temp` is left only if it holds the sole whole copy of
/// the text, the error then saying so.
pub(super) fn put_in_place(temp: &Path, target: &Path) -> io::Result<()> {
    let Ok(old) = std::fs::metadata(target) else {
        return std::fs::rename(temp, target).or_else(|error| discard(temp, error));
    };
    if names_of(target).is_ok_and(|names| names > 1) {
        return write_over(temp, target);
    }
    let (from, to) = (wide(temp), wide(target));
    // SAFETY: both paths are ended by a zero and outlive the call.
    let replaced = unsafe {
        ReplaceFileW(
            PCWSTR(to.as_ptr()),
            PCWSTR(from.as_ptr()),
            PCWSTR::null(),
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )
    };
    // A file system that cannot (some shares): the plain way.
    if replaced.is_err() {
        std::fs::rename(temp, target).or_else(|error| discard(temp, error))?;
    }
    // Hidden, system and the like. The text is saved whether or not it works.
    // SAFETY: as above.
    let _ = unsafe {
        SetFileAttributesW(
            PCWSTR(to.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(old.file_attributes()),
        )
    };
    Ok(())
}

fn discard(temp: &Path, error: io::Error) -> io::Result<()> {
    let _ = std::fs::remove_file(temp);
    Err(error)
}

/// How many names (hard links) the file has.
fn names_of(path: &Path) -> io::Result<u32> {
    let file = File::open(path)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and `info` is writable for the call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info) }
        .map_err(io::Error::other)?;
    Ok(info.nNumberOfLinks)
}

/// Writes into the file itself, so that its other names see the text. Not in
/// one step: `temp` stays until it is done.
fn write_over(temp: &Path, target: &Path) -> io::Result<()> {
    let mut from = File::open(temp)?;
    let mut to = match OpenOptions::new().write(true).truncate(true).open(target) {
        Ok(file) => file,
        // Nothing of the target was touched.
        Err(error) => return discard(temp, error),
    };
    io::copy(&mut from, &mut to)
        .and_then(|_| to.sync_all())
        .map_err(|error| {
            io::Error::other(format!("{error}. The whole text is in {}", temp.display()))
        })?;
    drop(from);
    let _ = std::fs::remove_file(temp);
    Ok(())
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

#[cfg(test)]
mod tests;
