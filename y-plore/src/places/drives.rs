//! The drives, for the sidebar's This PC (phase 4, D2): the letters from
//! `GetLogicalDrives` (a bit mask, no drive touched) and the type from
//! `GetDriveTypeW` (asked of the system, not the drive), then each drive's
//! label and free space read on a thread of its own, with a time limit: a
//! network drive whose server is away, or an optical drive spinning up,
//! never holds the others, and one that does not answer in time is shown
//! greyed. Called from a worker, never the UI thread.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use windows::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows::core::PCWSTR;
use y_core::window::wide;

/// `GetDriveTypeW`'s answers (`DRIVE_*`, in a feature of the `windows`
/// crate we do not enable).
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;

/// What kind of drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Optical,
    /// A RAM disk, or a type Windows did not say.
    Other,
}

/// One drive, as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    /// `C:\`.
    pub root: String,
    pub kind: DriveKind,
    /// The volume label, empty if none.
    pub label: String,
    /// Bytes free for the user, and the size of the volume: what the overlay
    /// of a hovered drive shows (nothing is read when it opens).
    pub free: Option<u64>,
    pub total: Option<u64>,
    /// The file system (`NTFS`, `exFAT`…), empty if it did not say.
    pub fs: String,
    /// It answered: false for a drive without a disc, a network drive whose
    /// server is away, one that took too long.
    pub ready: bool,
}

/// The drive roots there are (`C:\`, `D:\`, …). Touches no drive.
pub fn roots() -> Vec<String> {
    // SAFETY: a plain query.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|bit| mask & (1 << bit) != 0)
        .map(|bit| format!("{}:\\", char::from(b'A' + bit)))
        .collect()
}

/// What kind of drive `root` is. Asks the system, not the drive.
fn kind_of(root: &str) -> DriveKind {
    let wide = wide(root);
    // SAFETY: a NUL-terminated root.
    match unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) } {
        DRIVE_FIXED => DriveKind::Fixed,
        DRIVE_REMOVABLE => DriveKind::Removable,
        DRIVE_REMOTE => DriveKind::Network,
        DRIVE_CDROM => DriveKind::Optical,
        _ => DriveKind::Other,
    }
}

/// Reads one drive's label and free space (this blocks as long as the
/// drive does).
fn read(root: &str, kind: DriveKind) -> Drive {
    let wide = wide(root);
    let path = PCWSTR(wide.as_ptr());
    // SAFETY: a NUL-terminated root and buffers of the size given.
    unsafe {
        let mut name = [0u16; 261];
        let mut fs = [0u16; 32];
        let ready =
            GetVolumeInformationW(path, Some(&mut name), None, None, None, Some(&mut fs)).is_ok();
        let text = |buffer: &[u16]| {
            let length = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            String::from_utf16_lossy(&buffer[..length])
        };
        let (mut free, mut total) = (0u64, 0u64);
        let sizes =
            ready && GetDiskFreeSpaceExW(path, Some(&mut free), Some(&mut total), None).is_ok();
        Drive {
            root: root.to_string(),
            kind,
            label: text(&name),
            free: sizes.then_some(free),
            total: sizes.then_some(total),
            fs: if ready { text(&fs) } else { String::new() },
            ready,
        }
    }
}

/// Every drive of `roots`, each read on a thread of its own, waiting
/// `limit` in all: a drive that has not answered by then is not ready (its
/// thread ends when the drive answers, and its answer is dropped). In the
/// order of `roots`.
pub fn read_all(roots: &[String], limit: Duration) -> Vec<Drive> {
    let mut drives: Vec<Drive> = roots
        .iter()
        .map(|root| Drive {
            root: root.clone(),
            kind: kind_of(root),
            label: String::new(),
            free: None,
            total: None,
            fs: String::new(),
            ready: false,
        })
        .collect();
    let (sender, receiver) = mpsc::channel::<(usize, Drive)>();
    for (index, drive) in drives.iter().enumerate() {
        let sender = sender.clone();
        let (root, kind) = (drive.root.clone(), drive.kind);
        let _ = std::thread::Builder::new()
            .name("drive".into())
            .spawn(move || {
                let _ = sender.send((index, read(&root, kind)));
            });
    }
    drop(sender);
    let deadline = Instant::now() + limit;
    let mut missing = roots.len();
    while missing > 0 {
        let left = deadline.saturating_duration_since(Instant::now());
        match receiver.recv_timeout(left) {
            Ok((index, drive)) => {
                drives[index] = drive;
                missing -= 1;
            }
            Err(_) => break,
        }
    }
    drives
}
