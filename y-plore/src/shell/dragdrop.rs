//! Drag and drop, both ways (spike S4, made the app's).
//!
//! **Out**: [`drag_out`] starts a shell drag of some files (blocks until the
//! drop: call it through `y_core::window::defer`, not inside a handler); the
//! shell animates it and the target does the copy or move.
//!
//! **In**: [`DropTarget`] is our own drop target for the list. It takes what
//! carries files (`CF_HDROP`: Explorer, other apps, our own drags), says what
//! would happen (move on the same volume, copy otherwise; Ctrl copies, Shift
//! moves) and on the drop posts a [`DropRequest`] to the window, which hands
//! the job to the file-operations thread. Nothing here touches the disk, so
//! a slow share cannot freeze the window while a drag passes over it.
//!
//! **In, routed**: [`RoutedTarget`] asks its window what a drop at the
//! pointer would do (the tab strip, where it depends on the part under it).

use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::{HWND, LPARAM, POINTL, WPARAM};
use windows::Win32::System::Com::{
    CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IBindCtx, IDataObject, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
    IDropSource, IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    DragQueryFileW, HDROP, ILFindLastID, SHCreateDataObject, SHDoDragDrop, SHParseDisplayName,
};
use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
use windows::core::{PCWSTR, Ref, Result};
use windows_core::implement;
use y_core::window::{post_box, take_box};

use crate::ui::wide;

/// What a drop asks of the window: copy or move `items` into `dest`.
pub struct DropRequest {
    pub items: Vec<String>,
    pub dest: String,
    pub copy: bool,
}

/// Takes back the box posted in a message's `LPARAM`.
///
/// # Safety
/// `lparam` must come from the message a [`DropTarget`] posted, taken once.
pub unsafe fn take(lparam: LPARAM) -> Box<DropRequest> {
    // SAFETY: by the contract above; posted with `post_box`.
    unsafe { take_box(lparam) }
}

/// Whether two paths are on the same volume as far as their text says: the
/// same drive letter, or the same `\\server\share`. A move inside a volume is
/// a rename; across volumes it is a copy and a delete, which is why the
/// default differs.
pub fn same_volume(a: &str, b: &str) -> bool {
    fn root(path: &str) -> Option<String> {
        let bytes = path.as_bytes();
        if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
            return Some(path[..2].to_ascii_lowercase());
        }
        let unc = path.strip_prefix("\\\\")?;
        let mut parts = unc.split('\\');
        Some(format!("\\\\{}\\{}", parts.next()?, parts.next()?).to_ascii_lowercase())
    }
    matches!((root(a), root(b)), (Some(x), Some(y)) if x == y)
}

/// The folder an item is in (its path without the last name).
fn folder_of(path: &str) -> &str {
    path.rsplit_once('\\').map_or("", |(folder, _)| folder)
}

/// What a drop of `sources` onto `dest` would do, given the keys held and
/// what the source allows (`DROPEFFECT_*` bits): Shift moves, Ctrl copies,
/// otherwise a move on the same volume and a copy elsewhere. Moving into the
/// folder the items are already in does nothing, so it is refused (copying
/// there makes a copy, as in Explorer).
pub fn choose_effect(sources: &[String], dest: &str, keys: u32, allowed: u32) -> u32 {
    let Some(first) = sources.first() else {
        return DROPEFFECT_NONE.0;
    };
    let (copy, mv) = (DROPEFFECT_COPY.0, DROPEFFECT_MOVE.0);
    let wanted = if keys & MK_SHIFT.0 != 0 {
        mv
    } else if keys & MK_CONTROL.0 != 0 {
        copy
    } else if same_volume(first, dest) {
        mv
    } else {
        copy
    };
    let wanted = if wanted & allowed != 0 {
        wanted
    } else if (copy | mv) & allowed & !wanted != 0 {
        (copy | mv) & allowed & !wanted
    } else {
        return DROPEFFECT_NONE.0;
    };
    let in_place = sources
        .iter()
        .all(|s| folder_of(s).eq_ignore_ascii_case(dest.trim_end_matches('\\')));
    if wanted == mv && in_place {
        DROPEFFECT_NONE.0
    } else {
        wanted
    }
}

/// The paths a data object carries as `CF_HDROP`, if it does.
fn paths_of(data: &IDataObject) -> Vec<String> {
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: the medium is released after reading; the drop handle is valid
    // while it is held.
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else {
            return Vec::new();
        };
        let drop = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(drop, u32::MAX, None);
        let mut paths = Vec::with_capacity(count as usize);
        for index in 0..count {
            let length = DragQueryFileW(drop, index, None) as usize;
            let mut buffer = vec![0u16; length + 1];
            let written = DragQueryFileW(drop, index, Some(&mut buffer)) as usize;
            paths.push(String::from_utf16_lossy(&buffer[..written]));
        }
        ReleaseStgMedium(&mut medium);
        paths
    }
}

/// Our drop target. `dest` is the folder shown, kept current by the window.
#[implement(IDropTarget)]
pub struct DropTarget {
    window: isize,
    message: u32,
    dest: Arc<Mutex<String>>,
    /// What the drag in progress carries, read once at its start.
    sources: RefCell<Vec<String>>,
}

impl DropTarget {
    /// A target that posts its drops to `window` as `message` (a
    /// `Box<DropRequest>` in `LPARAM`, see [`take`]).
    pub fn create(window: HWND, message: u32, dest: Arc<Mutex<String>>) -> IDropTarget {
        DropTarget {
            window: window.0 as isize,
            message,
            dest,
            sources: RefCell::new(Vec::new()),
        }
        .into()
    }

    fn dest(&self) -> String {
        self.dest.lock().map(|d| d.clone()).unwrap_or_default()
    }

    fn answer(&self, keys: MODIFIERKEYS_FLAGS, effect: *mut DROPEFFECT) {
        // SAFETY: OLE passes a valid pointer to the allowed effects.
        unsafe {
            let allowed = (*effect).0;
            *effect = DROPEFFECT(choose_effect(
                &self.sources.borrow(),
                &self.dest(),
                keys.0,
                allowed,
            ));
        }
    }
}

// The signatures are the COM interface's: OLE hands raw out-pointers to valid effects.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        *self.sources.borrow_mut() = data.as_ref().map(paths_of).unwrap_or_default();
        self.answer(keys, effect);
        Ok(())
    }

    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.answer(keys, effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.sources.borrow_mut().clear();
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        _: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let items = data.as_ref().map(paths_of).unwrap_or_default();
        *self.sources.borrow_mut() = items.clone();
        self.answer(keys, effect);
        self.sources.borrow_mut().clear();
        // SAFETY: OLE passes a valid pointer to the chosen effect.
        let chosen = unsafe { (*effect).0 };
        if chosen == DROPEFFECT_NONE.0 || items.is_empty() {
            return Ok(());
        }
        let request = DropRequest {
            items,
            dest: self.dest(),
            copy: chosen == DROPEFFECT_COPY.0,
        };
        // The window is gone: nothing to drop into.
        let _ = post_box(HWND(self.window as _), self.message, WPARAM(0), request);
        Ok(())
    }
}

/// Where a drag over a [`RoutedTarget`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPhase {
    /// Entered or moved (or the keys changed).
    Over,
    /// Left, or was cancelled.
    Leave,
    /// Dropped: the window acts on it now.
    Drop,
}

/// What a [`RoutedTarget`] asks its window, by `SendMessage` with a pointer
/// to this in `LPARAM`: the window fills in `effect`.
pub struct DragQuery<'a> {
    pub phase: DragPhase,
    /// The pointer, in screen coordinates.
    pub point: (i32, i32),
    /// `MK_*` keys held.
    pub keys: u32,
    /// `DROPEFFECT_*` bits the source allows.
    pub allowed: u32,
    /// The paths dragged (`CF_HDROP`); empty if the drag carries no files.
    pub sources: &'a [String],
    /// The answer: the `DROPEFFECT_*` the drop would have (none by default).
    pub effect: u32,
}

/// A drop target whose answers depend on what is under the pointer, which
/// only the window knows (the tab strip: a tab is a folder, the empty part
/// opens tabs). Every call is handed to the window as a sent `message` with
/// a [`DragQuery`]. OLE calls a target on the thread that registered it,
/// from its message loop or from inside a drag this thread started (which
/// the app starts after its handler returned, `y_core::window::defer`), so
/// the window procedure is never re-entered from inside itself.
#[implement(IDropTarget)]
pub struct RoutedTarget {
    window: isize,
    message: u32,
    sources: RefCell<Vec<String>>,
}

impl RoutedTarget {
    pub fn create(window: HWND, message: u32) -> IDropTarget {
        RoutedTarget {
            window: window.0 as isize,
            message,
            sources: RefCell::new(Vec::new()),
        }
        .into()
    }

    /// Asks the window; the effect it answered.
    fn ask(&self, phase: DragPhase, keys: u32, point: &POINTL, allowed: u32) -> u32 {
        let sources = self.sources.borrow();
        let mut query = DragQuery {
            phase,
            point: (point.x, point.y),
            keys,
            allowed,
            sources: &sources,
            effect: DROPEFFECT_NONE.0,
        };
        // SAFETY: our own window, on this thread: a direct call, `query`
        // outlives it.
        unsafe {
            SendMessageW(
                HWND(self.window as _),
                self.message,
                Some(WPARAM(0)),
                Some(LPARAM(&mut query as *mut DragQuery as isize)),
            )
        };
        query.effect
    }
}

// The signatures are the COM interface's: OLE hands raw out-pointers to valid effects.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl IDropTarget_Impl for RoutedTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<'_, IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        *self.sources.borrow_mut() = data.as_ref().map(paths_of).unwrap_or_default();
        // SAFETY: OLE passes a valid pointer to the allowed effects.
        unsafe { (*effect).0 = self.ask(DragPhase::Over, keys.0, point, (*effect).0) };
        Ok(())
    }

    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        // SAFETY: as above.
        unsafe { (*effect).0 = self.ask(DragPhase::Over, keys.0, point, (*effect).0) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.ask(DragPhase::Leave, 0, &POINTL::default(), 0);
        self.sources.borrow_mut().clear();
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        *self.sources.borrow_mut() = data.as_ref().map(paths_of).unwrap_or_default();
        // SAFETY: as above.
        unsafe { (*effect).0 = self.ask(DragPhase::Drop, keys.0, point, (*effect).0) };
        self.sources.borrow_mut().clear();
        Ok(())
    }
}

/// Makes `target` the drop target of `window` (OLE must be initialized on
/// this thread).
pub fn register(window: HWND, target: &IDropTarget) {
    // SAFETY: our own window.
    let _ = unsafe { RegisterDragDrop(window, target) };
}

/// Takes the drop target away again.
pub fn revoke(window: HWND) {
    // SAFETY: our own window.
    let _ = unsafe { RevokeDragDrop(window) };
}

/// Starts a drag of `paths`, which are in `dir`. Blocks until the drop (the
/// shell runs the loop and animates it): start it with `y_core::window::defer`.
/// The effect the target chose, or why it could not start.
pub fn drag_out(owner: HWND, dir: &str, paths: &[String]) -> std::result::Result<u32, String> {
    let parse = |path: &str| {
        let path = wide(path);
        let mut pidl = std::ptr::null_mut();
        // SAFETY: a NUL-terminated path and a valid out pointer.
        unsafe { SHParseDisplayName(PCWSTR(path.as_ptr()), None::<&IBindCtx>, &mut pidl, 0, None) }
            .ok()
            .map(|()| pidl)
    };
    let parent = parse(dir).ok_or("cannot parse the folder")?;
    let mut pidls: Vec<*mut ITEMIDLIST> = paths.iter().filter_map(|p| parse(p)).collect();
    // The data object wants the parent folder and the items relative to it:
    // the last id of each absolute list, which lives inside that list.
    // SAFETY: valid lists from SHParseDisplayName, freed after the drag.
    let list: Vec<*const ITEMIDLIST> = pidls
        .iter()
        .map(|&p| unsafe { ILFindLastID(p) } as *const ITEMIDLIST)
        .collect();
    pidls.push(parent);
    // SAFETY: as above.
    let result = unsafe {
        let data: Result<IDataObject> =
            SHCreateDataObject(Some(parent), Some(&list), None::<&IDataObject>);
        let result = data.and_then(|data| {
            SHDoDragDrop(
                Some(owner),
                &data,
                None::<&IDropSource>,
                DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
            )
        });
        for pidl in pidls {
            CoTaskMemFree(Some(pidl as *const c_void));
        }
        result
    };
    result.map(|effect| effect.0).map_err(|e| e.message())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }
    const ALL: u32 = 1 | 2 | 4;

    #[test]
    fn volumes_are_told_apart_by_their_text() {
        assert!(same_volume(r"C:\a\b", r"c:\x"));
        assert!(!same_volume(r"C:\a", r"D:\a"));
        assert!(same_volume(r"\\srv\share\a", r"\\SRV\Share\b\c"));
        assert!(!same_volume(r"\\srv\one\a", r"\\srv\two\a"));
        assert!(!same_volume(r"C:\a", r"\\srv\share"));
    }

    #[test]
    fn the_default_is_move_on_a_volume_and_copy_across() {
        let from = paths(&[r"C:\a\file.txt"]);
        assert_eq!(choose_effect(&from, r"C:\b", 0, ALL), DROPEFFECT_MOVE.0);
        assert_eq!(choose_effect(&from, r"D:\b", 0, ALL), DROPEFFECT_COPY.0);
    }

    #[test]
    fn the_keys_decide_when_they_are_held() {
        let from = paths(&[r"C:\a\file.txt"]);
        assert_eq!(
            choose_effect(&from, r"C:\b", MK_CONTROL.0, ALL),
            DROPEFFECT_COPY.0
        );
        assert_eq!(
            choose_effect(&from, r"D:\b", MK_SHIFT.0, ALL),
            DROPEFFECT_MOVE.0
        );
    }

    #[test]
    fn moving_into_the_same_folder_does_nothing_but_copying_there_is_allowed() {
        let from = paths(&[r"C:\a\file.txt", r"C:\a\other"]);
        assert_eq!(choose_effect(&from, r"C:\a", 0, ALL), DROPEFFECT_NONE.0);
        assert_eq!(
            choose_effect(&from, r"C:\a\", MK_CONTROL.0, ALL),
            DROPEFFECT_COPY.0
        );
    }

    #[test]
    fn what_the_source_does_not_allow_is_not_offered() {
        let from = paths(&[r"C:\a\file.txt"]);
        // Only copy allowed: a move by default becomes a copy.
        assert_eq!(choose_effect(&from, r"C:\b", 0, 1), DROPEFFECT_COPY.0);
        assert_eq!(choose_effect(&from, r"C:\b", 0, 0), DROPEFFECT_NONE.0);
        assert_eq!(choose_effect(&[], r"C:\b", 0, ALL), DROPEFFECT_NONE.0);
    }
}
