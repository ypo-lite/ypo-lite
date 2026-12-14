//! A theme file to be written back, as [`super::file`] does the settings.

use std::io;
use std::path::Path;

use y_core::xml::kept::{self, Note, Part};
use y_core::xml::{self, Document, Node, Warn, Writer};

use super::Reader;
use super::theme::{ColorsRule, ThemeText};
use super::write::{self, List, Was};

/// A theme file as read, to be edited and written back.
#[derive(Clone, Debug)]
pub struct ThemeDocument {
    /// What is edited; the rules through [`ThemeDocument::rules`].
    pub theme: ThemeText,
    base_was: bool,
    prolog: Vec<Note>,
    epilog: Vec<Note>,
    /// The root element's own: its attributes in `extra`.
    root: Part,
    rules: Vec<Was<ColorsRule>>,
    tail: Vec<Note>,
}

impl ThemeDocument {
    /// The theme file `text`, and what is wrong with it.
    ///
    /// # Errors
    ///
    /// The text is not XML.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), xml::Error> {
        let document = Document::parse(text)?;
        let root = document.root();
        let mut reader = Reader::default();
        let dark = reader.base(root);
        let (mut theme, mut rules, mut pending) = (Vec::new(), Vec::new(), Vec::new());
        for node in root.children_with_comments() {
            let element = match node {
                Node::Comment(comment) => {
                    pending.push(Note::of(comment));
                    continue;
                }
                Node::Element(element) => element,
            };
            match reader.theme_entry(element) {
                Some(rule) => {
                    let part = Part::of(element, std::mem::take(&mut pending), &[]);
                    theme.push(rule);
                    rules.push(Was::read(part, rule));
                }
                None => pending.push(Note::of_element(element)),
            }
        }
        let file = Self {
            theme: ThemeText { dark, rules: theme },
            base_was: dark,
            prolog: kept::notes_of(document.prolog_comments()),
            epilog: kept::notes_of(document.epilog_comments()),
            root: Part::of(root, Vec::new(), &[]),
            rules,
            tail: pending,
        };
        let warnings = std::mem::take(reader.warnings_mut());
        Ok((file, warnings))
    }

    /// Its `<colors>`, to add to, take from or reorder.
    pub fn rules(&mut self) -> List<'_, ColorsRule> {
        List::new(&mut self.theme.rules, &mut self.rules)
    }

    /// The text of the file.
    pub fn to_xml(&self) -> String {
        let base = |dark: bool| {
            vec![(
                "base",
                Some(if dark { "dark" } else { "light" }.to_string()),
            )]
        };
        let mut w = Writer::new();
        w.declaration();
        kept::write_notes(&mut w, &self.prolog);
        w.open("theme");
        let root = write::merged(
            &self.root.extra,
            Some(&base(self.base_was)),
            &base(self.theme.dark),
        );
        write::write_attributes(&mut w, &root);
        for (rule, was) in self.theme.rules.iter().zip(&self.rules) {
            write::entry(&mut w, "colors", rule, was, ColorsRule::attributes);
        }
        kept::write_notes(&mut w, &self.tail);
        w.close();
        kept::write_notes(&mut w, &self.epilog);
        w.finish()
    }

    /// Writes [`ThemeDocument::to_xml`] to `path` ([`write::save`]).
    ///
    /// # Errors
    ///
    /// The file cannot be written; what was there is then as it was.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        write::save(path, &self.to_xml())
    }
}
