//! What the host's settings choose of the editor: the font, and how tabs and
//! colours are shown and typed.

use super::{Face, LanguageFont, TextEdit};

/// Where the rows of a wrapped line start, after the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WrapIndent {
    /// Under the line's indent in code, at the left edge in prose (Markdown,
    /// plain text, a document with no file).
    #[default]
    Auto,
    /// Under the line's indent.
    Indent,
    /// At the left edge.
    Left,
}

/// The editor's settings, given to each document ([`TextEdit::set_options`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    /// The face of the text.
    pub face: Face,
    /// The languages that have some of their own.
    pub fonts: Vec<LanguageFont>,
    /// The cells a tab takes, and the width of one indent.
    pub tab_width: usize,
    /// Tab and the indent of a block write spaces rather than a tab.
    pub indent_spaces: bool,
    /// Enter keeps the line's indent and Shift+Enter does not; the other way
    /// round if `false`.
    pub auto_indent: bool,
    /// Brackets and quotes bring their closing ones.
    pub auto_close: bool,
    /// In Markdown, Enter goes on with a list or a quote.
    pub continue_lists: bool,
    /// In Markdown, an address pasted over words makes a link of them.
    pub paste_link: bool,
    /// A file of code is indented as its own lines are.
    pub detect_indent: bool,
    /// The caret's line is marked.
    pub current_line: bool,
    /// Code is coloured, by the file's extension.
    pub colours: bool,
    /// The lines are numbered, in a margin left of the text.
    pub line_numbers: bool,
    /// The margin marks the lines that are not saved.
    pub changed_lines: bool,
    /// Long lines go on the next rows rather than off the window.
    pub wrap: bool,
    /// Where those rows start.
    pub wrap_indent: WrapIndent,
    /// Spaces and tabs are shown.
    pub show_whitespace: bool,
    /// Each line shows the kind of its break.
    pub show_eol: bool,
    /// Control and invisible characters are named.
    pub show_control: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            face: Face::default(),
            fonts: Vec::new(),
            tab_width: 4,
            indent_spaces: false,
            auto_indent: true,
            auto_close: false,
            continue_lists: true,
            paste_link: true,
            detect_indent: true,
            current_line: true,
            colours: true,
            line_numbers: true,
            changed_lines: true,
            wrap: false,
            wrap_indent: WrapIndent::Auto,
            show_whitespace: false,
            show_eol: false,
            show_control: false,
        }
    }
}

impl TextEdit {
    /// Applies `options`; the next paint shows them.
    pub fn set_options(&mut self, options: &Options) {
        self.face = options.face.clone();
        self.fonts = options.fonts.clone();
        self.line_numbers = options.line_numbers;
        self.changed_lines = options.changed_lines;
        self.current_line = options.current_line;
        self.auto_indent = options.auto_indent;
        self.view.set_layout(options);
    }
}
