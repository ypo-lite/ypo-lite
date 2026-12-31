//! The clipboard's picture, read for a program that writes it out, holding as
//! little of it as Windows allows.
//!
//! Three ways, the first that applies:
//!
//! - a PNG is handed over as it is;
//! - a `CF_DIBV5` the program gave with an alpha channel, its bytes in the
//!   order blue, green, red, alpha, is read with it. That leaves a copy of the whole bitmap in this process (measured), given back
//!   by [`release_copies`] once the clipboard has changed;
//! - else `CF_BITMAP`, a GDI bitmap Windows holds, is read a few rows at a
//!   time: nothing is left behind, but there is no transparency. A `CF_DIBV5`
//!   with its bytes in another order comes this way too.
//!
//! `CF_DIB` is never read: it would leave the same copy, for no alpha.

use windows::Win32::Foundation::{HGLOBAL, HWND};
use windows::Win32::Graphics::Gdi::{
    BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, GetDC, GetDIBits, GetObjectW, HBITMAP,
    HDC, HGDIOBJ, ReleaseDC,
};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EnumClipboardFormats, GetClipboardData,
    OpenClipboard, RegisterClipboardFormatW, RemoveClipboardFormatListener,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{CF_BITMAP, CF_DIB, CF_DIBV5};
use windows::core::w;

/// Rows of a GDI bitmap read at once.
const BAND: usize = 16;

/// What [`read_picture`] hands the picture to: either a whole PNG file, or a
/// start followed by the rows.
pub trait PictureSink {
    /// A whole PNG file.
    ///
    /// # Errors
    ///
    /// Why it is not taken.
    fn png(&mut self, file: &[u8]) -> Result<(), String>;
    /// Starts a picture given row by row; called once, before the first
    /// [`Self::row`]. With `alpha` the rows are BGRA, the colours not multiplied
    /// by the alpha; else they are BGR.
    ///
    /// # Errors
    ///
    /// Why it is not taken.
    fn start(&mut self, width: u32, height: u32, alpha: bool) -> Result<(), String>;
    /// The next row, from the top.
    ///
    /// # Errors
    ///
    /// Why it is not taken.
    fn row(&mut self, row: &[u8]) -> Result<(), String>;
}

/// What [`read_picture`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureRead {
    /// `true`: there was a picture, and the sink has all of it. `false`: there
    /// was none. An error: the clipboard is in use, the bitmap cannot be read,
    /// or the sink refused.
    pub found: Result<bool, String>,
    /// A copy of clipboard data stays in this process, even after an error: see
    /// [`release_copies`].
    pub copy_kept: bool,
}

/// Gives the clipboard's picture to `sink`.
pub fn read_picture(sink: &mut dyn PictureSink) -> PictureRead {
    // SAFETY: no owner; closed below.
    if unsafe { OpenClipboard(None) }.is_err() {
        return PictureRead {
            found: Err("the clipboard is in use".to_string()),
            copy_kept: false,
        };
    }
    let read = from_open(sink);
    // SAFETY: the clipboard just opened.
    let _ = unsafe { CloseClipboard() };
    read
}

fn from_open(sink: &mut dyn PictureSink) -> PictureRead {
    let formats = formats();
    // SAFETY: a NUL-terminated name; the same name always gives the same format.
    let png = unsafe { RegisterClipboardFormatW(w!("PNG")) };
    let mut copy_kept = false;
    if formats.contains(&png)
        && let Some(taken) = with_bytes(png, |block| whole_png(block).map(|file| sink.png(file)))
    {
        // Reading it left a copy here, whatever it holds.
        copy_kept = true;
        // What is no PNG is left for the bitmaps.
        if let Some(taken) = taken {
            return PictureRead {
                found: taken.map(|()| true),
                copy_kept,
            };
        }
    }
    // A bitmap is offered in three formats. The program gave one, which is
    // listed first, and Windows makes the other two from it.
    let bitmaps = [CF_BITMAP.0, CF_DIB.0, CF_DIBV5.0].map(u32::from);
    let first = formats.iter().find(|format| bitmaps.contains(format));
    if first == Some(&u32::from(CF_DIBV5.0)) {
        let taken = with_bytes(u32::from(CF_DIBV5.0), |dib| with_alpha(dib, sink));
        copy_kept |= taken.is_some();
        if let Some(Some(taken)) = taken {
            return PictureRead {
                found: taken.map(|()| true),
                copy_kept,
            };
        }
    }
    let found = match first {
        Some(_) => bitmap(sink),
        None => Ok(false),
    };
    PictureRead { found, copy_kept }
}

/// The formats of the open clipboard, in the order it lists them.
fn formats() -> Vec<u32> {
    let mut all = Vec::new();
    let mut format = 0;
    loop {
        // SAFETY: the clipboard is open; 0 starts the list and ends it.
        format = unsafe { EnumClipboardFormats(format) };
        if format == 0 {
            return all;
        }
        all.push(format);
    }
}

/// Calls `read` with the open clipboard's data in `format`, where it is.
fn with_bytes<T>(format: u32, read: impl FnOnce(&[u8]) -> T) -> Option<T> {
    // SAFETY: the clipboard is open; the block is its own, locked while read,
    // and `GlobalSize` bytes long.
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let size = GlobalSize(memory);
        let pointer = GlobalLock(memory);
        if pointer.is_null() {
            return None;
        }
        let result = read(std::slice::from_raw_parts(pointer.cast::<u8>(), size));
        let _ = GlobalUnlock(memory);
        Some(result)
    }
}

/// The PNG file at the start of `block`, which another program filled and
/// Windows may have padded: up to the end of its `IEND` chunk. `None` if it
/// does not start as a PNG or stops before that. The chunks are not checked.
fn whole_png(block: &[u8]) -> Option<&[u8]> {
    const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
    if !block.starts_with(SIGNATURE) {
        return None;
    }
    let mut at = SIGNATURE.len();
    loop {
        // A chunk: its data's length, its name, the data and a checksum.
        let head = block.get(at..at.checked_add(8)?)?;
        let length = u32::from_be_bytes(head[..4].try_into().ok()?);
        let end = at.checked_add(12)?.checked_add(length as usize)?;
        let file = block.get(..end)?;
        if &head[4..] == b"IEND" {
            return Some(file);
        }
        at = end;
    }
}

/// The rows of a `CF_DIBV5` with alpha.
struct Alpha<'a> {
    width: u32,
    height: u32,
    /// Rows of `width * 4` bytes, as stored.
    pixels: &'a [u8],
    bottom_up: bool,
}

impl<'a> Alpha<'a> {
    /// `None` if `dib` is not 32 bits of blue, green, red and alpha, in that
    /// order, or holds nothing but zeroes as alpha.
    fn of(dib: &'a [u8]) -> Option<Alpha<'a>> {
        let u32_at = |at: usize| {
            let bytes = dib.get(at..at + 4)?;
            Some(u32::from_le_bytes(bytes.try_into().ok()?))
        };
        let header = u32_at(0)? as usize;
        if header < 108 || dib.get(14..16)? != [32, 0] || u32_at(52)? != 0xFF00_0000 {
            return None;
        }
        // Where red, green and blue are: said by the masks with
        // `BI_BITFIELDS`, always this with `BI_RGB`.
        let masks = dib.get(40..52)?;
        let bitfields = match u32_at(16)? {
            0 => false,
            3 if [u32_at(40)?, u32_at(44)?, u32_at(48)?] == [0x00FF_0000, 0xFF00, 0xFF] => true,
            _ => return None,
        };
        let width = u32::try_from(u32_at(4)? as i32).ok()?;
        let signed_height = u32_at(8)? as i32;
        let height = signed_height.unsigned_abs();
        let length = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(4)?;
        // With `BI_BITFIELDS` some blocks have the three masks again before the
        // pixels. The size alone does not say: a block may have room to spare.
        let repeated = bitfields
            && dib.len() >= header + 12 + length
            && dib.get(header..header + 12) == Some(masks);
        let start = header + if repeated { 12 } else { 0 };
        let pixels = dib.get(start..start.checked_add(length)?)?;
        pixels
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[3] != 0)
            .then_some(Alpha {
                width,
                height,
                pixels,
                bottom_up: signed_height > 0,
            })
    }

    /// The rows from the top.
    fn rows(&self) -> impl Iterator<Item = &'a [u8]> {
        let stride = self.width as usize * 4;
        let count = self.height as usize;
        let (pixels, bottom_up) = (self.pixels, self.bottom_up);
        (0..count).map(move |y| {
            let at = if bottom_up { count - 1 - y } else { y };
            &pixels[at * stride..][..stride]
        })
    }
}

fn with_alpha(dib: &[u8], sink: &mut dyn PictureSink) -> Option<Result<(), String>> {
    let picture = Alpha::of(dib)?;
    Some(
        sink.start(picture.width, picture.height, true)
            .and_then(|()| picture.rows().try_for_each(|row| sink.row(row))),
    )
}

/// The open clipboard's `CF_BITMAP`, false if it has none.
fn bitmap(sink: &mut dyn PictureSink) -> Result<bool, String> {
    // SAFETY: the clipboard is open.
    let Ok(handle) = (unsafe { GetClipboardData(u32::from(CF_BITMAP.0)) }) else {
        return Ok(false);
    };
    // SAFETY: the screen's context, given back below.
    let screen = unsafe { GetDC(None) };
    let read = bands(screen, HBITMAP(handle.0), sink);
    // SAFETY: the context just got.
    unsafe { ReleaseDC(None, screen) };
    read.map(|()| true)
}

/// Gives `bitmap`, the clipboard's and left to it, to `sink` `BAND` rows at a
/// time.
fn bands(screen: HDC, bitmap: HBITMAP, sink: &mut dyn PictureSink) -> Result<(), String> {
    let unreadable = || "the clipboard's bitmap cannot be read".to_string();
    let mut found = BITMAP::default();
    // SAFETY: a bitmap the open clipboard holds, and a structure of the size
    // said.
    let got = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut found).cast()),
        )
    };
    let width = found.bmWidth.max(0) as usize;
    let height = found.bmHeight.unsigned_abs() as usize;
    if got == 0 || width == 0 || height == 0 {
        return Err(unreadable());
    }
    let stride = (width * 3).next_multiple_of(4);
    let mut band = vec![0u8; stride * BAND];
    // Rows from the bottom, 24 bits a pixel, not compressed.
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: found.bmWidth,
            biHeight: height as i32,
            biPlanes: 1,
            biBitCount: 24,
            ..Default::default()
        },
        ..Default::default()
    };
    sink.start(width as u32, height as u32, false)?;
    let mut top = 0;
    while top < height {
        let rows = BAND.min(height - top);
        // Scan lines are counted from the bottom.
        let first = height - top - rows;
        // SAFETY: `band` holds `BAND` rows of `stride` bytes, and no more are
        // asked for.
        let read = unsafe {
            GetDIBits(
                screen,
                bitmap,
                first as u32,
                rows as u32,
                Some(band.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            )
        };
        if read as usize != rows {
            return Err(unreadable());
        }
        for row in band[..rows * stride].chunks_exact(stride).rev() {
            sink.row(&row[..width * 3])?;
        }
        top += rows;
    }
    Ok(())
}

/// Tells `hwnd`, or stops telling it, of each change of the clipboard with
/// `WM_CLIPBOARDUPDATE`. False if Windows refuses.
pub fn watch(hwnd: HWND, on: bool) -> bool {
    // SAFETY: our own window.
    unsafe {
        if on {
            AddClipboardFormatListener(hwnd).is_ok()
        } else {
            RemoveClipboardFormatListener(hwnd).is_ok()
        }
    }
}

/// Once the clipboard has changed, gives back the copies Windows made in this
/// process of what was read from it: opening it does that (measured). False if
/// it is in use.
pub fn release_copies() -> bool {
    // SAFETY: no owner; closed at once.
    unsafe { OpenClipboard(None).is_ok() && CloseClipboard().is_ok() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where red, green and blue are in a BGRA pixel.
    const BGR: [u32; 3] = [0x00FF_0000, 0x0000_FF00, 0x0000_00FF];

    /// A `CF_DIBV5` of two rows of one pixel, from the bottom.
    fn dib(alpha_mask: u32, repeated: bool, pixels: [u8; 8]) -> Vec<u8> {
        let mut dib = vec![0; 124];
        for (at, field) in [(0, 124), (4, 1), (8, 2), (16, 3), (52, alpha_mask)] {
            dib[at..at + 4].copy_from_slice(&u32::to_le_bytes(field));
        }
        for (at, mask) in [40, 44, 48].into_iter().zip(BGR) {
            dib[at..at + 4].copy_from_slice(&mask.to_le_bytes());
        }
        dib[14] = 32;
        if repeated {
            dib.extend(BGR.iter().flat_map(|mask| mask.to_le_bytes()));
        }
        dib.extend(pixels);
        dib
    }

    #[test]
    fn a_png_block_is_cut_at_its_end_and_what_is_no_png_is_not_taken() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        // Two chunks, their checksums not looked at.
        png.extend(*b"\0\0\0\x02IHDRab....\0\0\0\0IEND....");
        let mut padded = png.clone();
        padded.extend([0; 16]);
        assert_eq!(whole_png(&png), Some(png.as_slice()));
        assert_eq!(whole_png(&padded), Some(png.as_slice()));
        assert_eq!(whole_png(&png[..png.len() - 1]), None);
        assert_eq!(whole_png(b"not a picture"), None);
        let mut endless = png[..8].to_vec();
        endless.extend(*b"\xFF\xFF\xFF\xFFIDAT");
        assert_eq!(whole_png(&endless), None);
    }

    #[test]
    fn the_rows_of_a_bitmap_with_alpha_come_from_the_top() {
        for repeated in [false, true] {
            let dib = dib(0xFF00_0000, repeated, [1, 2, 3, 4, 5, 6, 7, 8]);
            let picture = Alpha::of(&dib).expect("alpha");
            let rows: Vec<_> = picture.rows().collect();
            assert_eq!(rows, [[5, 6, 7, 8], [1, 2, 3, 4]]);
        }
    }

    #[test]
    fn a_bitmap_without_alpha_is_left_to_the_other_way() {
        assert!(Alpha::of(&dib(0, false, [255; 8])).is_none());
        let empty = dib(0xFF00_0000, false, [9, 9, 9, 0, 9, 9, 9, 0]);
        assert!(Alpha::of(&empty).is_none());
        assert!(Alpha::of(&[0; 20]).is_none());
    }

    #[test]
    fn only_blue_green_red_alpha_is_read() {
        let pixels = [1, 2, 3, 4, 5, 6, 7, 8];
        let mut red_first = dib(0xFF00_0000, false, pixels);
        red_first[40..44].copy_from_slice(&BGR[2].to_le_bytes());
        red_first[48..52].copy_from_slice(&BGR[0].to_le_bytes());
        assert!(Alpha::of(&red_first).is_none());

        assert!(Alpha::of(&dib(0x0000_00FF, false, pixels)).is_none());

        let mut compressed = dib(0xFF00_0000, false, pixels);
        compressed[16] = 5;
        assert!(Alpha::of(&compressed).is_none());

        // Not compressed: the colour masks say nothing, the order is BGR.
        let mut plain = dib(0xFF00_0000, false, pixels);
        plain[16] = 0;
        plain[40..52].fill(0);
        assert!(Alpha::of(&plain).is_some());
    }

    #[test]
    fn room_to_spare_in_the_block_does_not_shift_the_rows() {
        let mut padded = dib(0xFF00_0000, false, [1, 2, 3, 4, 5, 6, 7, 8]);
        padded.extend([0; 16]);
        let rows: Vec<_> = Alpha::of(&padded).expect("alpha").rows().collect();
        assert_eq!(rows, [[5, 6, 7, 8], [1, 2, 3, 4]]);
    }
}
