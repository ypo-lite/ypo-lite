//! The go-to box's completion: splitting what was typed into a folder and a
//! fragment, listing that folder's subfolders, and ranking them against the
//! fragment. No UI here; see `docs/design/file-explorer.md`, "Getting to a
//! folder fast".

use std::cmp::Ordering;

use windows::core::Result;

use crate::listing::{self, Method, natural_cmp};

/// What the box holds, split at its last separator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Split {
    /// The folder whose subfolders are suggested, absolute, ending with `\`.
    pub base: String,
    /// What is typed after it: the filter.
    pub fragment: String,
}

/// Expands `~` (the user profile, at the start) and `%NAME%` variables.
pub fn expand(text: &str) -> String {
    let mut text = text.replace('/', "\\");
    if (text == "~" || text.starts_with("~\\"))
        && let Ok(home) = std::env::var("USERPROFILE")
    {
        text = format!("{home}{}", &text[1..]);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => match std::env::var(&after[..end]) {
                Ok(value) => {
                    out.push_str(&value);
                    rest = &after[end + 1..];
                }
                Err(_) => {
                    out.push('%');
                    rest = after;
                }
            },
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Whether `path` is absolute: `X:…` or `\\…`.
fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    (bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic())
        || path.starts_with("\\\\")
}

/// `current` with exactly one trailing `\`.
fn with_separator(current: &str) -> String {
    format!("{}\\", current.trim_end_matches('\\'))
}

/// Splits the box's text. Text without a separator is relative to
/// `current`; `X:` alone means the root of that drive.
pub fn split(text: &str, current: &str) -> Split {
    let text = expand(text);
    let bytes = text.as_bytes();
    if bytes.len() == 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return Split {
            base: format!("{text}\\"),
            fragment: String::new(),
        };
    }
    match text.rfind('\\') {
        Some(cut) => {
            let (base, fragment) = text.split_at(cut + 1);
            let base = if is_absolute(base) {
                base.to_string()
            } else {
                format!("{}{base}", with_separator(current))
            };
            Split {
                base,
                fragment: fragment.to_string(),
            }
        }
        None => Split {
            base: with_separator(current),
            fragment: text,
        },
    }
}

/// The folder above `base` (which ends with `\`), also ending with `\`;
/// `None` at a drive root or a share root.
pub fn parent(base: &str) -> Option<String> {
    let trimmed = base.trim_end_matches('\\');
    let cut = trimmed.rfind('\\')?;
    let parent = &trimmed[..=cut];
    // `\\server\` is no folder: a share root has no parent here.
    if parent.len() <= 2 || (parent.starts_with("\\\\") && parent[2..].matches('\\').count() < 2) {
        return None;
    }
    Some(parent.to_string())
}

/// The longest text all `names` begin with (case ignored), spelt as in the
/// first name: what Tab completes when several folders match, as a terminal
/// does. Empty for no names.
pub fn common_prefix(names: &[&str]) -> String {
    let Some((first, rest)) = names.split_first() else {
        return String::new();
    };
    let mut length = first.chars().count();
    for name in rest {
        length = first
            .chars()
            .zip(name.chars())
            .take(length)
            .take_while(|(a, b)| a == b || a.to_lowercase().eq(b.to_lowercase()))
            .count();
    }
    first.chars().take(length).collect()
}

/// A subfolder, as suggested.
#[derive(Clone, Debug)]
pub struct Folder {
    pub name: String,
    pub hidden: bool,
}

/// The subfolders of `dir`, in natural order.
pub fn subfolders(dir: &str) -> Result<Vec<Folder>> {
    const DIRECTORY: u32 = 0x10;
    const HIDDEN: u32 = 0x2;
    let path: Vec<u16> = dir.trim_end_matches('\\').encode_utf16().collect();
    // A drive root keeps its separator: `C:` alone means "current
    // directory of C:".
    let path = if path.len() == 2 {
        dir.encode_utf16().collect()
    } else {
        path
    };
    let mut names: Vec<(Vec<u16>, bool)> = Vec::new();
    listing::enumerate(&path, Method::HandleInfo, &mut |name, attributes, _, _| {
        if attributes & DIRECTORY != 0 {
            names.push((name.to_vec(), attributes & HIDDEN != 0));
        }
        true
    })?;
    names.sort_by(|a, b| natural_cmp(&a.0, &b.0));
    Ok(names
        .into_iter()
        .map(|(name, hidden)| Folder {
            name: String::from_utf16_lossy(&name),
            hidden,
        })
        .collect())
}

/// The suggestions for `fragment`, as indices into `folders`: names that
/// start with it first, then names that contain it, each group in the
/// folders' order. Case-insensitive. An empty fragment suggests everything.
pub fn rank(folders: &[Folder], fragment: &str) -> Vec<usize> {
    if fragment.is_empty() {
        return (0..folders.len()).collect();
    }
    let fragment = fragment.to_lowercase();
    let mut matches: Vec<(Ordering, usize)> = folders
        .iter()
        .enumerate()
        .filter_map(|(index, folder)| {
            let name = folder.name.to_lowercase();
            if name.starts_with(&fragment) {
                Some((Ordering::Less, index))
            } else if name.contains(&fragment) {
                Some((Ordering::Greater, index))
            } else {
                None
            }
        })
        .collect();
    matches.sort_by_key(|&(group, index)| (group, index));
    matches.into_iter().map(|(_, index)| index).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_completes_what_all_matches_share() {
        assert_eq!(
            common_prefix(&["Program Files", "Program Files (x86)", "ProgramData"]),
            "Program"
        );
        assert_eq!(
            common_prefix(&["Users", "users2"]),
            "Users",
            "case ignored, first spelling"
        );
        assert_eq!(common_prefix(&["Windows"]), "Windows");
        assert_eq!(common_prefix(&["abc", "xyz"]), "");
        assert_eq!(common_prefix(&[]), "");
    }

    fn folders(names: &[&str]) -> Vec<Folder> {
        names
            .iter()
            .map(|name| Folder {
                name: name.to_string(),
                hidden: false,
            })
            .collect()
    }

    #[test]
    fn splits_at_the_last_separator() {
        let s = split("C:\\Dev\\Git", "D:\\x");
        assert_eq!(s.base, "C:\\Dev\\");
        assert_eq!(s.fragment, "Git");
        let s = split("C:\\Dev\\", "D:\\x");
        assert_eq!((s.base.as_str(), s.fragment.as_str()), ("C:\\Dev\\", ""));
    }

    #[test]
    fn relative_text_is_under_the_current_folder() {
        let s = split("src", "C:\\Dev\\ypo-lite");
        assert_eq!(
            (s.base.as_str(), s.fragment.as_str()),
            ("C:\\Dev\\ypo-lite\\", "src")
        );
        let s = split("core/sr", "C:\\");
        assert_eq!((s.base.as_str(), s.fragment.as_str()), ("C:\\core\\", "sr"));
    }

    #[test]
    fn a_drive_letter_is_its_root() {
        let s = split("d:", "C:\\Dev");
        assert_eq!((s.base.as_str(), s.fragment.as_str()), ("d:\\", ""));
    }

    #[test]
    fn shares_are_absolute() {
        let s = split("\\\\server\\share\\do", "C:\\");
        assert_eq!(s.base, "\\\\server\\share\\");
    }

    #[test]
    fn parents_stop_at_roots() {
        assert_eq!(parent("C:\\Dev\\Github\\").as_deref(), Some("C:\\Dev\\"));
        assert_eq!(parent("C:\\Dev\\").as_deref(), Some("C:\\"));
        assert_eq!(parent("C:\\"), None);
        assert_eq!(parent("\\\\server\\share\\"), None);
        assert_eq!(
            parent("\\\\server\\share\\docs\\").as_deref(),
            Some("\\\\server\\share\\")
        );
    }

    #[test]
    fn expands_variables() {
        // SAFETY: tests in this module do not read this variable concurrently.
        unsafe { std::env::set_var("YPLORE_TEST_DIR", "C:\\Temp") };
        assert_eq!(expand("%YPLORE_TEST_DIR%\\x"), "C:\\Temp\\x");
        assert_eq!(expand("100%"), "100%");
        assert_eq!(expand("%NO_SUCH_VARIABLE_HERE%"), "%NO_SUCH_VARIABLE_HERE%");
    }

    #[test]
    fn prefix_matches_come_first() {
        let list = folders(&["docs", "my-docs", "Documents", "src", "Downloads"]);
        let ranked: Vec<&str> = rank(&list, "do")
            .into_iter()
            .map(|i| list[i].name.as_str())
            .collect();
        assert_eq!(ranked, ["docs", "Documents", "Downloads", "my-docs"]);
        assert_eq!(rank(&list, "").len(), 5);
        assert!(rank(&list, "zz").is_empty());
    }
}
