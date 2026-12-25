//! The settings file to be written back: [`SettingsFile`] is the settings
//! with what else the file held (comments, unknown attributes, unusable
//! elements as comments, the order of its elements), for the settings app.
//!
//! A value that was not changed is written as it was spelled, and a setting
//! the file did not say is not added.

use std::io;
use std::path::Path;

use y_core::keys::{KeyEntry, KeyList, KeyTable, Keys};
use y_core::xml::kept::{self, Note, Part, Section};
use y_core::xml::{self, Document, Element, Node, Warn, Writer};
use y_textedit::LanguageFont;

use super::attributes::{self, SECTIONS};
use super::tabicons::IconRule;
use super::theme::ColorsRule;
use super::write::{self, List, Was, merged};
use super::{HostSection, Reader, Settings};
use crate::commands::{self, Command};
use crate::identity::names;

#[derive(Clone, Debug, Default)]
pub(super) struct Kept {
    prolog: Vec<Note>,
    epilog: Vec<Note>,
    /// The root element's attributes.
    root: Vec<(String, String)>,
    /// After the last section.
    tail: Vec<Note>,
    /// The elements under the root that were read, by name, in their order.
    order: Vec<String>,
    /// By name. A part's `extra` is all the attributes the element had.
    sections: Vec<(String, Section)>,
    colors: Vec<Was<ColorsRule>>,
    languages: Vec<Was<LanguageFont>>,
    keys: Vec<Was<KeyEntry<Command>>>,
    icons: Vec<Was<IconRule>>,
}

/// `<keys>` as the settings app changes it.
impl KeyList<Command> for SettingsFile {
    fn entries(&self) -> &[KeyEntry<Command>] {
        &self.settings.key_entries
    }

    fn replace_keys(&mut self, at: usize, keys: Vec<Keys>) {
        self.settings.key_entries[at].keys = keys;
    }

    fn remove_entry(&mut self, at: usize) {
        self.keys().remove(at);
    }

    fn add_entry(&mut self, entry: KeyEntry<Command>) {
        self.keys().push(entry);
    }

    fn table(&self) -> KeyTable<Command> {
        commands::table(&self.settings.key_entries).0
    }

    fn defaults_of(&self, action: Command) -> Vec<Keys> {
        commands::defaults_of(action)
    }

    fn accepts(&self, keys: Keys) -> bool {
        commands::is_shortcut(keys)
    }
}

/// What a section holds that is no entry of it.
fn inside(element: Element<'_>, reader: &mut Reader) -> Vec<Note> {
    let name = element.name();
    element
        .children_with_comments()
        .map(|node| match node {
            Node::Comment(comment) => Note::of(comment),
            Node::Element(child) => {
                reader.warn(
                    child,
                    format!("<{}> is not expected in <{name}>", child.name()),
                );
                Note::of_element(child)
            }
        })
        .collect()
}

/// The entries read, what was with each set aside.
fn split<T: Clone>(read: Vec<(T, Part)>, kept: &mut Vec<Was<T>>) -> Vec<T> {
    read.into_iter()
        .map(|(entry, part)| {
            kept.push(Was::read(part, entry.clone()));
            entry
        })
        .collect()
}

pub(super) fn read(text: &str) -> Result<(Settings, Kept, Vec<String>), xml::Error> {
    let document = Document::parse(text)?;
    let root = document.root();
    let mut settings = Settings::default();
    let mut reader = Reader::default();
    let mut kept = Kept {
        prolog: kept::notes_of(document.prolog_comments()),
        epilog: kept::notes_of(document.epilog_comments()),
        root: Part::of(root, Vec::new(), &[]).extra,
        ..Kept::default()
    };
    let name = names::get().name;
    if root.name() != name {
        reader.warn(root, format!("the root element is not <{name}>"));
    }
    reader.check(root, &[]);
    let mut pending = Vec::new();
    for node in root.children_with_comments() {
        let element = match node {
            Node::Comment(comment) => {
                pending.push(Note::of(comment));
                continue;
            }
            Node::Element(element) => element,
        };
        let name = element.name().to_string();
        // One per side or language, so there may be several.
        if name == "colors" || name == "language" {
            let lead = std::mem::take(&mut pending);
            let part = Part::of(element, lead, &[]);
            let accepted = if name == "colors" {
                let rule = reader.colors(element);
                if let Some(rule) = rule {
                    settings.color_rules.push(rule);
                    kept.colors.push(Was::read(part.clone(), rule));
                }
                rule.is_some()
            } else {
                let before = settings.editor.fonts.len();
                reader.own_font(element, &mut settings.editor.fonts);
                let own = settings.editor.fonts.get(before);
                if let Some(own) = own {
                    kept.languages.push(Was::read(part.clone(), own.clone()));
                }
                own.is_some()
            };
            if accepted {
                kept.order.push(name);
            } else {
                pending = part.lead;
                pending.push(Note::of_element(element));
            }
            continue;
        }
        if kept.order.contains(&name) {
            reader.warn_second(element, &name);
            pending.push(Note::of_element(element));
            continue;
        }
        let host = names::get().host_sections.contains(&name.as_str());
        if !host && !SECTIONS.contains(&name.as_str()) {
            reader.warn(element, format!("<{name}> is not a section"));
            pending.push(Note::of_element(element));
            continue;
        }
        let part = Part::of(element, std::mem::take(&mut pending), &[]);
        let tail = match name.as_str() {
            "keys" => {
                let (entries, after) = reader.keys(element);
                settings.key_entries = split(entries, &mut kept.keys);
                after
            }
            "tab-icons" => {
                let (rules, after) = reader.tab_icons(element);
                settings.icon_rules = split(rules, &mut kept.icons);
                after
            }
            _ if host => {
                settings.host.push(HostSection::of(element));
                element
                    .children_with_comments()
                    .map(|node| match node {
                        Node::Comment(comment) => Note::of(comment),
                        Node::Element(child) => Note::of_element(child),
                    })
                    .collect()
            }
            simple => {
                match simple {
                    "editor" => reader.editor(element, &mut settings),
                    "show" => reader.show(element, &mut settings.editor),
                    "files" => reader.files(element, &mut settings),
                    "tabs" => settings.pinned = reader.tabs(element),
                    "recent" => reader.recent(element, &mut settings),
                    "clipboard" => reader.clipboard(element, &mut settings.clipboard),
                    "preview" => reader.preview(element, &mut settings),
                    "session" => reader.session(element, &mut settings),
                    "window" => reader.window(element, &mut settings),
                    "markdown" => reader.markdown(element, &mut settings),
                    _ => {}
                }
                inside(element, &mut reader)
            }
        };
        kept.order.push(name.clone());
        kept.sections.push((name, Section { part, tail }));
    }
    kept.tail = pending;
    Ok((settings, kept, reader.warnings))
}

/// What is written under the root, in one place of it.
#[derive(Clone, Copy, PartialEq)]
enum Slot {
    Section(&'static str),
    Language(usize),
    Colors(usize),
}

impl Slot {
    fn rank(self) -> usize {
        let name = match self {
            Self::Section(name) => name,
            Self::Language(_) => "language",
            Self::Colors(_) => "colors",
        };
        SECTIONS
            .iter()
            .position(|s| *s == name)
            .unwrap_or(SECTIONS.len())
    }
}

/// The settings file as read, to be edited and written back.
#[derive(Clone, Debug)]
pub struct SettingsFile {
    /// What is edited. A list is added to, taken from and reordered through
    /// its method ([`SettingsFile::colors`]...), so that comments follow.
    pub settings: Settings,
    loaded: Settings,
    kept: Kept,
}

impl SettingsFile {
    /// The file `text`, and what is wrong with it.
    ///
    /// # Errors
    ///
    /// The text is not XML.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), xml::Error> {
        let (settings, kept, warnings) = read(text)?;
        let file = Self {
            loaded: settings.clone(),
            settings,
            kept,
        };
        Ok((file, warnings))
    }

    /// The `<colors>`, to add to, take from or reorder.
    pub fn colors(&mut self) -> List<'_, ColorsRule> {
        List::new(&mut self.settings.color_rules, &mut self.kept.colors)
    }

    /// The `<language>` fonts, likewise.
    pub fn languages(&mut self) -> List<'_, LanguageFont> {
        List::new(&mut self.settings.editor.fonts, &mut self.kept.languages)
    }

    /// The `<key>`s, likewise.
    pub fn keys(&mut self) -> List<'_, KeyEntry<Command>> {
        List::new(&mut self.settings.key_entries, &mut self.kept.keys)
    }

    /// The `<icon>`s, likewise.
    pub fn icons(&mut self) -> List<'_, IconRule> {
        List::new(&mut self.settings.icon_rules, &mut self.kept.icons)
    }

    fn section(&self, name: &str) -> Option<&Section> {
        let found = self.kept.sections.iter().find(|(n, _)| n == name);
        found.map(|(_, section)| section)
    }

    /// A section's attributes; `None` if it is not to be written.
    fn attributes(&self, name: &str) -> Option<Vec<(String, String)>> {
        let mut was = attributes::section(&self.loaded, name);
        let now = attributes::section(&self.settings, name);
        let section = self.section(name);
        let mut raw = section.map_or_else(Vec::new, |s| s.part.extra.clone());
        // The three ways of naming a theme go together: all kept, or none.
        if name == "editor" && self.loaded.theme_names != self.settings.theme_names {
            let theme = |name: &str| name.starts_with("theme");
            raw.retain(|(name, _)| !theme(name));
            for (name, value) in &mut was {
                if theme(name) {
                    *value = None;
                }
            }
        }
        let attributes = merged(&raw, Some(&was), &now);
        let entries = match name {
            "keys" => !self.settings.key_entries.is_empty(),
            "tab-icons" => !self.settings.icon_rules.is_empty(),
            _ => false,
        };
        (section.is_some() || entries || !attributes.is_empty()).then_some(attributes)
    }

    /// Where each element goes: the file's order, a new one before what
    /// comes after it in [`SECTIONS`].
    fn slots(&self) -> Vec<Slot> {
        let (mut colors, mut languages) = (0, 0);
        let mut slots = Vec::new();
        for name in &self.kept.order {
            match name.as_str() {
                "colors" if colors < self.settings.color_rules.len() => {
                    slots.push(Slot::Colors(colors));
                    colors += 1;
                }
                "language" if languages < self.settings.editor.fonts.len() => {
                    slots.push(Slot::Language(languages));
                    languages += 1;
                }
                name => {
                    let known = SECTIONS.iter().find(|s| **s == name);
                    let entry = name == "colors" || name == "language";
                    slots.extend(known.filter(|_| !entry).map(|s| Slot::Section(s)));
                }
            }
        }
        let new_sections = SECTIONS
            .iter()
            .filter(|s| !matches!(**s, "colors" | "language"))
            .filter(|s| !self.kept.order.iter().any(|o| o == *s))
            .map(|s| Slot::Section(s));
        let new = (languages..self.settings.editor.fonts.len())
            .map(Slot::Language)
            .chain((colors..self.settings.color_rules.len()).map(Slot::Colors))
            .chain(new_sections);
        for slot in new {
            let at = slots.iter().position(|s| s.rank() > slot.rank());
            slots.insert(at.unwrap_or(slots.len()), slot);
        }
        slots
    }

    fn write_section(&self, w: &mut Writer, name: &str) {
        let Some(attributes) = self.attributes(name) else {
            return;
        };
        let section = self.section(name);
        if section.is_none() {
            w.blank_line();
        }
        kept::open_entry(w, name, section.map(|s| &s.part));
        write::write_attributes(w, &attributes);
        match name {
            "keys" => {
                let entries = self.settings.key_entries.iter().zip(&self.kept.keys);
                for (entry, was) in entries {
                    write::entry(w, "key", entry, was, attributes::key);
                }
            }
            "tab-icons" => {
                let rules = self.settings.icon_rules.iter().zip(&self.kept.icons);
                for (rule, was) in rules {
                    write::entry(w, "icon", rule, was, attributes::icon);
                }
            }
            _ => {}
        }
        if let Some(section) = section {
            kept::write_notes(w, &section.tail);
        }
        w.close();
    }

    /// The text of the file. Writing what was read gives the same bytes again.
    pub fn to_xml(&self) -> String {
        let mut w = Writer::new();
        w.declaration();
        kept::write_notes(&mut w, &self.kept.prolog);
        w.open(names::get().name);
        write::write_attributes(&mut w, &self.kept.root);
        for slot in self.slots() {
            match slot {
                Slot::Section(name) => self.write_section(&mut w, name),
                Slot::Language(at) => {
                    let (own, was) = (&self.settings.editor.fonts[at], &self.kept.languages[at]);
                    write::entry(&mut w, "language", own, was, attributes::language);
                }
                Slot::Colors(at) => {
                    let (rule, was) = (&self.settings.color_rules[at], &self.kept.colors[at]);
                    write::entry(&mut w, "colors", rule, was, ColorsRule::attributes);
                }
            }
        }
        kept::write_notes(&mut w, &self.kept.tail);
        w.close();
        kept::write_notes(&mut w, &self.kept.epilog);
        w.finish()
    }

    /// Writes [`SettingsFile::to_xml`] to `path` ([`write::save`]).
    ///
    /// # Errors
    ///
    /// The file cannot be written; what was there is then as it was.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        write::save(path, &self.to_xml())
    }
}

#[cfg(test)]
mod tests;
