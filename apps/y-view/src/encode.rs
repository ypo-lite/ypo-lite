//! Writing a PNG with Windows' encoder, a row at a time: the clipboard's
//! picture, and a pasted one saved.

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use windows::Win32::Graphics::Imaging::{
    GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGRA,
    IWICBitmapEncoder, IWICBitmapFrameEncode, WICBitmapEncoderNoCache,
};
use windows::core::Result;
use y_core::clipboard::PictureSink;
use y_core::color::unpremultiply;
use y_core::file::beside;

use crate::decode::{self, Depth, Whole};
use crate::file_stream;
use crate::orientation::Orientation;

/// A PNG being written to a file: it takes a whole PNG, or a picture's rows.
pub struct Png {
    target: PathBuf,
    /// Once a picture of rows is started.
    open: Option<(IWICBitmapEncoder, IWICBitmapFrameEncode)>,
}

impl Png {
    /// Writes nothing until it is given a picture.
    pub fn new(target: &Path) -> Png {
        Png {
            target: target.to_path_buf(),
            open: None,
        }
    }

    fn encoder(
        &self,
        (width, height): (u32, u32),
        alpha: bool,
    ) -> Result<(IWICBitmapEncoder, IWICBitmapFrameEncode)> {
        let factory = decode::factory()?;
        // Opened by us: by its path, WIC would refuse a file that others may
        // delete, as a pasted picture's is.
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&self.target)?;
        let stream = file_stream::of(file);
        // SAFETY: a stream, an encoder and one frame, in the order WIC asks.
        unsafe {
            let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut frame, mut options) = (None, None);
            encoder.CreateNewFrame(&mut frame, &mut options)?;
            let frame = frame.ok_or_else(windows::core::Error::empty)?;
            frame.Initialize(options.as_ref())?;
            frame.SetSize(width, height)?;
            let mut format = if alpha {
                GUID_WICPixelFormat32bppBGRA
            } else {
                GUID_WICPixelFormat24bppBGR
            };
            frame.SetPixelFormat(&mut format)?;
            Ok((encoder, frame))
        }
    }

    /// Ends the file.
    ///
    /// # Errors
    ///
    /// Why it cannot be written.
    pub fn finish(self) -> std::result::Result<(), String> {
        let Some((encoder, frame)) = self.open else {
            return Ok(());
        };
        // SAFETY: all the rows are written.
        unsafe { frame.Commit().and_then(|()| encoder.Commit()) }.map_err(|error| error.message())
    }
}

impl PictureSink for Png {
    fn png(&mut self, file: &[u8]) -> std::result::Result<(), String> {
        std::fs::write(&self.target, file).map_err(|error| error.to_string())
    }

    fn start(&mut self, width: u32, height: u32, alpha: bool) -> std::result::Result<(), String> {
        let open = self.encoder((width, height), alpha);
        self.open = Some(open.map_err(|error| error.message())?);
        Ok(())
    }

    fn row(&mut self, row: &[u8]) -> std::result::Result<(), String> {
        let Some((_, frame)) = &self.open else {
            return Err("no picture is started".to_string());
        };
        // SAFETY: one row, as long as said.
        unsafe { frame.WritePixels(1, row.len() as u32, row) }.map_err(|error| error.message())
    }
}

/// Writes a picture as [`decode::whole`] gives it to `target`; without alpha
/// if nothing of it is transparent.
///
/// # Errors
///
/// Why it is not written.
pub fn write_whole(mut whole: Whole, target: &Path) -> std::result::Result<(), String> {
    let (width, height) = whole.size;
    if whole.depth == Depth::Bits24 {
        let mut png = Png::new(target);
        png.start(width, height, false)?;
        for row in whole.pixels.chunks_exact(width.max(1) as usize * 3) {
            png.row(row)?;
        }
        return png.finish();
    }
    let alpha = whole
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .any(|pixel| pixel[3] != 255);
    let mut png = Png::new(target);
    png.start(width, height, alpha)?;
    let mut opaque = vec![0; if alpha { 0 } else { width as usize * 3 }];
    for row in whole.pixels.chunks_exact_mut(width.max(1) as usize * 4) {
        if alpha {
            let pixels = row.as_chunks_mut::<4>().0.iter_mut();
            pixels.for_each(|pixel| straighten(pixel));
            png.row(row)?;
        } else {
            let to = opaque.as_chunks_mut::<3>().0.iter_mut();
            for (to, from) in to.zip(row.as_chunks::<4>().0) {
                to.copy_from_slice(&from[..3]);
            }
            png.row(&opaque)?;
        }
    }
    png.finish()
}

/// Saves the pasted picture of `file` as a PNG at `target`: the file as it is,
/// unless it is turned. It is written beside `target` and renamed over it, so
/// that a failure leaves a file already there as it was. A turned one is
/// decoded again, at `depth` if it has no transparency.
///
/// # Errors
///
/// `target` is not a `.png`, or the picture cannot be read or written.
pub fn save(
    file: &Path,
    target: &Path,
    turn: Orientation,
    depth: Depth,
) -> std::result::Result<(), String> {
    let png = target
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
    if !png {
        return Err("only PNG is written: give the name the .png extension".to_string());
    }
    // Named after this process: another may be saving there too.
    let temporary = beside(target, &format!(".{}.tmp", std::process::id()));
    let saved = write(file, &temporary, turn, depth)
        .and_then(|()| std::fs::rename(&temporary, target).map_err(|error| error.to_string()));
    if saved.is_err() {
        // The error to report is the save's.
        let _ = std::fs::remove_file(&temporary);
    }
    saved
}

fn write(
    file: &Path,
    target: &Path,
    turn: Orientation,
    depth: Depth,
) -> std::result::Result<(), String> {
    if turn != Orientation::default() {
        return write_whole(decode::whole(file, turn, depth)?, target);
    }
    // Not `fs::copy`: the source is a file removed on closing.
    let copy =
        File::open(file).and_then(|mut from| std::io::copy(&mut from, &mut File::create(target)?));
    copy.map(drop).map_err(|error| error.to_string())
}

/// A premultiplied BGRA pixel with its colours no longer multiplied.
fn straighten(pixel: &mut [u8]) {
    let alpha = pixel[3];
    for colour in &mut pixel[..3] {
        *colour = unpremultiply(*colour, alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;

    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("y-view-encode-{}-{name}", std::process::id()))
    }

    #[test]
    fn rows_are_written_and_read_back_turned_with_their_alpha() {
        let flat = scratch("flat.png");
        let turned = scratch("turned.png");
        let mut png = Png::new(&flat);
        png.start(2, 1, true).expect("started");
        png.row(&[0, 0, 255, 255, 255, 0, 0, 0]).expect("row");
        png.finish().expect("written");
        let whole = decode::whole(&flat, Orientation::RIGHT, Depth::Bits24).expect("read");
        assert_eq!(whole.depth, Depth::Bits32, "transparency is kept");
        write_whole(whole, &turned).expect("written");
        let read = decode::whole(&turned, Orientation::default(), Depth::Bits32).expect("read");
        assert_eq!(read.size, (1, 2));
        assert_eq!(read.pixels, [0, 0, 255, 255, 0, 0, 0, 0]);
        let _ = std::fs::remove_file(flat);
        let _ = std::fs::remove_file(turned);
    }

    #[test]
    fn an_opaque_picture_is_read_at_24_bits_turned_and_written_back() {
        let flat = scratch("opaque.png");
        let turned = scratch("opaque-turned.png");
        let mut png = Png::new(&flat);
        png.start(2, 1, false).expect("started");
        png.row(&[1, 2, 3, 4, 5, 6]).expect("row");
        png.finish().expect("written");
        let whole = decode::whole(&flat, Orientation::RIGHT, Depth::Bits24).expect("read");
        assert_eq!((whole.depth, whole.size), (Depth::Bits24, (1, 2)));
        assert_eq!(whole.pixels, [1, 2, 3, 4, 5, 6]);
        write_whole(whole, &turned).expect("written");
        let read = decode::whole(&turned, Orientation::default(), Depth::Bits32).expect("read");
        assert_eq!(read.pixels, [1, 2, 3, 255, 4, 5, 6, 255]);
        let _ = std::fs::remove_file(flat);
        let _ = std::fs::remove_file(turned);
    }

    /// A folder with a picture to save and a file already where it goes.
    fn to_replace(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let folder = scratch(name);
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("folder");
        let (source, target) = (folder.join("source.png"), folder.join("target.png"));
        std::fs::write(&source, b"new").expect("source");
        std::fs::write(&target, b"old").expect("target");
        (folder, source, target)
    }

    fn files_in(folder: &Path) -> usize {
        std::fs::read_dir(folder).expect("listed").count()
    }

    #[test]
    fn a_save_replaces_the_file_and_leaves_nothing_beside_it() {
        let (folder, source, target) = to_replace("replaced");
        save(&source, &target, Orientation::default(), Depth::Bits24).expect("saved");
        assert_eq!(std::fs::read(&target).expect("read"), b"new");
        assert_eq!(files_in(&folder), 2);
        std::fs::remove_dir_all(folder).expect("removed");
    }

    #[test]
    fn a_source_that_cannot_be_read_leaves_the_old_file() {
        let (folder, source, target) = to_replace("unreadable");
        // It opens, and reading it fails.
        let lock = File::open(&source).expect("opened");
        lock.lock().expect("locked");
        let saved = save(&source, &target, Orientation::default(), Depth::Bits24);
        assert!(saved.is_err());
        assert_eq!(std::fs::read(&target).expect("read"), b"old");
        assert_eq!(files_in(&folder), 2);
        drop(lock);
        std::fs::remove_dir_all(folder).expect("removed");
    }

    #[test]
    fn a_file_that_cannot_be_replaced_is_left_with_nothing_beside_it() {
        let (folder, source, target) = to_replace("held");
        // Shared for reading only: it may not be renamed over.
        let held = OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&target)
            .expect("held");
        let saved = save(&source, &target, Orientation::default(), Depth::Bits24);
        assert!(saved.is_err());
        drop(held);
        assert_eq!(std::fs::read(&target).expect("read"), b"old");
        assert_eq!(files_in(&folder), 2);
        std::fs::remove_dir_all(folder).expect("removed");
    }
}
