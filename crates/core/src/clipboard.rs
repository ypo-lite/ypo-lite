//! The clipboard: its text, read and replaced, a picture put on it, and one
//! read from it (`picture`).
//!
//! Plain Unicode text (`CF_UNICODETEXT`), what a launcher needs for a text
//! box's copy and paste, and the list of files Explorer copied (`CF_HDROP`).

mod picture;

pub use picture::{PictureRead, PictureSink, read_picture, release_copies, watch};

use crate::color::unpremultiply;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber,
    IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};
use windows::core::PCWSTR;

/// A number that changes each time the clipboard's content does.
pub fn sequence() -> u32 {
    // SAFETY: no argument; 0 if the number cannot be had.
    unsafe { GetClipboardSequenceNumber() }
}

/// The clipboard's text, or `None` if it holds none or cannot be opened
/// (another program has it open; the caller just does nothing).
pub fn text() -> Option<String> {
    unsafe { OpenClipboard(None) }.ok()?;
    let text = read();
    let _ = unsafe { CloseClipboard() };
    text
}

fn read() -> Option<String> {
    unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32) }.ok()?;
    let handle = unsafe { GetClipboardData(CF_UNICODETEXT.0 as u32) }.ok()?;
    let memory = HGLOBAL(handle.0);
    let pointer = unsafe { GlobalLock(memory) };
    if pointer.is_null() {
        return None;
    }
    let text = unsafe { PCWSTR(pointer.cast()).to_string() }.ok();
    let _ = unsafe { GlobalUnlock(memory) };
    text
}

/// The files Explorer copied or cut, in order; empty if the clipboard holds
/// none or cannot be opened.
pub fn files() -> Vec<PathBuf> {
    if unsafe { OpenClipboard(None) }.is_err() {
        return Vec::new();
    }
    let files = read_files();
    let _ = unsafe { CloseClipboard() };
    files
}

fn read_files() -> Vec<PathBuf> {
    if unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32) }.is_err() {
        return Vec::new();
    }
    let Ok(handle) = (unsafe { GetClipboardData(CF_HDROP.0 as u32) }) else {
        return Vec::new();
    };
    // `drop` is the clipboard's file list, valid while the clipboard stays
    // open.
    list_of(HDROP(handle.0))
}

/// The files of a `WM_DROPFILES` message (`handle` is its `wparam`), whose
/// memory is then released: once per message.
pub fn dropped_files(handle: usize) -> Vec<PathBuf> {
    let drop = HDROP(handle as *mut _);
    let files = list_of(drop);
    // SAFETY: the list was given to this process with the message.
    unsafe { DragFinish(drop) };
    files
}

fn list_of(drop: HDROP) -> Vec<PathBuf> {
    // SAFETY: a list the caller holds valid; index `u32::MAX` asks for the
    // count.
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    (0..count)
        .map(|index| {
            // SAFETY: as above; no buffer asks for the length.
            let length = unsafe { DragQueryFileW(drop, index, None) };
            let mut buffer = vec![0u16; length as usize + 1];
            // SAFETY: as above; the buffer is ours and its length goes with it.
            let length = unsafe { DragQueryFileW(drop, index, Some(&mut buffer)) };
            PathBuf::from(OsString::from_wide(&buffer[..length as usize]))
        })
        .collect()
}

/// Replaces the clipboard with `text`. `owner` is a window of this process:
/// Windows ties the clipboard's contents to one, and a clipboard emptied with
/// no owner refuses to be filled. Returns whether it worked.
pub fn set_text(owner: HWND, text: &str) -> bool {
    let wide = crate::text::wide(text);
    let bytes: Vec<u8> = wide.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    set(owner, &[(u32::from(CF_UNICODETEXT.0), &bytes)])
}

/// Replaces the clipboard with a picture, `w` by `h`: `pixels` are its rows
/// from the top in premultiplied BGRA, `png` the picture as a PNG file if
/// there is one. `owner` as for [`set_text`].
///
/// A program takes the form it knows: the PNG, else a bitmap with its alpha
/// channel, else a plain bitmap on white, which every program can paste. The
/// first two keep the transparency.
pub fn set_image(owner: HWND, w: u32, h: u32, pixels: &[u8], png: Option<&[u8]>) -> bool {
    let (Some(alpha), Some(plain)) = (dib_v5(w, h, pixels), dib(w, h, pixels)) else {
        return false;
    };
    // SAFETY: a NUL-terminated name; the same name always gives the same format.
    let png_format = unsafe { RegisterClipboardFormatW(windows::core::w!("PNG")) };
    let mut forms: Vec<(u32, &[u8])> = Vec::new();
    // The best first: a program that walks the formats takes the first it can.
    if let Some(png) = png.filter(|_| png_format != 0) {
        forms.push((png_format, png));
    }
    forms.push((u32::from(CF_DIBV5.0), &alpha));
    forms.push((u32::from(CF_DIB.0), &plain));
    set(owner, &forms)
}

/// [`set_image`] for a picture with no transparency: `pixels` are its rows
/// from the top in BGR, with nothing between them. Windows makes the other
/// bitmap forms from the one stored.
pub fn set_image_opaque(owner: HWND, w: u32, h: u32, pixels: &[u8]) -> bool {
    let Some(plain) = dib24(w, h, pixels) else {
        return false;
    };
    set(owner, &[(u32::from(CF_DIB.0), &plain)])
}

/// The picture as `CF_DIB` of 24 bits a pixel: each row a multiple of 4 bytes.
fn dib24(w: u32, h: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let row = (w as usize).checked_mul(3)?;
    let whole = row.checked_mul(h as usize)?;
    if whole == 0 || pixels.len() != whole {
        return None;
    }
    let stored = row.next_multiple_of(4);
    let mut out = header(40, w, h, 24);
    out.reserve_exact(stored * h as usize);
    for line in pixels.chunks_exact(row).rev() {
        out.extend_from_slice(line);
        out.resize(out.len() + stored - row, 0);
    }
    Some(out)
}

/// Whether `pixels` are the rows of a picture `w` by `h`; the length of one.
fn row_length(w: u32, h: u32, pixels: &[u8]) -> Option<usize> {
    let row = (w as usize).checked_mul(4)?;
    let whole = row.checked_mul(h as usize)?;
    (whole > 0 && pixels.len() == whole).then_some(row)
}

/// The start of a bitmap header of `length` bytes: `bits` a pixel, rows from
/// the bottom, not compressed.
fn header(length: u32, w: u32, h: u32, bits: u16) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend(length.to_le_bytes());
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(bits.to_le_bytes());
    // The compression and the five fields after it: none, or worked out.
    out.extend([0; 24]);
    out
}

/// The picture as `CF_DIB`, its transparency flattened on white.
fn dib(w: u32, h: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    let row = row_length(w, h, pixels)?;
    let mut out = header(40, w, h, 32);
    out.reserve_exact(pixels.len());
    for line in pixels.chunks_exact(row).rev() {
        for pixel in line.as_chunks::<4>().0 {
            let white = 255 - pixel[3];
            out.extend(pixel[..3].iter().map(|c| c.saturating_add(white)));
            out.push(255);
        }
    }
    Some(out)
}

/// The picture as `CF_DIBV5`: with its alpha channel, the colours not
/// multiplied by it.
fn dib_v5(w: u32, h: u32, pixels: &[u8]) -> Option<Vec<u8>> {
    const HEADER: u32 = 124;
    let row = row_length(w, h, pixels)?;
    let mut out = header(HEADER, w, h, 32);
    // Where red, green, blue and alpha are in a pixel, then "sRGB".
    for field in [
        0x00FF_0000u32,
        0x0000_FF00,
        0x0000_00FF,
        0xFF00_0000,
        0x7352_4742,
    ] {
        out.extend(field.to_le_bytes());
    }
    // The end points and gammas sRGB does not use; then the intent, "images".
    out.extend([0; 48]);
    out.extend(4u32.to_le_bytes());
    out.resize(HEADER as usize, 0);
    out.reserve_exact(pixels.len());
    for line in pixels.chunks_exact(row).rev() {
        for pixel in line.as_chunks::<4>().0 {
            let alpha = pixel[3];
            out.extend(pixel[..3].iter().map(|&c| unpremultiply(c, alpha)));
            out.push(pixel[3]);
        }
    }
    Some(out)
}

/// Replaces the clipboard with the same thing in each of `forms`: a format
/// and its bytes. Returns whether all were stored.
fn set(owner: HWND, forms: &[(u32, &[u8])]) -> bool {
    if unsafe { OpenClipboard(Some(owner)) }.is_err() {
        return false;
    }
    let stored = unsafe { EmptyClipboard() }.is_ok()
        && forms.iter().all(|&(format, data)| put(format, data));
    let _ = unsafe { CloseClipboard() };
    stored
}

/// Adds `data` to the open clipboard in `format`.
fn put(format: u32, data: &[u8]) -> bool {
    let bytes = data.len();
    let Ok(memory) = (unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }) else {
        return false;
    };
    let target = unsafe { GlobalLock(memory) };
    if target.is_null() {
        let _ = unsafe { GlobalFree(Some(memory)) };
        return false;
    }
    // SAFETY: `target` is the locked block, `bytes` long: exactly `data`.
    unsafe {
        std::ptr::copy_nonoverlapping(data.as_ptr(), target.cast::<u8>(), bytes);
        let _ = GlobalUnlock(memory);
    }
    // On success the clipboard owns the memory; on failure we still do.
    let stored = unsafe { SetClipboardData(format, Some(HANDLE(memory.0))) }.is_ok();
    if !stored {
        let _ = unsafe { GlobalFree(Some(memory)) };
    }
    stored
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_goes_bottom_up_with_white_where_it_is_clear() {
        // Two rows of one pixel: opaque on top, clear below.
        let out = dib(1, 2, &[1, 2, 3, 255, 0, 0, 0, 0]).expect("a picture");
        assert_eq!(out.len(), 40 + 8);
        assert_eq!(out[40..], [255, 255, 255, 255, 1, 2, 3, 255]);
        assert_eq!(dib(2, 2, &[0; 4]), None);
    }

    #[test]
    fn an_opaque_picture_goes_bottom_up_with_rows_padded_to_four_bytes() {
        let out = dib24(1, 2, &[1, 2, 3, 4, 5, 6]).expect("a picture");
        assert_eq!(out[14..16], [24, 0]);
        assert_eq!(out[40..], [4, 5, 6, 0, 1, 2, 3, 0]);
        assert_eq!(dib24(2, 2, &[0; 4]), None);
    }

    #[test]
    fn a_picture_with_alpha_keeps_it_and_its_own_colours() {
        // Half transparent: premultiplied 100 is a colour of about 200.
        let out = dib_v5(1, 1, &[100, 50, 0, 128]).expect("a picture");
        assert_eq!(out.len(), 124 + 4);
        assert_eq!(out[124..], [199, 100, 0, 128]);
    }
}
