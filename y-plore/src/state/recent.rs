//! The recent folders (phase 4, D6): the folders shown, the latest first,
//! for quick jump (slice 9) and the start page (slice 14), not the sidebar.
//! The user removes one (the start page's menu, `Shift+Delete` in quick
//! jump), clears them, or stops remembering them (`keep="0"`, applied at
//! once). `<recent keep="50"/>` says
//! how many are kept, `keep="0"` turns it off (and empties the list).
//!
//! A folder is not checked when listed (that would touch the disk): one
//! that no longer exists fails when opened, as a typed path does, and is
//! dropped from the list then ([`forget`]). Folders are told apart as the
//! tabs do, ignoring ASCII case.

/// `folder` was shown: it is the latest, once, and at most `keep` are kept.
pub fn visit(recent: &mut Vec<String>, folder: &str, keep: usize) {
    recent.retain(|f| !f.eq_ignore_ascii_case(folder));
    if keep > 0 && !folder.is_empty() {
        recent.insert(0, folder.to_string());
    }
    recent.truncate(keep);
}

/// `folder` could not be opened: it leaves the list.
pub fn forget(recent: &mut Vec<String>, folder: &str) {
    recent.retain(|f| !f.eq_ignore_ascii_case(folder));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_comes_first_once() {
        let mut recent = Vec::new();
        for folder in [r"C:\a", r"C:\b", r"C:\c", r"c:\A"] {
            visit(&mut recent, folder, 50);
        }
        assert_eq!(
            recent,
            [r"c:\A", r"C:\c", r"C:\b"],
            "C:\\a is the same folder as c:\\A"
        );
    }

    #[test]
    fn only_keep_are_kept_and_zero_keeps_none() {
        let mut recent = Vec::new();
        for n in 0..10 {
            visit(&mut recent, &format!(r"C:\{n}"), 3);
        }
        assert_eq!(recent, [r"C:\9", r"C:\8", r"C:\7"]);
        visit(&mut recent, r"C:\x", 0);
        assert!(recent.is_empty(), "keep=\"0\" turns it off and empties it");
    }

    #[test]
    fn a_folder_that_cannot_be_opened_is_forgotten() {
        let mut recent = vec![r"C:\a".to_string(), r"D:\gone".to_string()];
        forget(&mut recent, r"d:\GONE");
        assert_eq!(recent, [r"C:\a"]);
    }
}
