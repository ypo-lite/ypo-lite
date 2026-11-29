//! Spike S18 (`docs/design/display-modes.md`): a file list **of our own**,
//! aimed at "The reference: Explorer's screens": details, content, grid and
//! list, with groups, from one layout code (`place.rs`). See `docs/spikes.md`.
//!
//! ```text
//! s18-owngrid [folder]          a real folder, read only
//! s18-owngrid --rows 100000     made-up rows
//! ```
//!
//! Nothing is written: a rename opens the box, and the name typed is thrown
//! away.

#[path = "../s15-views/caption.rs"]
mod caption;
mod check;
mod control;

#[path = "../s15-views/groups.rs"]
mod groups;
#[allow(dead_code)] // The badges are not tried here.
#[path = "../s15-views/images.rs"]
mod images;
mod lines;
mod look;
mod menu;
mod order;
mod place;
mod report;
#[allow(dead_code)]
#[path = "../s15-views/rows.rs"]
mod rows;
mod select;
mod settings;
mod state_send;
mod when;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Controls::{SB_SETTEXTW, STATUSCLASSNAMEW};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, GetWindowRect, MoveWindow, SW_SHOW, SWP_NOACTIVATE,
    SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_COMMAND, WM_CREATE,
    WM_DESTROY, WM_DPICHANGED, WM_SETFOCUS, WM_SIZE, WS_CHILD, WS_CLIPCHILDREN,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::ui::wide;

use crate::rows::Row;
use crate::settings::Settings;
use crate::state_send::send;

/// The window around the list: the menu and the status bar.
struct App {
    rows: Option<Vec<Row>>,
    list: HWND,
    status: HWND,
}

impl App {
    fn create(&mut self, window: HWND) -> Result<()> {
        // SAFETY: plain child creation.
        self.status = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                STATUSCLASSNAMEW,
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(window),
                None,
                None,
                None,
            )
        }?;
        menu::make(window)?;
        let rows = self.rows.take().unwrap_or_default();
        let settings = Settings::default();
        caption::set_dark(window, settings.dark);
        self.list = control::create(window, rows, settings)?;
        self.show_status();
        Ok(())
    }

    fn layout(&self, window: HWND) {
        let (width, height) = window::client_size(window);
        let mut bar = RECT::default();
        send(self.status, WM_SIZE, 0, 0);
        // SAFETY: our own windows.
        unsafe {
            let _ = GetWindowRect(self.status, &mut bar);
            if !self.list.is_invalid() {
                let height = height - (bar.bottom - bar.top);
                let _ = MoveWindow(self.list, 0, 0, width, height, true);
            }
        }
    }

    fn show_status(&self) {
        if let Some(text) = control::with(|l| wide(&l.describe())) {
            send(self.status, SB_SETTEXTW, 0, text.as_ptr() as isize);
        }
    }

    fn focus_list(&self) {
        // SAFETY: our own child.
        let _ = unsafe { SetFocus(Some(self.list)) };
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        window: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_CREATE => {
                if self.create(window).is_err() {
                    return Some(LRESULT(-1));
                }
                self.layout(window);
                Some(LRESULT(0))
            }
            WM_SIZE => {
                self.layout(window);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                self.focus_list();
                Some(LRESULT(0))
            }
            control::WM_CHANGED => {
                self.show_status();
                Some(LRESULT(0))
            }
            // A command may run a modal loop (the report): not from inside
            // this call.
            WM_COMMAND | control::WM_COMMAND_KEY => {
                let command = if msg == WM_COMMAND {
                    menu::of_id(wparam.0 & 0xFFFF)
                } else {
                    menu::of_key(wparam.0 as u16)
                }?;
                let list = self.list;
                window::defer(move || {
                    menu::run(window, command);
                    if command != menu::Command::Rename {
                        // SAFETY: our own child.
                        let _ = unsafe { SetFocus(Some(list)) };
                    }
                });
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                // SAFETY: the suggested rectangle Windows sends with this message.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
                // SAFETY: our own window.
                let _ = unsafe {
                    SetWindowPos(
                        window,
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
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// The window, not yet shown.
fn make_window(class: &str, rows: Vec<Row>) -> Result<HWND> {
    // SAFETY: once, on the thread that asks the shell for icons.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let spec = WindowSpec::new(class, "s18-owngrid — Ctrl+1…4 layouts, Ctrl+I report")
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
        .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (880, 900));
    let app = App {
        rows: Some(rows),
        list: HWND::default(),
        status: HWND::default(),
    };
    window::create(&spec, Box::new(app))
}

/// The rows the command line asks for.
fn rows_asked() -> std::result::Result<Vec<Row>, String> {
    let mut arguments = std::env::args().skip(1);
    match arguments.next() {
        Some(flag) if flag == "--rows" => {
            let count: usize = arguments
                .next()
                .and_then(|text| text.parse().ok())
                .ok_or("--rows needs a number")?;
            Ok(rows::made_up(count, when::now()))
        }
        folder => {
            let folder = folder.unwrap_or_else(|| ".".to_string());
            rows::of_folder(&folder).map_err(|error| format!("{folder}: {error}"))
        }
    }
}

fn main() -> Result<()> {
    let rows = match rows_asked() {
        Ok(rows) => rows,
        Err(problem) => {
            eprintln!("{problem}");
            std::process::exit(1);
        }
    };
    let window = make_window("YpoLite.YPlore.S18", rows)?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(window, SW_SHOW) };
    window::run_message_loop()
}
