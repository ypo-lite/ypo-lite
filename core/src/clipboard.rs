//! The clipboard's text: reading it and replacing it.
//!
//! Plain Unicode text (`CF_UNICODETEXT`), what a launcher needs for a text
//! box's copy and paste, and the list of files Explorer copied (`CF_HDROP`).

use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::PCWSTR;

/// Longest path `DragQueryFileW` fills in without the long-path prefix.
const MAX_PATH: usize = 260;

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
    let drop = HDROP(handle.0);
    // SAFETY: `drop` is the clipboard's file list, valid while the clipboard
    // stays open; index `u32::MAX` asks for the count.
    let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
    (0..count)
        .map(|index| {
            let mut buffer = [0u16; MAX_PATH];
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
    let bytes = wide.len() * size_of::<u16>();

    let Ok(memory) = (unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) }) else {
        return false;
    };
    let target = unsafe { GlobalLock(memory) };
    if target.is_null() {
        let _ = unsafe { GlobalFree(Some(memory)) };
        return false;
    }
    // SAFETY: `target` is the locked block, `bytes` long: exactly `wide`.
    unsafe {
        std::ptr::copy_nonoverlapping(wide.as_ptr(), target.cast::<u16>(), wide.len());
        let _ = GlobalUnlock(memory);
    }

    if unsafe { OpenClipboard(Some(owner)) }.is_err() {
        let _ = unsafe { GlobalFree(Some(memory)) };
        return false;
    }
    let stored = unsafe { EmptyClipboard() }.is_ok()
        // On success the clipboard owns the memory; on failure we still do.
        && unsafe { SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(memory.0))) }.is_ok();
    let _ = unsafe { CloseClipboard() };
    if !stored {
        let _ = unsafe { GlobalFree(Some(memory)) };
    }
    stored
}
