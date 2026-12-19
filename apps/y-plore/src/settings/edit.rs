//! Changing `y-plore.xml`'s lists the way the settings app does: add, remove,
//! move, duplicate (Phase 1.6 of `apps/y-plore-config/docs/design/architecture.md`). The
//! typed lists and their [`Part`]s (comments, unknown attributes) change
//! together, so a comment stays with its entry through every move; the
//! comments of a removed entry go with it.
//!
//! Nothing here knows about a window: a function takes an index and answers
//! with what happened (the new index, or `false`/`None` when there was nothing
//! to do), which is what a settings app needs to select the right row and say
//! what it did. An Undo clones the [`Draft`] first.
//!
//! Renaming an icon or a colour changes its entry only: the places that use
//! the old name, in either file, are **reported** ([`Draft::uses_of_icon`],
//! [`Draft::uses_of_color`]), for the app to show or change.
//!
//! What makes a name or a glyph's code wrong is the reader's too
//! ([`name_problem`], [`glyph_of`]), and so is a list's default
//! ([`Draft::reset_list`]).
//!
//! The ranges and words a screen offers are the reader's: [`QUICK_JUMP_MAX`],
//! [`GIT_TIMEOUT`], [`MARK_OPACITY`], `BadgeLook::SIZES`, `Layout::sizes`,
//! [`SHAPE_WORDS`], [`STATE_WORDS`], `marks::STYLES`.

use std::path::Path;

use super::kept::{Kept, Part};
use super::keys::Keys;
use super::{Loaded, Settings};
use crate::folders::Folders;
use crate::look::{Catalog, ColorDef, FileType, IconDef, ListStyle};
use crate::shortcuts::{DEFAULTS, KeyEntry, KeyTable, Shortcut};
use crate::vcs::status::State;
use crate::vcs::style::{StateStyle, Symbol};

pub use super::catalog::glyph_of;
pub use super::git::is_full_path;
pub use super::write::{SHAPE_WORDS, STATE_WORDS};
pub use super::{
    ADDRESS_MIN, GIT_TIMEOUT, MARK_OPACITY, OPEN_ASK_ABOVE, QUICK_JUMP_MAX, RECENT_KEEP,
    TREE_MAX_FOLDERS,
};

/// What the settings app edits: the values and what goes with them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Draft {
    pub settings: Settings,
    pub kept: Kept,
}

impl From<Loaded> for Draft {
    fn from(loaded: Loaded) -> Self {
        Draft {
            settings: loaded.settings,
            kept: loaded.kept,
        }
    }
}

/// The lists an editor changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// `<file-types>`.
    FileTypes,
    /// `<icons>`.
    Icons,
    /// `<colors>`.
    Colors,
}

/// Parts are parallel to the values; a list changed without them is short
/// of some: they read as empty.
fn aligned<T>(values: &[T], parts: &mut Vec<Part>) {
    parts.resize(values.len(), Part::default());
}

fn insert<T>(values: &mut Vec<T>, parts: &mut Vec<Part>, index: usize, value: T) -> usize {
    aligned(values, parts);
    let index = index.min(values.len());
    values.insert(index, value);
    parts.insert(index, Part::default());
    index
}

fn remove<T>(values: &mut Vec<T>, parts: &mut Vec<Part>, index: usize) -> bool {
    aligned(values, parts);
    if index >= values.len() {
        return false;
    }
    values.remove(index);
    parts.remove(index);
    true
}

/// Swaps `index` with the one before it (`down` false) or after it.
fn step<T>(values: &mut [T], parts: &mut Vec<Part>, index: usize, down: bool) -> Option<usize> {
    aligned(values, parts);
    let other = if down {
        index.checked_add(1)?
    } else {
        index.checked_sub(1)?
    };
    if index >= values.len() || other >= values.len() {
        return None;
    }
    values.swap(index, other);
    parts.swap(index, other);
    Some(other)
}

/// A copy of `index` right after it, without its comments (they are about
/// the first), with what [`Part::extra`] it had.
fn duplicate<T: Clone>(
    values: &mut Vec<T>,
    parts: &mut Vec<Part>,
    index: usize,
    rename: impl FnOnce(&mut T),
) -> Option<usize> {
    aligned(values, parts);
    let mut copy = values.get(index)?.clone();
    rename(&mut copy);
    let extra = parts[index].extra.clone();
    let at = insert(values, parts, index + 1, copy);
    parts[at].extra = extra;
    Some(at)
}

/// `name` made free among `taken` (case does not count): `name 2`, `name 3`…
pub fn free_name<'a>(name: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    let free = |candidate: &str| !taken.clone().any(|t| t.eq_ignore_ascii_case(candidate));
    (2..)
        .map(|n| format!("{name} {n}"))
        .find(|candidate| free(candidate))
        .unwrap_or_default()
}

/// Why `name` cannot name an entry of `list` (`taken`: an earlier entry has
/// it), as y-plore says it: `needs a name`, `cannot be called "-"`, `called
/// "star" is there already: the first one is used`. File types have no name.
pub fn name_problem(list: List, name: &str, taken: bool) -> Option<String> {
    let reserved: &[&str] = match list {
        List::Icons => &["folder", "-"],
        List::Colors => &["-"],
        List::FileTypes => return None,
    };
    super::catalog::bad_name(name.trim(), reserved, taken)
}

impl Draft {
    /// The text of the file.
    pub fn to_xml(&self) -> String {
        super::to_xml(&self.settings, &self.kept)
    }

    /// Saves it (see [`super::save`]).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        super::save(path, &self.settings, &self.kept)
    }

    pub fn len_of(&self, list: List) -> usize {
        match list {
            List::FileTypes => self.settings.list.types.len(),
            List::Icons => self.settings.catalog.icons.len(),
            List::Colors => self.settings.catalog.colors.len(),
        }
    }

    pub fn insert_file_type(&mut self, index: usize, rule: FileType) -> usize {
        insert(
            &mut self.settings.list.types,
            &mut self.kept.file_types,
            index,
            rule,
        )
    }

    pub fn insert_icon(&mut self, index: usize, icon: IconDef) -> usize {
        insert(
            &mut self.settings.catalog.icons,
            &mut self.kept.icons,
            index,
            icon,
        )
    }

    /// A rule of `<open-with>` at `index`, with no comments yet.
    pub fn insert_open_rule(&mut self, index: usize, rule: super::OpenRule) -> usize {
        insert(
            &mut self.settings.open_with,
            &mut self.kept.open_with,
            index,
            rule,
        )
    }

    pub fn remove_open_rule(&mut self, index: usize) -> bool {
        remove(
            &mut self.settings.open_with,
            &mut self.kept.open_with,
            index,
        )
    }

    /// Moves the `<program>` at `index` past the next (`down`) or previous
    /// `<program>`: the other kinds of rule are not in its way (only the
    /// order of programs matters). Its new index.
    pub fn move_open_program(&mut self, index: usize, down: bool) -> Option<usize> {
        let is_program =
            |rule: &super::OpenRule| matches!(rule.target, super::Target::Extensions(_));
        let rules = &self.settings.open_with;
        if !is_program(rules.get(index)?) {
            return None;
        }
        let goal = if down {
            (index + 1..rules.len()).find(|at| is_program(&rules[*at]))?
        } else {
            (0..index).rev().find(|at| is_program(&rules[*at]))?
        };
        let mut at = index;
        while at != goal {
            at = step(
                &mut self.settings.open_with,
                &mut self.kept.open_with,
                at,
                down,
            )?;
        }
        Some(at)
    }

    pub fn insert_color(&mut self, index: usize, color: ColorDef) -> usize {
        insert(
            &mut self.settings.catalog.colors,
            &mut self.kept.colors,
            index,
            color,
        )
    }

    pub fn remove_entry(&mut self, list: List, index: usize) -> bool {
        let (s, k) = (&mut self.settings, &mut self.kept);
        match list {
            List::FileTypes => remove(&mut s.list.types, &mut k.file_types, index),
            List::Icons => remove(&mut s.catalog.icons, &mut k.icons, index),
            List::Colors => remove(&mut s.catalog.colors, &mut k.colors, index),
        }
    }

    /// Moves the entry one place up (`down` false) or down: its new index.
    pub fn move_entry(&mut self, list: List, index: usize, down: bool) -> Option<usize> {
        let (s, k) = (&mut self.settings, &mut self.kept);
        match list {
            List::FileTypes => step(&mut s.list.types, &mut k.file_types, index, down),
            List::Icons => step(&mut s.catalog.icons, &mut k.icons, index, down),
            List::Colors => step(&mut s.catalog.colors, &mut k.colors, index, down),
        }
    }

    /// A copy right after the entry: its index. An icon's or a colour's copy
    /// gets a free name (`star 2`); a file type's has no extension yet (two
    /// rules for one extension: the first counts), so it starts empty.
    pub fn duplicate_entry(&mut self, list: List, index: usize) -> Option<usize> {
        let (s, k) = (&mut self.settings, &mut self.kept);
        match list {
            List::FileTypes => duplicate(&mut s.list.types, &mut k.file_types, index, |rule| {
                rule.extensions.clear()
            }),
            List::Icons => {
                let names: Vec<String> =
                    s.catalog.icons.iter().map(|i| i.name.to_string()).collect();
                duplicate(&mut s.catalog.icons, &mut k.icons, index, |icon| {
                    icon.name = free_name(&icon.name, names.iter().map(String::as_str)).into();
                })
            }
            List::Colors => {
                let names: Vec<String> = s
                    .catalog
                    .colors
                    .iter()
                    .map(|c| c.name.to_string())
                    .collect();
                duplicate(&mut s.catalog.colors, &mut k.colors, index, |color| {
                    color.name = free_name(&color.name, names.iter().map(String::as_str)).into();
                })
            }
        }
    }

    /// Puts back the list y-plore uses when the file has none (the 25 glyphs,
    /// the 8 colours, the default file types); the entries' comments go with
    /// them. Whether anything changed.
    pub fn reset_list(&mut self, list: List) -> bool {
        let (s, k) = (&mut self.settings, &mut self.kept);
        let had_parts = |parts: &[Part]| parts.iter().any(|part| *part != Part::default());
        match list {
            List::FileTypes => {
                let types = ListStyle::default().types;
                let changed = s.list.types != types || had_parts(&k.file_types);
                s.list.types = types;
                k.file_types.clear();
                changed
            }
            List::Icons => {
                let icons = Catalog::default().icons;
                let changed = s.catalog.icons != icons || had_parts(&k.icons);
                s.catalog.icons = icons;
                k.icons.clear();
                changed
            }
            List::Colors => {
                let colors = Catalog::default().colors;
                let changed = s.catalog.colors != colors || had_parts(&k.colors);
                s.catalog.colors = colors;
                k.colors.clear();
                changed
            }
        }
    }

    /// The icon names used in this file or in `folders` that no icon has,
    /// each with where it is used (see [`Draft::uses_of_icon`]), in the order
    /// first met. What a rename or a removal left behind.
    pub fn unknown_icons(&self, folders: &Folders) -> Vec<(String, Vec<String>)> {
        let s = &self.settings;
        let mut names: Vec<&str> = Vec::new();
        names.extend(s.start_page.look.icon_text());
        names.extend(s.list.types.iter().filter_map(|t| t.look.icon_text()));
        for state in State::ALL {
            if let Some(Symbol::Icon(icon)) = &s.git.style.of(state).symbol {
                names.push(icon);
            }
        }
        names.extend(folders.favourites.iter().filter_map(|f| f.look.icon_text()));
        names.extend(folders.looks.list.iter().filter_map(|(_, l)| l.icon_text()));
        unknown(
            names,
            |name| s.catalog.icon(name).is_some(),
            |name| self.uses_of_icon(name, folders),
        )
    }

    /// The colour names used that no colour has; see [`Draft::unknown_icons`].
    pub fn unknown_colors(&self, folders: &Folders) -> Vec<(String, Vec<String>)> {
        use super::marks::MarkColor;
        let s = &self.settings;
        let mut names: Vec<&str> = Vec::new();
        names.extend(s.start_page.look.color_text());
        names.extend(s.list.folder.color_text());
        names.extend(s.list.types.iter().filter_map(|t| t.look.color_text()));
        for mark in [&s.marks.cut, &s.marks.copied] {
            for color in [
                Some(&mark.color),
                mark.background.as_ref(),
                mark.text.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                if let MarkColor::Named(name) = color {
                    names.push(name);
                }
            }
        }
        for state in State::ALL {
            names.extend(s.git.style.of(state).color.as_deref());
        }
        names.extend(
            folders
                .favourites
                .iter()
                .filter_map(|f| f.look.color_text()),
        );
        names.extend(
            folders
                .looks
                .list
                .iter()
                .filter_map(|(_, l)| l.color_text()),
        );
        unknown(
            names,
            |name| s.catalog.color(name).is_some(),
            |name| self.uses_of_color(name, folders),
        )
    }

    /// Gives `state` its own look (`<state>`); the default one takes the
    /// `<state>` away, with its comments.
    pub fn set_state(&mut self, state: State, style: StateStyle) {
        if style == StateStyle::default() {
            self.kept.states.retain(|(s, _)| *s != state);
        }
        *self.settings.git.style.of_mut(state) = style;
    }

    /// Renames the icon at `index`. The places that use the old name are not
    /// changed: see [`Draft::uses_of_icon`], asked before.
    pub fn rename_icon(&mut self, index: usize, name: &str) -> bool {
        match self.settings.catalog.icons.get_mut(index) {
            Some(icon) if &*icon.name != name => {
                icon.name = name.into();
                true
            }
            _ => false,
        }
    }

    /// Renames the colour at `index`; see [`Draft::rename_icon`].
    pub fn rename_color(&mut self, index: usize, name: &str) -> bool {
        match self.settings.catalog.colors.get_mut(index) {
            Some(color) if &*color.name != name => {
                color.name = name.into();
                true
            }
            _ => false,
        }
    }

    /// Where the icon `name` is used, in this file and in `folders` (the
    /// other file), each as a short text: `the start page`, `the file type
    /// "rs toml"`, `the git state "modified"`, `the favourite "Dev"`, `the
    /// look of C:\Photos`.
    pub fn uses_of_icon(&self, name: &str, folders: &Folders) -> Vec<String> {
        let same = |text: Option<&str>| text.is_some_and(|t| t.eq_ignore_ascii_case(name));
        let s = &self.settings;
        let mut uses = Vec::new();
        if same(s.start_page.look.icon_text()) {
            uses.push("the start page".to_string());
        }
        for rule in &s.list.types {
            if same(rule.look.icon_text()) {
                uses.push(format!("the file type \"{}\"", rule.extensions.join(" ")));
            }
        }
        for state in State::ALL {
            if let Some(Symbol::Icon(icon)) = &s.git.style.of(state).symbol
                && same(Some(icon))
            {
                uses.push(format!(
                    "the git state \"{}\"",
                    super::write::state_word(state)
                ));
            }
        }
        uses.extend(folder_uses(folders, |look| same(look.icon_text())));
        uses
    }

    /// The keys in use: the defaults with `<keys>` over them.
    pub fn key_table(&self) -> KeyTable {
        KeyTable::new(&self.settings.keys).0
    }

    /// Gives `action` exactly `keys` (keys plan, step 7): each is taken from
    /// any other `<key>` that has it, so no key is given twice; its default
    /// keys, the action needs no `<key>` (it goes, with its comments).
    /// Whether anything changed.
    pub fn set_action_keys(&mut self, action: Shortcut, keys: &[Keys]) -> bool {
        let before = self.settings.keys.clone();
        let mut wanted: Vec<Keys> = Vec::new();
        for key in keys {
            if !wanted.contains(key) {
                wanted.push(*key);
            }
        }
        for entry in &mut self.settings.keys {
            if entry.action != action {
                entry.keys.retain(|key| !wanted.contains(key));
            }
        }
        let defaults: Vec<Keys> = DEFAULTS
            .iter()
            .filter(|(_, s)| *s == action)
            .map(|(key, _)| *key)
            .collect();
        let same_as_defaults =
            wanted.len() == defaults.len() && wanted.iter().all(|key| defaults.contains(key));
        let at = self
            .settings
            .keys
            .iter()
            .position(|entry| entry.action == action);
        match at {
            Some(at) if same_as_defaults => {
                self.settings.keys.remove(at);
                if at < self.kept.keys.len() {
                    self.kept.keys.remove(at);
                }
            }
            Some(at) => self.settings.keys[at].keys = wanted,
            None if same_as_defaults => {}
            None => {
                self.settings.keys.push(KeyEntry {
                    action,
                    keys: wanted,
                });
                // Parallel to the entries: a new one has nothing kept.
                let parts = self.settings.keys.len() - 1;
                self.kept.keys.resize(parts, Part::default());
                self.kept.keys.push(Part::default());
            }
        }
        self.settings.keys != before
    }

    /// `action` back to its default keys, taken back from any `<key>` that
    /// had them.
    pub fn reset_action_keys(&mut self, action: Shortcut) -> bool {
        let defaults: Vec<Keys> = DEFAULTS
            .iter()
            .filter(|(_, s)| *s == action)
            .map(|(key, _)| *key)
            .collect();
        self.set_action_keys(action, &defaults)
    }

    /// Where the colour `name` is used; see [`Draft::uses_of_icon`].
    pub fn uses_of_color(&self, name: &str, folders: &Folders) -> Vec<String> {
        use super::marks::MarkColor;
        let same = |text: Option<&str>| text.is_some_and(|t| t.eq_ignore_ascii_case(name));
        let s = &self.settings;
        let mut uses = Vec::new();
        if same(s.start_page.look.color_text()) {
            uses.push("the start page".to_string());
        }
        if same(s.list.folder.color_text()) {
            uses.push("the folders' colour of the list".to_string());
        }
        for rule in &s.list.types {
            if same(rule.look.color_text()) {
                uses.push(format!("the file type \"{}\"", rule.extensions.join(" ")));
            }
        }
        for (kind, mark) in [("cut", &s.marks.cut), ("copy", &s.marks.copied)] {
            let named = [
                Some(&mark.color),
                mark.background.as_ref(),
                mark.text.as_ref(),
            ]
            .into_iter()
            .flatten()
            .any(|color| matches!(color, MarkColor::Named(n) if same(Some(n))));
            if named {
                uses.push(format!("the {kind} mark"));
            }
        }
        for state in State::ALL {
            if same(s.git.style.of(state).color.as_deref()) {
                uses.push(format!(
                    "the git state \"{}\"",
                    super::write::state_word(state)
                ));
            }
        }
        uses.extend(folder_uses(folders, |look| same(look.color_text())));
        uses
    }
}

/// Of `names`, those `known` says no, each once (case does not count), with
/// their `uses`.
fn unknown(
    names: Vec<&str>,
    known: impl Fn(&str) -> bool,
    uses: impl Fn(&str) -> Vec<String>,
) -> Vec<(String, Vec<String>)> {
    let mut seen: Vec<&str> = Vec::new();
    for name in names {
        if !known(name) && !seen.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            seen.push(name);
        }
    }
    seen.into_iter()
        .map(|name| (name.to_string(), uses(name)))
        .collect()
}

/// The favourites and the folder looks of `folders` whose look `uses`.
fn folder_uses(folders: &Folders, uses: impl Fn(&crate::look::Look) -> bool) -> Vec<String> {
    let favourites = folders
        .favourites
        .iter()
        .filter(|f| uses(&f.look))
        .map(|f| format!("the favourite \"{}\"", f.name));
    let looks = folders
        .looks
        .list
        .iter()
        .filter(|(_, look)| uses(look))
        .map(|(folder, _)| format!("the look of {folder}"));
    favourites.chain(looks).collect()
}

#[cfg(test)]
mod tests;
