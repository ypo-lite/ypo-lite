//! What a save of `y-plore.xml` gives back besides the values (Phase 1 of
//! `apps/y-plore-config/docs/design/architecture.md`): the comments, the attributes
//! y-plore does not read, and the elements it could not use. The pieces are
//! `y_core::xml::kept` (see there for the model: a comment goes with the entry
//! that follows it); this is the shape of y-plore's file.
//!
//! It is in [`Loaded`](super::Loaded), not in [`Settings`](super::Settings):
//! the running y-plore never writes the file, so its windows do not carry the
//! comments. The editor keeps the two side by side.
//!
//! The lists are parallel to the typed ones: `icons[i]` goes with
//! `catalog.icons[i]`, `colors` with `catalog.colors`, `file_types` with
//! `list.types`. `<marks>` and `<git>` have entries of a fixed set (a kind, a
//! state): their parts are by that key. Every edit that inserts, removes or
//! moves an entry does the same to its part (see `edit`); a missing part reads
//! as empty.
//!
//! **Simplification, deliberate:** a `<state>` and a `<mark>` are written in
//! a fixed order (the states' order of urgency; cut, then copy), not in the
//! file's; each keeps its comments.

pub use y_core::xml::kept::{Note, Part, Section};

use crate::vcs::status::State;

/// The section elements of `y-plore.xml`, in the order they are written.
pub const SECTIONS: &[&str] = &[
    "operations",
    "tabs",
    "start-page",
    "session",
    "instance",
    "recent",
    "sidebar",
    "quick-jump",
    "path-bar",
    "list",
    "file-types",
    "second-pane",
    "keys",
    "open-with",
    "marks",
    "icons",
    "colors",
    "git",
];

/// The sections whose children are entries: their comments go with the
/// entries, the rest is the section's tail.
pub const LISTS: &[&str] = &[
    "file-types",
    "keys",
    "open-with",
    "marks",
    "icons",
    "colors",
    "git",
];

/// Everything a save gives back that is not a value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// Comments before the root element, and after it.
    pub prolog: Vec<Note>,
    pub epilog: Vec<Note>,
    /// Comments (and unusable elements) after the last section.
    pub root_tail: Vec<Note>,
    /// By element name, see [`SECTIONS`]; a section the file does not have is
    /// not here.
    pub sections: Vec<(String, Section)>,
    /// Parallel to `catalog.icons`, `catalog.colors` and `list.types`.
    pub icons: Vec<Part>,
    pub colors: Vec<Part>,
    pub file_types: Vec<Part>,
    /// Parallel to `keys`.
    pub keys: Vec<Part>,
    /// Parallel to `open_with`.
    pub open_with: Vec<Part>,
    /// `<mark>`: true for the cut one.
    pub marks: Vec<(bool, Part)>,
    /// `<state>`, by its state.
    pub states: Vec<(State, Part)>,
}

impl Kept {
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, section)| section)
    }

    pub fn section_mut(&mut self, name: &str) -> &mut Section {
        let at = match self.sections.iter().position(|(known, _)| known == name) {
            Some(at) => at,
            None => {
                self.sections.push((name.to_owned(), Section::default()));
                self.sections.len() - 1
            }
        };
        &mut self.sections[at].1
    }

    pub fn mark(&self, cut: bool) -> Option<&Part> {
        self.marks.iter().find(|(c, _)| *c == cut).map(|(_, p)| p)
    }

    pub fn state(&self, state: State) -> Option<&Part> {
        self.states
            .iter()
            .find(|(s, _)| *s == state)
            .map(|(_, p)| p)
    }

    /// How many comments there are in all: the number a round trip keeps.
    pub fn comment_count(&self) -> usize {
        let parts = |parts: &mut dyn Iterator<Item = &Part>| -> usize {
            parts.map(|part| part.lead.len()).sum()
        };
        self.prolog.len()
            + self.epilog.len()
            + self.root_tail.len()
            + self
                .sections
                .iter()
                .map(|(_, s)| s.part.lead.len() + s.tail.len())
                .sum::<usize>()
            + parts(&mut self.icons.iter())
            + parts(&mut self.colors.iter())
            + parts(&mut self.file_types.iter())
            + parts(&mut self.keys.iter())
            + parts(&mut self.open_with.iter())
            + parts(&mut self.marks.iter().map(|(_, p)| p))
            + parts(&mut self.states.iter().map(|(_, p)| p))
    }
}
