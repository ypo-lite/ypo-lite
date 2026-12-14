//! Writing the text out without ever holding it: the pieces are copied,
//! block by block, to a temporary file beside the target, which then takes
//! the target's place in one step. A failure at any point leaves the target as
//! it was.

use std::fs::File;
use std::io::{self, Write};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::buffer::{Origin, Piece};
use crate::encoding::{Encoder, SaveFormat};
use crate::source::open_shared;

/// What is written at a time.
const BLOCK: usize = 256 * 1024;

/// Everything a save needs, owned, so a worker can do it.
pub struct SavePlan {
    /// The file the pieces of the file are in.
    pub original: Option<PathBuf>,
    /// The text, in order.
    pub pieces: Vec<Piece>,
    /// The append buffer the `Added` pieces point into.
    pub added: Vec<u8>,
    /// The file to write (replaced in one step when the copy is whole).
    pub target: PathBuf,
    /// The encoding, the mark and the line breaks to write.
    pub format: SaveFormat,
}

/// How a file was when it was read: a save over a file that changed since is
/// refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    /// The size, and the time in nanoseconds since 1970, to write it down.
    pub fn parts(self) -> (u64, Option<u64>) {
        let since = |t: SystemTime| t.duration_since(SystemTime::UNIX_EPOCH).ok();
        let time = self.modified.and_then(since);
        (
            self.len,
            time.and_then(|t| u64::try_from(t.as_nanos()).ok()),
        )
    }

    /// What [`Stamp::parts`] gave.
    pub fn from_parts(len: u64, nanos: Option<u64>) -> Self {
        let at = |n| SystemTime::UNIX_EPOCH.checked_add(std::time::Duration::from_nanos(n));
        Self {
            len,
            modified: nanos.and_then(at),
        }
    }

    /// How `path` is now.
    ///
    /// # Errors
    ///
    /// The file's size and time cannot be read.
    pub fn of(path: &Path) -> io::Result<Self> {
        let meta = std::fs::metadata(path)?;
        Ok(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }
}

/// The temporary file's name: beside the target, on the same volume.
fn temp_path(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".y-dit-tmp");
    target.with_file_name(name)
}

/// Writes the text of `plan` over `plan.target`.
///
/// # Errors
///
/// The temporary file cannot be written or put in the target's place, or the
/// text cannot be said in the format asked for (see [`Encoder`]); the target
/// is then as it was.
pub fn write_out(plan: &SavePlan) -> io::Result<()> {
    let temp = temp_path(&plan.target);
    let written = write_temp(plan, &temp).and_then(|()| std::fs::rename(&temp, &plan.target));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

fn write_temp(plan: &SavePlan, temp: &Path) -> io::Result<()> {
    let original = match (
        &plan.original,
        plan.pieces.iter().any(|p| p.origin == Origin::File),
    ) {
        (Some(path), true) => Some(open_shared(path)?),
        _ => None,
    };
    let file = File::create(temp)?;
    let mut out = Encoder::new(
        file,
        plan.format.encoding,
        plan.format.bom,
        plan.format.line_ending,
    )?;
    let mut block = vec![0u8; BLOCK];
    for piece in &plan.pieces {
        match piece.origin {
            Origin::Added => {
                let from = piece.start as usize;
                out.write_all(&plan.added[from..from + piece.len as usize])?;
            }
            Origin::File => {
                let file = original
                    .as_ref()
                    .ok_or_else(|| io::Error::other("the original file is gone"))?;
                copy_range(file, piece.start, piece.len, &mut block, &mut out)?;
            }
        }
    }
    out.finish()?.sync_all()
}

fn copy_range(
    file: &File,
    start: u64,
    len: u64,
    block: &mut [u8],
    out: &mut impl Write,
) -> io::Result<()> {
    let mut done = 0;
    while done < len {
        let want = ((len - done) as usize).min(block.len());
        let read = file.seek_read(&mut block[..want], start + done)?;
        if read == 0 {
            return Err(io::Error::other("the file is shorter than it was"));
        }
        out.write_all(&block[..read])?;
        done += read as u64;
    }
    Ok(())
}
