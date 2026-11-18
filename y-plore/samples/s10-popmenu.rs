//! Spike S10: the internal context menu (own GDI popup with a first row of
//! icon buttons) and "More options…", the real shell menu, prepared in a helper
//! process while the internal menu is open. The S4 list (file operations) is the
//! base, so every entry of the menu does something. See `docs/spikes.md`.
//!
//! ```text
//! s10-popmenu [folder]
//! s10-popmenu --host <parent hwnd> <x> <y> <extended 0|1> <folder> [paths...]   (internal)
//! ```
//!
//! Right-click: the internal menu. Shift+right-click: straight to the shell
//! menu (helper). **F3** cycles *when the helper is started* while the
//! internal menu is open: `immediate` (as the menu opens), `delay150` (150 ms
//! after), `hover` (when "More options…" is highlighted), `click` (only when it
//! is clicked: the baseline, the user waits ~400 ms). **F4** cycles the menu's
//! theme: system, dark, light. Every menu is logged to `s10-popmenu.log` next to
//! the exe (timings: first paint, helper start / ready, the wait after the
//! click on "More options…", whether the helper was wasted).
//!
//! The list's keys are those of S4 (Ctrl+C/X/V, Delete, F2, Ctrl+Shift+N...).

#![windows_subsystem = "windows"]

use std::ffi::c_void;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HFONT};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IDataObject};
use windows::Win32::System::Ole::{
    DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, IDropSource, IDropTarget, OleInitialize,
    OleUninitialize, RegisterDragDrop, RevokeDragDrop,
};
use windows::Win32::UI::Controls::{
    LVM_EDITLABELW, LVN_BEGINDRAG, LVN_BEGINLABELEDITW, LVN_ENDLABELEDITW, LVN_KEYDOWN, NMHDR,
    NMLVDISPINFOW, NMLVKEYDOWN, SB_SETTEXTW, SBARS_SIZEGRIP, STATUSCLASSNAMEW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_CONTROL, VK_DELETE, VK_F2, VK_F3, VK_F4, VK_SHIFT,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_SFUIObject, ILFindLastID, IShellItem, SHCreateDataObject, SHCreateItemFromParsingName,
    SHDoDragDrop, SHParseDisplayName,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CW_USEDEFAULT, CreateWindowExW, DispatchMessageW, GetCursorPos,
    GetWindowRect, IsWindow, KillTimer, MSG, MoveWindow, PM_REMOVE, PeekMessageW, PostMessageW,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetTimer,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP,
    WM_CONTEXTMENU, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_NOTIFY, WM_SETFOCUS, WM_SETFONT,
    WM_SIZE, WM_TIMER, WS_CHILD, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::browser::{Browser, WM_LISTED};
use y_plore::clipfiles;
use y_plore::fileops::{FileOps, Job, take, unused_name};
use y_plore::listing::Method;
use y_plore::popmenu::{self, Button, Close, Controller, Entry, Item};
use y_plore::shellmenu::{self, Prepared};
use y_plore::ui::{message_font, wide};
use y_plore::watch::Watcher;

const LIST_ID: i32 = 100;
const TIMER_STATUS: usize = 1;
const TIMER_REFRESH: usize = 2;
const WM_FILEOP: u32 = WM_APP + 2;
const WM_CHANGED: u32 = WM_APP + 3;
/// Posted by the helper to the main window when its menu is built: `WPARAM` is
/// the build time in microseconds, `LPARAM` the helper's window.
const WM_HELPER_READY: u32 = WM_APP + 4;
/// To the helper's window: show the menu at (`WPARAM`, `LPARAM`).
const WM_HELPER_SHOW: u32 = WM_APP + 5;
/// To the helper's own window once created: build the menu.
const WM_HELPER_PREPARE: u32 = WM_APP + 6;

const ID_CUT: u32 = 1;
const ID_COPY: u32 = 2;
const ID_PASTE: u32 = 3;
const ID_RENAME: u32 = 4;
const ID_DELETE: u32 = 5;
const ID_DELETE_PERMANENT: u32 = 6;
const ID_OPEN: u32 = 10;
const ID_COPY_PATH: u32 = 11;
const ID_NEW_FOLDER: u32 = 12;
const ID_REFRESH: u32 = 13;
const ID_MORE: u32 = 100;

#[derive(Clone, Copy, PartialEq)]
enum Trigger {
    Immediate,
    Delay,
    Hover,
    Click,
}

impl Trigger {
    fn name(self) -> &'static str {
        match self {
            Trigger::Immediate => "immediate",
            Trigger::Delay => "delay150",
            Trigger::Hover => "hover",
            Trigger::Click => "click",
        }
    }

    fn next(self) -> Self {
        match self {
            Trigger::Immediate => Trigger::Delay,
            Trigger::Delay => Trigger::Hover,
            Trigger::Hover => Trigger::Click,
            Trigger::Click => Trigger::Immediate,
        }
    }
}

struct App {
    start: String,
    browser: Option<Browser>,
    ops: Option<FileOps>,
    watcher: Option<Watcher>,
    status: HWND,
    font: HFONT,
    synced_dir: String,
    drop_target: Option<IDropTarget>,
    editing: bool,
    last: String,
    trigger: Trigger,
    /// `None`: follow the system.
    dark: Option<bool>,
}

fn key_down(vk: u16) -> bool {
    // SAFETY: reads the keyboard state of this thread.
    unsafe { GetKeyState(vk as i32) < 0 }
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Logs next to the executable (`s10-popmenu.log`), appended to by the main
/// process and by every helper.
fn init_log() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = y_core::log::init(&exe.with_extension("log"));
    }
}

fn describe(paths: &[String]) -> String {
    match paths {
        [] => "background".to_string(),
        [one] => format!(
            "{}{}",
            if std::path::Path::new(one).is_dir() {
                "dir"
            } else {
                "file"
            },
            std::path::Path::new(one)
                .extension()
                .map_or(String::new(), |e| format!(":{}", e.to_string_lossy()))
        ),
        many => format!("{}items", many.len()),
    }
}

/// The folder's own drop target (S4).
fn folder_drop_target(dir: &str) -> Option<IDropTarget> {
    let path = wide(dir);
    // SAFETY: a NUL-terminated path.
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None::<&IBindCtx>).ok()?;
        item.BindToHandler(None::<&IBindCtx>, &BHID_SFUIObject).ok()
    }
}

/// Starts a drag of `paths` (S4).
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

// ---- the helper, seen from the explorer ---------------------------------

/// What the helper needs to build the shell menu.
struct SpawnArgs {
    parent: isize,
    at: POINT,
    extended: bool,
    dir: String,
    paths: Vec<String>,
}

/// The helper process of one menu session: started, ready, shown or killed.
struct Session {
    opened: Instant,
    args: SpawnArgs,
    child: Option<Child>,
    started_at: Option<Duration>,
    ready_at: Option<Duration>,
    helper_hwnd: isize,
    helper_build: Option<Duration>,
}

impl Session {
    fn new(args: SpawnArgs) -> Self {
        Self {
            opened: Instant::now(),
            args,
            child: None,
            started_at: None,
            ready_at: None,
            helper_hwnd: 0,
            helper_build: None,
        }
    }

    fn start(&mut self) {
        if self.child.is_some() {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut command = Command::new(exe);
        command
            .arg("--host")
            .arg(self.args.parent.to_string())
            .arg(self.args.at.x.to_string())
            .arg(self.args.at.y.to_string())
            .arg(u8::from(self.args.extended).to_string())
            .arg(&self.args.dir)
            .args(&self.args.paths);
        if let Ok(child) = command.spawn() {
            // SAFETY: lets the helper take the foreground for its menu.
            let _ = unsafe { AllowSetForegroundWindow(child.id()) };
            self.started_at = Some(self.opened.elapsed());
            self.child = Some(child);
        }
    }

    /// `true` if `msg` was the helper's ready message.
    fn on_message(&mut self, msg: &MSG) -> bool {
        if msg.message != WM_HELPER_READY {
            return false;
        }
        self.ready_at = Some(self.opened.elapsed());
        self.helper_build = Some(Duration::from_micros(msg.wParam.0 as u64));
        self.helper_hwnd = msg.lParam.0;
        true
    }

    /// Pumps messages until the helper is ready (or `timeout`).
    fn wait_ready(&mut self, timeout: Duration) {
        let end = Instant::now() + timeout;
        while self.helper_hwnd == 0 && Instant::now() < end {
            let mut msg = MSG::default();
            // SAFETY: the thread's own message loop.
            unsafe {
                if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if !self.on_message(&msg) {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
        }
    }

    /// Tells a ready helper to show its menu; `false` if it never got ready.
    fn show(&mut self, at: POINT) -> bool {
        if self.helper_hwnd == 0 {
            return false;
        }
        // The right given when the helper started was cancelled by the user's
        // own click: give it again now, or the helper's menu gets no focus (and
        // so does not close on a click elsewhere).
        if let Some(child) = &self.child {
            // SAFETY: lets the helper take the foreground for its menu.
            let _ = unsafe { AllowSetForegroundWindow(child.id()) };
        }
        // SAFETY: a plain post to the helper's window.
        let posted = unsafe {
            PostMessageW(
                Some(HWND(self.helper_hwnd as _)),
                WM_HELPER_SHOW,
                WPARAM(at.x as isize as usize),
                LPARAM(at.y as isize),
            )
        };
        posted.is_ok()
    }

    fn kill(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The internal menu's [`Controller`]: starts the helper when the trigger
/// says so and listens for its ready message.
struct Watching<'a> {
    trigger: Trigger,
    session: &'a mut Session,
    hovering_more: bool,
}

impl Controller for Watching<'_> {
    fn opened(&mut self) {
        if self.trigger == Trigger::Immediate {
            self.session.start();
        }
    }

    fn tick(&mut self, since_open: Duration) {
        if self.trigger == Trigger::Delay && since_open >= Duration::from_millis(150) {
            self.session.start();
        }
    }

    fn hover(&mut self, id: Option<u32>) {
        self.hovering_more = id == Some(ID_MORE);
        if self.trigger == Trigger::Hover && self.hovering_more {
            self.session.start();
        }
    }

    fn message(&mut self, msg: &MSG) -> bool {
        self.session.on_message(msg)
    }
}

fn button(id: u32, glyph: char, tip: &'static str, enabled: bool) -> Button {
    Button {
        id,
        glyph,
        tip,
        enabled,
    }
}

fn entry(id: u32, glyph: char, label: &str, hint: &str, chevron: bool) -> Item {
    Item::Entry(Entry {
        id,
        label: label.into(),
        hint: hint.into(),
        glyph: Some(glyph),
        enabled: true,
        chevron,
    })
}

/// The internal menu: what the explorer itself offers, icon row first.
fn menu_items(selection: usize, is_dir: bool) -> Vec<Item> {
    let paste = clipfiles::has_files();
    if selection == 0 {
        return vec![
            Item::Icons(vec![button(ID_PASTE, '\u{E77F}', "Paste", paste)]),
            Item::Separator,
            entry(
                ID_NEW_FOLDER,
                '\u{E8F4}',
                "New folder",
                "Ctrl+Shift+N",
                false,
            ),
            entry(ID_REFRESH, '\u{E72C}', "Refresh", "F5", false),
            entry(ID_COPY_PATH, '\u{E8C8}', "Copy folder path", "", false),
            Item::Separator,
            entry(ID_MORE, '\u{E712}', "More options…", "", true),
        ];
    }
    vec![
        Item::Icons(vec![
            button(ID_CUT, '\u{E8C6}', "Cut", true),
            button(ID_COPY, '\u{E8C8}', "Copy", true),
            button(ID_PASTE, '\u{E77F}', "Paste", paste),
            button(ID_RENAME, '\u{E8AC}', "Rename", selection == 1),
            button(ID_DELETE, '\u{E74D}', "Delete", true),
        ]),
        Item::Separator,
        entry(
            ID_OPEN,
            '\u{E8E5}',
            if is_dir { "Open folder" } else { "Open" },
            "Enter",
            false,
        ),
        entry(
            ID_COPY_PATH,
            '\u{E8C8}',
            "Copy as path",
            "Ctrl+Shift+C",
            false,
        ),
        entry(
            ID_DELETE_PERMANENT,
            '\u{E74D}',
            "Delete permanently",
            "Shift+Del",
            false,
        ),
        Item::Separator,
        entry(ID_MORE, '\u{E712}', "More options…", "", true),
    ]
}

impl App {
    fn set_status(&self) {
        let Some(browser) = &self.browser else { return };
        let text = wide(&format!(
            "[helper: {} · menu theme: {}]  {}{}",
            self.trigger.name(),
            match self.dark {
                None => "system",
                Some(true) => "dark",
                Some(false) => "light",
            },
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

    /// What a key or a menu entry asks for.
    fn action(&mut self, hwnd: HWND, id: u32) {
        let Some(browser) = &mut self.browser else {
            return;
        };
        let selected = browser.selected_paths();
        match id {
            ID_COPY | ID_CUT => {
                let cut = id == ID_CUT;
                if !selected.is_empty() && clipfiles::put(hwnd, &selected, cut) {
                    self.last = format!(
                        "{} item(s) on the clipboard to {}",
                        selected.len(),
                        if cut { "move" } else { "copy" }
                    );
                }
            }
            ID_COPY_PATH => {
                let text = if selected.is_empty() {
                    browser.dir.clone()
                } else {
                    selected.join("\r\n")
                };
                y_core::clipboard::set_text(hwnd, &text);
                self.last = "path copied as text".into();
            }
            ID_PASTE => {
                let Some((items, cut)) = clipfiles::get() else {
                    self.last = "nothing to paste".into();
                    return;
                };
                let dest = browser.dir.clone();
                if cut {
                    clipfiles::clear(hwnd);
                    self.submit(Job::Move { items, dest });
                } else {
                    self.submit(Job::Copy { items, dest });
                }
            }
            ID_DELETE | ID_DELETE_PERMANENT if !selected.is_empty() => {
                self.submit(if id == ID_DELETE_PERMANENT {
                    Job::Delete(selected)
                } else {
                    Job::Recycle(selected)
                });
            }
            ID_RENAME => {
                if let Some(row) = browser.focused_row() {
                    // SAFETY: focus our own list so the label editor can open.
                    let _ = unsafe { SetFocus(Some(browser.list.hwnd)) };
                    browser.list.send(LVM_EDITLABELW, row, 0);
                }
            }
            ID_NEW_FOLDER => {
                let dir = browser.dir.clone();
                let name = unused_name(&dir, "New folder");
                browser.select_when_listed(&name, true);
                self.submit(Job::NewFolder { dir, name });
            }
            ID_REFRESH => browser.refresh(),
            ID_OPEN => {
                if let Some(path) = selected.first() {
                    if std::path::Path::new(path).is_dir() {
                        browser.navigate(path);
                    } else {
                        y_core::shell::open(std::path::Path::new(path));
                    }
                }
            }
            _ => {}
        }
        self.sync_dir();
    }

    /// The keys of the spike; `true` if one was ours.
    fn on_key(&mut self, hwnd: HWND, vk: u16) -> bool {
        let ctrl = key_down(VK_CONTROL.0);
        let shift = key_down(VK_SHIFT.0);
        let id = match (vk, ctrl, shift) {
            (0x43, true, false) => ID_COPY,
            (0x58, true, false) => ID_CUT,
            (0x43, true, true) => ID_COPY_PATH,
            (0x56, true, false) => ID_PASTE,
            (0x4E, true, true) => ID_NEW_FOLDER,
            (vk, false, false) if vk == VK_DELETE.0 => ID_DELETE,
            (vk, false, true) if vk == VK_DELETE.0 => ID_DELETE_PERMANENT,
            (vk, false, false) if vk == VK_F2.0 => ID_RENAME,
            (vk, false, false) if vk == VK_F3.0 => {
                self.trigger = self.trigger.next();
                self.last = format!("helper trigger: {}", self.trigger.name());
                self.set_status();
                return true;
            }
            (vk, false, false) if vk == VK_F4.0 => {
                self.dark = match self.dark {
                    None => Some(true),
                    Some(true) => Some(false),
                    Some(false) => None,
                };
                self.last = format!(
                    "menu theme: {} (only the menu changes: right-click to see it)",
                    match self.dark {
                        None => "system",
                        Some(true) => "dark",
                        Some(false) => "light",
                    }
                );
                self.set_status();
                return true;
            }
            _ => return false,
        };
        self.action(hwnd, id);
        self.set_status();
        true
    }

    /// Right-click: the internal menu with the helper behind it; Shift: the
    /// shell menu at once.
    fn on_context_menu(&mut self, hwnd: HWND, lparam: LPARAM) {
        let Some(browser) = &self.browser else { return };
        let mut at = POINT {
            x: (lparam.0 & 0xFFFF) as i16 as i32,
            y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
        };
        if lparam.0 == -1 {
            // SAFETY: a valid out pointer.
            let _ = unsafe { GetCursorPos(&mut at) };
        }
        let paths = browser.selected_paths();
        let dir = browser.dir.clone();
        let is_dir = paths.len() == 1 && std::path::Path::new(&paths[0]).is_dir();
        let target = describe(&paths);
        let shift = key_down(VK_SHIFT.0);
        let trigger = self.trigger;
        let dark = self.dark.unwrap_or_else(y_core::theme::is_dark);
        let mut session = Session::new(SpawnArgs {
            parent: hwnd.0 as isize,
            at,
            extended: shift,
            dir,
            paths: paths.clone(),
        });

        if shift {
            session.start();
            session.wait_ready(Duration::from_secs(5));
            let waited = session.opened.elapsed();
            let shown = session.show(at);
            y_core::log::line(format!(
                "menu    mode=shell-direct target={target} wait_ms={:.1} helper_build_ms={:.1} shown={shown}",
                ms(waited),
                session.helper_build.map_or(-1.0, ms),
            ));
            self.last = format!("shell menu after {:.0} ms", ms(waited));
            return; // the helper owns itself now; it exits after its menu
        }

        let items = menu_items(paths.len(), is_dir);
        let mut watching = Watching {
            trigger,
            session: &mut session,
            hovering_more: false,
        };
        let outcome = popmenu::track(hwnd, &items, at, dark, &mut watching);
        let open_for = session.opened.elapsed();
        let (first_paint, close, origin) = match outcome {
            Ok(outcome) => (outcome.first_paint, outcome.close, outcome.origin),
            Err(error) => {
                self.last = format!("menu failed: {}", error.message());
                session.kill();
                return;
            }
        };

        let mut result = String::new();
        let mut waited = None;
        let mut wasted = false;
        match close {
            Close::Chose(ID_MORE) => {
                result.push_str("more");
                session.start(); // no-op if already started
                let before = Instant::now();
                session.wait_ready(Duration::from_secs(5));
                waited = Some(before.elapsed());
                // The shell menu takes the internal menu's place, as in Explorer.
                if !session.show(origin) {
                    session.kill();
                    self.last = "the shell menu could not be prepared".into();
                }
                // else: the helper shows its menu, runs the command and exits
            }
            Close::Chose(id) => {
                result = format!("id:{id}");
                wasted = session.child.is_some();
                session.kill();
                self.action(hwnd, id);
            }
            Close::Dismissed(reason) => {
                result = format!("dismissed:{reason}");
                wasted = session.child.is_some();
                session.kill();
            }
        }
        y_core::log::line(format!(
            "menu    trigger={} target={target} first_paint_ms={:.1} open_ms={:.1} helper_start_ms={} ready_ms={} helper_build_ms={} wait_after_more_ms={} result={result} helper_wasted={wasted}",
            trigger.name(),
            first_paint.map_or(-1.0, ms),
            ms(open_for),
            session
                .started_at
                .map_or("-".into(), |d| format!("{:.1}", ms(d))),
            session
                .ready_at
                .map_or("-".into(), |d| format!("{:.1}", ms(d))),
            session
                .helper_build
                .map_or("-".into(), |d| format!("{:.1}", ms(d))),
            waited.map_or("-".into(), |d| format!("{:.1}", ms(d))),
        ));
        self.last = format!(
            "menu: first paint {} ms, {result}{}",
            first_paint.map_or("?".into(), |d| format!("{:.0}", ms(d))),
            waited.map_or(String::new(), |d| format!(
                ", waited {:.0} ms for the shell menu",
                ms(d)
            )),
        );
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
                return Some(LRESULT(0));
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
        if let Some(result) = shellmenu::forward(msg, wparam, lparam) {
            return Some(result);
        }
        match msg {
            WM_CREATE => {
                // SAFETY: our own window.
                let dpi = unsafe { GetDpiForWindow(hwnd) };
                let browser = match Browser::new(hwnd, LIST_ID, dpi, false, Method::HandleInfo) {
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
                self.last =
                    "right-click: menu · Shift+right-click: shell menu · F3 trigger · F4 theme"
                        .into();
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
            WM_CONTEXTMENU => {
                self.on_context_menu(hwnd, lparam);
                self.set_status();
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
                // SAFETY: our own window.
                unsafe { SetTimer(Some(hwnd), TIMER_REFRESH, 250, None) };
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == TIMER_REFRESH => {
                if self.editing {
                    return Some(LRESULT(0));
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
                    // SAFETY: our own list window.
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

// ---- the helper itself ---------------------------------------------------

/// The helper's window: builds the shell menu as soon as it exists, tells the
/// explorer, then waits to be told where to show it (or to be killed).
struct Host {
    args: SpawnArgs,
    prepared: Option<Prepared>,
    /// When a command was chosen: from then on the helper only waits for it
    /// to finish.
    invoked_at: Option<Instant>,
}

const TIMER_LINGER: usize = 2;

/// Whether this process has a visible window on any thread: a dialog the
/// chosen command opened (Properties, a progress window...).
fn has_visible_windows() -> bool {
    use std::sync::atomic::{AtomicBool, Ordering};
    use windows::Win32::System::Threading::GetCurrentProcessId;
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
    };
    use windows::core::BOOL;
    static FOUND: AtomicBool = AtomicBool::new(false);
    unsafe extern "system" fn visit(hwnd: HWND, _: LPARAM) -> BOOL {
        let mut pid = 0u32;
        // SAFETY: plain queries on a window handle EnumWindows gave us.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == GetCurrentProcessId() && IsWindowVisible(hwnd).as_bool() {
                FOUND.store(true, Ordering::Relaxed);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    FOUND.store(false, Ordering::Relaxed);
    // SAFETY: the callback above only touches its static.
    let _ = unsafe { EnumWindows(Some(visit), LPARAM(0)) };
    FOUND.load(Ordering::Relaxed)
}

impl WindowHandler for Host {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        if let Some(result) = shellmenu::forward(msg, wparam, lparam) {
            return Some(result);
        }
        match msg {
            WM_HELPER_PREPARE => {
                match shellmenu::prepare(hwnd, &self.args.dir, &self.args.paths, self.args.extended)
                {
                    Ok(prepared) => {
                        let build = prepared.build;
                        y_core::log::line(format!(
                            "host    prepared build_ms={:.1} entries={}",
                            ms(build),
                            prepared.items
                        ));
                        self.prepared = Some(prepared);
                        // SAFETY: a plain post to the explorer's window.
                        let _ = unsafe {
                            PostMessageW(
                                Some(HWND(self.args.parent as _)),
                                WM_HELPER_READY,
                                WPARAM(build.as_micros() as usize),
                                LPARAM(hwnd.0 as isize),
                            )
                        };
                    }
                    Err(error) => {
                        y_core::log::line(format!("host    failed: {}", error.message()));
                        window::quit(1);
                    }
                }
                Some(LRESULT(0))
            }
            WM_HELPER_SHOW => {
                if let Some(prepared) = self.prepared.take() {
                    let at = POINT {
                        x: wparam.0 as isize as i32,
                        y: lparam.0 as i32,
                    };
                    // SAFETY: lets our menu come to the front.
                    let _ = unsafe { SetForegroundWindow(hwnd) };
                    let shown = prepared.track(hwnd, at);
                    match shown {
                        Ok(shown) => {
                            y_core::log::line(format!(
                                "host    shown chosen={}",
                                shown.chosen.as_deref().unwrap_or("-")
                            ));
                            if shown.chosen.is_some() {
                                // Most verbs finish on shell threads (Properties
                                // opens its dialog from one): stay until their
                                // windows are gone.
                                self.invoked_at = Some(Instant::now());
                                // SAFETY: our own window.
                                unsafe { SetTimer(Some(hwnd), TIMER_LINGER, 500, None) };
                                return Some(LRESULT(0));
                            }
                        }
                        Err(error) => {
                            y_core::log::line(format!("host    show failed: {}", error.message()))
                        }
                    }
                }
                window::quit(0);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == TIMER_LINGER => {
                // Done once the command had time to start and shows no window.
                let waited = self.invoked_at.map_or(Duration::ZERO, |t| t.elapsed());
                if waited >= Duration::from_millis(1500) && !has_visible_windows() {
                    y_core::log::line(format!("host    done after {:.0} ms", ms(waited)));
                    window::quit(0);
                }
                Some(LRESULT(0))
            }
            WM_TIMER => {
                // The explorer is gone: nobody will ask for the menu (unless a
                // command is already running).
                // SAFETY: a plain query.
                if self.invoked_at.is_none()
                    && !unsafe { IsWindow(Some(HWND(self.args.parent as _))) }.as_bool()
                {
                    window::quit(0);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// `--host <parent hwnd> <x> <y> <extended> <folder> [paths...]`.
fn host(args: &[String]) -> Result<()> {
    let [parent, x, y, extended, dir, paths @ ..] = args else {
        return Ok(());
    };
    // SAFETY: once, on this thread, before any window.
    unsafe { OleInitialize(None)? };
    let spec = WindowSpec::new("YpoLite.YPlore.S10Host", "s10-host")
        .with_style(WS_POPUP, WS_EX_TOOLWINDOW)
        .with_bounds((0, 0), (0, 0));
    let host = Host {
        args: SpawnArgs {
            parent: parent.parse().unwrap_or(0),
            at: POINT {
                x: x.parse().unwrap_or(0),
                y: y.parse().unwrap_or(0),
            },
            extended: extended == "1",
            dir: dir.clone(),
            paths: paths.to_vec(),
        },
        prepared: None,
        invoked_at: None,
    };
    let hwnd = window::create(&spec, Box::new(host))?;
    // SAFETY: our own window.
    unsafe {
        SetTimer(Some(hwnd), 1, 1000, None);
        let _ = PostMessageW(Some(hwnd), WM_HELPER_PREPARE, WPARAM(0), LPARAM(0));
    }
    let result = window::run_message_loop();
    // A Cut or Copy from the shell menu put a lazy data object on the clipboard
    // that only this process can serve: hand the data over before exiting.
    // SAFETY: balances OleInitialize.
    unsafe {
        let _ = windows::Win32::System::Ole::OleFlushClipboard();
        OleUninitialize();
    }
    result
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    init_log();
    let is_host = args.first().map(String::as_str) == Some("--host");
    y_core::log::line(if is_host {
        "--- helper started"
    } else {
        "=== s10-popmenu started"
    });
    if is_host {
        return host(&args[1..]);
    }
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
        trigger: Trigger::Hover,
        dark: None,
    };
    let spec = WindowSpec::new("YpoLite.YPlore.S10", "s10-popmenu")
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
