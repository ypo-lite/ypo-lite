//! Files on the clipboard the way Explorer puts them (spike S4): `CF_HDROP`
//! plus the `Preferred DropEffect` format (2 = cut, 5 = copy). Both ways, so
//! a copy here pastes in Explorer and the other way round.

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::w;

const EFFECT_MOVE: u32 = 2;
const EFFECT_COPY: u32 = 5;

fn effect_format() -> u32 {
    // SAFETY: a literal name.
    unsafe { RegisterClipboardFormatW(w!("Preferred DropEffect")) }
}

fn global(bytes: &[u8]) -> Option<HGLOBAL> {
    // SAFETY: allocate, fill under lock, unlock; freed by the caller on failure.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?;
        let target = GlobalLock(memory);
        if target.is_null() {
            let _ = GlobalFree(Some(memory));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(memory);
        Some(memory)
    }
}

/// Replaces the clipboard with `paths`; `cut` marks them to be moved when
/// pasted. `owner` must be a window of this process.
pub fn put(owner: HWND, paths: &[String], cut: bool) -> bool {
    // DROPFILES: pFiles (u32) = header size, pt (2 × i32), fNC (u32), fWide (u32).
    let mut list: Vec<u8> = Vec::new();
    for value in [20u32, 0, 0, 0, 1] {
        list.extend(value.to_le_bytes());
    }
    for path in paths {
        for unit in path.encode_utf16() {
            list.extend(unit.to_le_bytes());
        }
        list.extend([0, 0]);
    }
    list.extend([0, 0]);
    let effect = if cut { EFFECT_MOVE } else { EFFECT_COPY }.to_le_bytes();

    let (Some(files), Some(effect)) = (global(&list), global(&effect)) else {
        return false;
    };
    // SAFETY: on success the clipboard owns each block; on failure we do.
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            let _ = GlobalFree(Some(files));
            let _ = GlobalFree(Some(effect));
            return false;
        }
        let _ = EmptyClipboard();
        let stored_files = SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(files.0))).is_ok();
        let stored_effect = SetClipboardData(effect_format(), Some(HANDLE(effect.0))).is_ok();
        let _ = CloseClipboard();
        if !stored_files {
            let _ = GlobalFree(Some(files));
        }
        if !stored_effect {
            let _ = GlobalFree(Some(effect));
        }
        stored_files
    }
}

/// Whether the clipboard holds files (a cheap check, for enabling Paste).
pub fn has_files() -> bool {
    // SAFETY: a plain query.
    unsafe { IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() }
}

/// Empties the clipboard (after a cut was pasted, as Explorer does).
pub fn clear(owner: HWND) {
    // SAFETY: open, empty, close.
    unsafe {
        if OpenClipboard(Some(owner)).is_ok() {
            let _ = EmptyClipboard();
            let _ = CloseClipboard();
        }
    }
}

/// What the clipboard holds, as [`peek`] found it.
pub enum Peek {
    /// No files.
    Nothing,
    /// Another program has it open: ask again later.
    Busy,
    /// Files, and whether they were cut.
    Files(Vec<String>, bool),
}

/// What the clipboard holds, telling "no files" from "could not look".
pub fn peek() -> Peek {
    // SAFETY: open, read, close; handles stay owned by the clipboard.
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err() {
            return Peek::Nothing;
        }
        if OpenClipboard(None).is_err() {
            return Peek::Busy;
        }
        let result = read();
        let _ = CloseClipboard();
        result.map_or(Peek::Nothing, |(paths, cut)| Peek::Files(paths, cut))
    }
}

/// The files on the clipboard and whether they were cut, or `None`.
pub fn get() -> Option<(Vec<String>, bool)> {
    // SAFETY: open, read, close; handles stay owned by the clipboard.
    unsafe {
        IsClipboardFormatAvailable(CF_HDROP.0 as u32).ok()?;
        OpenClipboard(None).ok()?;
        let result = read();
        let _ = CloseClipboard();
        result
    }
}

/// # Safety
/// The clipboard must be open.
unsafe fn read() -> Option<(Vec<String>, bool)> {
    // SAFETY: by the contract; the drop handle is valid while the clipboard is open.
    unsafe {
        let drop = HDROP(GetClipboardData(CF_HDROP.0 as u32).ok()?.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let mut paths = Vec::with_capacity(count as usize);
        for index in 0..count {
            let length = DragQueryFileW(drop, index, None) as usize;
            let mut buffer = vec![0u16; length + 1];
            let written = DragQueryFileW(drop, index, Some(&mut buffer)) as usize;
            paths.push(String::from_utf16_lossy(&buffer[..written]));
        }
        let mut cut = false;
        if let Ok(handle) = GetClipboardData(effect_format()) {
            let memory = HGLOBAL(handle.0);
            let pointer = GlobalLock(memory);
            if !pointer.is_null() {
                cut = pointer.cast::<u32>().read_unaligned() & EFFECT_MOVE != 0;
                let _ = GlobalUnlock(memory);
            }
        }
        (!paths.is_empty()).then_some((paths, cut))
    }
}
