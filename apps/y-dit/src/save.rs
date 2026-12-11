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
use crate::source::open_shared;

/// What is written at a time.
const BLOCK: usize = 256 * 1024;

/// Everything a save needs, owned, so a worker can do it.
pub struct SavePlan {
    /// The file the pieces of the file are in.
    pub original: Option<PathBuf>,
    pub pieces: Vec<Piece>,
    pub added: Vec<u8>,
    pub target: PathBuf,
}

/// How a file was when it was read: a save over a file that changed since is
/// refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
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
    let mut out = File::create(temp)?;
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
    out.sync_all()
}

fn copy_range(
    file: &File,
    start: u64,
    len: u64,
    block: &mut [u8],
    out: &mut File,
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
