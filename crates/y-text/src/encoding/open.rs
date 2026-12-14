//! Opening a file as text: what it is, and the buffer over it, in place when
//! it is UTF-8 and through a scratch copy in UTF-8 when it is not.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::os::windows::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::{
    Decoder, Encoding, Format, HEAD, LineEnding, bom_len, detect_encoding, detect_line_ending,
    looks_binary,
};
use crate::buffer::Buffer;
use crate::source::open_shared;

/// What is read from the file at a time while it is converted.
const BLOCK: usize = 256 * 1024;

/// A file in the temporary folder that is deleted when this is dropped.
pub struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("y-dit-{}-{n}.tmp", std::process::id())))
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A file opened as text.
pub struct Opened {
    /// The text, over the file or over its UTF-8 copy.
    pub buffer: Buffer,
    /// What the file was (kept when it is saved).
    pub format: Format,
    /// The file the buffer reads (the scratch copy, or the file itself): the
    /// lines are counted in it, and a save copies the unchanged pieces from it.
    pub content: PathBuf,
    /// The file [looks binary](looks_binary), whether it was read as it is or,
    /// with an encoding given, as text.
    pub binary: bool,
}

/// Reads up to `len` bytes of `file` from `at`.
fn read_at(file: &File, at: u64, len: usize) -> io::Result<Vec<u8>> {
    let mut data = vec![0u8; len];
    let mut have = 0;
    while have < len {
        match file.seek_read(&mut data[have..], at + have as u64)? {
            0 => break,
            n => have += n,
        }
    }
    data.truncate(have);
    Ok(data)
}

/// Opens the file at `path` as text: finds its format in the first window and
/// reads it in place if it is UTF-8 with LF or CRLF breaks, else converts it
/// to a UTF-8 copy first. A binary file is read in place, byte for byte: its
/// format says UTF-8 without a mark and LF, so that a copy of it is exact.
///
/// # Errors
///
/// The file cannot be read, or the copy cannot be written.
pub fn open_text(path: &Path) -> io::Result<Opened> {
    open_as(path, None)
}

/// [`open_text`], with the encoding given rather than found: for a file the
/// detection got wrong, a binary one included. A byte-order mark of that
/// encoding is still skipped.
///
/// # Errors
///
/// The file cannot be read, or the copy cannot be written.
pub fn open_as(path: &Path, chosen: Option<Encoding>) -> io::Result<Opened> {
    let file = open_shared(path)?;
    let size = file.metadata()?.len();
    let head = read_at(&file, 0, HEAD.min(size as usize))?;
    let binary = looks_binary(&head, size);
    if binary && chosen.is_none() {
        let format = Format {
            line_ending: LineEnding::Lf,
            ..Format::NEW
        };
        let buffer = Buffer::open_skipping(path, 0, None)?;
        return Ok(Opened {
            buffer,
            format,
            content: path.to_path_buf(),
            binary,
        });
    }
    let (encoding, bom) = match chosen {
        Some(encoding) => (encoding, has_mark(&head, encoding)),
        None => detect_encoding(&head, size),
    };
    let skip = bom_len(encoding, bom);

    let mut text = Vec::new();
    Decoder::new(encoding, false).push(&head[(skip as usize).min(head.len())..], &mut text)?;
    let (line_ending, mixed) =
        detect_line_ending(&text).unwrap_or((Format::NEW.line_ending, false));
    let format = Format {
        encoding,
        bom,
        line_ending,
        mixed,
    };

    if encoding == Encoding::Utf8 && line_ending != LineEnding::Cr {
        let buffer = Buffer::open_skipping(path, skip, None)?;
        return Ok(Opened {
            buffer,
            format,
            content: path.to_path_buf(),
            binary,
        });
    }
    let scratch = Scratch::new();
    convert(
        &file,
        skip,
        size,
        encoding,
        line_ending == LineEnding::Cr,
        scratch.path(),
    )?;
    let content = scratch.path().to_path_buf();
    let buffer = Buffer::open_skipping(&content, 0, Some(scratch))?;
    Ok(Opened {
        buffer,
        format,
        content,
        binary,
    })
}

/// Whether `head` starts with the byte-order mark of `encoding`.
fn has_mark(head: &[u8], encoding: Encoding) -> bool {
    match encoding {
        Encoding::Utf8 => head.starts_with(&[0xEF, 0xBB, 0xBF]),
        Encoding::Utf16Le => head.starts_with(&[0xFF, 0xFE]),
        Encoding::Utf16Be => head.starts_with(&[0xFE, 0xFF]),
        Encoding::Ansi => false,
    }
}

/// Writes the text of `file` (from `skip`) in UTF-8 to `to`, a block at a
/// time.
fn convert(
    file: &File,
    skip: u64,
    size: u64,
    encoding: Encoding,
    cr_to_lf: bool,
    to: &Path,
) -> io::Result<()> {
    let mut out = BufWriter::with_capacity(BLOCK, File::create(to)?);
    let mut decoder = Decoder::new(encoding, cr_to_lf);
    let mut converted = Vec::with_capacity(BLOCK + BLOCK / 2);
    let mut at = skip;
    while at < size {
        let block = read_at(file, at, BLOCK)?;
        if block.is_empty() {
            break;
        }
        at += block.len() as u64;
        converted.clear();
        decoder.push(&block, &mut converted)?;
        out.write_all(&converted)?;
    }
    converted.clear();
    decoder.finish(&mut converted);
    out.write_all(&converted)?;
    out.flush()
}
