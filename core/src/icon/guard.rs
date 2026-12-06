//! Whether a file may be read for its icon without waiting or downloading.
//! Reading a program's or a shortcut's icon opens the file: on a share that
//! can block for seconds, and on a cloud file that is only online it starts a
//! download. A caller that lists arbitrary folders asks first; one given a
//! path by the user's own configuration reads it as asked.

use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::core::PCWSTR;

use crate::text::wide;

/// A file that is not on this machine: `FILE_ATTRIBUTE_OFFLINE`,
/// `…_RECALL_ON_OPEN`, `…_RECALL_ON_DATA_ACCESS` (cloud files).
const ONLY_ONLINE: u32 = 0x1000 | 0x0004_0000 | 0x0040_0000;
/// `GetDriveTypeW`'s answer for a network drive.
const DRIVE_REMOTE: u32 = 4;

/// Whether a file with these attributes can be read without downloading it.
pub fn is_here(attributes: u32) -> bool {
    attributes & ONLY_ONLINE == 0
}

/// The drive `path` is on (`C:\`), or `None` for a share, a distribution of
/// WSL and anything else that is not on a drive letter.
fn drive_of(path: &str) -> Option<String> {
    let path = path.strip_prefix(r"\\?\").unwrap_or(path);
    let mut characters = path.chars();
    let letter = characters.next().filter(char::is_ascii_alphabetic)?;
    (characters.next() == Some(':')).then(|| format!(r"{letter}:\"))
}

/// Whether `path` is on the network (or is no path of a drive at all). Asks
/// the system what the drive is, never the drive: no wait.
pub fn is_remote(path: &str) -> bool {
    let Some(drive) = drive_of(path) else {
        return true;
    };
    let drive = wide(&drive);
    // SAFETY: a NUL-terminated root.
    unsafe { GetDriveTypeW(PCWSTR(drive.as_ptr())) == DRIVE_REMOTE }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_only_online_is_not_here() {
        assert!(is_here(0x20));
        for attributes in [0x1000, 0x0004_0000, 0x0040_0020] {
            assert!(!is_here(attributes), "{attributes:#x}");
        }
    }

    #[test]
    fn only_a_drives_path_can_be_local() {
        assert_eq!(drive_of(r"c:\Windows").as_deref(), Some(r"c:\"));
        assert_eq!(drive_of(r"\\?\D:\x").as_deref(), Some(r"D:\"));
        for path in [
            r"\\server\share",
            r"\\wsl.localhost\U",
            r"\\?\UNC\s\x",
            "x.exe",
            "",
        ] {
            assert!(drive_of(path).is_none(), "{path}");
            assert!(is_remote(path), "{path}");
        }
        let windows = std::env::var("SystemRoot").unwrap();
        assert!(!is_remote(&windows));
    }
}
