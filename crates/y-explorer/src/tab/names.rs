//! What a new name for a file or folder may be (rename, new folder), judged
//! on the text alone: no window, no disk. Whether the name is already taken
//! is asked of the caller, which knows the folder's entries.

/// The characters Windows does not allow in a file name.
pub const INVALID_CHARS: &str = "\\/:*?\"<>|";

/// What is wrong with a name, in the words the tip under the edit box uses.
#[derive(Debug, PartialEq, Eq)]
pub enum NameError {
    Empty,
    InvalidChar,
    Reserved,
    TooLong,
    Exists,
}

impl NameError {
    pub fn message(&self) -> String {
        match self {
            NameError::Empty => "A name can't be empty.".into(),
            NameError::InvalidChar => format!(
                "A file name can't contain any of the following characters:\n{}",
                INVALID_CHARS
                    .chars()
                    .map(String::from)
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            NameError::Reserved => "That name is reserved by Windows.".into(),
            NameError::TooLong => "That name is too long.".into(),
            NameError::Exists => "A file or folder with that name already exists.".into(),
        }
    }
}

/// Whether Windows refuses this character in a name (a typed one is turned
/// away with a tip, as Explorer does). Control characters count too, but the
/// edit box needs Backspace and the like, so callers use this for what they
/// let through only.
pub fn is_invalid_char(c: char) -> bool {
    INVALID_CHARS.contains(c)
}

const DEVICES: [&str; 4] = ["CON", "PRN", "AUX", "NUL"];

fn is_device(name: &str) -> bool {
    // `CON.txt` is reserved as much as `CON`.
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let upper = stem.to_ascii_uppercase();
    if DEVICES.contains(&upper.as_str()) {
        return true;
    }
    let numbered = |prefix: &str| {
        upper
            .strip_prefix(prefix)
            .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
    };
    numbered("COM") || numbered("LPT")
}

/// The name as it will be used (trailing spaces and dots go, as Windows
/// does), or what is wrong with it. `taken` says whether another item of the
/// folder already has the name.
pub fn clean_name(name: &str, taken: &dyn Fn(&str) -> bool) -> Result<String, NameError> {
    let clean = name.trim_end_matches([' ', '.']).trim_start();
    if clean.is_empty() {
        return Err(NameError::Empty);
    }
    if clean.chars().any(|c| is_invalid_char(c) || c.is_control()) {
        return Err(NameError::InvalidChar);
    }
    if is_device(clean) {
        return Err(NameError::Reserved);
    }
    if clean.encode_utf16().count() > 255 {
        return Err(NameError::TooLong);
    }
    if taken(clean) {
        return Err(NameError::Exists);
    }
    Ok(clean.to_string())
}

/// `base`, else `base (2)`, `base (3)`…: the first name `taken` does not know.
pub fn unused_name(base: &str, taken: &dyn Fn(&str) -> bool) -> String {
    let mut candidate = base.to_string();
    let mut n = 2;
    while taken(&candidate) {
        candidate = format!("{base} ({n})");
        n += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> bool {
        false
    }

    #[test]
    fn a_plain_name_is_kept_and_trailing_spaces_and_dots_go() {
        assert_eq!(clean_name("notes.txt", &none).as_deref(), Ok("notes.txt"));
        assert_eq!(clean_name("notes. ", &none).as_deref(), Ok("notes"));
        assert_eq!(clean_name("  a b ", &none).as_deref(), Ok("a b"));
    }

    #[test]
    fn an_empty_name_is_refused() {
        assert_eq!(clean_name("", &none), Err(NameError::Empty));
        assert_eq!(clean_name(" . ", &none), Err(NameError::Empty));
    }

    #[test]
    fn the_characters_windows_refuses_are_refused() {
        for c in INVALID_CHARS.chars() {
            assert_eq!(
                clean_name(&format!("a{c}b"), &none),
                Err(NameError::InvalidChar),
                "{c}"
            );
        }
        assert_eq!(clean_name("a\u{7}b", &none), Err(NameError::InvalidChar));
        assert!(is_invalid_char('\\') && !is_invalid_char('a') && !is_invalid_char('\u{8}'));
    }

    #[test]
    fn device_names_are_reserved_with_or_without_an_extension() {
        for name in ["con", "NUL", "Aux.txt", "COM1", "lpt9.log"] {
            assert_eq!(clean_name(name, &none), Err(NameError::Reserved), "{name}");
        }
        for name in ["COM0", "COM10", "console", "com", "lpt"] {
            assert!(clean_name(name, &none).is_ok(), "{name}");
        }
    }

    #[test]
    fn a_name_that_is_too_long_is_refused() {
        assert_eq!(clean_name(&"a".repeat(256), &none), Err(NameError::TooLong));
        assert!(clean_name(&"a".repeat(255), &none).is_ok());
    }

    #[test]
    fn a_taken_name_is_refused() {
        let taken = |n: &str| n == "docs";
        assert_eq!(clean_name("docs", &taken), Err(NameError::Exists));
        assert_eq!(clean_name("docs. ", &taken), Err(NameError::Exists));
        assert!(clean_name("docs2", &taken).is_ok());
    }

    #[test]
    fn the_first_free_name_is_numbered() {
        let taken = |n: &str| n == "New folder" || n == "New folder (2)";
        assert_eq!(unused_name("New folder", &taken), "New folder (3)");
        assert_eq!(unused_name("New folder", &none), "New folder");
    }
}
