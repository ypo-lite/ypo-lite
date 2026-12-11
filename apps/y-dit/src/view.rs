//! What the window shows of a document: where the view starts, the lines
//! from there, the caret, the status text. The text is the [`Buffer`]'s: of
//! the file only the page cache is held.
//!
//! The view always starts at the start of a line (`top`, a byte offset). The
//! scrollbar and the indicators go by bytes first, as `less` does, and by
//! lines as far as the worker (`lineindex`) has got. The caret and the edits
//! are in `view/caret.rs`, the save in `view/save.rs`.

mod caret;
mod save;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use y_dit::buffer::Buffer;
use y_dit::lexer::{self, Span, State, lex_line};
use y_dit::lineindex::LineIndex;
use y_dit::save::Stamp;

/// A line shows this many bytes at most (the rest is cut, see the plan on
/// long lines).
pub const LINE_CAP: usize = 4000;

/// The colour of the first line shown comes from lexing this many bytes before
/// it at most (0.4 ms for 64 KB): a block comment or a string that starts
/// further back is not known. Checkpoints would know, but an edit moves them
/// all; this costs no memory and cannot go stale.
const LOOKBACK: u64 = 64 * 1024;

/// A line to draw: its text (tabs as four spaces) and its coloured runs, as
/// byte offsets in the text.
pub struct Row {
    pub text: String,
    pub spans: Vec<Span>,
}

pub struct TextView {
    buffer: Buffer,
    /// The worker counting the lines of the file as it was read; none for a
    /// document that has no file.
    index: Option<LineIndex>,
    path: Option<PathBuf>,
    /// How the file was when it was read.
    stamp: Option<Stamp>,
    /// The start of the first line shown.
    top: u64,
    /// How many bytes the lines shown span (set by [`TextView::rows`]).
    spanned: u64,
    /// How many lines the window shows, and where each starts (set by
    /// [`TextView::rows`]).
    visible: usize,
    row_starts: Vec<u64>,
    /// Whether the lines are coloured (by the file's extension).
    coloured: bool,
    caret: u64,
    /// The column up and down keep, until another key is used.
    want_col: Option<usize>,
    /// The answer of a save in progress.
    saving: Option<Receiver<io::Result<()>>>,
}

impl TextView {
    fn with(buffer: Buffer, index: Option<LineIndex>, path: Option<PathBuf>) -> Self {
        let stamp = path.as_deref().and_then(|p| Stamp::of(p).ok());
        let coloured = path
            .as_deref()
            .and_then(|p| p.extension())
            .and_then(|e| e.to_str())
            .is_some_and(lexer::handles);
        Self {
            buffer,
            index,
            path,
            stamp,
            top: 0,
            spanned: 0,
            visible: 1,
            row_starts: Vec::new(),
            coloured,
            caret: 0,
            want_col: None,
            saving: None,
        }
    }

    pub fn open(path: &Path) -> io::Result<Self> {
        let buffer = Buffer::open(path)?;
        let index = LineIndex::start(path, buffer.len());
        Ok(Self::with(buffer, Some(index), Some(path.to_path_buf())))
    }

    /// A document with no file and no text.
    pub fn empty() -> Self {
        Self::with(Buffer::empty(), None, None)
    }

    pub fn is_modified(&self) -> bool {
        self.buffer.is_modified()
    }

    /// The lines from the top, `count` of them at most, ready to draw (tabs
    /// as four spaces). A text that ends with a break, or is empty, has a last
    /// empty line, where the caret can be.
    pub fn rows(&mut self, count: usize) -> Vec<Row> {
        let mut rows = Vec::with_capacity(count);
        self.row_starts.clear();
        self.visible = count.max(1);
        let size = self.buffer.len();
        let mut state = if self.coloured { self.state_at(self.top) } else { State::Normal };
        let mut start = self.top;
        while rows.len() < count && start < size {
            let next = self.buffer.next_line_start(start);
            let bytes = self
                .buffer
                .read(start, ((next - start) as usize).min(LINE_CAP));
            let text = String::from_utf8_lossy(&bytes);
            let text = text.trim_end_matches(['\n', '\r']).replace('\t', "    ");
            let mut spans = Vec::new();
            if self.coloured {
                state = lex_line(state, &text, &mut spans);
            }
            rows.push(Row { text, spans });
            self.row_starts.push(start);
            if next <= start {
                break;
            }
            start = next;
        }
        self.spanned = start - self.top;
        let at_end = start >= size && rows.len() < count;
        if at_end && (size == 0 || self.buffer.read(size - 1, 1) == b"\n") {
            rows.push(Row { text: String::new(), spans: Vec::new() });
            self.row_starts.push(size);
        }
        rows
    }

    /// The lexer's state at the start of the line at `at`: lexed from a line
    /// start [`LOOKBACK`] bytes back (or the start of the text).
    fn state_at(&mut self, at: u64) -> State {
        let from = self.buffer.line_start(at.saturating_sub(LOOKBACK));
        let mut state = State::Normal;
        if from >= at {
            return state;
        }
        let bytes = self.buffer.read(from, (at - from) as usize);
        let text = String::from_utf8_lossy(&bytes);
        let mut spans = Vec::new();
        for line in text.split_inclusive('\n') {
            let line = line.trim_end_matches(['\n', '\r']);
            let line = &line[..line.floor_char_boundary(LINE_CAP)];
            spans.clear();
            state = lex_line(state, line, &mut spans);
        }
        state
    }

    /// Where the top is between the start (0) and the last page (1).
    pub fn fraction(&self) -> f64 {
        let room = self.buffer.len().saturating_sub(self.spanned);
        if room == 0 {
            0.0
        } else {
            (self.top as f64 / room as f64).min(1.0)
        }
    }

    /// How much of the text the lines shown are (for the thumb's length).
    pub fn shown_fraction(&self) -> f64 {
        match self.buffer.len() {
            0 => 1.0,
            size => (self.spanned as f64 / size as f64).min(1.0),
        }
    }

    /// Puts the top where the fraction `f` of the text is, at a line's start.
    pub fn scroll_to_fraction(&mut self, f: f64) {
        let room = self.buffer.len().saturating_sub(self.spanned);
        let target = (f.clamp(0.0, 1.0) * room as f64) as u64;
        self.top = self.buffer.line_start(target);
    }

    /// Moves by `lines` lines (negative: up), stopping at the ends.
    pub fn scroll_lines(&mut self, lines: i64) {
        let size = self.buffer.len();
        for _ in 0..lines.unsigned_abs() {
            if lines > 0 {
                let next = self.buffer.next_line_start(self.top);
                if next >= size {
                    break;
                }
                self.top = next;
            } else if self.top == 0 {
                break;
            } else {
                self.top = self.buffer.prev_line_start(self.top);
            }
        }
    }

    /// Whether the worker is still counting lines.
    pub fn indexing(&self) -> bool {
        self.index.as_ref().is_some_and(|i| !i.snapshot().done)
    }

    /// The status bar's text: the line, the lines in all, the column, the
    /// size.
    pub fn status(&mut self) -> String {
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
        let state = if self.saving.is_some() {
            "    Saving…"
        } else if self.is_modified() {
            "    Modified"
        } else {
            ""
        };
        format!(
            "Ln {line} of {total}    Col {column}    {}    {:.0}%{state}",
            size_text(self.buffer.len()),
            self.fraction() * 100.0
        )
    }

    /// `file_lines` of the file, with what the edits added or took away.
    fn lines_now(&self, file_lines: u64) -> u64 {
        (file_lines as i64 + self.buffer.line_delta()).max(1) as u64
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

    #[test]
    fn a_comment_that_starts_above_the_top_colours_the_lines_below() {
        use y_dit::lexer::Kind;
        let path = std::env::temp_dir().join("y-dit-view-colour-test.rs");
        std::fs::write(&path, "/* open\nstill a comment\n*/ let x = 1;\nlet y;\n").unwrap();
        let mut view = TextView::open(&path).unwrap();
        view.scroll_lines(1);
        let rows = view.rows(3);
        let _ = std::fs::remove_file(&path);
        assert_eq!(rows[0].spans[0].kind, Kind::Comment);
        assert_eq!(rows[1].spans[0].kind, Kind::Comment, "up to the closing mark");
        assert_eq!(rows[1].spans[1].kind, Kind::Keyword, "code after the comment ends");
    }

    #[test]
    fn prose_is_not_coloured() {
        let path = std::env::temp_dir().join("y-dit-view-prose-test.txt");
        std::fs::write(&path, "if it is \"so\" for 3 days\n").unwrap();
        let mut view = TextView::open(&path).unwrap();
        let rows = view.rows(1);
        let _ = std::fs::remove_file(&path);
        assert!(rows[0].spans.is_empty());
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
}
