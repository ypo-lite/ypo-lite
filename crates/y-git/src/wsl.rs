//! WSL, seen from Windows (spike S6): the distributions from the registry
//! (no `wsl.exe`, so nothing is started), and `\\wsl.localhost\<distro>\…`
//! paths split into a distribution and a Linux path.

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, REG_DWORD, REG_SZ, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW,
};
use windows::core::{Owned, PCWSTR, PWSTR, w};
use y_core::registry::open_user_key;

const LXSS: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Lxss");

#[derive(Debug, Clone)]
pub struct Distribution {
    pub name: String,
    /// Where its virtual disk lives.
    pub base_path: String,
    /// 1 or 2.
    pub version: Option<u32>,
}

/// The registered distributions, in registry order. Reads
/// `HKCU\…\Lxss\{guid}` values; never contacts WSL.
pub fn distributions() -> Vec<Distribution> {
    let mut found = Vec::new();
    let Ok(lxss) = open_user_key(LXSS, KEY_READ) else {
        return found;
    };
    let root = *lxss;
    // SAFETY: plain registry reads with buffers of the announced size; the
    // keys opened are closed on drop.
    unsafe {
        let mut index = 0;
        loop {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            let status = RegEnumKeyExW(
                root,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            );
            if status != ERROR_SUCCESS {
                break;
            }
            index += 1;
            let mut key = HKEY::default();
            if RegOpenKeyExW(root, PCWSTR(name.as_ptr()), None, KEY_READ, &mut key).is_err() {
                continue;
            }
            // Closed at the end of this turn of the loop.
            let owned = Owned::new(key);
            let key = *owned;
            if let Some(distribution_name) = read_string(key, w!("DistributionName")) {
                found.push(Distribution {
                    name: distribution_name,
                    base_path: read_string(key, w!("BasePath")).unwrap_or_default(),
                    version: read_dword(key, w!("Version")),
                });
            }
        }
    }
    found
}

/// # Safety
/// `key` must be an open registry key.
unsafe fn read_string(key: HKEY, name: PCWSTR) -> Option<String> {
    let mut buffer = [0u16; 512];
    let mut size = size_of_val(&buffer) as u32;
    let mut kind = REG_SZ;
    // SAFETY: a buffer of the announced size.
    let status = unsafe {
        RegQueryValueExW(
            key,
            name,
            None,
            Some(&mut kind),
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS && kind == REG_SZ).then(|| {
        let units = (size as usize / 2).min(buffer.len());
        String::from_utf16_lossy(&buffer[..units])
            .trim_end_matches('\0')
            .to_string()
    })
}

/// # Safety
/// `key` must be an open registry key.
unsafe fn read_dword(key: HKEY, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let mut kind = REG_DWORD;
    // SAFETY: a 4-byte buffer.
    let status = unsafe {
        RegQueryValueExW(
            key,
            name,
            None,
            Some(&mut kind),
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS && kind == REG_DWORD).then_some(value)
}

/// `\\wsl.localhost\Ubuntu\home\me\src` → (`Ubuntu`, `/home/me/src`); also the
/// older `\\wsl$\…`. `None` for anything else.
pub fn split_unc(path: &str) -> Option<(String, String)> {
    let path = path.replace('/', "\\");
    let rest = path
        .strip_prefix("\\\\wsl.localhost\\")
        .or_else(|| path.strip_prefix("\\\\wsl$\\"))?;
    let (distribution, linux) = match rest.split_once('\\') {
        Some((distribution, linux)) => (distribution, linux.replace('\\', "/")),
        None => (rest, String::new()),
    };
    (!distribution.is_empty()).then(|| (distribution.to_string(), format!("/{linux}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unc_path_is_split_into_distribution_and_linux_path() {
        assert_eq!(
            split_unc(r"\\wsl.localhost\Ubuntu\home\me\src"),
            Some(("Ubuntu".into(), "/home/me/src".into()))
        );
        assert_eq!(
            split_unc(r"\\wsl$\Debian"),
            Some(("Debian".into(), "/".into()))
        );
        assert_eq!(split_unc(r"C:\Users\me"), None);
    }
}
