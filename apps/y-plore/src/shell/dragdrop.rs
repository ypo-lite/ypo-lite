//! Drag and drop, both ways (spike S4, made the app's).
//!
//! **Out**: [`drag_out`] starts a shell drag of some files (blocks until the
//! drop: call it through `y_core::window::defer`, not inside a handler); the
//! shell animates it and the target does the copy or move.
//!
//! **In**: [`RoutedTarget`] takes what carries files (`CF_HDROP`: Explorer,
//! other apps, our own drags) and asks its window what a drop at the pointer
//! would do, since that depends on what is under it: a folder row of the list
//! or the folder shown, a tab, a place of the sidebar. [`choose_effect`] gives
//! the rules (move on the same volume, copy otherwise; Ctrl copies, Shift
//! moves; never into itself). The window hands the job to the file-operations
//! thread. Nothing here touches the disk, so a slow share cannot freeze the
//! window while a drag passes over it.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};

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

use crate::controls::text::wide;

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

/// Whether `dest` is one of `sources` or inside one of them: a folder dropped
/// onto itself or one of its own subfolders. By the text of the paths, case
/// ignored (the UI thread does not touch the disk).
pub fn into_itself(sources: &[String], dest: &str) -> bool {
    let dest = dest.trim_end_matches('\\').to_lowercase();
    sources.iter().any(|source| {
        let source = source.trim_end_matches('\\').to_lowercase();
        !source.is_empty()
            && dest
                .strip_prefix(&source)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('\\'))
    })
}

/// What a drop of `sources` onto `dest` would do, given the keys held and
/// what the source allows (`DROPEFFECT_*` bits): Shift moves, Ctrl copies,
/// otherwise a move on the same volume and a copy elsewhere. Moving into the
/// folder the items are already in does nothing, so it is refused (copying
/// there makes a copy, as in Explorer). A folder dropped onto itself or one
/// of its own subfolders is refused either way ([`into_itself`]).
pub fn choose_effect(sources: &[String], dest: &str, keys: u32, allowed: u32) -> u32 {
    let Some(first) = sources.first() else {
        return DROPEFFECT_NONE.0;
    };
    if into_itself(sources, dest) {
        return DROPEFFECT_NONE.0;
    }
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
    sources: Mutex<Vec<String>>,
}

impl RoutedTarget {
    pub fn create(window: HWND, message: u32) -> IDropTarget {
        RoutedTarget {
            window: window.0 as isize,
            message,
            sources: Mutex::new(Vec::new()),
        }
        .into()
    }

    /// The paths of the drag in progress. The lock is only ever taken on the
    /// OLE thread (`windows` asks a COM object to be `Sync`); a poisoned one
    /// still holds usable paths.
    fn sources(&self) -> MutexGuard<'_, Vec<String>> {
        self.sources
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Asks the window; the effect it answered.
    fn ask(&self, phase: DragPhase, keys: u32, point: &POINTL, allowed: u32) -> u32 {
        let sources = self.sources();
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
        *self.sources() = data.as_ref().map(paths_of).unwrap_or_default();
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
        self.sources().clear();
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<'_, IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        point: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        *self.sources() = data.as_ref().map(paths_of).unwrap_or_default();
        // SAFETY: as above.
        unsafe { (*effect).0 = self.ask(DragPhase::Drop, keys.0, point, (*effect).0) };
        self.sources().clear();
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

/// The shell's data object for `paths`, which are in `dir`: what a drag
/// carries, and what the shell's *Properties* of several items takes. A path
/// that cannot be parsed is left out. The paths are parsed here, on the
/// calling thread.
pub(crate) fn data_object(dir: &str, paths: &[String]) -> std::result::Result<IDataObject, String> {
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
    // SAFETY: valid lists from SHParseDisplayName, freed once the object,
    // which copies them, is made.
    let list: Vec<*const ITEMIDLIST> = pidls
        .iter()
        .map(|&p| unsafe { ILFindLastID(p) } as *const ITEMIDLIST)
        .collect();
    pidls.push(parent);
    // SAFETY: as above.
    let data: Result<IDataObject> = unsafe {
        let data = SHCreateDataObject(Some(parent), Some(&list), None::<&IDataObject>);
        for pidl in pidls {
            CoTaskMemFree(Some(pidl as *const c_void));
        }
        data
    };
    data.map_err(|e| e.message())
}

/// Starts a drag of `paths`, which are in `dir`. Blocks until the drop (the
/// shell runs the loop and animates it): start it with `y_core::window::defer`.
/// The effect the target chose, or why it could not start.
pub fn drag_out(owner: HWND, dir: &str, paths: &[String]) -> std::result::Result<u32, String> {
    let data = data_object(dir, paths)?;
    // SAFETY: our own window and a data object of the shell's.
    let result = unsafe {
        SHDoDragDrop(
            Some(owner),
            &data,
            None::<&IDropSource>,
            DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
        )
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
    fn a_folder_is_never_dropped_onto_itself_or_inside_itself() {
        let from = paths(&[r"C:\a\file.txt", r"C:\a\Folder"]);
        for keys in [0, MK_CONTROL.0, MK_SHIFT.0] {
            for dest in [r"C:\a\folder", r"C:\A\Folder\", r"C:\a\folder\sub\deeper"] {
                assert_eq!(choose_effect(&from, dest, keys, ALL), DROPEFFECT_NONE.0);
            }
        }
        // A name that only starts the same is another folder.
        assert_eq!(
            choose_effect(&from, r"C:\a\folder two", 0, ALL),
            DROPEFFECT_MOVE.0
        );
        // A file's name is not a folder to be inside of.
        assert!(!into_itself(&paths(&[r"C:\a\file.txt"]), r"C:\a\other"));
        assert!(into_itself(&paths(&[r"C:\a\b"]), r"c:\A\B\c"));
        assert!(!into_itself(&paths(&[r"C:\a\b"]), r"C:\a"));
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
