//! What an editor's save must give back besides the values: the comments of
//! the file, the attributes the program does not read, and the elements it
//! could not use. Shared by the apps whose settings app writes their file
//! (y-coustic, y-plore); y-pop keeps its own, a tree shaped by its menus.
//!
//! An app keeps its typed settings exactly as the program reads them, and a
//! `Kept` of its own beside them (the shape of its file: its sections, its
//! lists) made of the pieces here. A program that only runs never looks at it;
//! the editor writes it all back.
//!
//! **The model, deliberately simple:** a comment in a list belongs to the
//! entry that follows it ([`Part::lead`]) and travels with it when the entry
//! moves; there is no "free" comment that stays in place. One blank line
//! before a comment, or between a comment and its entry, is remembered, so the
//! grouping of the file survives. Comments after the last entry of a list are
//! the list's *tail*.
//!
//! An element the program cannot use (an unknown one, a wrong one, a second
//! copy) becomes a comment holding its own XML ([`element_xml`]), ahead of the
//! entry that follows, and is reported once as a warning by the app. A comment
//! is read as a comment on the next load, so the file settles after the first
//! save and the warning does not come back.
//!
//! ```
//! use y_core::xml::{Document, Writer, kept};
//!
//! let document = Document::parse(
//!     "<list>\n  <!-- mine -->\n  <item a=\"1\" b=\"2\"/>\n  <bad/>\n</list>",
//! )
//! .unwrap();
//! let (items, tail) = kept::walk(document.root(), |element| {
//!     (element.name() == "item").then(|| (element.attr("a").unwrap().to_owned(), &["a"][..]))
//! });
//! assert_eq!(items[0].0, "1");
//! assert_eq!(items[0].1.lead[0].text, "mine");
//! assert_eq!(items[0].1.extra, [("b".to_owned(), "2".to_owned())]);
//! assert_eq!(tail[0].text, "<bad/>");
//!
//! let mut writer = Writer::new();
//! writer.open("list");
//! for (a, part) in &items {
//!     kept::open_entry(&mut writer, "item", Some(part));
//!     writer.attr("a", a);
//!     kept::write_extra(&mut writer, Some(part));
//!     writer.close();
//! }
//! kept::write_notes(&mut writer, &tail);
//! writer.close();
//! let text = writer.finish();
//! assert!(text.contains("<!-- mine -->") && text.contains("b=\"2\""));
//! ```

use super::{Comment, Element, Node, Writer};

/// One comment: its text, and whether an empty line came before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub blank_before: bool,
}

impl Note {
    pub fn new(text: impl Into<String>, blank_before: bool) -> Self {
        Self {
            text: text.into(),
            blank_before,
        }
    }

    /// A comment of the file, as read.
    pub fn of(comment: Comment<'_>) -> Self {
        Self::new(comment.text(), comment.blank_before())
    }

    /// An element that cannot be used, kept as a comment of its XML.
    pub fn of_element(element: Element<'_>) -> Self {
        Self::new(element_xml(element), element.blank_before())
    }
}

/// What goes with one element: the comments above it, whether an empty line
/// separates it from them (or from the sibling above, with no comments), and
/// the attributes the program does not read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    pub lead: Vec<Note>,
    pub blank_before: bool,
    pub extra: Vec<(String, String)>,
}

impl Part {
    /// `element`'s part: `lead` above it, the attributes not in `known`.
    pub fn of(element: Element<'_>, lead: Vec<Note>, known: &[&str]) -> Self {
        Self {
            lead,
            blank_before: element.blank_before(),
            extra: unknown_attributes(element, known),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.lead.is_empty() && !self.blank_before && self.extra.is_empty()
    }
}

/// One section element: its [`Part`], and the comments inside it after its
/// last entry (all of its comments, for a section with no entries).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Section {
    pub part: Part,
    pub tail: Vec<Note>,
}

/// The comments of an iterator of them, as notes.
pub fn notes_of<'a>(comments: impl Iterator<Item = Comment<'a>>) -> Vec<Note> {
    comments.map(Note::of).collect()
}

/// The comments directly inside `element` (its elements are left out).
pub fn inner_notes(element: Element<'_>) -> Vec<Note> {
    notes_of(
        element
            .children_with_comments()
            .filter_map(|node| match node {
                Node::Comment(comment) => Some(comment),
                Node::Element(_) => None,
            }),
    )
}

/// The entries of a list element, each with what goes with it. `read` gives
/// the value and the attributes it reads, or `None` (after its own warning):
/// the element is then kept as a comment, ahead of the next entry. The second
/// value is the comments after the last entry.
pub fn walk<T>(
    list: Element<'_>,
    mut read: impl FnMut(Element<'_>) -> Option<(T, &'static [&'static str])>,
) -> (Vec<(T, Part)>, Vec<Note>) {
    let mut items = Vec::new();
    let mut pending: Vec<Note> = Vec::new();
    for node in list.children_with_comments() {
        match node {
            Node::Comment(comment) => pending.push(Note::of(comment)),
            Node::Element(element) => match read(element) {
                Some((value, known)) => {
                    let part = Part::of(element, std::mem::take(&mut pending), known);
                    items.push((value, part));
                }
                None => pending.push(Note::of_element(element)),
            },
        }
    }
    (items, pending)
}

/// The attributes of `element` that are not in `known`.
pub fn unknown_attributes(element: Element<'_>, known: &[&str]) -> Vec<(String, String)> {
    element
        .attributes()
        .filter(|(name, _)| !known.contains(name))
        .map(|(name, value)| (name.to_owned(), value.to_owned()))
        .collect()
}

/// `element` as the XML it was written as, for a comment: its attributes and
/// its child elements, one line each. Text and comments inside it are not kept.
pub fn element_xml(element: Element<'_>) -> String {
    let mut writer = Writer::new();
    write_element(&mut writer, element);
    writer.finish().trim().to_owned()
}

fn write_element(writer: &mut Writer, element: Element<'_>) {
    writer.open(element.name());
    for (name, value) in element.attributes() {
        writer.attr(name, value);
    }
    for child in element.children() {
        write_element(writer, child);
    }
    writer.close();
}

/// `notes` at the writer's depth.
pub fn write_notes(writer: &mut Writer, notes: &[Note]) {
    for note in notes {
        if note.blank_before {
            writer.blank_line();
        }
        writer.comment(&note.text);
    }
}

/// The start of an entry: its comments, the empty line it carried, its tag.
pub fn open_entry(writer: &mut Writer, name: &str, part: Option<&Part>) {
    if let Some(part) = part {
        write_notes(writer, &part.lead);
        if part.blank_before {
            writer.blank_line();
        }
    }
    writer.open(name);
}

/// The attributes the program does not read, at the end of the start tag.
pub fn write_extra(writer: &mut Writer, part: Option<&Part>) {
    if let Some(part) = part {
        for (name, value) in &part.extra {
            writer.attr(name, value);
        }
    }
}
