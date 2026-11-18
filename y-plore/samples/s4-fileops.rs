//! Spike S4: file operations that behave as in Explorer. The S1 list plus
//! copy / cut / paste through the clipboard (`CF_HDROP` + `Preferred
//! DropEffect`), delete and permanent delete, rename in place, new folder, all
//! run by `IFileOperation` on a worker, drag out of the list (a shell data
//! object, so Explorer and any other target accept it) and drops into the
//! list through the folder's own `IDropTarget`. See `docs/spikes.md`.
//!
//! ```text
//! s4-fileops [folder]
//! ```
//!
//! Keys: Ctrl+C / Ctrl+X / Ctrl+V, Delete (Recycle Bin), Shift+Delete
//! (permanent), F2 (rename), Ctrl+Shift+N (new folder), Ctrl+Shift+C (copy the
//! path as text); the list's own: Enter, Backspace, F5, F9.

#![windows_subsystem = "windows"]

use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HFONT};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IDataObject};
use windows::Win32::System::Ole::{
    DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, IDropSource, IDropTarget, OleInitialize,
    OleUninitialize, RegisterDragDrop, RevokeDragDrop,
};
use windows::Win32::UI::Controls::{
    LVN_BEGINDRAG, LVN_BEGINLABELEDITW, LVN_ENDLABELEDITW, LVN_KEYDOWN, LVM_EDITLABELW, NMHDR,
    NMLVDISPINFOW, NMLVKEYDOWN, SB_SETTEXTW, SBARS_SIZEGRIP, STATUSCLASSNAMEW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_CONTROL, VK_DELETE, VK_F2, VK_SHIFT,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_SFUIObject, ILFindLastID, SHCreateDataObject, SHCreateItemFromParsingName, SHDoDragDrop,
    SHParseDisplayName, IShellItem,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, GetWindowRect, KillTimer, MoveWindow, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOZORDER, SendMessageW, SetTimer, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_APP, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_NOTIFY, WM_SETFOCUS, WM_SETFONT, WM_SIZE,
    WM_TIMER, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::browser::{Browser, WM_LISTED};
use y_plore::clipfiles;
use y_plore::fileops::{FileOps, Job, take, unused_name};
use y_plore::listing::Method;
use y_plore::ui::{message_font, wide};
use y_plore::watch::Watcher;

const LIST_ID: i32 = 100;
const TIMER_STATUS: usize = 1;
const TIMER_REFRESH: usize = 2;
const WM_FILEOP: u32 = WM_APP + 2;
const WM_CHANGED: u32 = WM_APP + 3;

struct App {
    start: String,
    browser: Option<Browser>,
    ops: Option<FileOps>,
    watcher: Option<Watcher>,
    status: HWND,
    font: HFONT,
    /// The folder the drop target and the watcher are set up for.
    synced_dir: String,
    drop_target: Option<IDropTarget>,
    editing: bool,
    last: String,
}

fn key_down(vk: u16) -> bool {
    // SAFETY: reads the keyboard state of this thread.
    unsafe { GetKeyState(vk as i32) < 0 }
}

/// The folder's own drop target: drops from Explorer, browsers and mail
/// clients then behave exactly as in Explorer.
fn folder_drop_target(dir: &str) -> Option<IDropTarget> {
    let path = wide(dir);
    // SAFETY: a NUL-terminated path.
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None::<&IBindCtx>).ok()?;
        item.BindToHandler(None::<&IBindCtx>, &BHID_SFUIObject).ok()
    }
}

/// Starts a drag of `paths` (blocks until the drop; the shell animates it).
fn drag(hwnd: HWND, dir: &str, paths: &[String]) -> String {
    let parse = |path: &str| {
        let path = wide(path);
        let mut pidl = std::ptr::null_mut();
        // SAFETY: a NUL-terminated path and a valid out pointer.
        unsafe { SHParseDisplayName(PCWSTR(path.as_ptr()), None::<&IBindCtx>, &mut pidl, 0, None) }
            .ok()
            .map(|()| pidl)
    };
    let Some(parent) = parse(dir) else {
        return "drag failed: cannot parse the folder".into();
    };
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
                Some(hwnd),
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
    match result {
        Ok(effect) if effect == DROPEFFECT_MOVE => "drag: moved".into(),
        Ok(effect) if effect == DROPEFFECT_COPY => "drag: copied".into(),
        Ok(effect) if effect == DROPEFFECT_LINK => "drag: linked".into(),
        Ok(_) => "drag: nothing dropped".into(),
        Err(error) => format!("drag failed: {}", error.message()),
    }
}

impl App {
    fn set_status(&self) {
        let Some(browser) = &self.browser else { return };
        let text = wide(&format!(
            "{}{}",
            if self.last.is_empty() {
                String::new()
            } else {
                format!("{}   ·   ", self.last)
            },
            browser.status()
        ));
        // SAFETY: a NUL-terminated string for our own status bar.
        unsafe {
            SendMessageW(
                self.status,
                SB_SETTEXTW,
                Some(WPARAM(0)),
                Some(LPARAM(text.as_ptr() as isize)),
            )
        };
    }

    fn layout(&self, hwnd: HWND) {
        let Some(browser) = &self.browser else { return };
        let mut client = RECT::default();
        let mut bar = RECT::default();
        // SAFETY: our own windows.
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);
            SendMessageW(self.status, WM_SIZE, None, None);
            let _ = GetWindowRect(self.status, &mut bar);
            let _ = MoveWindow(
                browser.list.hwnd,
                0,
                0,
                client.right,
                client.bottom - (bar.bottom - bar.top),
                true,
            );
        }
    }

    fn set_font(&mut self, dpi: u32) {
        let old = self.font;
        self.font = message_font(dpi);
        if let Some(browser) = &self.browser {
            browser.list.set_font(self.font);
            browser.list.set_dpi(dpi);
        }
        // SAFETY: our own child; the old font is no longer selected anywhere.
        unsafe {
            SendMessageW(
                self.status,
                WM_SETFONT,
                Some(WPARAM(self.font.0 as usize)),
                Some(LPARAM(1)),
            );
            if !old.is_invalid() {
                let _ = DeleteObject(old.into());
            }
        }
    }

    /// Points the drop target and the watcher at the folder now shown.
    fn sync_dir(&mut self) {
        let Some(browser) = &self.browser else { return };
        if browser.dir == self.synced_dir {
            return;
        }
        self.synced_dir = browser.dir.clone();
        // SAFETY: our own list window.
        unsafe {
            let _ = RevokeDragDrop(browser.list.hwnd);
            self.drop_target = folder_drop_target(&self.synced_dir);
            if let Some(target) = &self.drop_target {
                let _ = RegisterDragDrop(browser.list.hwnd, target);
            }
        }
        if let Some(watcher) = &mut self.watcher {
            watcher.watch(&self.synced_dir);
        }
    }

    fn submit(&mut self, job: Job) {
        self.last = format!("{}…", job.label());
        if let Some(ops) = &self.ops {
            ops.submit(job);
        }
    }

    /// The keys of the spike; `true` if one was ours.
    fn on_key(&mut self, hwnd: HWND, vk: u16) -> bool {
        let ctrl = key_down(VK_CONTROL.0);
        let shift = key_down(VK_SHIFT.0);
        let Some(browser) = &mut self.browser else {
            return false;
        };
        let selected = browser.selected_paths();
        match (vk, ctrl, shift) {
            (0x43 /* C */, true, false) | (0x58 /* X */, true, false) => {
                let cut = vk == 0x58;
                if !selected.is_empty() && clipfiles::put(hwnd, &selected, cut) {
                    self.last = format!(
                        "{} item(s) on the clipboard to {}",
                        selected.len(),
                        if cut { "move" } else { "copy" }
                    );
                }
            }
            (0x43, true, true) => {
                if !selected.is_empty() {
                    y_core::clipboard::set_text(hwnd, &selected.join("\r\n"));
                    self.last = "path copied as text".into();
                }
            }
            (0x56 /* V */, true, false) => {
                let Some((items, cut)) = clipfiles::get() else {
                    self.last = "nothing to paste".into();
                    return true;
                };
                let dest = browser.dir.clone();
                if cut {
                    clipfiles::clear(hwnd);
                    self.submit(Job::Move { items, dest });
                } else {
                    self.submit(Job::Copy { items, dest });
                }
            }
            (vk, false, shift) if vk == VK_DELETE.0 => {
                if !selected.is_empty() {
                    self.submit(if shift {
                        Job::Delete(selected)
                    } else {
                        Job::Recycle(selected)
                    });
                }
            }
            (vk, false, false) if vk == VK_F2.0 => {
                if let Some(row) = browser.focused_row() {
                    browser.list.send(LVM_EDITLABELW, row, 0);
                }
            }
            (0x4E /* N */, true, true) => {
                let dir = browser.dir.clone();
                let name = unused_name(&dir, "New folder");
                browser.select_when_listed(&name, true);
                self.submit(Job::NewFolder { dir, name });
            }
            _ => return false,
        }
        self.set_status();
        true
    }

    fn on_notify(&mut self, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        let list = self.browser.as_ref()?.list.hwnd;
        if header.hwndFrom != list {
            return None;
        }
        match header.code {
            LVN_KEYDOWN => {
                // SAFETY: the structure that goes with this code.
                let vk = unsafe { &*(lparam.0 as *const NMLVKEYDOWN) }.wVKey;
                if self.on_key(hwnd, vk) {
                    return Some(LRESULT(0));
                }
            }
            LVN_BEGINDRAG => {
                let browser = self.browser.as_ref()?;
                let paths = browser.selected_paths();
                if !paths.is_empty() {
                    self.last = drag(hwnd, &browser.dir, &paths);
                    self.set_status();
                }
                return Some(LRESULT(0));
            }
            LVN_BEGINLABELEDITW => {
                self.editing = true;
                return Some(LRESULT(0)); // allow
            }
            LVN_ENDLABELEDITW => {
                self.editing = false;
                // SAFETY: the structure that goes with this code.
                let info = unsafe { &*(lparam.0 as *const NMLVDISPINFOW) };
                if !info.item.pszText.is_null() {
                    // SAFETY: NUL-terminated text of the edit control.
                    let name = unsafe { info.item.pszText.to_string() }.unwrap_or_default();
                    let browser = self.browser.as_mut()?;
                    if let Some((item, _)) = browser.path_of_row(info.item.iItem.max(0) as usize) {
                        let old = item.rsplit('\\').next().unwrap_or("");
                        if !name.is_empty() && name != old {
                            browser.select_when_listed(&name, false);
                            self.submit(Job::Rename { item, name });
                            self.set_status();
                        }
                    }
                }
                return Some(LRESULT(0));
            }
            _ => {}
        }
        let result = self.browser.as_mut()?.on_notify(lparam);
        if result.is_some() {
            self.sync_dir();
            self.set_status();
        }
        result
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_CREATE => {
                // SAFETY: our own window.
                let dpi = unsafe { GetDpiForWindow(hwnd) };
                let browser =
                    match Browser::new(hwnd, LIST_ID, dpi, false, Method::HandleInfo) {
                        Ok(browser) => browser,
                        Err(_) => return Some(LRESULT(-1)),
                    };
                browser.list.enable_label_edit();
                // SAFETY: plain child creation.
                self.status = unsafe {
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        STATUSCLASSNAMEW,
                        PCWSTR::null(),
                        WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SBARS_SIZEGRIP),
                        0,
                        0,
                        0,
                        0,
                        Some(hwnd),
                        None,
                        None,
                        None,
                    )
                }
                .unwrap_or_default();
                self.browser = Some(browser);
                self.ops = Some(FileOps::new(hwnd, WM_FILEOP));
                self.watcher = Some(Watcher::new(hwnd, WM_CHANGED));
                self.set_font(dpi);
                let start = self.start.clone();
                if let Some(browser) = &mut self.browser {
                    browser.navigate(&start);
                }
                self.sync_dir();
                self.last = "Ctrl+C/X/V · Del · Shift+Del · F2 · Ctrl+Shift+N · drag".into();
                // SAFETY: our own window.
                unsafe { SetTimer(Some(hwnd), TIMER_STATUS, 1000, None) };
                Some(LRESULT(0))
            }
            WM_SIZE => {
                self.layout(hwnd);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                if let Some(browser) = &self.browser {
                    // SAFETY: our own child.
                    let _ = unsafe { SetFocus(Some(browser.list.hwnd)) };
                }
                Some(LRESULT(0))
            }
            WM_NOTIFY => self.on_notify(hwnd, lparam),
            WM_LISTED => {
                if let Some(browser) = &mut self.browser {
                    browser.on_listed(wparam, lparam);
                }
                self.set_status();
                Some(LRESULT(0))
            }
            WM_FILEOP => {
                // SAFETY: posted by our FileOps, taken once.
                let outcome = unsafe { take(lparam) };
                self.last = outcome.describe();
                self.set_status();
                Some(LRESULT(0))
            }
            WM_CHANGED => {
                // Debounce: re-list 250 ms after the last change.
                // SAFETY: our own window.
                unsafe { SetTimer(Some(hwnd), TIMER_REFRESH, 250, None) };
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == TIMER_REFRESH => {
                if self.editing {
                    return Some(LRESULT(0)); // try again at the next tick
                }
                // SAFETY: our own window and timer.
                let _ = unsafe { KillTimer(Some(hwnd), TIMER_REFRESH) };
                if let Some(browser) = &mut self.browser {
                    browser.refresh();
                }
                Some(LRESULT(0))
            }
            WM_TIMER => {
                self.set_status();
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                let dpi = (wparam.0 >> 16) as u32 & 0xFFFF;
                // SAFETY: the suggested rectangle Windows sends with this message.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
                self.set_font(dpi);
                // SAFETY: our own window.
                let _ = unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                if let Some(browser) = &self.browser {
                    // SAFETY: our own list window and timers.
                    let _ = unsafe { RevokeDragDrop(browser.list.hwnd) };
                }
                self.drop_target = None;
                self.watcher = None;
                // SAFETY: our own window and timers.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_STATUS);
                    let _ = KillTimer(Some(hwnd), TIMER_REFRESH);
                }
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let start = args
        .iter()
        .find(|a| !a.starts_with("--"))
        .cloned()
        .or_else(|| {
            std::env::current_dir()
                .ok()
                .map(|d| d.display().to_string())
        })
        .unwrap_or_else(|| "C:\\".into());
    let start = std::path::absolute(&start).map_or(start, |p| p.display().to_string());
    // Drag and drop needs OLE (an STA), not just COM.
    // SAFETY: once, on the UI thread, before any window.
    unsafe { OleInitialize(None)? };
    let app = App {
        start,
        browser: None,
        ops: None,
        watcher: None,
        status: HWND::default(),
        font: HFONT::default(),
        synced_dir: String::new(),
        drop_target: None,
        editing: false,
        last: String::new(),
    };
    let spec = WindowSpec::new("YpoLite.YPlore.S4", "s4-fileops")
        .with_style(WS_OVERLAPPEDWINDOW, WINDOW_EX_STYLE(0))
        .with_bounds(
            (CW_USEDEFAULT, CW_USEDEFAULT),
            (CW_USEDEFAULT, CW_USEDEFAULT),
        );
    let hwnd = window::create(&spec, Box::new(app))?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    let result = window::run_message_loop();
    // SAFETY: balances OleInitialize.
    unsafe { OleUninitialize() };
    result
}
