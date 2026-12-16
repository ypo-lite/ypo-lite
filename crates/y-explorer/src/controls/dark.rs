//! The undocumented half of dark mode for Win32 controls: three `uxtheme.dll`
//! exports that have no name, only an ordinal, used by Notepad++, the
//! `win32-darkmode` sample and others since Windows 10 1903:
//!
//! | Ordinal | Function | Effect |
//! | --- | --- | --- |
//! | 104 | `RefreshImmersiveColorPolicyState()` | re-reads the system setting |
//! | 133 | `AllowDarkModeForWindow(HWND, BOOL)` | lets a control pick its dark theme |
//! | 135 | `SetPreferredAppMode(mode)` | popup menus (and scrollbars of some controls) follow it |
//! | 136 | `FlushMenuThemes()` | applies the new mode to menus |
//!
//! Nothing guarantees these stay put in a future Windows build (spike S3
//! found them in place and the themed controls acceptable). Every pointer is
//! optional and checked, so on a build without them the window simply stays
//! light: [`UxDark::available`] says which it is.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{BOOL, PCSTR, w};

/// `SetPreferredAppMode` values.
#[derive(Clone, Copy)]
#[repr(i32)]
pub enum AppMode {
    /// Follow the system setting.
    AllowDark = 1,
    ForceDark = 2,
    ForceLight = 3,
}

type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
type AllowDarkModeForWindow = unsafe extern "system" fn(HWND, BOOL) -> BOOL;
type Void = unsafe extern "system" fn();

pub struct UxDark {
    set_mode: Option<SetPreferredAppMode>,
    allow_window: Option<AllowDarkModeForWindow>,
    flush_menus: Option<Void>,
    refresh_policy: Option<Void>,
}

impl UxDark {
    pub fn load() -> Self {
        // SAFETY: loading a system DLL by name from System32 only; it stays
        // loaded for the process (it is already, for visual styles).
        let module =
            unsafe { LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) };
        let Ok(module) = module else {
            return Self {
                set_mode: None,
                allow_window: None,
                flush_menus: None,
                refresh_policy: None,
            };
        };
        // An ordinal is passed as a "name" whose pointer value is the number.
        // SAFETY: each pointer is transmuted to the signature that ordinal
        // is known to have; a missing export gives None.
        unsafe {
            let ordinal = |n: usize| GetProcAddress(module, PCSTR(n as *const u8));
            Self {
                set_mode: ordinal(135).map(|f| std::mem::transmute::<_, SetPreferredAppMode>(f)),
                allow_window: ordinal(133)
                    .map(|f| std::mem::transmute::<_, AllowDarkModeForWindow>(f)),
                flush_menus: ordinal(136).map(|f| std::mem::transmute::<_, Void>(f)),
                refresh_policy: ordinal(104).map(|f| std::mem::transmute::<_, Void>(f)),
            }
        }
    }

    pub fn available(&self) -> bool {
        self.set_mode.is_some() && self.allow_window.is_some()
    }

    pub fn set_app_mode(&self, mode: AppMode) {
        // SAFETY: the ordinals' known signatures (see the module doc).
        unsafe {
            if let Some(set_mode) = self.set_mode {
                set_mode(mode as i32);
            }
            if let Some(refresh) = self.refresh_policy {
                refresh();
            }
            if let Some(flush) = self.flush_menus {
                flush();
            }
        }
    }

    pub fn allow_for_window(&self, hwnd: HWND, dark: bool) {
        if let Some(allow) = self.allow_window {
            // SAFETY: the ordinal's known signature, on our own window.
            let _ = unsafe { allow(hwnd, dark.into()) };
        }
    }
}
