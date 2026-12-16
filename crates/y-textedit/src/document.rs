//! What the window shows of a document: where the view starts, the lines
//! from there, the caret, the status text. The text is the [`Buffer`]'s: of
//! the file only the page cache is held.
//!
//! The view starts at a screen row: a line, or a part of one when the words
//! are wrapped (`document/rows.rs`, measured by `document/line.rs`). The
//! scrollbar and the indicators go by bytes first, as `less` does, and by
//! lines as far as the worker (`lineindex`) has got. The caret and the edits
//! are in `document/caret.rs`, the save in `document/save.rs`.

mod backup;
#[cfg_attr(not(feature = "bookmarks"), path = "document/bookmarks/off.rs")]
mod bookmarks;
mod brackets;
mod caret;
mod comment;
mod detect;
mod find;
mod follow;
mod format;
pub(crate) mod hex;
pub(crate) mod language;
mod line;
mod lines;
mod markdown;
pub(crate) mod marks;
mod multi;
mod pairs;
mod rows;
mod save;
mod status;
mod transform;
mod unsaved;
pub(crate) mod width;
mod words;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use y_text::buffer::Buffer;
use y_text::encoding::{self, Format, LineEnding};
use y_text::lexer::Span;
use y_text::lineindex::LineIndex;
use y_text::save::Stamp;
use y_text::search::Query;

use crate::control::{Options, WrapIndent};
use crate::document::language::Language;
use crate::document::marks::{Mark, Shown};

pub use backup::Restored;
#[cfg(feature = "bookmarks")]
pub use bookmarks::Bookmark;
pub use caret::COPY_MAX;
pub(crate) use lines::Edited;
pub use lines::REWRITE_MAX;
pub use markdown::{CellEdit, Markup};
pub use multi::Direction;
pub use status::{Status, grouped};
pub(crate) use transform::Rewrite;

/// What another program did to the document's file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outside {
    Changed,
    Deleted,
}

/// How a binary file is looked at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BinaryView {
    /// Rows of bytes: their digits and their characters.
    #[default]
    Hex,
    /// Rows of plain ASCII characters only, more bytes in each.
    Binary,
    /// Lines of text, as the file's encoding reads them.
    Plain,
}

impl BinaryView {
    /// The one a toggle goes to.
    pub fn next(self) -> Self {
        match self {
            Self::Hex => Self::Binary,
            Self::Binary => Self::Plain,
            Self::Plain => Self::Hex,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Hex => "Hex",
            Self::Binary => "Binary",
            Self::Plain => "Plain",
        }
    }
}

/// What the document's file holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Nature {
    #[default]
    Text,
    /// Its bytes as they are, not to be changed.
    Binary,
    /// A binary file the user asked to read in an encoding.
    BinaryAsText,
}

impl Nature {
    /// Of a file that `looks_binary`, read in an encoding that was `chosen`.
    fn of(looks_binary: bool, chosen: bool) -> Self {
        match (looks_binary, chosen) {
            (false, _) => Self::Text,
            (true, false) => Self::Binary,
            (true, true) => Self::BinaryAsText,
        }
    }
}

/// Whether the file at `path` is prose: text to read, with no indent to keep.
fn is_prose(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_none_or(|e| {
        ["md", "markdown", "txt", "text", "log"]
            .iter()
            .any(|p| p.eq_ignore_ascii_case(e))
    })
}

/// A row to draw: its text (tabs as spaces) and its coloured runs, as
/// byte offsets in the text.
pub struct Row {
    /// What the row shows of its line, tabs as spaces.
    pub text: String,
    /// The coloured runs of `text`, in order; empty if the file is not code.
    pub spans: Vec<Span>,
    /// The special characters shown in the row.
    pub marks: Vec<Mark>,
    /// The cell of the screen its text starts in (negative: left of it).
    pub x: i64,
}

/// The document and what is shown of it: the text (a [`Buffer`]), the top
/// line, the caret and the selection, the file it came from and the format it
/// will be saved in. No window.
pub struct TextView {
    buffer: Buffer,
    /// The worker counting the lines of the file as it was read; none for a
    /// document that has no file.
    index: Option<LineIndex>,
    path: Option<PathBuf>,
    /// The file the buffer reads: the file itself, or the UTF-8 copy made of
    /// a UTF-16, ANSI or CR file.
    content: Option<PathBuf>,
    /// What the file is, and what a save will make of it (the user may change
    /// the target).
    format: Format,
    target: Format,
    nature: Nature,
    /// How a binary file is looked at.
    binary_view: BinaryView,
    /// On the bytes, the caret is in the column of their characters.
    in_ascii: bool,
    /// How the file was when it was read.
    stamp: Option<Stamp>,
    /// The start of the line the first row shown is of, and where that row
    /// starts in it (0 unless the words are wrapped).
    top: u64,
    top_sub: u64,
    /// How many bytes the rows shown span (set by [`TextView::rows`]).
    spanned: u64,
    /// How many rows the window shows, and which they are (set by
    /// [`TextView::rows`]).
    visible: usize,
    spans: Vec<rows::RowSpan>,
    /// The cells the text area holds across.
    width: usize,
    /// The words are wrapped at that width, and how the next rows start.
    wrap: bool,
    wrap_indent: WrapIndent,
    /// Without wrapping: the column at the left edge, and the widest line
    /// seen.
    left: usize,
    widest: usize,
    /// The caret at this byte is shown at the end of a wrapped row, not at the
    /// start of the next.
    upper: Option<u64>,
    /// What was measured of long or wrapped lines.
    cache: line::Cache,
    /// Where the selection being dragged would land.
    drop: Option<u64>,
    /// The language chosen by hand; else the file's extension says.
    language: Option<Language>,
    /// Indentation chosen for this document, over the settings'.
    own_spaces: Option<bool>,
    own_tab_width: Option<usize>,
    /// Whether code is coloured.
    colours: bool,
    /// The cells a tab takes.
    tab_width: usize,
    /// The special characters shown.
    shown: Shown,
    /// Tab and the indent of a block write spaces.
    indent_spaces: bool,
    caret: u64,
    /// The other end of the selection, when there is one: the text between it
    /// and the caret. Two offsets, whatever the size of the selection.
    anchor: Option<u64>,
    /// The other carets, or the column, when there are any
    /// (`document/multi.rs`).
    multi: multi::Multi,
    /// What the file's own lines say of its indentation (`document/detect.rs`).
    detected: Option<detect::Indent>,
    /// Brackets and quotes bring their closing ones (`document/pairs.rs`).
    auto_close: bool,
    continue_lists: bool,
    paste_link: bool,
    /// The column up and down keep, until another key is used.
    want_col: Option<usize>,
    /// The answer of a save in progress.
    saving: Option<Receiver<io::Result<()>>>,
    /// The file that save writes: the document's once it has.
    save_target: Option<PathBuf>,
    outside: Option<Outside>,
    /// The text is not to be changed: asked for, or a large file. A binary
    /// file is not either way ([`TextView::is_read_only`]).
    read_only: bool,
    /// What is added to the file is shown as it comes (`document/follow.rs`).
    following: bool,
    /// What is marked on the lines shown (the host's search).
    highlight: Option<Query>,
}

impl TextView {
    /// Gives back the pages of the file kept for reading it again.
    pub(crate) fn rest(&mut self) {
        self.buffer.drop_cache();
    }

    fn with(
        buffer: Buffer,
        index: Option<LineIndex>,
        path: Option<PathBuf>,
        content: Option<PathBuf>,
        format: Format,
    ) -> Self {
        let stamp = path.as_deref().and_then(|p| Stamp::of(p).ok());
        Self {
            buffer,
            index,
            path,
            content,
            format,
            target: format,
            nature: Nature::Text,
            binary_view: BinaryView::Hex,
            in_ascii: false,
            stamp,
            top: 0,
            top_sub: 0,
            spanned: 0,
            visible: 1,
            spans: Vec::new(),
            // Not painted yet: nothing is scrolled across.
            width: 10_000,
            wrap: false,
            wrap_indent: WrapIndent::Auto,
            left: 0,
            widest: 0,
            upper: None,
            cache: line::Cache::default(),
            drop: None,
            language: None,
            own_spaces: None,
            own_tab_width: None,
            colours: true,
            tab_width: 4,
            shown: Shown::default(),
            indent_spaces: false,
            caret: 0,
            anchor: None,
            multi: multi::Multi::default(),
            detected: None,
            auto_close: false,
            continue_lists: false,
            paste_link: false,
            want_col: None,
            saving: None,
            save_target: None,
            outside: None,
            read_only: false,
            following: false,
            highlight: None,
        }
    }

    /// The document of the file at `path`, as it is now (nothing is read
    /// whole), with the lines being counted on a worker.
    ///
    /// # Errors
    ///
    /// The file cannot be opened or read.
    pub fn open(path: &Path) -> io::Result<Self> {
        let opened = encoding::open_text(path)?;
        let index = LineIndex::start(&opened.content, opened.buffer.len());
        let content = Some(opened.content);
        let path = Some(path.to_path_buf());
        let mut view = Self::with(opened.buffer, Some(index), path, content, opened.format);
        view.nature = Nature::of(opened.binary, false);
        if !view.is_binary() {
            view.detected = view.detect_indent();
        }
        Ok(view)
    }

    /// A document with no file and no text.
    pub fn empty() -> Self {
        Self::empty_as(Format::NEW)
    }

    /// A document with no file and no text, to be saved in `format`.
    pub fn empty_as(format: Format) -> Self {
        Self::with(Buffer::empty(), None, None, None, format)
    }

    /// How tabs take room and are typed, and whether code is coloured.
    pub(crate) fn set_layout(&mut self, options: &Options) {
        // Chosen for this document, else seen in it, else the settings'.
        let seen = self.detected.filter(|_| options.detect_indent);
        let width = self.own_tab_width.or(seen.and_then(|s| s.1));
        self.tab_width = width.unwrap_or(options.tab_width).max(1);
        let spaces = self.own_spaces.or(seen.map(|s| s.0));
        self.indent_spaces = spaces.unwrap_or(options.indent_spaces);
        self.auto_close = options.auto_close;
        self.continue_lists = options.continue_lists;
        self.paste_link = options.paste_link;
        self.colours = options.colours;
        self.shown = Shown {
            whitespace: options.show_whitespace,
            eol: options.show_eol,
            control: options.show_control,
        };
        self.want_col = None;
        self.widest = 0;
        self.wrap_indent = options.wrap_indent;
        if self.wrap != options.wrap {
            self.wrap = options.wrap;
            self.top_sub = 0;
            self.left = 0;
            self.upper = None;
            self.reveal();
        }
    }

    /// Whether a wrapped line goes on under its indent: asked for, or left to
    /// the kind of file (not for prose, nor a document with no file).
    fn wrap_indents(&self) -> bool {
        match self.wrap_indent {
            WrapIndent::Indent => true,
            WrapIndent::Left => false,
            WrapIndent::Auto => match self.language {
                Some(language) => language.is_code(),
                None => self.path.as_deref().is_some_and(|p| !is_prose(p)),
            },
        }
    }

    /// The Tab key: a tab, or the spaces up to the next indent.
    pub(crate) fn type_tab(&mut self) {
        if self.is_multi() {
            self.tab_at_carets();
        } else if self.indent_spaces {
            let column = self.selection_start_column();
            self.type_text(&" ".repeat(self.tab_width - column % self.tab_width));
        } else {
            self.type_text("\t");
        }
    }

    /// The text being edited, for whoever reads it (a preview takes it as its
    /// `TextSource`).
    pub fn buffer_mut(&mut self) -> &mut Buffer {
        &mut self.buffer
    }

    /// The document's file, if it has one.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The byte where the first row shown starts.
    pub fn top_byte(&self) -> u64 {
        self.top + self.top_sub
    }

    /// The file is shown byte for byte, read-only.
    pub fn is_binary(&self) -> bool {
        self.nature == Nature::Binary
    }

    /// The file looks binary and is read in an encoding because that was
    /// asked for: what a host remembers to open it so again.
    pub fn is_binary_as_text(&self) -> bool {
        self.nature == Nature::BinaryAsText
    }

    /// The text was edited, or the format it will be saved in was changed.
    pub fn is_modified(&self) -> bool {
        self.buffer.is_modified() || self.target != self.format
    }

    /// The text has no byte.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// There is an edit to take back.
    pub fn can_undo(&self) -> bool {
        self.buffer.can_undo()
    }

    /// There is an undone edit to do again.
    pub fn can_redo(&self) -> bool {
        self.buffer.can_redo()
    }

    /// What the file is now (as read).
    pub fn format(&self) -> Format {
        self.format
    }

    /// The encoding, mark and line ending a save writes.
    pub fn target(&self) -> Format {
        self.target
    }

    /// The break Enter types: the file's own (a CR file is read with LF).
    pub fn typed_break(&self) -> &'static str {
        if self.format.line_ending == LineEnding::CrLf {
            "\r\n"
        } else {
            "\n"
        }
    }

    /// Text from the clipboard: its breaks are made the file's.
    pub(crate) fn type_pasted(&mut self, text: &str) {
        if self.is_multi() {
            self.paste_at_carets(text);
            return;
        }
        let same = text.replace("\r\n", "\n").replace('\r', "\n");
        let same = if self.typed_break() == "\n" {
            same
        } else {
            same.replace('\n', "\r\n")
        };
        self.type_text(&same);
    }

    /// The bytes of the text.
    pub fn len(&self) -> u64 {
        self.buffer.len()
    }

    /// The rows a page moves by: those shown, less one.
    pub(crate) fn page_rows(&self) -> u64 {
        (self.visible as u64).saturating_sub(1).max(1)
    }

    /// Whether the words are wrapped: not where bytes are shown.
    fn wraps(&self) -> bool {
        self.wrap && !self.shows_bytes()
    }

    /// The start of the row a view at byte `at` starts with.
    fn top_for(&mut self, at: u64) -> u64 {
        let at = at.min(self.buffer.len());
        if self.shows_bytes() {
            self.hex_row_of(at) * self.per_row()
        } else {
            self.buffer.line_start(at)
        }
    }

    /// Whether the worker is still counting lines.
    pub fn indexing(&self) -> bool {
        self.index.as_ref().is_some_and(|i| !i.snapshot().done)
    }

    /// The lines of the text, estimated while they are being counted.
    pub fn total_lines(&self) -> u64 {
        self.lines_now(self.index.as_ref().map_or(1, LineIndex::estimate))
    }

    /// `file_lines` of the file, with what the edits added or took away.
    fn lines_now(&self, file_lines: u64) -> u64 {
        (file_lines as i64 + self.buffer.line_delta()).max(1) as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use y_text::encoding::Encoding;

    #[test]
    fn a_comment_that_starts_above_the_top_colours_the_lines_below() {
        use y_text::lexer::Kind;
        let path = std::env::temp_dir().join("y-dit-view-colour-test.rs");
        std::fs::write(&path, "/* open\nstill a comment\n*/ let x = 1;\nlet y;\n").unwrap();
        let mut view = TextView::open(&path).unwrap();
        view.scroll_lines(1);
        let rows = view.rows(3);
        let _ = std::fs::remove_file(&path);
        assert_eq!(rows[0].spans[0].kind, Kind::Comment);
        assert_eq!(
            rows[1].spans[0].kind,
            Kind::Comment,
            "up to the closing mark"
        );
        assert_eq!(
            rows[1].spans[1].kind,
            Kind::Keyword,
            "code after the comment ends"
        );
    }

    #[test]
    fn enter_and_paste_follow_the_files_line_ending() {
        let path = std::env::temp_dir().join("y-dit-view-crlf-test.txt");
        std::fs::write(&path, "a\r\nb\r\n").unwrap();
        let mut view = TextView::open(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(view.format().line_ending, LineEnding::CrLf);
        view.move_doc_end();
        view.type_break(false);
        view.type_pasted("x\ny\rz");
        assert_eq!(view.buffer.read(0, 100), b"a\r\nb\r\n\r\nx\r\ny\r\nz");
    }

    #[test]
    fn a_new_format_is_a_change_that_a_save_writes() {
        let path = std::env::temp_dir().join("y-dit-view-format-test.txt");
        std::fs::write(&path, "a\nb\n").unwrap();
        let mut view = TextView::open(&path).unwrap();
        assert!(!view.is_modified());
        assert_eq!(
            view.save_format().line_ending,
            None,
            "breaks are kept as they are"
        );
        view.set_line_ending(LineEnding::CrLf);
        view.set_encoding(Encoding::Utf16Le, true);
        assert!(view.is_modified());
        view.begin_save().unwrap();
        while view.poll_save().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let written = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let expected: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("a\r\nb\r\n".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(written, expected);
        assert!(!view.is_modified(), "read again as it is now");
        assert_eq!(view.format().encoding, Encoding::Utf16Le);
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
}
