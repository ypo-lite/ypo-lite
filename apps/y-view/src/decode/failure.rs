//! Why a file is not shown, in words that say what to do.

use std::path::Path;

/// The message for `file`, which the codecs refused with `reason`: for a
/// format that needs a Store extension, its name.
pub(super) fn message(file: &Path, reason: &str) -> String {
    let kind = file
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let needed = match kind.as_str() {
        "heic" | "heif" | "hif" => "HEIF Image Extensions (and HEVC Video Extensions)",
        "avif" => "AV1 Video Extension",
        "webp" => "WebP Image Extensions",
        "jxl" => "JPEG XL Image Extension",
        "dng" => "Raw Image Extension",
        _ => return format!("Cannot show this file: {reason}"),
    };
    format!("Cannot show this file. It may need \u{201c}{needed}\u{201d} from the Microsoft Store.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_format_names_its_extension() {
        let heic = message(Path::new("a.HEIC"), "no codec");
        assert!(heic.contains("HEIF Image Extensions"), "{heic}");
        let text = message(Path::new("a.txt"), "no codec");
        assert_eq!(text, "Cannot show this file: no codec");
    }
}
