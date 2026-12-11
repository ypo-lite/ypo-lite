//! The registry, under `HKEY_CURRENT_USER`: a key opened here is closed when
//! the returned [`Owned`] handle is dropped, including on early returns.

use windows::Win32::System::Registry::{HKEY, HKEY_CURRENT_USER, REG_SAM_FLAGS, RegOpenKeyExW};
use windows::core::{Owned, PCWSTR, Result};

/// Opens `path` under `HKEY_CURRENT_USER` with `access` (`KEY_READ`,
/// `KEY_SET_VALUE`, …). An error if it does not exist or access is refused.
pub fn open_user_key(path: PCWSTR, access: REG_SAM_FLAGS) -> Result<Owned<HKEY>> {
    let mut key = HKEY::default();
    // SAFETY: `path` is a valid NUL-terminated string, `key` ours to fill.
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, path, None, access, &mut key) }.ok()?;
    // SAFETY: just opened, owned by nothing else; closed once, on drop.
    Ok(unsafe { Owned::new(key) })
}
