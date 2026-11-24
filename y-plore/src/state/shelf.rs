//! The shelf (phase 4, D5): the folders put aside for the day's work, in
//! the order they were put (or dragged to). One shelf for the whole process
//! (user, 2026-11-25), kept with the session: restored with it, gone when the
//! session is not restored.
//!
//! Folders are told apart as the sidebar and the favourites do: ignoring
//! ASCII case and a trailing separator. Nothing here touches the disk: a
//! folder that is gone is greyed by the sidebar's worker, and fails when
//! opened.

/// The same folder, ignoring ASCII case and a trailing separator.
pub fn same_folder(a: &str, b: &str) -> bool {
    a.trim_end_matches('\\')
        .eq_ignore_ascii_case(b.trim_end_matches('\\'))
}

/// Whether `folder` is on the shelf.
pub fn contains(shelf: &[String], folder: &str) -> bool {
    shelf.iter().any(|f| same_folder(f, folder))
}

/// `folder` put on the shelf, last. False if it was there already (or is
/// empty): the shelf is unchanged.
pub fn put(shelf: &mut Vec<String>, folder: &str) -> bool {
    if folder.is_empty() || contains(shelf, folder) {
        return false;
    }
    shelf.push(folder.to_string());
    true
}

/// `folder` taken off the shelf. False if it was not there.
pub fn take(shelf: &mut Vec<String>, folder: &str) -> bool {
    let before = shelf.len();
    shelf.retain(|f| !same_folder(f, folder));
    shelf.len() != before
}

/// The entry `from` moved to stand at index `to` (as the entries are
/// counted before the move). False if either is out of range or nothing
/// moves.
pub fn move_to(shelf: &mut Vec<String>, from: usize, to: usize) -> bool {
    if from >= shelf.len() || to >= shelf.len() || from == to {
        return false;
    }
    let folder = shelf.remove(from);
    shelf.insert(to, folder);
    true
}

/// The folders of `other` that are not on the shelf yet, put after its own
/// (a previous session brought back). True if any was added.
pub fn merge(shelf: &mut Vec<String>, other: &[String]) -> bool {
    let mut added = false;
    for folder in other {
        added |= put(shelf, folder);
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shelf(folders: &[&str]) -> Vec<String> {
        folders.iter().map(|f| f.to_string()).collect()
    }

    #[test]
    fn a_folder_is_put_once_whatever_its_case_or_trailing_separator() {
        let mut s = Vec::new();
        assert!(put(&mut s, r"C:\Dev"));
        assert!(!put(&mut s, r"c:\dev\"), "the same folder");
        assert!(!put(&mut s, ""), "nothing");
        assert!(put(&mut s, r"D:\"));
        assert_eq!(s, [r"C:\Dev", r"D:\"], "in the order they were put");
        assert!(contains(&s, "d:"), "a drive, with or without its backslash");
    }

    #[test]
    fn a_folder_is_taken_off_and_one_not_there_changes_nothing() {
        let mut s = shelf(&[r"C:\a", r"C:\b"]);
        assert!(take(&mut s, r"c:\A"));
        assert_eq!(s, [r"C:\b"]);
        assert!(!take(&mut s, r"C:\a"));
        assert_eq!(s, [r"C:\b"]);
    }

    #[test]
    fn an_entry_moves_to_a_place_of_the_list() {
        let mut s = shelf(&["a", "b", "c", "d"]);
        assert!(move_to(&mut s, 0, 2));
        assert_eq!(s, ["b", "c", "a", "d"]);
        assert!(move_to(&mut s, 3, 0));
        assert_eq!(s, ["d", "b", "c", "a"]);
        assert!(!move_to(&mut s, 1, 1), "nothing moves");
        assert!(!move_to(&mut s, 1, 9), "out of range");
        assert!(!move_to(&mut s, 9, 0));
        assert_eq!(s, ["d", "b", "c", "a"]);
    }

    #[test]
    fn a_session_brought_back_adds_only_what_is_missing() {
        let mut s = shelf(&[r"C:\a"]);
        assert!(merge(&mut s, &shelf(&[r"c:\A", r"C:\b"])));
        assert_eq!(s, [r"C:\a", r"C:\b"]);
        assert!(!merge(&mut s, &shelf(&[r"C:\B"])));
    }
}
