//! Spike S5: the shell's context menu on demand, in-process or in a helper
//! process. The S1 list; right-click shows the real shell menu of the
//! selection (or of the folder, on the empty part), and the status line gives
//! what it cost. See `docs/spikes.md`.
//!
//! ```text
//! s5-shellmenu [folder]
//! s5-shellmenu --host <parent hwnd> <x> <y> <extended 0|1> <folder> [paths...]   (internal)
//! ```
//!
//! Right-click: the menu. Shift+right-click: with the extended verbs. F3:
//! switches between building the menu in this process and in a short-lived
//! helper (this same exe with `--host`). F8: `CoFreeUnusedLibraries` and trim
//! the working set, to see what the menu's DLLs leave behind.

#![windows_subsystem = "windows"]

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HFONT};
use windows::Win32::System::Com::CoFreeUnusedLibraries;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::UI::Controls::{
    LVN_KEYDOWN, NMHDR, NMLVKEYDOWN, SB_SETTEXTW, SBARS_SIZEGRIP, STATUSCLASSNAMEW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_F3, VK_F8, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, CW_USEDEFAULT, CreateWindowExW, GetCursorPos, GetWindowRect,
    KillTimer, MoveWindow, PostMessageW, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW,
    SetTimer, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CONTEXTMENU,
    WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_NOTIFY, WM_SETFOCUS, WM_SETFONT, WM_SIZE, WM_TIMER,
    WS_CHILD, WS_EX_TOOLWINDOW, WS_OVERLAPPEDWINDOW, WS_POPUP, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::browser::{Browser, WM_LISTED};
use y_plore::listing::Method;
use y_plore::metrics::{memory, module_count, trim};
use y_plore::shellmenu;
use y_plore::ui::{message_font, wide};

const LIST_ID: i32 = 100;
const TIMER: usize = 1;
/// Posted by the helper to the main window once its menu is filled; `WPARAM`
/// is the bind + query time in microseconds.
const WM_MENU_SHOWN: u32 = WM_APP + 4;

struct App {
    start: String,
    browser: Option<Browser>,
    status: HWND,
    font: HFONT,
    out_of_process: bool,
    clicked: Option<std::time::Instant>,
    last: String,
}

fn shift_down() -> bool {
    // SAFETY: reads the keyboard state of this thread.
    unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 }
}

impl App {
    fn set_status(&self) {
        let Some(browser) = &self.browser else { return };
        let text = wide(&format!(
            "[{}] {}   ·   {}",
            if self.out_of_process {
                "helper process"
            } else {
                "in-process"
            },
            self.last,
            memory().summary()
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
        let _ = browser;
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

    fn on_context_menu(&mut self, hwnd: HWND, lparam: LPARAM) {
        let Some(browser) = &self.browser else { return };
        let mut at = POINT {
            x: (lparam.0 & 0xFFFF) as i16 as i32,
            y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
        };
        if lparam.0 == -1 {
            // From the keyboard: next to the pointer, good enough for a spike.
            // SAFETY: a valid out pointer.
            let _ = unsafe { GetCursorPos(&mut at) };
        }
        let paths = browser.selected_paths();
        let dir = browser.dir.clone();
        let extended = shift_down();

        if self.out_of_process {
            self.clicked = Some(std::time::Instant::now());
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            let mut command = std::process::Command::new(exe);
            command
                .arg("--host")
                .arg((hwnd.0 as isize).to_string())
                .arg(at.x.to_string())
                .arg(at.y.to_string())
                .arg(u8::from(extended).to_string())
                .arg(&dir)
                .args(&paths);
            match command.spawn() {
                Ok(child) => {
                    // SAFETY: lets the helper take the foreground for its menu.
                    let _ = unsafe { AllowSetForegroundWindow(child.id()) };
                    self.last = "helper started…".into();
                }
                Err(error) => self.last = format!("cannot start the helper: {error}"),
            }
            return;
        }

        let before = (memory(), module_count());
        let clicked = std::time::Instant::now();
        let result = shellmenu::show(hwnd, &dir, &paths, at, extended, |_| {});
        let after = (memory(), module_count());
        if let Ok(shown) = &result {
            y_core::log::line(format!(
                "inproc  target={} build_ms={:.1} total_ms={:.1} entries={} chosen={} dlls={}->{} private_ws={}->{} ws={}->{}",
                describe(&paths, extended),
                shown.build.as_secs_f64() * 1000.0,
                clicked.elapsed().as_secs_f64() * 1000.0,
                shown.items,
                shown.chosen.as_deref().unwrap_or("-"),
                before.1,
                after.1,
                before.0.private_working_set,
                after.0.private_working_set,
                before.0.working_set,
                after.0.working_set,
            ));
        }
        self.last = match result {
            Ok(shown) => format!(
                "menu of {} item(s): bind+query {:.0} ms, {} entries, chose {} · total {:.0} ms · DLLs {} → {} · private WS {} → {}",
                paths.len(),
                shown.build.as_secs_f64() * 1000.0,
                shown.items,
                shown.chosen.as_deref().unwrap_or("nothing"),
                clicked.elapsed().as_secs_f64() * 1000.0,
                before.1,
                after.1,
                y_plore::metrics::mb(before.0.private_working_set),
                y_plore::metrics::mb(after.0.private_working_set),
            ),
            Err(error) => format!("menu failed: {}", error.message()),
        };
    }

    fn on_notify(&mut self, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.hwndFrom != self.browser.as_ref()?.list.hwnd {
            return None;
        }
        if header.code == LVN_KEYDOWN {
            // SAFETY: the structure that goes with this code.
            let vk = unsafe { &*(lparam.0 as *const NMLVKEYDOWN) }.wVKey;
            if vk == VK_F3.0 {
                self.out_of_process = !self.out_of_process;
                self.set_status();
                return Some(LRESULT(0));
            }
            if vk == VK_F8.0 {
                let before = (memory(), module_count());
                // SAFETY: plain COM housekeeping on the thread that initialised it.
                unsafe { CoFreeUnusedLibraries() };
                trim();
                let after = (memory(), module_count());
                y_core::log::line(format!(
                    "free    dlls={}->{} private_ws={}->{} ws={}->{}",
                    before.1,
                    after.1,
                    before.0.private_working_set,
                    after.0.private_working_set,
                    before.0.working_set,
                    after.0.working_set,
                ));
                self.last = format!(
                    "freed unused libraries + trim: DLLs {} → {} · private WS {} → {}",
                    before.1,
                    after.1,
                    y_plore::metrics::mb(before.0.private_working_set),
                    y_plore::metrics::mb(after.0.private_working_set),
                );
                self.set_status();
                return Some(LRESULT(0));
            }
        }
        let result = self.browser.as_mut()?.on_notify(lparam);
        if result.is_some() {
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
                self.set_font(dpi);
                let start = self.start.clone();
                if let Some(browser) = &mut self.browser {
                    browser.navigate(&start);
                }
                self.last =
                    "right-click · Shift+right-click extended · F3 mode · F8 free libraries".into();
                // SAFETY: our own window.
                unsafe { SetTimer(Some(hwnd), TIMER, 1000, None) };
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
            WM_MENU_SHOWN => {
                let since = self
                    .clicked
                    .map_or(0.0, |t| t.elapsed().as_secs_f64() * 1000.0);
                let m = memory();
                y_core::log::line(format!(
                    "helper  click_to_ready_ms={since:.1} helper_build_ms={:.1} main_dlls={} main_private_ws={} main_ws={}",
                    wparam.0 as f64 / 1000.0,
                    module_count(),
                    m.private_working_set,
                    m.working_set,
                ));
                self.last = format!(
                    "helper: menu ready {since:.0} ms after the click (bind+query in the helper {:.0} ms)",
                    wparam.0 as f64 / 1000.0
                );
                self.set_status();
                Some(LRESULT(0))
            }
            WM_NOTIFY => self.on_notify(lparam),
            WM_LISTED => {
                if let Some(browser) = &mut self.browser {
                    browser.on_listed(wparam, lparam);
                }
                self.set_status();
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
                // SAFETY: our own window and timer.
                let _ = unsafe { KillTimer(Some(hwnd), TIMER) };
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// The helper's window: invisible, only there to own the menu and pass its
/// owner-draw messages on.
struct Host;

impl WindowHandler for Host {
    fn handle_message(
        &mut self,
        _hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        shellmenu::forward(msg, wparam, lparam)
    }
}

/// `--host <parent hwnd> <x> <y> <extended> <folder> [paths...]`: build, show
/// and run one menu, then exit (taking the menu's DLLs with the process).
fn host(args: &[String]) -> Result<()> {
    let [parent, x, y, extended, dir, paths @ ..] = args else {
        return Ok(());
    };
    let parent = HWND(parent.parse::<isize>().unwrap_or(0) as _);
    let at = POINT {
        x: x.parse().unwrap_or(0),
        y: y.parse().unwrap_or(0),
    };
    // SAFETY: once, on this thread, before any window.
    unsafe { OleInitialize(None)? };
    let spec = WindowSpec::new("YpoLite.YPlore.S5Host", "s5-host")
        .with_style(WS_POPUP, WS_EX_TOOLWINDOW)
        .with_bounds((0, 0), (0, 0));
    let hwnd = window::create(&spec, Box::new(Host))?;
    let result = shellmenu::show(hwnd, dir, paths, at, extended == "1", |build| {
        // SAFETY: a plain post to the parent's window.
        let _ = unsafe {
            PostMessageW(
                Some(parent),
                WM_MENU_SHOWN,
                WPARAM(build.as_micros() as usize),
                LPARAM(0),
            )
        };
    });
    let m = memory();
    match &result {
        Ok(shown) => y_core::log::line(format!(
            "host    target={} build_ms={:.1} entries={} chosen={} dlls={} private_ws={} ws={}",
            describe(paths, extended == "1"),
            shown.build.as_secs_f64() * 1000.0,
            shown.items,
            shown.chosen.as_deref().unwrap_or("-"),
            module_count(),
            m.private_working_set,
            m.working_set,
        )),
        Err(error) => y_core::log::line(format!("host    failed: {}", error.message())),
    }
    // SAFETY: balances OleInitialize.
    unsafe { OleUninitialize() };
    result.map(|_| ())
}

/// `3 files (.txt…)`, `folder`/`background`: enough to tell the cases apart in the log.
fn describe(paths: &[String], extended: bool) -> String {
    let what = match paths {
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
    };
    if extended {
        format!("{what}+shift")
    } else {
        what
    }
}

/// Logs next to the executable (`s5-shellmenu.log`), appended to by the main
/// process and by every helper.
fn init_log() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = y_core::log::init(&exe.with_extension("log"));
    }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    init_log();
    y_core::log::line(if args.first().map(String::as_str) == Some("--host") {
        "--- helper started"
    } else {
        "=== s5-shellmenu started"
    });
    if args.first().map(String::as_str) == Some("--host") {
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
    // The menu's verbs (copy, cut, send to...) use OLE.
    // SAFETY: once, on the UI thread, before any window.
    unsafe { OleInitialize(None)? };
    let app = App {
        start,
        browser: None,
        status: HWND::default(),
        font: HFONT::default(),
        out_of_process: false,
        clicked: None,
        last: String::new(),
    };
    let spec = WindowSpec::new("YpoLite.YPlore.S5", "s5-shellmenu")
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
