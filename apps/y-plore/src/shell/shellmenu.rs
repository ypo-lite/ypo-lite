//! The shell's own context menu, built on demand (spike S5).
//!
//! `IContextMenu` of the selected items (or of the folder, for the
//! background), filled into a popup menu, tracked, then the chosen command is
//! invoked. The extension DLLs the menu loads stay loaded in the process that
//! built it: the spike measures that cost in-process, and the same code runs in
//! a short-lived helper process (`s5-shellmenu --host ...`) to compare.
//!
//! Owner-drawn items ("Send to", "Open with" icons) need the window to forward
//! `WM_INITMENUPOPUP`/`WM_DRAWITEM`/`WM_MEASUREITEM`/`WM_MENUCHAR` to the menu
//! while it is tracked: [`forward`], to call first in the window procedure.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{E_FAIL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_SFObject, BHID_SFUIObject, CMF_DEFAULTONLY, CMF_EXPLORE, CMF_EXTENDEDVERBS, CMF_NORMAL,
    CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, IContextMenu, IContextMenu2, IContextMenu3,
    IShellFolder, IShellItem, SHCreateItemFromParsingName, SHCreateShellItemArrayFromIDLists,
    SHParseDisplayName,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, DestroyMenu, GMDI_USEDISABLED, GetMenuDefaultItem, HMENU, SW_SHOWNORMAL,
    TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_DRAWITEM, WM_INITMENUPOPUP,
    WM_MEASUREITEM, WM_MENUCHAR,
};
use windows::core::{Error, Interface, PCSTR, PCWSTR, PSTR, Result};

use crate::controls::text::wide;

const CMIC_MASK_UNICODE: u32 = 0x4000;
const CMIC_MASK_NOASYNC: u32 = 0x100;
const CMIC_MASK_PTINVOKE: u32 = 0x2000_0000;
const GCS_VERBW: u32 = 4;
const FIRST_COMMAND: u32 = 1;
const LAST_COMMAND: u32 = 0x7FFF;

struct Active {
    menu2: Option<IContextMenu2>,
    menu3: Option<IContextMenu3>,
}

thread_local! {
    static ACTIVE: RefCell<Option<Active>> = const { RefCell::new(None) };
}

/// What one menu cost and did.
pub struct Shown {
    /// Binding to the `IContextMenu` and `QueryContextMenu`: the time before
    /// the menu can appear.
    pub build: Duration,
    /// Items the shell put in the top-level menu.
    pub items: i32,
    /// The verb of the chosen command (or its id), `None` if dismissed.
    pub chosen: Option<String>,
}

fn parse(path: &str) -> Option<*mut ITEMIDLIST> {
    let path = wide(path);
    let mut pidl = std::ptr::null_mut();
    // SAFETY: a NUL-terminated path and a valid out pointer.
    unsafe { SHParseDisplayName(PCWSTR(path.as_ptr()), None::<&IBindCtx>, &mut pidl, 0, None) }
        .ok()
        .map(|()| pidl)
}

/// The context menu of `paths` (all in `dir`), or of `dir` itself if empty.
fn bind(owner: HWND, dir: &str, paths: &[String]) -> Result<IContextMenu> {
    // SAFETY: COM calls with valid arguments; the pidls are freed after use.
    unsafe {
        if paths.is_empty() {
            let path = wide(dir);
            let folder: IShellItem =
                SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None::<&IBindCtx>)?;
            let folder: IShellFolder = folder.BindToHandler(None::<&IBindCtx>, &BHID_SFObject)?;
            return folder.CreateViewObject(owner);
        }
        let pidls: Vec<*mut ITEMIDLIST> = paths.iter().filter_map(|p| parse(p)).collect();
        let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|&p| p as *const _).collect();
        let menu = SHCreateShellItemArrayFromIDLists(&list)
            .and_then(|array| array.BindToHandler(None::<&IBindCtx>, &BHID_SFUIObject));
        for pidl in pidls {
            CoTaskMemFree(Some(pidl as *const _));
        }
        menu
    }
}

/// Opens `paths` (all in one folder) as Explorer's Enter does on a selection:
/// the default command of the shell's menu of those items, invoked. The shell
/// hands the files to the program its own way (`Player` takes them all, others
/// are started once each, package apps and handlers get them as a data
/// object). Needs OLE on the calling thread.
///
/// # Errors
///
/// The shell has no menu or no default command for these items, or the command
/// failed.
pub fn open_together(owner: HWND, paths: &[String]) -> Result<()> {
    let menu = bind(owner, "", paths)?;
    // SAFETY: a menu we create, fill, read and destroy on this thread; the
    // command id passed back is one the shell just put in it.
    unsafe {
        let hmenu = CreatePopupMenu()?;
        let invoked = (|| {
            menu.QueryContextMenu(hmenu, 0, FIRST_COMMAND, LAST_COMMAND, CMF_DEFAULTONLY)
                .ok()?;
            let command = GetMenuDefaultItem(hmenu, 0, GMDI_USEDISABLED);
            if !(FIRST_COMMAND..=LAST_COMMAND).contains(&command) {
                return Err(Error::new(E_FAIL, "these files have no default command"));
            }
            let id = (command - FIRST_COMMAND) as usize;
            let info = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: CMIC_MASK_UNICODE | CMIC_MASK_NOASYNC,
                hwnd: owner,
                lpVerb: PCSTR(id as *const u8),
                lpVerbW: PCWSTR(id as *const u16),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            menu.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO)
        })();
        let _ = DestroyMenu(hmenu);
        invoked
    }
}

/// A menu built and filled, not shown yet: the expensive part (~100-700 ms)
/// done ahead, so showing it later is instant. Lives on the thread that built it.
pub struct Prepared {
    menu: IContextMenu,
    hmenu: HMENU,
    /// Binding to the `IContextMenu` and `QueryContextMenu`.
    pub build: Duration,
    /// Items the shell put in the top-level menu.
    pub items: i32,
}

impl Drop for Prepared {
    fn drop(&mut self) {
        // SAFETY: a menu we created and still own (`track` replaces it with a null handle).
        if !self.hmenu.is_invalid() {
            let _ = unsafe { DestroyMenu(self.hmenu) };
        }
    }
}

/// Binds and fills the menu. `extended`: the hidden verbs Shift shows in
/// Explorer.
pub fn prepare(owner: HWND, dir: &str, paths: &[String], extended: bool) -> Result<Prepared> {
    let started = Instant::now();
    let menu = bind(owner, dir, paths)?;
    // SAFETY: a menu we create and fill on this thread.
    unsafe {
        let hmenu = CreatePopupMenu()?;
        let flags = CMF_NORMAL | CMF_EXPLORE | if extended { CMF_EXTENDEDVERBS } else { 0 };
        let queried = menu.QueryContextMenu(hmenu, 0, FIRST_COMMAND, LAST_COMMAND, flags);
        let build = started.elapsed();
        if queried.is_err() {
            let _ = DestroyMenu(hmenu);
            return Err(queried.into());
        }
        let items = windows::Win32::UI::WindowsAndMessaging::GetMenuItemCount(Some(hmenu));
        Ok(Prepared {
            menu,
            hmenu,
            build,
            items,
        })
    }
}

/// [`prepare`] then [`Prepared::track`]. `on_built` is called once the menu
/// is filled, just before it is tracked.
pub fn show(
    owner: HWND,
    dir: &str,
    paths: &[String],
    at: POINT,
    extended: bool,
    on_built: impl FnOnce(Duration),
) -> Result<Shown> {
    let prepared = prepare(owner, dir, paths, extended)?;
    on_built(prepared.build);
    prepared.track(owner, at)
}

impl Prepared {
    /// Shows the menu at `at` (screen coordinates) and runs the chosen command.
    pub fn track(mut self, owner: HWND, at: POINT) -> Result<Shown> {
        let (menu, hmenu) = (self.menu.clone(), self.hmenu);
        let (build, items) = (self.build, self.items);
        self.hmenu = HMENU::default(); // destroyed below, not by `drop`
        // SAFETY: a menu we track and destroy on this thread.
        unsafe {
            ACTIVE.with(|active| {
                *active.borrow_mut() = Some(Active {
                    menu2: menu.cast().ok(),
                    menu3: menu.cast().ok(),
                });
            });
            y_core::window::set_foreground(owner);
            let command = TrackPopupMenuEx(
                hmenu,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
                at.x,
                at.y,
                owner,
                None,
            )
            .0 as u32;
            ACTIVE.with(|active| *active.borrow_mut() = None);
            let _ = DestroyMenu(hmenu);

            let mut chosen = None;
            if command >= FIRST_COMMAND {
                let id = (command - FIRST_COMMAND) as usize;
                let mut verb = [0u8; 128];
                chosen = Some(
                    if menu
                        .GetCommandString(id, GCS_VERBW, None, PSTR(verb.as_mut_ptr()), 64)
                        .is_ok()
                    {
                        let units: Vec<u16> = verb
                            .chunks_exact(2)
                            .map(|c| u16::from_le_bytes([c[0], c[1]]))
                            .take_while(|&u| u != 0)
                            .collect();
                        format!("{} (#{id})", String::from_utf16_lossy(&units))
                    } else {
                        format!("#{id}")
                    },
                );
                let info = CMINVOKECOMMANDINFOEX {
                    cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                    fMask: CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE,
                    hwnd: owner,
                    lpVerb: PCSTR(id as *const u8),
                    lpVerbW: PCWSTR(id as *const u16),
                    nShow: SW_SHOWNORMAL.0,
                    ptInvoke: at,
                    ..Default::default()
                };
                menu.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO)?;
            }
            Ok(Shown {
                build,
                items,
                chosen,
            })
        }
    }
}

/// Gives the menu being tracked its owner-draw messages. Call first in the
/// window procedure of the menu's owner; `Some` means it was handled.
pub fn forward(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    if !matches!(
        msg,
        WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR
    ) {
        return None;
    }
    ACTIVE.with(|active| {
        let active = active.borrow();
        let active = active.as_ref()?;
        let mut result = LRESULT(0);
        // SAFETY: the interfaces are alive while the menu is tracked.
        unsafe {
            if let Some(menu) = &active.menu3 {
                menu.HandleMenuMsg2(msg, wparam, lparam, Some(&mut result))
                    .ok()?;
            } else if let Some(menu) = &active.menu2 {
                menu.HandleMenuMsg(msg, wparam, lparam).ok()?;
            } else {
                return None;
            }
        }
        Some(result)
    })
}
