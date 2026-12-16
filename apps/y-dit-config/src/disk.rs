//! What is on disk of what the editor writes, to see that it was changed by
//! something else meanwhile.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

/// The settings file at `path` and the themes beside it, as one number.
pub fn fingerprint(path: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    std::fs::read(path).ok().hash(&mut hasher);
    let themes = path.parent().unwrap_or(path).join("themes");
    let mut files: Vec<_> = std::fs::read_dir(themes)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|file| {
            file.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("xml"))
        })
        .collect();
    files.sort();
    for file in files {
        file.file_name().hash(&mut hasher);
        std::fs::read(&file).ok().hash(&mut hasher);
    }
    hasher.finish()
}
