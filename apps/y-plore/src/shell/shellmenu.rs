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
    CreatePopupMenu, DestroyMenu, GMDI_USEDISABLED, GetMenuDefaultItem, GetMenuItemCount, HMENU,
    SW_SHOWNORMAL, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_DRAWITEM, WM_INITMENUPOPUP,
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

/// A popup menu the shell fills, destroyed on drop. Not `y_core`'s
/// `PopupMenu`: its drop frees each item's data as its own, and here that data
/// belongs to the shell's extensions.
struct ShellPopup(HMENU);

impl ShellPopup {
    fn new() -> Result<Self> {
        // SAFETY: no argument; the menu made is owned by `Self`.
        unsafe { CreatePopupMenu() }.map(Self)
    }
}

impl Drop for ShellPopup {
    fn drop(&mut self) {
        // SAFETY: the menu `new` made, destroyed this once.
        let _ = unsafe { DestroyMenu(self.0) };
    }
}

/// Runs `command`, an id `QueryContextMenu` gave one of `menu`'s items.
/// `mask` adds to `CMIC_MASK_UNICODE`; `at` is read with `CMIC_MASK_PTINVOKE`.
fn invoke(menu: &IContextMenu, owner: HWND, command: u32, mask: u32, at: POINT) -> Result<()> {
    let verb = (command - FIRST_COMMAND) as usize;
    let info = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: CMIC_MASK_UNICODE | mask,
        hwnd: owner,
        // A value below 0x10000 is read as a command offset, not a string.
        lpVerb: PCSTR(verb as *const u8),
        lpVerbW: PCWSTR(verb as *const u16),
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: at,
        ..Default::default()
    };
    // SAFETY: `cbSize` says the pointer is to the extended structure.
    unsafe { menu.InvokeCommand(&info as *const _ as *const CMINVOKECOMMANDINFO) }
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
    let popup = ShellPopup::new()?;
    // SAFETY: the menu is alive, and the ids it may give are the range passed.
    unsafe { menu.QueryContextMenu(popup.0, 0, FIRST_COMMAND, LAST_COMMAND, CMF_DEFAULTONLY) }
        .ok()?;
    // SAFETY: `popup` is a live menu.
    let command = unsafe { GetMenuDefaultItem(popup.0, 0, GMDI_USEDISABLED) };
    if !(FIRST_COMMAND..=LAST_COMMAND).contains(&command) {
        return Err(Error::new(E_FAIL, "these files have no default command"));
    }
    invoke(&menu, owner, command, CMIC_MASK_NOASYNC, POINT::default())
}

/// A menu built and filled, not shown yet: the expensive part (~100-700 ms)
/// done ahead, so showing it later is instant. Lives on the thread that built it.
pub struct Prepared {
    menu: IContextMenu,
    popup: ShellPopup,
    /// Binding to the `IContextMenu` and `QueryContextMenu`.
    pub build: Duration,
    /// Items the shell put in the top-level menu.
    pub items: i32,
}

/// Binds and fills the menu. `extended`: the hidden verbs Shift shows in
/// Explorer.
pub fn prepare(owner: HWND, dir: &str, paths: &[String], extended: bool) -> Result<Prepared> {
    let started = Instant::now();
    let menu = bind(owner, dir, paths)?;
    let popup = ShellPopup::new()?;
    let flags = CMF_NORMAL | CMF_EXPLORE | if extended { CMF_EXTENDEDVERBS } else { 0 };
    // SAFETY: the menu is alive, and the ids it may give are the range passed.
    let queried = unsafe { menu.QueryContextMenu(popup.0, 0, FIRST_COMMAND, LAST_COMMAND, flags) };
    let build = started.elapsed();
    queried.ok()?;
    // SAFETY: `popup` is a live menu.
    let items = unsafe { GetMenuItemCount(Some(popup.0)) };
    Ok(Prepared {
        menu,
        popup,
        build,
        items,
    })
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
    pub fn track(self, owner: HWND, at: POINT) -> Result<Shown> {
        let Prepared {
            menu,
            popup,
            build,
            items,
        } = self;
        // SAFETY: `popup`, `menu` and the caller's `owner` are alive while the
        // menu is tracked; `GetCommandString` writes at most 64 UTF-16 units
        // (128 bytes) in `verb`.
        unsafe {
            ACTIVE.with(|active| {
                *active.borrow_mut() = Some(Active {
                    menu2: menu.cast().ok(),
                    menu3: menu.cast().ok(),
                });
            });
            y_core::window::set_foreground(owner);
            let command = TrackPopupMenuEx(
                popup.0,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
                at.x,
                at.y,
                owner,
                None,
            )
            .0 as u32;
            ACTIVE.with(|active| *active.borrow_mut() = None);
            drop(popup); // before the command runs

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
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|c| u16::from_le_bytes([c[0], c[1]]))
                            .take_while(|&u| u != 0)
                            .collect();
                        format!("{} (#{id})", String::from_utf16_lossy(&units))
                    } else {
                        format!("#{id}")
                    },
                );
                invoke(&menu, owner, command, CMIC_MASK_PTINVOKE, at)?;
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
