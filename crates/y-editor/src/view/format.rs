//! What a document is, apart from its text: the encoding and line ending it
//! will be saved with, its language, its indentation.

use y_text::encoding::{Encoding, LineEnding, SaveFormat};

use super::TextView;
use crate::language::Language;

impl TextView {
    /// The encoding (and byte-order mark) the next save writes; the text in
    /// memory is not touched.
    pub fn set_encoding(&mut self, encoding: Encoding, bom: bool) {
        self.target.encoding = encoding;
        self.target.bom = bom;
        self.adopt_if_new();
    }

    /// Every line break is made `line_ending` when the text is saved.
    pub fn set_line_ending(&mut self, line_ending: LineEnding) {
        self.target.line_ending = line_ending;
        // Choosing the kind a mixed file is shown as makes them all that.
        self.target.mixed = false;
        self.adopt_if_new();
    }

    /// A document with no file and no text has nothing to convert: it simply
    /// is what was chosen.
    fn adopt_if_new(&mut self) {
        if self.path.is_none() && self.buffer.is_empty() {
            self.format = self.target;
        }
    }

    /// What a save writes. The breaks are kept as they are (a file that
    /// mixes them stays so) unless a kind was chosen, or the file was read
    /// with its CR breaks made LF.
    pub(super) fn save_format(&self) -> SaveFormat {
        let convert = self.target.line_ending != self.format.line_ending
            || self.target.mixed != self.format.mixed
            || self.format.line_ending == LineEnding::Cr;
        SaveFormat {
            encoding: self.target.encoding,
            bom: self.target.bom,
            line_ending: convert.then_some(self.target.line_ending),
        }
    }

    /// The language chosen by hand, else the one the file's name says.
    pub fn language(&self) -> Language {
        self.language.unwrap_or_else(|| {
            self.path.as_deref().map_or(Language::PLAIN, Language::of)
        })
    }

    /// Makes the document `language`, whatever its file is called.
    pub fn set_language(&mut self, language: Language) {
        self.language = Some(language);
        self.measure_again();
    }

    /// Whether Tab writes spaces, and the cells a tab takes.
    pub fn indentation(&self) -> (bool, usize) {
        (self.indent_spaces, self.tab_width)
    }

    /// Tab writes spaces, or a tab: for this document, whatever the settings
    /// say.
    pub fn set_indent_spaces(&mut self, spaces: bool) {
        self.own_spaces = Some(spaces);
        self.indent_spaces = spaces;
    }

    /// The cells a tab takes in this document, whatever the settings say.
    pub fn set_tab_width(&mut self, width: usize) {
        self.own_tab_width = Some(width);
        self.tab_width = width.max(1);
        self.measure_again();
    }

    /// The rows of the text may no longer be where they were.
    fn measure_again(&mut self) {
        self.cache = Default::default();
        self.widest = 0;
        self.top_sub = 0;
        self.upper = None;
        self.want_col = None;
    }
}
