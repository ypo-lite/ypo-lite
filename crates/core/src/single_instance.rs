//! One process per user, and a way for the second one to say hello.
//!
//! A named mutex is the usual Win32 answer: creating it always succeeds, but
//! `ERROR_ALREADY_EXISTS` tells the newcomer that somebody got there first.
//! The guard must live as long as the process — the kernel destroys the mutex
//! when the last handle closes, so dropping it early lets a second instance
//! through.

use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, SYNCHRONIZATION_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowExW, FindWindowW, GetPropW, GetWindowThreadProcessId,
    HWND_BROADCAST, IsIconic, PostMessageW, SMTO_ABORTIFHUNG, SW_RESTORE, SendMessageTimeoutW,
    SetForegroundWindow, ShowWindow, WM_COPYDATA,
};
use windows::core::{Error, HSTRING, PCWSTR, PWSTR, Result};

/// Holds the named mutex for as long as this process is the running instance.
pub struct SingleInstance {
    handle: HANDLE,
}

impl SingleInstance {
    /// Claims `name` for this process.
    ///
    /// Returns `Ok(None)` when another instance already holds it. The name is
    /// prefixed with `Local\`, which scopes it to the logon session: two users
    /// on the same machine each get their own instance, which is what a
    /// per-user tray application wants. (`Global\` would be one per machine
    /// and needs a matching ACL to work across sessions.)
    pub fn acquire(name: &str) -> Result<Option<Self>> {
        let name = HSTRING::from(format!("Local\\{name}"));
        let handle = unsafe { CreateMutexW(None, true, PCWSTR(name.as_ptr()))? };

        // CreateMutexW succeeds either way; only the last error distinguishes
        // "created" from "opened an existing one".
        if Error::from_thread().code() == ERROR_ALREADY_EXISTS.to_hresult() {
            let _ = unsafe { CloseHandle(handle) };
            return Ok(None);
        }

        Ok(Some(Self { handle }))
    }
}

/// Whether some process currently holds the single-instance mutex `name` —
/// i.e. whether that application is running in this logon session. For a
/// *different* program asking about it (a settings app checking for the
/// tray app it configures); never claims the mutex itself.
///
/// Opening rather than creating, so asking can't accidentally become the
/// instance. `SYNCHRONIZE` is the least access `OpenMutexW` accepts.
pub fn is_running(name: &str) -> bool {
    let name = HSTRING::from(format!("Local\\{name}"));
    match unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(name.as_ptr())) } {
        Ok(handle) => {
            let _ = unsafe { CloseHandle(handle) };
            true
        }
        Err(_) => false,
    }
}

/// Brings the running instance's window titled `title` to the front,
/// restoring it if minimized — for an application with a visible window
/// whose second launch should hand over to the first rather than open
/// another. (A tray app has nothing to bring forward and uses
/// [`notify_running_instance`] instead.) Returns whether such a window was
/// found.
///
/// By title rather than class: a framework-created window (WinUI) has the
/// framework's class name, shared by every app built on it. Windows may
/// refuse the foreground switch if this process wasn't started by the
/// user's last input; the window then flashes in the taskbar instead.
pub fn bring_to_front(title: &str) -> bool {
    let title = HSTRING::from(title);
    let Ok(hwnd) = (unsafe { FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) }) else {
        return false;
    };
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
    true
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

/// Tells the instance already running that the user started the application
/// again — the moment to pop the UI up, not to exit silently.
///
/// Broadcast rather than addressed: finding the other window would mean
/// enumerating top-level windows, and the running instance is the only one
/// that has registered `message`. Registered messages (`0xC000..=0xFFFF`, see
/// `RegisterWindowMessageW`) are the only ones safe to broadcast; every other
/// window sees an id it does not know and ignores it.
pub fn notify_running_instance(message: u32) {
    let _ = unsafe { PostMessageW(Some(HWND_BROADCAST), message, WPARAM(0), LPARAM(0)) };
}

/// [`notify_running_instance`] with the message's two parameters, for a request
/// that carries a little data. Plain integers only: a pointer would mean
/// nothing in the other process.
pub fn notify_running_instance_with(message: u32, wparam: usize, lparam: isize) {
    let _ = unsafe {
        PostMessageW(
            Some(HWND_BROADCAST),
            message,
            WPARAM(wparam),
            LPARAM(lparam),
        )
    };
}

/// Registers (and on later calls, looks up) a broadcast message id by name.
///
/// Both instances call this with the same name and get the same id back.
pub fn broadcast_message(name: &str) -> u32 {
    let name = HSTRING::from(name);
    unsafe {
        windows::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(PCWSTR(name.as_ptr()))
    }
}

/// The registered message that asks the programs whose window class is
/// `class` to read their settings again. Same id in every process.
pub fn reload_message(class: &str) -> u32 {
    broadcast_message(&format!("{class}.Reload"))
}

/// Sends [`reload_message`] if `running` (the program says how it knows);
/// returns `running`: whether there was one to ask, not whether it reloaded.
pub fn request_reload(class: &str, running: bool) -> bool {
    if running {
        notify_running_instance(reload_message(class));
    }
    running
}

/// Whether a top-level window of class `class` exists in this session, of any
/// program: for a settings app asking about an application that may have
/// several windows and no one mutex.
pub fn window_exists(class: &str) -> bool {
    let class = HSTRING::from(class);
    // SAFETY: a plain search among the top-level windows.
    unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) }.is_ok()
}

/// A window of class `class` of a running copy of this same executable (a
/// portable copy and an installed one, or a debug and a release build, stay
/// apart).
pub fn window_of_this_program(class: &str) -> Option<HWND> {
    let ours = std::env::current_exe().ok()?.display().to_string();
    let me = std::process::id();
    let class = HSTRING::from(class);
    let mut after: Option<HWND> = None;
    loop {
        // SAFETY: a plain search among the top-level windows.
        let hwnd =
            unsafe { FindWindowExW(None, after, PCWSTR(class.as_ptr()), PCWSTR::null()) }.ok()?;
        let pid = process_of(hwnd);
        if pid != me && image_of(pid).is_some_and(|image| image.eq_ignore_ascii_case(&ours)) {
            return Some(hwnd);
        }
        after = Some(hwnd);
    }
}

/// Brings to the front the window of class `class` that [`crate::window::mark`]
/// marked `mark`. Whether there is one.
pub fn show_marked_window(class: &str, mark: &str) -> bool {
    let class = HSTRING::from(class);
    let mark = HSTRING::from(mark);
    let mut after: Option<HWND> = None;
    loop {
        // SAFETY: a plain search among the top-level windows.
        let found = unsafe { FindWindowExW(None, after, PCWSTR(class.as_ptr()), PCWSTR::null()) };
        let Ok(hwnd) = found else {
            return false;
        };
        // SAFETY: a plain query; the name is NUL-terminated.
        if !unsafe { GetPropW(hwnd, PCWSTR(mark.as_ptr())) }.is_invalid() {
            // SAFETY: we were just started by the user, so may give the front.
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
            return true;
        }
        after = Some(hwnd);
    }
}

fn process_of(hwnd: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: a plain query.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    pid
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

/// Hands `data` to the window `target` of another process as `WM_COPYDATA`
/// marked `magic`: whether it took it (answered other than 0) in `timeout_ms`.
/// Its process is allowed to bring a window to the front.
pub fn send_data(target: HWND, magic: usize, data: &[u8], timeout_ms: u32) -> bool {
    // We are the foreground process (the user just started us).
    // SAFETY: a plain call.
    let _ = unsafe { AllowSetForegroundWindow(process_of(target)) };
    let carried = COPYDATASTRUCT {
        dwData: magic,
        cbData: data.len() as u32,
        lpData: data.as_ptr() as _,
    };
    let mut accepted = 0usize;
    // SAFETY: `carried` and `data` outlive the call.
    let sent = unsafe {
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&carried as *const COPYDATASTRUCT as isize),
            SMTO_ABORTIFHUNG,
            timeout_ms,
            Some(&mut accepted),
        )
    };
    sent.0 != 0 && accepted != 0
}

/// The bytes of a `WM_COPYDATA` marked `magic`, `None` for another's.
///
/// # Safety
/// `lparam` is the `lParam` of a `WM_COPYDATA` being handled.
pub unsafe fn received_data(lparam: LPARAM, magic: usize) -> Option<Vec<u8>> {
    // SAFETY: with WM_COPYDATA, lParam is a COPYDATASTRUCT valid for the
    // duration of the call.
    let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
    if data.dwData != magic {
        return None;
    }
    if data.lpData.is_null() || data.cbData == 0 {
        return Some(Vec::new());
    }
    // SAFETY: as above, cbData bytes at lpData.
    let bytes =
        unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
    Some(bytes.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_running_follows_whoever_holds_the_mutex() {
        // Unique per run, so a parallel test run can't hold it already.
        let name = format!("YpoLite.Test.IsRunning.{}", std::process::id());
        assert!(!is_running(&name));

        let guard = SingleInstance::acquire(&name)
            .expect("creates")
            .expect("first holder");
        assert!(is_running(&name));

        drop(guard);
        assert!(!is_running(&name));
    }
}
