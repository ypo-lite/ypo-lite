//! One process (phase 4, slice 3, D8): a second `y-plore [folder]` finds a
//! running y-plore of the same executable (a window of our class, whose
//! process runs the same file: a portable copy and an installed one, or a
//! debug and a release build, stay apart), hands it the folder as
//! `WM_COPYDATA` and exits. The running process opens it where
//! `<instance open>` says ([`where_to`]); the window that gets it comes to
//! the front.
//!
//! `--stats`, `--config` and `--legacy-list` keep a process of their own: the
//! first measures its own process, the second asks for another configuration,
//! the third for the list view of before the list of our own. If the
//! running process does not answer (hung, or of a higher integrity level,
//! which blocks the message), the second start runs on its own.

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowExW, GetWindowThreadProcessId, SMTO_ABORTIFHUNG,
    SendMessageTimeoutW, WM_COPYDATA,
};
use windows::core::{PCWSTR, PWSTR};
use y_plore::settings::InstanceOpen;
use y_plore::ui::wide;

use crate::ui::toplevel::CLASS;

/// `COPYDATASTRUCT::dwData` of a folder handed over ("YPLO"); the data is
/// the folder in UTF-8, empty for none.
const OPEN_MAGIC: usize = 0x5950_4C4F;
/// How long the second start waits for the running process.
const SEND_TIMEOUT_MS: u32 = 3000;

/// Where a folder handed over opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    /// A new tab of the most recently active window.
    NewTab,
    /// A new window (beside the most recently active one).
    NewWindow,
}

/// Where a second start's folder opens, by `<instance open>` and the
/// windows open; a start without a folder opens a window, as Ctrl+N.
pub fn where_to(open: InstanceOpen, windows: usize, folder_given: bool) -> Where {
    match (folder_given, open) {
        (false, _) | (true, InstanceOpen::Window) => Where::NewWindow,
        (true, InstanceOpen::Tab) => Where::NewTab,
        (true, InstanceOpen::Auto) if windows <= 1 => Where::NewTab,
        (true, InstanceOpen::Auto) => Where::NewWindow,
    }
}

/// Whether this start keeps a process of its own whatever runs already.
pub fn own_process() -> bool {
    std::env::args().skip(1).any(|a| {
        ["--stats", "--config", "--legacy-list"]
            .iter()
            .any(|own| a.eq_ignore_ascii_case(own))
    })
}

/// The file a process runs, `None` if it cannot be asked.
fn image_of(pid: u32) -> Option<String> {
    // SAFETY: a handle opened, queried and closed here.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let queried = QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(process);
        queried.ok()?;
        Some(String::from_utf16_lossy(&buffer[..length as usize]))
    }
}

/// A window of a running y-plore of this executable, and its process.
fn running() -> Option<(HWND, u32)> {
    let ours = std::env::current_exe().ok()?.display().to_string();
    let me = std::process::id();
    let class = wide(CLASS);
    let mut after: Option<HWND> = None;
    loop {
        // SAFETY: a plain search among the top-level windows.
        let hwnd =
            unsafe { FindWindowExW(None, after, PCWSTR(class.as_ptr()), PCWSTR::null()) }.ok()?;
        let mut pid = 0;
        // SAFETY: a plain query.
        unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
        if pid != me && image_of(pid).is_some_and(|image| image.eq_ignore_ascii_case(&ours)) {
            return Some((hwnd, pid));
        }
        after = Some(hwnd);
    }
}

/// Hands `folder` (or none) to a running y-plore: whether it took it (this
/// process then has nothing left to do).
pub fn hand_over(folder: Option<&str>) -> bool {
    let Some((target, pid)) = running() else {
        return false;
    };
    // We are the foreground process (the user just started us): the running
    // one may bring its window to the front.
    // SAFETY: a plain call.
    let _ = unsafe { AllowSetForegroundWindow(pid) };
    let text = folder.unwrap_or("");
    let data = COPYDATASTRUCT {
        dwData: OPEN_MAGIC,
        cbData: text.len() as u32,
        lpData: text.as_ptr() as _,
    };
    let mut accepted = 0usize;
    // SAFETY: `data` and `text` outlive the call.
    let sent = unsafe {
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&data as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            SEND_TIMEOUT_MS,
            Some(&mut accepted),
        )
    };
    sent.0 != 0 && accepted != 0
}

/// The folder handed over by a second start, if this `WM_COPYDATA` is one:
/// `Some(None)` for a start without a folder.
///
/// # Safety
/// `lparam` is the `lParam` of a `WM_COPYDATA` being handled.
pub unsafe fn received(lparam: LPARAM) -> Option<Option<String>> {
    // SAFETY: with WM_COPYDATA, lParam is a COPYDATASTRUCT valid for the
    // duration of the call.
    let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
    if data.dwData != OPEN_MAGIC {
        return None;
    }
    if data.lpData.is_null() || data.cbData == 0 {
        return Some(None);
    }
    // SAFETY: as above, cbData bytes at lpData.
    let bytes =
        unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
    Some(std::str::from_utf8(bytes).ok().map(str::to_string))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_opens_a_tab_in_a_lone_window_and_a_window_beside_several() {
        assert_eq!(where_to(InstanceOpen::Auto, 1, true), Where::NewTab);
        assert_eq!(where_to(InstanceOpen::Auto, 3, true), Where::NewWindow);
        assert_eq!(where_to(InstanceOpen::Tab, 3, true), Where::NewTab);
        assert_eq!(where_to(InstanceOpen::Window, 1, true), Where::NewWindow);
    }

    #[test]
    fn a_start_without_a_folder_opens_a_window() {
        for open in [InstanceOpen::Auto, InstanceOpen::Tab, InstanceOpen::Window] {
            assert_eq!(where_to(open, 1, false), Where::NewWindow);
        }
    }

    #[test]
    fn a_folder_survives_the_trip_through_copydata() {
        let text = r"C:\Dev\R&D é";
        let data = COPYDATASTRUCT {
            dwData: OPEN_MAGIC,
            cbData: text.len() as u32,
            lpData: text.as_ptr() as _,
        };
        let lparam = LPARAM(&data as *const COPYDATASTRUCT as isize);
        // SAFETY: a COPYDATASTRUCT of ours, alive for the call.
        assert_eq!(unsafe { received(lparam) }, Some(Some(text.to_string())));
        let empty = COPYDATASTRUCT {
            dwData: OPEN_MAGIC,
            cbData: 0,
            lpData: std::ptr::null_mut(),
        };
        let lparam = LPARAM(&empty as *const COPYDATASTRUCT as isize);
        // SAFETY: as above.
        assert_eq!(unsafe { received(lparam) }, Some(None));
        let other = COPYDATASTRUCT {
            dwData: 1,
            cbData: 0,
            lpData: std::ptr::null_mut(),
        };
        let lparam = LPARAM(&other as *const COPYDATASTRUCT as isize);
        // SAFETY: as above.
        assert_eq!(
            unsafe { received(lparam) },
            None,
            "not ours: carried tabs, say"
        );
    }
}
