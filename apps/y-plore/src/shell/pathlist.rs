//! The paths handed to a helper process (`menuhost`, `openhost`) on its
//! standard input: a command line could not hold a large selection.
//!
//! The folder is written once, on the first line, then one line per path: the
//! name alone for an item of that folder, else the whole path.

/// The text to write for `paths`.
pub fn encode(paths: &[String]) -> String {
    // With its `\`, so that decoding only concatenates (`C:\` included).
    let folder = paths
        .first()
        .and_then(|path| path.rfind('\\').map(|at| &path[..=at]))
        .unwrap_or_default();
    let mut text = String::from(folder);
    for path in paths {
        let entry = match path.strip_prefix(folder) {
            Some(name) if !name.is_empty() && !is_whole(name) => name,
            _ => path,
        };
        text.push('\n');
        text.push_str(entry);
    }
    text
}

/// The paths of a text written by [`encode`].
pub fn decode(text: &str) -> Vec<String> {
    let mut lines = text.split('\n');
    let folder = lines.next().unwrap_or_default();
    lines
        .map(|entry| {
            if is_whole(entry) {
                entry.to_string()
            } else {
                format!("{folder}{entry}")
            }
        })
        .collect()
}

/// Whether `entry` stands alone: a file name has neither `\` nor `:`.
fn is_whole(entry: &str) -> bool {
    entry.contains(['\\', ':'])
}

#[cfg(test)]
mod tests {
    use super::{decode, encode};

    fn owned(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|path| path.to_string()).collect()
    }

    #[test]
    fn the_folder_is_written_once() {
        let paths = owned(&[r"C:\music\a.mp3", r"C:\music\été b.mp3"]);
        let text = encode(&paths);
        assert_eq!(text, "C:\\music\\\na.mp3\nété b.mp3");
        assert_eq!(decode(&text), paths);
    }

    #[test]
    fn what_is_not_in_the_folder_stays_whole() {
        for paths in [
            owned(&[r"C:\a\x", r"D:\b\y", r"C:\a\sub\z"]),
            owned(&[r"C:\"]),
            owned(&[r"C:\a\x", "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"]),
            owned(&[r"\\server\share\x", r"\\server\share\y"]),
            owned(&[]),
        ] {
            assert_eq!(decode(&encode(&paths)), paths);
        }
    }
}
