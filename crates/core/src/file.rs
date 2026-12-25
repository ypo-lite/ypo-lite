//! Writing a file so that half of it is never where the whole one was.

use std::io;
use std::path::{Path, PathBuf};

/// `path` followed by `suffix`: `y-pop.xml` and `.bak` give `y-pop.xml.bak`.
pub fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Puts `content` in `path`, its folder made if need be: written to a temporary
/// file beside it, named after this process since another may be writing too,
/// and renamed over it.
///
/// # Errors
///
/// A step fails; the file is then as it was.
pub fn replace(path: &Path, content: impl AsRef<[u8]>) -> io::Result<()> {
    if let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) {
        std::fs::create_dir_all(folder)?;
    }
    let temporary = beside(path, &format!(".{}.tmp", std::process::id()));
    std::fs::write(&temporary, content)?;
    std::fs::rename(&temporary, path).inspect_err(|_| {
        // The error to report is the rename's.
        let _ = std::fs::remove_file(&temporary);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_made_then_replaced_and_nothing_is_left_beside_it() {
        let folder = std::env::temp_dir().join(format!("y-core-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("deeper").join("a.xml");
        replace(&path, "one").expect("made");
        replace(&path, "two").expect("replaced");
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "two");
        let left = std::fs::read_dir(folder.join("deeper")).expect("listed");
        assert_eq!(left.count(), 1);
        assert_eq!(beside(&path, ".bak").file_name().unwrap(), "a.xml.bak");
        std::fs::remove_dir_all(&folder).expect("removed");
    }
}
