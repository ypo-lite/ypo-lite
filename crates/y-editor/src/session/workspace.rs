//! The folder a window is for, if the host gives one: its sessions and
//! backups are kept apart, in `<name>-projects/<folder's name>-<hash>`, and
//! it has one window.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// This process's: a window keeps the folder it was started for.
static OURS: OnceLock<Workspace> = OnceLock::new();

pub(crate) struct Workspace {
    /// Tells it apart from the others: a mutex, a window and a folder of
    /// state are named by it.
    pub id: String,
    pub state: PathBuf,
}

/// The window is `folder`'s; said once, before anything reads a session.
pub(crate) fn set(folder: &Path) {
    let id = id_of(folder);
    let state = crate::config::state_path("projects").join(&id);
    let _ = OURS.set(Workspace { id, state });
}

pub(crate) fn get() -> Option<&'static Workspace> {
    OURS.get()
}

/// The folder's name, to be read by a person, and a hash of its whole path,
/// whatever its case. The hash is written out here: it has to be the same
/// from one build to the next.
fn id_of(folder: &Path) -> String {
    let whole = folder.to_string_lossy().to_lowercase();
    let whole = whole.trim_end_matches(['\\', '/']);
    let hash = whole.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    let name: String = whole
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .take(40)
        .collect();
    format!("{name}-{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_known_whatever_its_case_and_its_last_separator() {
        let id = id_of(Path::new(r"C:\Dev\My Tool"));
        assert_eq!(id, id_of(Path::new("c:\\dev\\my tool\\")));
        assert!(id.starts_with("mytool-"), "{id}");
        assert_ne!(id, id_of(Path::new(r"D:\Dev\My Tool")));
    }
}
