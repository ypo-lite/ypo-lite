//! Which rows shown are of lines that are not saved, for the margin.

use y_text::buffer::Unsaved;

use super::TextView;
use crate::ChangeKind;

impl TextView {
    /// What each row shown is marked with: a line written, or, under the line
    /// they followed, lines gone. Nothing for a document with no file.
    pub(crate) fn row_unsaved(&mut self) -> Vec<Option<ChangeKind>> {
        let (Some(first), Some(last)) = (self.spans.first(), self.spans.last()) else {
            return Vec::new();
        };
        let (from, to) = (first.line, last.next);
        let found = self.buffer.unsaved_in(from, to);
        if found.is_empty() {
            return Vec::new();
        }
        let len = self.buffer.len();
        let open_end = len > 0 && self.buffer.read(len - 1, 1) != b"\n";
        self.spans
            .iter()
            .map(|row| {
                // The last line holds the end of the text if no break ends it.
                let holds = |at: u64| {
                    at == row.line
                        || (row.line < at && at < row.next)
                        || (open_end && at == len && row.next == len && row.line < len)
                };
                let mut gone = false;
                for difference in &found {
                    match *difference {
                        Unsaved::Written { from, to } if from == to && holds(from) => {
                            return Some(ChangeKind::Changed);
                        }
                        Unsaved::Written { from, to } if from < row.next && to > row.line => {
                            return Some(ChangeKind::Changed);
                        }
                        // Under the line before; above the first there is
                        // none, so under that one.
                        Unsaved::Gone { at } => {
                            gone |=
                                row.ends_line && at == if at == 0 { row.line } else { row.next };
                        }
                        Unsaved::Written { .. } => {}
                    }
                }
                gone.then_some(ChangeKind::Removed)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(name: &str, text: &str) -> TextView {
        let path =
            std::env::temp_dir().join(format!("y-textedit-unsaved-{}-{name}", std::process::id()));
        std::fs::write(&path, text).unwrap();
        TextView::open(&path).unwrap()
    }

    fn marks(view: &mut TextView) -> Vec<Option<ChangeKind>> {
        view.rows(10);
        view.row_unsaved()
    }

    #[test]
    fn the_rows_of_lines_not_saved_are_marked() {
        const C: Option<ChangeKind> = Some(ChangeKind::Changed);
        const R: Option<ChangeKind> = Some(ChangeKind::Removed);
        let mut view = opened("typed", "one\ntwo\nthree");
        assert_eq!(marks(&mut view), []);
        view.caret = view.buffer.len();
        view.type_text("!");
        assert_eq!(marks(&mut view), [None, None, C]);

        let mut view = opened("gone", "one\ntwo\nthree\n");
        view.buffer.delete(4, 8);
        assert_eq!(marks(&mut view)[..2], [R, None]);
    }
}
