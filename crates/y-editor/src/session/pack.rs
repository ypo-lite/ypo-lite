//! The backup's files compressed, with Windows' XPRESS (chosen for its speed
//! over the Huffman variant, and for being part of the system). A packed file
//! is [`MAGIC`], a method byte, the length of what it holds, then the data;
//! anything else is read as it is. No window.

use std::ffi::c_void;
use std::io;
use std::path::{Path, PathBuf};

use windows::Win32::Storage::Compression::{
    COMPRESS_ALGORITHM_XPRESS, COMPRESSOR_HANDLE, CloseCompressor, CloseDecompressor, Compress,
    CreateCompressor, CreateDecompressor, DECOMPRESSOR_HANDLE, Decompress,
};
use y_text::encoding::Scratch;

/// Long and starting with a zero, not to be met by chance.
const MAGIC: &[u8; 8] = b"\0YDITPK1";
const STORED: u8 = 0;
const XPRESS: u8 = 1;
const HEADER: usize = MAGIC.len() + 1 + 8;
/// Smaller than this gains nothing on a disk's blocks.
const SMALL: usize = 4 * 1024;
/// More than a record can hold: a length above it is a broken header.
const MOST: u64 = 2 * 1024 * 1024 * 1024;

fn headed(method: u8, len: usize, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + data.len());
    out.extend_from_slice(MAGIC);
    out.push(method);
    out.extend_from_slice(&(len as u64).to_le_bytes());
    out.extend_from_slice(data);
    out
}

/// `bytes` as a backup file holds them, compressed if `small` asks for it and
/// it gains.
pub(crate) fn pack(bytes: &[u8], small: bool) -> Vec<u8> {
    if small
        && bytes.len() > SMALL
        && let Ok(packed) = compress(bytes)
        && packed.len() + HEADER < bytes.len()
    {
        return headed(XPRESS, bytes.len(), &packed);
    }
    // As it is, unless it would be taken for a packed one.
    match bytes.starts_with(MAGIC) {
        true => headed(STORED, bytes.len(), bytes),
        false => bytes.to_vec(),
    }
}

/// What [`pack`] was given; `None` if `file` is a packed one that is broken.
pub(crate) fn unpack(file: Vec<u8>) -> Option<Vec<u8>> {
    if !file.starts_with(MAGIC) {
        return Some(file);
    }
    let method = *file.get(MAGIC.len())?;
    let len = u64::from_le_bytes(file.get(MAGIC.len() + 1..HEADER)?.try_into().ok()?);
    let data = file.get(HEADER..)?;
    let bytes = match method {
        STORED => data.to_vec(),
        XPRESS if len <= MOST => decompress(data, usize::try_from(len).ok()?).ok()?,
        _ => return None,
    };
    (bytes.len() as u64 == len).then_some(bytes)
}

/// The file at `path` as what it holds: itself, or a temporary copy unpacked,
/// which goes when dropped. `None` if it cannot be read.
pub(crate) fn unpacked_file(path: &Path) -> Option<(PathBuf, Option<Scratch>)> {
    use std::io::Read;

    let mut head = [0; MAGIC.len()];
    let mut file = std::fs::File::open(path).ok()?;
    if file.read_exact(&mut head).is_err() || head != *MAGIC {
        return Some((path.to_path_buf(), None));
    }
    let bytes = unpack(std::fs::read(path).ok()?)?;
    let scratch = Scratch::holding(&bytes).ok()?;
    Some((scratch.path().to_path_buf(), Some(scratch)))
}

fn compress(bytes: &[u8]) -> io::Result<Vec<u8>> {
    // Room for what does not compress.
    let mut out = vec![0u8; bytes.len() + bytes.len() / 8 + 1024];
    let mut size = 0;
    let mut handle = COMPRESSOR_HANDLE::default();
    // SAFETY: the handle is written, used and closed here; both buffers live
    // for the call and their sizes are given.
    let done = unsafe {
        CreateCompressor(COMPRESS_ALGORITHM_XPRESS, None, &mut handle)?;
        let done = Compress(
            handle,
            Some(bytes.as_ptr().cast::<c_void>()),
            bytes.len(),
            Some(out.as_mut_ptr().cast::<c_void>()),
            out.len(),
            &mut size,
        );
        let _ = CloseCompressor(handle);
        done
    };
    done?;
    out.truncate(size);
    Ok(out)
}

fn decompress(data: &[u8], len: usize) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| io::Error::from(io::ErrorKind::OutOfMemory))?;
    out.resize(len, 0);
    let mut size = 0;
    let mut handle = DECOMPRESSOR_HANDLE::default();
    // SAFETY: as in `compress`.
    let done = unsafe {
        CreateDecompressor(COMPRESS_ALGORITHM_XPRESS, None, &mut handle)?;
        let done = Decompress(
            handle,
            Some(data.as_ptr().cast::<c_void>()),
            data.len(),
            Some(out.as_mut_ptr().cast::<c_void>()),
            out.len(),
            Some(&mut size),
        );
        let _ = CloseDecompressor(handle);
        done
    };
    done?;
    out.truncate(size);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_packed_comes_back() {
        let large = b"some text, again and again\n".repeat(2000);
        let small = b"short".to_vec();
        let lookalike = [&MAGIC[..], b"not a header"].concat();
        for bytes in [large.clone(), small.clone(), lookalike, Vec::new()] {
            for compress in [true, false] {
                assert_eq!(unpack(pack(&bytes, compress)), Some(bytes.clone()));
            }
        }
        assert!(pack(&large, true).len() < large.len() / 4);
        assert_eq!(pack(&large, false), large);
        assert_eq!(pack(&small, true), small);
        // Written by a version that did not pack.
        assert_eq!(unpack(large.clone()), Some(large.clone()));
        let mut cut = pack(&large, true);
        cut.truncate(cut.len() / 2);
        assert_eq!(unpack(cut), None);
    }

    #[test]
    fn a_packed_file_is_read_through_a_copy_that_goes() {
        let path = std::env::temp_dir().join(format!("y-dit-pack-{}", std::process::id()));
        let text = b"line\n".repeat(5000);
        std::fs::write(&path, pack(&text, true)).unwrap();
        let (copy, scratch) = unpacked_file(&path).unwrap();
        assert_ne!(copy, path);
        assert_eq!(std::fs::read(&copy).unwrap(), text);
        drop(scratch);
        assert!(!copy.exists());

        std::fs::write(&path, "plain").unwrap();
        assert_eq!(unpacked_file(&path).unwrap().0, path);
        std::fs::remove_file(path).ok();
    }
}
