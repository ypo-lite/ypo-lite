//! Spike S15 (`docs/design/display-modes.md`): can the common list control do
//! the new layouts, **grouping** included? See `docs/spikes.md` for what to
//! look at.
//!
//! ```text
//! s15-views [folder]          a real folder, read only
//! s15-views --rows 100000     made-up rows
//! ```
//!
//! Nothing is written: a rename opens the box, and the name typed is thrown
//! away. Every command is in the menu; its keys hold `Ctrl`.

mod caption;
#[cfg(test)]
mod check;
mod commands;
mod content;
mod groups;
mod images;
mod list;
mod notify;
mod options;
mod owner_groups;
mod probe;
mod rows;
mod state;
mod visible;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Controls::{
    LVN_BEGINLABELEDITW, LVN_ENDLABELEDITW, LVN_GETDISPINFOW, LVN_GETINFOTIPW, LVN_ITEMCHANGED,
    LVN_KEYDOWN, LVN_ODCACHEHINT, LVN_ODFINDITEMW, LVN_ODSTATECHANGED, NM_CUSTOMDRAW, NMHDR,
    NMLVDISPINFOW, NMLVKEYDOWN, SB_SETTEXTW, STATUSCLASSNAMEW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, SetFocus, VK_CONTROL, VK_F2};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, GetClientRect, GetWindowRect, MoveWindow, PostMessageW,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_APP, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_NOTIFY, WM_SETFOCUS, WM_SETFONT,
    WM_SIZE, WS_CHILD, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::ui::wide;

use crate::options::Options;
use crate::rows::Row;
use crate::state::{SPIKE, Spike, send, with};

/// A command from a key: `wParam` is the virtual key. Posted, so that it runs
/// once the control is done with the key.
const WM_KEY: u32 = WM_APP + 1;
/// A rename has started on item `wParam`.
const WM_EDITING: u32 = WM_APP + 2;

fn show_status() {
    if let Some((status, text)) = with(|s| (s.status, wide(&s.describe()))) {
        send(status, SB_SETTEXTW, 0, text.as_ptr() as isize);
    }
}

/// The list fills the window above the status bar.
fn layout_window(window: HWND) {
    let Some((list, status)) = with(|s| (s.list, s.status)) else {
        return;
    };
    let mut client = RECT::default();
    let mut bar = RECT::default();
    // SAFETY: our own windows.
    unsafe {
        let _ = GetClientRect(window, &mut client);
        send(status, WM_SIZE, 0, 0);
        let _ = GetWindowRect(status, &mut bar);
        if !list.is_invalid() {
            let height = client.bottom - (bar.bottom - bar.top);
            let _ = MoveWindow(list, 0, 0, client.right, height, true);
        }
    }
}

/// All the rest is in [`SPIKE`].
struct App {
    start: Option<(Vec<Row>, Options)>,
}

fn create_children(window: HWND, rows: Vec<Row>, options: Options) -> Result<()> {
    // SAFETY: our own window.
    let dpi = unsafe { GetDpiForWindow(window) };
    // SAFETY: plain child creation.
    let status = unsafe {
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
    commands::make_menu(window)?;
    let spike = Spike::new(window, status, dpi, rows, options);
    send(status, WM_SETFONT, spike.font.0 as usize, 1);
    SPIKE.set(Some(spike));
    list::rebuild();
    show_status();
    Ok(())
}

/// `WM_NOTIFY` from the list.
fn on_notify(window: HWND, lparam: LPARAM) -> Option<LRESULT> {
    // SAFETY: WM_NOTIFY carries an NMHDR.
    let header = unsafe { &*(lparam.0 as *const NMHDR) };
    if with(|s| s.list) != Some(header.hwndFrom) {
        return None;
    }
    let post = |message: u32, value: usize| {
        // SAFETY: our own window.
        let _ = unsafe { PostMessageW(Some(window), message, WPARAM(value), LPARAM(0)) };
    };
    match header.code {
        LVN_GETDISPINFOW => {
            with(|s| s.on_dispinfo(lparam));
            Some(LRESULT(0))
        }
        NM_CUSTOMDRAW => Some(content::on_custom_draw(lparam)),
        LVN_ODFINDITEMW => with(|s| s.on_find(lparam)),
        LVN_ODCACHEHINT => {
            with(|s| s.on_cache_hint(lparam));
            Some(LRESULT(0))
        }
        LVN_GETINFOTIPW => {
            with(|s| s.on_info_tip(lparam));
            Some(LRESULT(0))
        }
        LVN_BEGINLABELEDITW => {
            // SAFETY: this code carries an NMLVDISPINFOW.
            let at = unsafe { (*(lparam.0 as *const NMLVDISPINFOW)).item.iItem } as usize;
            if list::is_heading(at) {
                // A heading is not renamed.
                return Some(LRESULT(1));
            }
            post(WM_EDITING, at);
            Some(LRESULT(0))
        }
        // Whatever was typed is thrown away.
        LVN_ENDLABELEDITW => Some(LRESULT(0)),
        LVN_ITEMCHANGED | LVN_ODSTATECHANGED => None,
        LVN_KEYDOWN => {
            // SAFETY: this code carries an NMLVKEYDOWN.
            let key = unsafe { (*(lparam.0 as *const NMLVKEYDOWN)).wVKey };
            // SAFETY: only reads the keyboard's state.
            let control = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
            if control || key == VK_F2.0 {
                post(WM_KEY, usize::from(key));
            }
            Some(LRESULT(0))
        }
        _ => None,
    }
}

fn on_key(window: HWND, key: u16) {
    if key == VK_F2.0 {
        use windows::Win32::UI::Controls::{LVM_EDITLABELW, LVM_GETNEXTITEM, LVNI_FOCUSED};
        let Some(list) = with(|s| s.list) else { return };
        let focused = send(list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize);
        if focused >= 0 {
            send(list, LVM_EDITLABELW, focused as usize, 0);
        }
    } else if let Some(command) = commands::of_key(key) {
        commands::run(window, command);
        focus_list();
    }
}

fn focus_list() {
    if let Some(list) = with(|s| s.list) {
        // SAFETY: our own child.
        let _ = unsafe { SetFocus(Some(list)) };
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
                let (rows, options) = self.start.take()?;
                if create_children(window, rows, options).is_err() {
                    return Some(LRESULT(-1));
                }
                Some(LRESULT(0))
            }
            WM_SIZE => {
                layout_window(window);
                list::fit_columns();
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                focus_list();
                Some(LRESULT(0))
            }
            WM_NOTIFY => on_notify(window, lparam),
            WM_COMMAND => {
                let command = commands::of_id(wparam.0 & 0xFFFF)?;
                commands::run(window, command);
                focus_list();
                Some(LRESULT(0))
            }
            WM_KEY => {
                on_key(window, wparam.0 as u16);
                Some(LRESULT(0))
            }
            WM_EDITING => {
                content::place_edit_box(wparam.0);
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
fn make_window(class: &str, rows: Vec<Row>, options: Options) -> Result<HWND> {
    // SAFETY: once, on the thread that asks the shell for icons.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let spec = WindowSpec::new(
        class,
        "s15-views — commands in the menu (Ctrl+1…5 layouts, Ctrl+I report)",
    )
    .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
    .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (1200, 850));
    let app = App {
        start: Some((rows, options)),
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
            Ok(rows::made_up(count, state::now()))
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
    let window = make_window("YpoLite.YPlore.S15", rows, Options::default())?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(window, SW_SHOW) };
    window::run_message_loop()
}
