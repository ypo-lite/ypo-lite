//! The edit box of an in-place rename: it hands its keys to the main window
//! (which knows the folder's names) and shows the error tip, the balloon
//! Explorer shows when a name is refused.

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Controls::{EDITBALLOONTIP, EM_SHOWBALLOONTIP, TTI_ERROR};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowTextLengthW, GetWindowTextW, SendMessageW, WM_CHAR, WM_KEYDOWN,
};
use windows::core::PCWSTR;
use y_plore::controls::text::wide;

pub use y_plore::msgs::WM_RENAME_KEY;

/// Puts our subclass on the edit box `edit`; its keys go to `main`.
pub fn install(edit: HWND, main: HWND) {
    // SAFETY: the edit box is a live child; the procedure outlives it.
    let _ = unsafe { SetWindowSubclass(edit, Some(subclass), 2, main.0 as usize) };
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    main: usize,
) -> LRESULT {
    let is_char = msg == WM_CHAR;
    if is_char || (msg == WM_KEYDOWN && wparam.0 == usize::from(VK_RETURN.0)) {
        // SAFETY: sent to our own top-level window, same thread.
        let swallowed = unsafe {
            SendMessageW(
                HWND(main as _),
                WM_RENAME_KEY,
                Some(wparam),
                Some(LPARAM(isize::from(is_char))),
            )
        };
        if swallowed.0 != 0 {
            return LRESULT(0);
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// What is typed in the edit box.
pub fn text(edit: HWND) -> String {
    // SAFETY: reading the text of a live control into a buffer of the size it announced.
    unsafe {
        let length = GetWindowTextLengthW(edit).max(0) as usize;
        let mut buffer = vec![0u16; length + 1];
        let copied = GetWindowTextW(edit, &mut buffer).max(0) as usize;
        String::from_utf16_lossy(&buffer[..copied])
    }
}

/// The error tip under the edit box.
pub fn show_tip(edit: HWND, title: &str, message: &str) {
    let title = wide(title);
    let message = wide(message);
    let tip = EDITBALLOONTIP {
        cbStruct: size_of::<EDITBALLOONTIP>() as u32,
        pszTitle: PCWSTR(title.as_ptr()),
        pszText: PCWSTR(message.as_ptr()),
        ttiIcon: TTI_ERROR,
    };
    // SAFETY: the structure and both texts live through the call (the
    // control copies them).
    unsafe {
        SendMessageW(
            edit,
            EM_SHOWBALLOONTIP,
            None,
            Some(LPARAM(&tip as *const _ as isize)),
        );
    }
}
