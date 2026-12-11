//! Low-level mouse and keyboard hooks (`WH_MOUSE_LL`, `WH_KEYBOARD_LL`):
//! what every one of them needs, once.
//!
//! [`Hook`] installs a hook procedure and removes it on drop. In the
//! procedure, [`MouseEvent::of`] and [`KeyEvent::of`] read what Windows
//! passes (nothing, unless `code` says there is something), and [`pass_on`]
//! hands the event to the next hook. The procedure itself, and the state it
//! works on, stay the application's: a plain `unsafe extern "system" fn` and
//! a `thread_local!`, never a lock.
//!
//! # The 300 ms rule
//!
//! Windows drops a low-level hook that takes longer than
//! `LowLevelHooksTimeout` (300 ms by default) to answer. The procedure runs
//! on the thread that installed the hook, so it must not allocate, take a
//! lock, or call into another process: record, post a message to a window of
//! the application, and return. The types here are `Copy` and read nothing
//! more than the event's own fields, so they cost nothing.

use windows::Win32::Foundation::{LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, HHOOK, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL,
};
use windows::core::Result;

/// A hook procedure, as Windows calls it: `code`, then the message in
/// `wParam` and a pointer to the event in `lParam`. Return [`pass_on`]'s
/// result, or `LRESULT(1)` to swallow the event.
pub type Procedure = unsafe extern "system" fn(i32, WPARAM, LPARAM) -> LRESULT;

/// An installed hook; removed when dropped.
pub struct Hook(HHOOK);

impl Hook {
    /// Installs `procedure` as a low-level mouse hook of this thread.
    ///
    /// # Errors
    ///
    /// The Windows error when the hook cannot be installed.
    pub fn mouse(procedure: Procedure) -> Result<Self> {
        Self::install(WH_MOUSE_LL, procedure)
    }

    /// Installs `procedure` as a low-level keyboard hook of this thread.
    ///
    /// # Errors
    ///
    /// The Windows error when the hook cannot be installed.
    pub fn keyboard(procedure: Procedure) -> Result<Self> {
        Self::install(WH_KEYBOARD_LL, procedure)
    }

    fn install(
        kind: windows::Win32::UI::WindowsAndMessaging::WINDOWS_HOOK_ID,
        procedure: Procedure,
    ) -> Result<Self> {
        // SAFETY: no pointer. For a low-level hook the procedure stays in this
        // process, and the module handle only keeps it loaded.
        let instance = unsafe { GetModuleHandleW(None)? };
        // SAFETY: `procedure` is a valid hook procedure, and is not called
        // after the hook is removed (on drop).
        let hook = unsafe { SetWindowsHookExW(kind, Some(procedure), Some(instance.into()), 0)? };
        Ok(Self(hook))
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        // Nothing to do when it fails: the hook is gone or was never working.
        // SAFETY: `self.0` is the handle `SetWindowsHookExW` returned.
        let _ = unsafe { UnhookWindowsHookEx(self.0) };
    }
}

/// Hands the event to the next hook, and so lets it through. What a hook
/// procedure returns for an event it does not swallow.
pub fn pass_on(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the arguments are the ones the hook procedure was called with.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// A mouse event of a low-level hook: the fields of `MSLLHOOKSTRUCT`.
#[derive(Debug, Clone, Copy)]
pub struct MouseEvent {
    /// Where the pointer is, in screen coordinates.
    pub point: POINT,
    /// `mouseData`: the wheel delta or the X button, in the high word (see
    /// [`MouseEvent::high_word`]).
    pub data: u32,
    /// `flags`; [`MouseEvent::injected`] reads its one bit.
    pub flags: u32,
    /// The time of the event, in milliseconds.
    pub time: u32,
    /// `dwExtraInfo`: what a program that sent the event with `SendInput` put
    /// there, to recognise its own.
    pub extra: usize,
}

impl MouseEvent {
    /// The event a mouse hook procedure was called with, or `None` when
    /// `code` says there is none (a procedure then only passes the call on).
    pub fn of(code: i32, lparam: LPARAM) -> Option<Self> {
        if code != HC_ACTION as i32 {
            return None;
        }
        // SAFETY: for `HC_ACTION` a low-level mouse hook's `lParam` points to a
        // valid `MSLLHOOKSTRUCT` for the duration of the call.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        Some(Self {
            point: info.pt,
            data: info.mouseData,
            flags: info.flags,
            time: info.time,
            extra: info.dwExtraInfo,
        })
    }

    /// The high word of `data`, signed: the delta of a wheel (positive away
    /// from the user, or to the right for a tilt), or which X button.
    pub fn high_word(&self) -> i16 {
        (self.data >> 16) as i16
    }

    /// Whether another program sent the event (`LLMHF_INJECTED`).
    pub fn injected(&self) -> bool {
        self.flags & 1 != 0
    }
}

/// A keyboard event of a low-level hook: the fields of `KBDLLHOOKSTRUCT`.
#[derive(Debug, Clone, Copy)]
pub struct KeyEvent {
    /// The virtual-key code (`vkCode`): the side-specific one for a modifier
    /// (`VK_LMENU`, not `VK_MENU`).
    pub vk: u32,
    /// `flags`; [`KeyEvent::injected`] reads its one bit.
    pub flags: u32,
    /// The time of the event, in milliseconds.
    pub time: u32,
    /// `dwExtraInfo`, as for [`MouseEvent::extra`].
    pub extra: usize,
}

impl KeyEvent {
    /// The event a keyboard hook procedure was called with, or `None` when
    /// `code` says there is none.
    pub fn of(code: i32, lparam: LPARAM) -> Option<Self> {
        if code != HC_ACTION as i32 {
            return None;
        }
        // SAFETY: for `HC_ACTION` a low-level keyboard hook's `lParam` points to
        // a valid `KBDLLHOOKSTRUCT` for the duration of the call.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        Some(Self {
            vk: info.vkCode,
            flags: info.flags.0,
            time: info.time,
            extra: info.dwExtraInfo,
        })
    }

    /// Whether another program sent the key (`LLKHF_INJECTED`).
    pub fn injected(&self) -> bool {
        self.flags & 0x10 != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_is_not_an_action_has_no_event() {
        // A negative code means "pass it on, do not look": `lParam` is not read.
        assert!(MouseEvent::of(-1, LPARAM(0)).is_none());
        assert!(KeyEvent::of(-1, LPARAM(0)).is_none());
    }

    #[test]
    fn a_mouse_event_is_read_from_the_system_structure() {
        let info = MSLLHOOKSTRUCT {
            pt: POINT { x: 10, y: -20 },
            mouseData: (-120i16 as u16 as u32) << 16,
            flags: 1,
            time: 7,
            dwExtraInfo: 42,
        };
        let event = MouseEvent::of(HC_ACTION as i32, LPARAM(&info as *const _ as isize))
            .expect("an action");
        assert_eq!((event.point.x, event.point.y), (10, -20));
        assert_eq!(event.high_word(), -120);
        assert!(event.injected());
        assert_eq!((event.time, event.extra), (7, 42));
    }

    #[test]
    fn a_key_event_is_read_from_the_system_structure() {
        use windows::Win32::UI::WindowsAndMessaging::KBDLLHOOKSTRUCT_FLAGS;
        let info = KBDLLHOOKSTRUCT {
            vkCode: 0xA4,
            scanCode: 0,
            flags: KBDLLHOOKSTRUCT_FLAGS(0x10),
            time: 9,
            dwExtraInfo: 0,
        };
        let event =
            KeyEvent::of(HC_ACTION as i32, LPARAM(&info as *const _ as isize)).expect("an action");
        assert_eq!(event.vk, 0xA4);
        assert!(event.injected());
    }
}
