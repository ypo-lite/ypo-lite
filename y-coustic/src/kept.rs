//! What a save must give back besides the values: the comments of the file,
//! the attributes y-coustic does not read, and the elements it could not use.
//!
//! The pieces ([`Note`], [`Part`], [`Section`], reading and writing them) are
//! `y_core::xml::kept`, shared with y-plore; see there for the model (a
//! comment goes with the entry that follows it, list tails, unusable elements
//! kept as comments). What is y-coustic's is the shape: [`Kept`], its sections
//! and lists, and [`GroupPart`] for `<keys>` groups.
//!
//! The typed settings (`Settings::hotkeys`, `controls`, `mouse`, the section
//! structs) stay exactly what the application reads; the lists of `Kept` are
//! parallel to them (`Kept::hotkeys[i]` is about `Settings::hotkeys[i]`;
//! `Kept::keys[g].layers[l]` about the layer `l` of the group `g`). Every edit
//! that inserts, removes or moves an entry does the same to its [`Part`] (see
//! `crate::edit`); a part that is missing reads as empty, so a list edited
//! without them loses nothing but the comments of the entries it touched.

pub use y_core::xml::kept::{
    Note, Part, Section, element_xml, inner_notes, notes_of, open_entry, unknown_attributes, walk,
    write_extra, write_notes,
};

/// A `<keys>` group: its own [`Part`], the [`Part`]s of its `<layer>` children
/// (parallel to the group's layers, when it has any) and the comments after the
/// last of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GroupPart {
    /// The group's own element.
    pub part: Part,
    /// The `<layer>` children.
    pub layers: Vec<Part>,
    /// The comments after the last child.
    pub tail: Vec<Note>,
}

impl GroupPart {
    /// Whether nothing is kept for the group.
    pub fn is_empty(&self) -> bool {
        self.part.is_empty() && self.layers.is_empty() && self.tail.is_empty()
    }
}

/// The names of the section elements, in the order they are written.
pub const SECTIONS: &[&str] = &[
    "volume", "watch", "controls", "hotkeys", "mouse", "tray", "mixer", "hud", "colors",
];

/// The sections whose children are entries of their own.
pub const LISTS: &[&str] = &["controls", "hotkeys", "mouse"];

/// Everything a save gives back that is not a value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    /// Comments before the root element, and after it.
    pub prolog: Vec<Note>,
    /// Comments after the root element.
    pub epilog: Vec<Note>,
    /// Comments (and unusable elements) after the last section.
    pub root_tail: Vec<Note>,
    /// By element name, see [`SECTIONS`]. A section the file does not have is
    /// not here.
    pub sections: Vec<(String, Section)>,
    /// Parallel to `Controls::keys`, `Settings::hotkeys` and `Settings::mouse`.
    pub keys: Vec<GroupPart>,
    /// One part per single `<hotkey>`, parallel to `Settings::hotkeys`.
    pub hotkeys: Vec<Part>,
    /// One part per `<wheel>` or `<button>`, parallel to `Settings::mouse`.
    pub mouse: Vec<Part>,
}

impl Kept {
    /// What is kept for the section called `name`, if the file had one.
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, section)| section)
    }

    /// What is kept for the section called `name`, added empty when the file had none.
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

    /// How many comments there are in all: the number a round trip must keep.
    pub fn comment_count(&self) -> usize {
        let parts = |parts: &[Part]| parts.iter().map(|part| part.lead.len()).sum::<usize>();
        self.prolog.len()
            + self.epilog.len()
            + self.root_tail.len()
            + self
                .sections
                .iter()
                .map(|(_, section)| section.part.lead.len() + section.tail.len())
                .sum::<usize>()
            + self
                .keys
                .iter()
                .map(|group| group.part.lead.len() + parts(&group.layers) + group.tail.len())
                .sum::<usize>()
            + parts(&self.hotkeys)
            + parts(&self.mouse)
    }
}
