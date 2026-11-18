//! Spike S1, window part: one folder in a virtual list view with system
//! image list icons, read in the background, and the memory it costs shown
//! live in the status bar. See `docs/spikes.md`.
//!
//! ```text
//! s1-list [folder] [--per-file] [--find]
//! ```
//!
//! `--per-file`: real icons for `.exe`, `.lnk`, `.ico`... (reads each file).
//! `--find`: start with `FindFirstFileExW` instead of the handle method.
//! Keys in the list: see `y_plore::browser`.

#![windows_subsystem = "windows"]

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HFONT};
use windows::Win32::UI::Controls::{SB_SETTEXTW, SBARS_SIZEGRIP, STATUSCLASSNAMEW};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, GetWindowRect, KillTimer, MoveWindow, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOZORDER, SendMessageW, SetTimer, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_NOTIFY, WM_SETFOCUS, WM_SETFONT, WM_SIZE, WM_TIMER,
    WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::browser::{Browser, WM_LISTED};
use y_plore::listing::Method;
use y_plore::ui::{message_font, wide};

const LIST_ID: i32 = 100;
const TIMER: usize = 1;

struct App {
    start: String,
    per_file: bool,
    method: Method,
    browser: Option<Browser>,
    status: HWND,
    font: HFONT,
}

impl App {
    fn set_status(&self) {
        let Some(browser) = &self.browser else { return };
        let text = wide(&format!(
            "{}   ·   Backspace up · F5 re-read · F6 sort · F7 method · F9 trim",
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
                let browser = match Browser::new(hwnd, LIST_ID, dpi, self.per_file, self.method) {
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
            WM_NOTIFY => {
                let result = self.browser.as_mut()?.on_notify(lparam);
                if result.is_some() {
                    self.set_status();
                }
                result
            }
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
    let app = App {
        start,
        per_file: args.iter().any(|a| a == "--per-file"),
        method: if args.iter().any(|a| a == "--find") {
            Method::FindFirstFile
        } else {
            Method::HandleInfo
        },
        browser: None,
        status: HWND::default(),
        font: HFONT::default(),
    };
    let spec = WindowSpec::new("YpoLite.YPlore.S1", "s1-list")
        .with_style(WS_OVERLAPPEDWINDOW, WINDOW_EX_STYLE(0))
        .with_bounds(
            (CW_USEDEFAULT, CW_USEDEFAULT),
            (CW_USEDEFAULT, CW_USEDEFAULT),
        );
    let hwnd = window::create(&spec, Box::new(app))?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    window::run_message_loop()
}
