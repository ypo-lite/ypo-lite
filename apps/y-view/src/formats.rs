//! The files offered as pictures: those Windows' codecs read. A file of
//! another name may still be opened; the decoder has the last word.

use std::ffi::OsStr;
use std::path::Path;

/// The built-in codecs' extensions, then those of the Store extensions.
const EXTENSIONS: [&str; 22] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "gif", "bmp", "dib", "tif", "tiff", "ico", "jxr", "wdp",
    "dds", "webp", "heic", "heif", "hif", "avif", "jxl", "dng", "cur",
];

/// Whether a file of this name is taken for a picture.
pub fn is_picture(name: &OsStr) -> bool {
    Path::new(name).extension().is_some_and(|found| {
        EXTENSIONS
            .iter()
            .any(|extension| found.eq_ignore_ascii_case(extension))
    })
}

/// The pattern of the Open dialog: `"*.jpg;*.jpeg;…"`.
pub fn dialog_pattern() -> String {
    EXTENSIONS
        .map(|extension| format!("*.{extension}"))
        .join(";")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pattern_lists_every_extension() {
        let pattern = dialog_pattern();
        assert!(pattern.starts_with("*.jpg;*.jpeg;"));
        assert_eq!(pattern.split(';').count(), EXTENSIONS.len());
        assert!(is_picture(OsStr::new("A.JPG")));
        assert!(!is_picture(OsStr::new("jpg")));
    }
}
