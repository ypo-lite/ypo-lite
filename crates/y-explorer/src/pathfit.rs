//! A path made to fit a width (pure, tested): the address bar in its split
//! mode shows the pane that has not the focus in a small room, so its middle
//! folders become `…` and the drive and the last folder stay.
//! `C:\Work\Projects\ypo-lite\src\ui` in a small room is `C:\…\src\ui`, then
//! `C:\…\ui`. Only whole folders are replaced; a name is cut in the middle
//! only when nothing else is left.

const ELLIPSIS: &str = "…";

/// `path` as it is if `measure` says it fits in `room`, else the longest of
/// its shortened forms that does (the last one, cut, if none does).
/// `measure` gives the width of a text in the unit `room` is in.
pub fn fit_path(path: &str, room: f32, measure: impl Fn(&str) -> f32) -> String {
    if measure(path) <= room {
        return path.to_string();
    }
    let (head, rest) = split_head(path);
    let folders: Vec<&str> = rest.split('\\').filter(|f| !f.is_empty()).collect();
    let Some((last, _)) = folders.split_last() else {
        return cut(path, room, &measure);
    };
    // The most folders kept at the end first: head, `…`, the last `k`.
    for keep in (1..folders.len()).rev() {
        let tail = folders[folders.len() - keep..].join("\\");
        let candidate = format!("{head}\\{ELLIPSIS}\\{tail}");
        if measure(&candidate) <= room {
            return candidate;
        }
    }
    let bare = format!("{ELLIPSIS}\\{last}");
    if measure(&bare) <= room {
        return bare;
    }
    let lead = format!("{ELLIPSIS}\\");
    let shortest = format!("{lead}{}", cut(last, room - measure(&lead), &measure));
    if measure(&shortest) <= room {
        shortest
    } else {
        ELLIPSIS.to_string()
    }
}

/// The drive (`C:`) or the share (`\\server\share`) the path starts with,
/// and what follows it.
fn split_head(path: &str) -> (&str, &str) {
    let skip = if path.starts_with("\\\\") { 2 } else { 0 };
    let parts = if skip == 2 { 2 } else { 1 };
    let mut end = path.len();
    let mut seen = 0;
    for (i, c) in path.char_indices().skip(skip) {
        if c == '\\' {
            seen += 1;
            if seen == parts {
                end = i;
                break;
            }
        }
    }
    (&path[..end], &path[end..])
}

/// `text` cut at its end, with an `…`, to fit `room`; just `…` if even one
/// character does not.
fn cut(text: &str, room: f32, measure: &impl Fn(&str) -> f32) -> String {
    let chars: Vec<char> = text.chars().collect();
    for n in (1..chars.len()).rev() {
        let candidate = format!("{}{ELLIPSIS}", chars[..n].iter().collect::<String>());
        if measure(&candidate) <= room {
            return candidate;
        }
    }
    ELLIPSIS.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One unit per character.
    fn chars(text: &str) -> f32 {
        text.chars().count() as f32
    }

    #[test]
    fn a_path_that_fits_is_left_as_it_is() {
        assert_eq!(fit_path(r"C:\Work\src", 20.0, chars), r"C:\Work\src");
    }

    #[test]
    fn the_middle_folders_become_an_ellipsis_and_the_end_is_kept() {
        let path = r"C:\Work\Projects\ypo-lite\src\ui";
        assert_eq!(fit_path(path, 20.0, chars), r"C:\…\ypo-lite\src\ui");
        assert_eq!(fit_path(path, 14.0, chars), r"C:\…\src\ui");
    }

    #[test]
    fn as_many_folders_as_fit_are_kept() {
        let path = r"C:\aaa\bbb\ccc\ddd";
        assert_eq!(fit_path(path, 17.0, chars), r"C:\…\bbb\ccc\ddd");
        assert_eq!(fit_path(path, 11.0, chars), r"C:\…\ddd");
    }

    #[test]
    fn without_room_for_the_drive_only_the_last_folder_is_left() {
        assert_eq!(fit_path(r"C:\Work\Projects\src", 6.0, chars), r"…\src");
    }

    #[test]
    fn a_name_is_cut_only_when_nothing_else_is_left() {
        let out = fit_path(r"C:\Work\a-very-long-folder-name", 8.0, chars);
        assert_eq!(out, r"…\a-ver…");
        assert!(chars(&out) <= 8.0);
    }

    #[test]
    fn nothing_fits_in_no_room() {
        assert_eq!(fit_path(r"C:\Work\src", 0.0, chars), "…");
    }

    #[test]
    fn a_share_is_kept_whole_like_a_drive() {
        let path = r"\\server\share\a\b\c\d";
        assert_eq!(fit_path(path, 20.0, chars), r"\\server\share\…\c\d");
    }

    #[test]
    fn a_root_alone_or_a_trailing_backslash_is_handled() {
        assert_eq!(fit_path(r"C:\", 5.0, chars), r"C:\");
        assert_eq!(
            fit_path(r"C:\Work\Projects\", 13.0, chars),
            r"C:\…\Projects"
        );
    }
}
