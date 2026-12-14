//! What the status bar says of a document, in parts the host can make
//! clickable.

use y_text::encoding::Encoding;
use y_text::lineindex::LineIndex;

use super::TextView;

/// What a part of the status is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// The line, the lines in all and the column.
    Position,
    /// The size, and how far down the view is.
    Size,
    /// How a binary file is looked at.
    View,
    Indentation,
    Encoding,
    LineEnding,
    Language,
    ReadOnly,
    /// The end of the file is followed.
    Follow,
    /// Saving, or changed.
    State,
}

impl TextView {
    /// The status, part by part, in the order they are shown.
    pub fn status(&mut self) -> Vec<(Status, String)> {
        if self.shows_bytes() {
            let mut parts = vec![
                (Status::Position, self.hex_position()),
                (Status::Size, self.size_part()),
                (Status::Encoding, self.encoding_text()),
            ];
            self.add_view_part(&mut parts);
            self.state_parts(&mut parts);
            return parts;
        }
        let line = match self.buffer.line_of(self.index.as_ref(), self.caret) {
            Some(n) => grouped(n),
            None => "…".to_string(),
        };
        let total = match &self.index {
            None => grouped(self.lines_now(1)),
            Some(index) => {
                let seen = index.snapshot();
                if seen.done {
                    grouped(self.lines_now(seen.lines))
                } else {
                    let size = self.buffer.len().max(1);
                    format!(
                        "~{} (counting, {}%)",
                        grouped(self.lines_now(index.estimate())),
                        seen.scanned * 100 / size
                    )
                }
            }
        };
        let column = self.caret_column() + 1;
        let size = self.size_part();
        let (spaces, width) = self.indentation();
        let indentation = format!("{}: {width}", if spaces { "Spaces" } else { "Tabs" });
        let encoding = self.encoding_text();
        let mixed = if self.target == self.format && self.format.mixed {
            " (mixed)"
        } else {
            ""
        };
        let mut parts = vec![
            (
                Status::Position,
                format!("Ln {line} of {total}    Col {column}{}", self.carets_text()),
            ),
            (Status::Size, size),
            (Status::Indentation, indentation),
            (Status::Encoding, encoding),
            (
                Status::LineEnding,
                format!("{}{mixed}", self.target.line_ending.label()),
            ),
            (Status::Language, self.language().name().to_string()),
        ];
        self.add_view_part(&mut parts);
        self.state_parts(&mut parts);
        parts
    }

    /// After the size, for a file that has several views.
    fn add_view_part(&self, parts: &mut Vec<(Status, String)>) {
        if let Some(view) = self.binary_view() {
            parts.insert(2, (Status::View, format!("View: {}", view.name())));
        }
    }

    fn size_part(&self) -> String {
        format!(
            "{}    {:.0}%",
            size_text(self.buffer.len()),
            self.fraction() * 100.0
        )
    }

    /// The parts that are there only at times.
    fn state_parts(&mut self, parts: &mut Vec<(Status, String)>) {
        if self.is_read_only() {
            parts.push((Status::ReadOnly, "Read-only".to_string()));
        }
        if self.is_following() {
            let paused = if self.at_end() { "" } else { " (paused)" };
            parts.push((Status::Follow, format!("Following{paused}")));
        }
        if self.saving.is_some() {
            parts.push((Status::State, "Saving…".to_string()));
        } else if self.is_modified() {
            parts.push((Status::State, "Modified".to_string()));
        }
    }

    /// The encoding of the next save; a binary file has none.
    fn encoding_text(&self) -> String {
        if self.is_binary() {
            return "Binary".to_string();
        }
        let mut encoding = self.target.encoding_label().to_string();
        if self.has_invalid_utf8() {
            encoding.push_str(" (invalid bytes)");
        }
        encoding
    }

    /// What the position adds when there are several carets.
    fn carets_text(&self) -> String {
        if self.is_column() {
            "    Column".to_string()
        } else if self.is_multi() {
            format!("    {} carets", self.caret_count())
        } else {
            String::new()
        }
    }

    /// The file was taken for UTF-8 and, further on than its start, is not.
    fn has_invalid_utf8(&self) -> bool {
        self.format.encoding == Encoding::Utf8
            && self
                .index
                .as_ref()
                .map(LineIndex::snapshot)
                .is_some_and(|s| s.invalid_utf8)
    }
}

/// `1234567` as "1,234,567".
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["bytes", "KB", "MB", "GB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} bytes")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::time::Duration;
    use y_text::encoding::LineEnding;

    fn part(view: &mut TextView, wanted: Status) -> String {
        view.status()
            .into_iter()
            .find_map(|(kind, text)| (kind == wanted).then_some(text))
            .unwrap_or_default()
    }

    fn file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = Path::new(&std::env::temp_dir()).join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn counted(view: &TextView) {
        while view.indexing() {
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn numbers_are_grouped_by_three() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1000), "1,000");
        assert_eq!(grouped(1_234_567), "1,234,567");
    }

    #[test]
    fn sizes_are_told_in_the_right_unit() {
        assert_eq!(size_text(10), "10 bytes");
        assert_eq!(size_text(2048), "2.0 KB");
        assert_eq!(size_text(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn a_bad_byte_past_the_start_is_said_and_another_encoding_reads_it() {
        // ASCII for longer than the detection looks, then an ANSI "é".
        let mut bytes = vec![b'a'; 70_000];
        bytes.push(0xE9);
        let path = file("y-dit-status-invalid-test.txt", &bytes);
        let mut view = TextView::open(&path).unwrap();
        counted(&view);
        assert_eq!(part(&mut view, Status::Encoding), "UTF-8 (invalid bytes)");
        view.reopen(Encoding::Ansi).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(part(&mut view, Status::Encoding), "ANSI");
        assert!(!view.is_modified());
    }

    #[test]
    fn a_binary_file_is_read_only_until_read_as_text() {
        let path = file("y-dit-status-binary-test.bin", b"MZ\0\0\rtext\n\0");
        let mut view = TextView::open(&path).unwrap();
        assert_eq!(part(&mut view, Status::Encoding), "Binary");
        assert_eq!(part(&mut view, Status::ReadOnly), "Read-only");
        assert!(view.set_read_only(false).is_err());
        view.type_text("x");
        assert!(!view.is_modified());
        assert!(view.begin_save().is_err());

        // A copy under another name has the same bytes, and is binary too.
        let copy = Path::new(&std::env::temp_dir()).join("y-dit-status-binary-copy.bin");
        view.begin_save_as(&copy).unwrap();
        while view.poll_save().is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&path).unwrap());
        assert!(view.is_binary());

        view.reopen(Encoding::Utf8).unwrap();
        assert!(view.is_binary_as_text() && !view.is_read_only());
        view.reload().unwrap();
        assert!(view.is_binary(), "found again");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&copy);
    }

    #[test]
    fn the_language_and_the_indentation_can_be_chosen() {
        let mut view = TextView::empty();
        assert_eq!(part(&mut view, Status::Language), "Plain text");
        view.set_language(crate::Language::named("Rust"));
        view.set_indent_spaces(true);
        view.set_tab_width(2);
        view.set_layout(&crate::Options::default());
        assert_eq!(part(&mut view, Status::Language), "Rust");
        assert_eq!(
            part(&mut view, Status::Indentation),
            "Spaces: 2",
            "over the settings"
        );
    }

    #[test]
    fn choosing_the_line_ending_of_a_mixed_file_makes_them_all_that() {
        let path = file("y-dit-status-mixed-test.txt", b"a\r\nb\nc\r\n");
        let mut view = TextView::open(&path).unwrap();
        assert_eq!(part(&mut view, Status::LineEnding), "CRLF (mixed)");
        view.set_line_ending(LineEnding::CrLf);
        assert!(view.is_modified());
        view.begin_save().unwrap();
        while view.poll_save().is_none() {
            std::thread::sleep(Duration::from_millis(5));
        }
        let written = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(written, b"a\r\nb\r\nc\r\n");
    }

    #[test]
    fn a_new_document_takes_the_format_chosen_without_being_modified() {
        let mut view = TextView::empty();
        view.set_encoding(Encoding::Utf16Le, true);
        view.set_line_ending(LineEnding::Lf);
        assert!(!view.is_modified());
        assert_eq!(part(&mut view, Status::Encoding), "UTF-16 LE BOM");
    }
}
