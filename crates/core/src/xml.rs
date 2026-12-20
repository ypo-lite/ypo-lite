//! A small XML reader, for configuration files.
//!
//! Not a general XML processor: no namespaces, no DTD, no entity definitions,
//! no validation. What it does read is the subset a settings file is written
//! in — elements, attributes, text, comments, CDATA, character references and
//! the five predefined entities — and it reports where it gave up, so a typo
//! in a configuration file produces a line number rather than a shrug.
//!
//! That subset is worth roughly two hundred lines and no dependency, which is
//! the whole argument for it. Anything beyond a settings file deserves a real
//! parser instead.
//!
//! ```
//! use y_core::xml::Document;
//!
//! let document = Document::parse(
//!     r#"<config>
//!            <!-- one binding -->
//!            <hotkey key="Win+Space" action="overlay" repeat="false"/>
//!        </config>"#,
//! )
//! .expect("valid");
//!
//! let hotkey = document.root().child("hotkey").expect("present");
//! assert_eq!(hotkey.attr("key"), Some("Win+Space"));
//! assert_eq!(hotkey.attr_bool("repeat"), Some(false));
//! assert_eq!(hotkey.attr("missing"), None);
//! ```
//!
//! # Limitations worth knowing
//!
//! * A `<!DOCTYPE …>` declaration is skipped up to its first `>`, so an
//!   internal subset containing one confuses it.
//! * Nesting is capped at [`MAX_DEPTH`]; a file crafted to recurse deeper is
//!   rejected rather than allowed to overflow the stack.
//! * Text is decoded but not normalised: whitespace is returned as written.
//!
//! # Comments
//!
//! Comments are parsed and kept, but stay out of the way: [`Element::children`]
//! returns elements only, so a reader that does not care never sees them. An
//! editor that must write a file back reads them with
//! [`Element::children_with_comments`] and [`Document::prolog_comments`], and
//! writes them again with [`Writer`].
//! [`kept`] ties them to the entries they go with, for such an editor.
//!
//! A reader that collects warnings instead of aborting (the severity split of
//! the settings files) implements [`Warn`] and gets `warn`, `check`, `flag`
//! and `number` with their messages and line numbers.

use std::fmt;

pub mod edit;
pub mod kept;
mod parse;
mod warn;
mod write;

pub use warn::Warn;
pub use write::Writer;

use parse::Parser;

/// How deep elements may nest before the file is rejected.
///
/// The parser recurses once per level, and a configuration file has no honest
/// reason to go anywhere near this deep.
pub const MAX_DEPTH: usize = 64;

/// Where parsing stopped, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub message: &'static str,
    /// One-based, counted in `\n`.
    pub line: u32,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for Error {}

/// A parsed document.
///
/// Nodes live in one flat arena and are addressed by index, which keeps the
/// tree free of both reference cycles and per-node allocations for links. The
/// root is always the first node.
#[derive(Debug)]
pub struct Document {
    nodes: Vec<NodeData>,
    root: usize,
    /// Comments before and after the root element, in document order.
    prolog: Vec<usize>,
    epilog: Vec<usize>,
}

/// An element or a comment. For a comment, `text` is the comment's text and
/// the other fields are empty.
#[derive(Debug)]
struct NodeData {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<usize>,
    text: String,
    line: u32,
    comment: bool,
    /// An empty line separates this node from the sibling before it.
    blank_before: bool,
}

impl NodeData {
    fn element(name: String, line: u32) -> Self {
        Self {
            name,
            attributes: Vec::new(),
            children: Vec::new(),
            text: String::new(),
            line,
            comment: false,
            blank_before: false,
        }
    }
}

impl Document {
    /// Parses a whole document. The text is expected to be UTF-8 already —
    /// an `encoding` in the XML declaration is not honoured.
    pub fn parse(text: &str) -> Result<Self, Error> {
        Parser::new(text).document()
    }

    /// The root element.
    pub fn root(&self) -> Element<'_> {
        Element {
            document: self,
            index: self.root,
        }
    }

    /// The comments before the root element, in order.
    pub fn prolog_comments(&self) -> impl Iterator<Item = Comment<'_>> {
        self.comments(&self.prolog)
    }

    /// The comments after the root element, in order.
    pub fn epilog_comments(&self) -> impl Iterator<Item = Comment<'_>> {
        self.comments(&self.epilog)
    }

    fn comments<'a>(&'a self, indices: &'a [usize]) -> impl Iterator<Item = Comment<'a>> {
        indices.iter().map(move |&index| Comment {
            document: self,
            index,
        })
    }
}

/// One child of an element, as [`Element::children_with_comments`] yields it.
#[derive(Clone, Copy)]
pub enum Node<'a> {
    Element(Element<'a>),
    Comment(Comment<'a>),
}

/// A comment, cheap to copy.
#[derive(Clone, Copy)]
pub struct Comment<'a> {
    document: &'a Document,
    index: usize,
}

impl<'a> Comment<'a> {
    fn data(&self) -> &'a NodeData {
        &self.document.nodes[self.index]
    }

    /// The comment's text without its delimiters. Surrounding blank space is
    /// trimmed, and the indentation shared by the lines after the first is
    /// removed, so the text reads the same wherever the comment was nested.
    pub fn text(&self) -> &'a str {
        &self.data().text
    }

    /// The line the comment opened on.
    pub fn line(&self) -> u32 {
        self.data().line
    }

    /// Whether an empty line separates it from the node before it.
    pub fn blank_before(&self) -> bool {
        self.data().blank_before
    }
}

/// One element of a [`Document`], cheap to copy.
#[derive(Clone, Copy)]
pub struct Element<'a> {
    document: &'a Document,
    index: usize,
}

impl<'a> Element<'a> {
    fn data(&self) -> &'a NodeData {
        &self.document.nodes[self.index]
    }

    pub fn name(&self) -> &'a str {
        &self.data().name
    }

    /// The line the element opened on — for error messages that point at the
    /// offending element rather than at the file.
    pub fn line(&self) -> u32 {
        self.data().line
    }

    /// The element's text content, entity references resolved, with the text
    /// of any child element left out.
    pub fn text(&self) -> &'a str {
        &self.data().text
    }

    /// Every child element, in document order.
    pub fn children(&self) -> impl Iterator<Item = Element<'a>> {
        let document = self.document;
        self.data()
            .children
            .iter()
            .filter(move |&&index| !document.nodes[index].comment)
            .map(move |&index| Element { document, index })
    }

    /// Every child, elements and comments alike, in document order.
    pub fn children_with_comments(&self) -> impl Iterator<Item = Node<'a>> {
        let document = self.document;
        self.data().children.iter().map(move |&index| {
            if document.nodes[index].comment {
                Node::Comment(Comment { document, index })
            } else {
                Node::Element(Element { document, index })
            }
        })
    }

    /// Whether an empty line separates the element from the node before it
    /// (an element or a comment). `false` for a first child.
    pub fn blank_before(&self) -> bool {
        self.data().blank_before
    }

    /// Every child element with this name, in document order.
    pub fn children_named(&self, name: &str) -> impl Iterator<Item = Element<'a>> {
        self.children().filter(move |child| child.name() == name)
    }

    /// The first child element with this name.
    pub fn child(&self, name: &str) -> Option<Element<'a>> {
        self.children().find(|child| child.name() == name)
    }

    /// Every attribute as written, in document order — for reporting the ones
    /// the application does not recognise, which is usually a typo the user
    /// would rather hear about.
    pub fn attributes(&self) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.data()
            .attributes
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
    }

    /// The value of an attribute, or `None` if it is absent.
    pub fn attr(&self, name: &str) -> Option<&'a str> {
        self.data()
            .attributes
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// A decimal number, or `None` if the attribute is absent *or* not a
    /// number. Callers pick the default with `unwrap_or`, and are free to
    /// tell the two cases apart with [`Element::attr`] when it matters.
    pub fn attr_u32(&self, name: &str) -> Option<u32> {
        self.attr(name)?.trim().parse().ok()
    }

    /// `true`/`yes`/`on`/`1` and `false`/`no`/`off`/`0`, in any case.
    pub fn attr_bool(&self, name: &str) -> Option<bool> {
        match self.attr(name)?.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" | "1" => Some(true),
            "false" | "no" | "off" | "0" => Some(false),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
