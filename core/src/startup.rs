//! Run at logon, through the per-user `Run` key.
//!
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` is the right place for
//! a tray tool: it needs no elevation, it is per-user, and the Startup tab of
//! Task Manager lists it so the user can turn it off where they expect to.
//! (A scheduled task or a service would be neither.)

use windows::Win32::Foundation::{E_FAIL, ERROR_FILE_NOT_FOUND};
use windows::Win32::System::Registry::{
    KEY_READ, KEY_WRITE, REG_SZ, RegDeleteValueW, RegQueryValueExW, RegSetValueExW,
};
use windows::core::{Error, HSTRING, PCWSTR, Result, w};

use crate::registry::open_user_key;

const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

/// Whether `name` is registered to start at logon.
pub fn is_enabled(name: &str) -> bool {
    let Ok(key) = open_user_key(RUN_KEY, KEY_READ) else {
        return false;
    };
    let name = HSTRING::from(name);

    let mut size = 0u32;
    let status = unsafe {
        RegQueryValueExW(
            *key,
            PCWSTR(name.as_ptr()),
            None,
            None,
            None,
            Some(&mut size),
        )
    };

    status.is_ok()
}

/// Registers this executable to start at logon under `name`.
///
/// The path is quoted: without quotes Windows splits `C:\Program Files\...`
/// at the space and starts `C:\Program.exe`.
pub fn enable(name: &str) -> Result<()> {
    let exe = std::env::current_exe()
        .map_err(|error| Error::new(E_FAIL, format!("cannot locate the executable: {error}")))?;
    let command = HSTRING::from(format!("\"{}\"", exe.display()));
    let name = HSTRING::from(name);

    let key = open_user_key(RUN_KEY, KEY_WRITE)?;

    // REG_SZ is measured in bytes, terminator included.
    // SAFETY: an HSTRING's buffer is NUL-terminated, so `len + 1` units.
    let bytes = unsafe {
        std::slice::from_raw_parts(
            command.as_ptr() as *const u8,
            (command.len() + 1) * size_of::<u16>(),
        )
    };

    unsafe { RegSetValueExW(*key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes)) }.ok()
}

/// Removes the registration. Succeeds if it was not there.
pub fn disable(name: &str) -> Result<()> {
    let key = open_user_key(RUN_KEY, KEY_WRITE)?;
    let name = HSTRING::from(name);

    let status = unsafe { RegDeleteValueW(*key, PCWSTR(name.as_ptr())) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    status.ok()
}

/// [`enable`] or [`disable`], for a settings checkbox.
pub fn set_enabled(name: &str, enabled: bool) -> Result<()> {
    if enabled { enable(name) } else { disable(name) }
}
