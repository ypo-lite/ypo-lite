//! A document that is not to be changed: read-only, or following its file,
//! showing what another program adds at the end of it (`tail -f`).
//!
//! The view stays at the end while it is there; scrolled up, it stays put
//! and the text still grows. A file that shrank or was replaced (a log that
//! was rotated) is read again.

use y_text::encoding::Encoding;
use y_text::save::Stamp;
use y_text::source::Growth;

use super::TextView;

impl TextView {
    /// The edits are refused: asked for, or the file is binary.
    pub fn is_read_only(&self) -> bool {
        self.read_only || self.is_binary()
    }

    /// Refuses the edits, or takes them again.
    ///
    /// # Errors
    ///
    /// There are changes not saved: they could not be saved any more. Or the
    /// file is binary, and stays read-only.
    pub fn set_read_only(&mut self, read_only: bool) -> Result<(), String> {
        if !read_only && self.is_binary() {
            return Err("A binary file is read-only".to_string());
        }
        if read_only && self.is_modified() {
            return Err("Save or undo the changes first".to_string());
        }
        self.read_only = read_only;
        Ok(())
    }

    pub fn is_following(&self) -> bool {
        self.following
    }

    /// Follows the end of the file, and goes there.
    ///
    /// # Errors
    ///
    /// The document has no file, has changes not saved, or its file is not
    /// read as it is (UTF-16, ANSI and CR files are converted first: not
    /// followed yet).
    pub fn start_follow(&mut self) -> Result<(), String> {
        if self.path.is_none() {
            return Err("This document has no file to follow".to_string());
        }
        if self.saving.is_some() {
            return Err("A save is running".to_string());
        }
        if self.is_modified() {
            return Err("Save or undo the changes first".to_string());
        }
        if !self.reads_its_file() {
            return Err("Only a UTF-8 file can be followed".to_string());
        }
        self.following = true;
        self.outside = None;
        self.poll_follow();
        self.show_end();
        Ok(())
    }

    pub fn stop_follow(&mut self) {
        self.following = false;
    }

    /// The text is read from the file itself, not from a copy converted to
    /// UTF-8.
    fn reads_its_file(&self) -> bool {
        self.format.encoding == Encoding::Utf8 && self.content == self.path
    }

    /// Takes what the followed file got since the last call. `true` if the
    /// text changed.
    pub fn poll_follow(&mut self) -> bool {
        if !self.following || self.saving.is_some() {
            return false;
        }
        let Some(path) = self.path.clone() else {
            return false;
        };
        let mut to_end = self.at_end();
        // A file that cannot be opened is being rotated: the next call.
        match self.buffer.grow(&path) {
            Ok(Growth::Grown) => {
                let size = self.buffer.file_size();
                if let Some(index) = &mut self.index {
                    index.extend(&path, size);
                }
                self.stamp = Stamp::of(&path).ok();
            }
            Ok(Growth::Replaced) => {
                if self.reread(None).is_err() {
                    return false;
                }
                self.following = self.reads_its_file();
                // Where the view was means nothing in another file.
                to_end = true;
            }
            Ok(Growth::Same) | Err(_) => return false,
        }
        if to_end {
            self.show_end();
        }
        true
    }

    /// Whether the last row of the text is in sight.
    pub(super) fn at_end(&mut self) -> bool {
        if self.shows_bytes() {
            return self.hex_at_end();
        }
        let mut row = self.top_row();
        for _ in 1..self.visible {
            match self.next_row(&row) {
                Some(next) => row = next,
                None => return true,
            }
        }
        self.next_row(&row).is_none()
    }

    /// Puts the last row at the bottom.
    fn show_end(&mut self) {
        if self.shows_bytes() {
            return self.hex_show_end();
        }
        let mut top = self.row_at(self.buffer.len());
        for _ in 1..self.visible {
            match self.prev_row(&top) {
                Some(above) => top = above,
                None => break,
            }
        }
        self.set_top_row(&top);
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use super::*;

    fn log(name: &str, lines: std::ops::Range<u32>) -> PathBuf {
        let path = Path::new(&std::env::temp_dir()).join(name);
        std::fs::write(&path, text(lines)).unwrap();
        path
    }

    fn text(lines: std::ops::Range<u32>) -> String {
        lines.map(|n| format!("line {n}\n")).collect()
    }

    fn append(path: &Path, more: &str) {
        let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(more.as_bytes()).unwrap();
    }

    fn top(view: &mut TextView) -> String {
        view.rows(4).swap_remove(0).text
    }

    #[test]
    fn what_is_added_is_shown_while_the_view_is_at_the_end() {
        let path = log("y-dit-follow-test.log", 0..20);
        let mut view = TextView::open(&path).unwrap();
        view.rows(4);
        view.start_follow().unwrap();
        assert!(!view.can_edit(), "read-only while following");
        assert_eq!(
            top(&mut view),
            "line 17",
            "with the empty line after the last break"
        );
        assert!(!view.poll_follow(), "nothing new");
        append(&path, &text(20..25));
        assert!(view.poll_follow());
        assert_eq!(top(&mut view), "line 22");
        while view.indexing() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(view.total_lines(), 25);

        view.scroll_lines(-10);
        append(&path, "more\n");
        assert!(view.poll_follow());
        assert_eq!(top(&mut view), "line 12", "scrolled up, it stays");

        // Rotated: shorter, and other lines.
        std::fs::write(&path, "new\n").unwrap();
        assert!(view.poll_follow());
        assert_eq!(top(&mut view), "new");
        assert!(view.is_following());
        view.stop_follow();
        assert!(view.can_edit());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_longer_file_with_another_text_is_read_again() {
        let path = log("y-dit-follow-replaced-test.log", 0..3);
        let mut view = TextView::open(&path).unwrap();
        view.rows(4);
        view.start_follow().unwrap();
        std::fs::write(&path, text(100..110)).unwrap();
        assert!(view.poll_follow());
        assert_eq!(view.buffer_mut().read(0, 9), b"line 100\n");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_read_only_document_is_not_changed_nor_saved() {
        let path = log("y-dit-readonly-test.txt", 0..2);
        let mut view = TextView::open(&path).unwrap();
        view.set_read_only(true).unwrap();
        view.type_text("x");
        assert!(!view.is_modified());
        assert!(view.begin_save().is_err());
        view.set_read_only(false).unwrap();
        view.type_text("x");
        assert!(view.set_read_only(true).is_err(), "not with changes");
        assert!(view.start_follow().is_err(), "nor following");
        let _ = std::fs::remove_file(&path);
    }
}
