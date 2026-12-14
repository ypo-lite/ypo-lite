//! The colours of `<colors>`: which of the file's rules a scope is, what is
//! chosen in it, what is painted for it, and how it is changed.

use y_core::paint::Rgba;
use y_editor::config::theme::{Chosen, ColorsRule, Marks};
use y_editor::config::{List, SettingsFile, ThemeDocument};
use y_textedit::Language;

/// Which `<colors>`: the side they are kept to and their language; `None` is
/// both sides, all languages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scope {
    pub dark: Option<bool>,
    pub language: Option<Language>,
}

/// A change to one entry; `None` takes the choice away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Color(Option<Rgba>),
    Marks(Option<Marks>),
}

impl Scope {
    fn holds(self, rule: &ColorsRule) -> bool {
        rule.dark == self.dark && rule.language == self.language
    }
}

/// A file that has `<colors>`: the settings, or a theme.
pub trait Rules {
    fn all(&self) -> &[ColorsRule];
    fn all_mut(&mut self) -> &mut [ColorsRule];
    /// To add, take out and move them, comments with them.
    fn list(&mut self) -> List<'_, ColorsRule>;
}

impl Rules for SettingsFile {
    fn all(&self) -> &[ColorsRule] {
        &self.settings.color_rules
    }

    fn all_mut(&mut self) -> &mut [ColorsRule] {
        &mut self.settings.color_rules
    }

    fn list(&mut self) -> List<'_, ColorsRule> {
        self.colors()
    }
}

impl Rules for ThemeDocument {
    fn all(&self) -> &[ColorsRule] {
        &self.theme.rules
    }

    fn all_mut(&mut self) -> &mut [ColorsRule] {
        &mut self.theme.rules
    }

    fn list(&mut self) -> List<'_, ColorsRule> {
        self.rules()
    }
}

fn of(all: &[ColorsRule], scope: Scope) -> impl DoubleEndedIterator<Item = &ColorsRule> {
    all.iter().filter(move |rule| scope.holds(rule))
}

/// The colour the scope itself chooses for the entry `at`.
pub fn color_in(all: &[ColorsRule], scope: Scope, at: usize) -> Option<Rgba> {
    of(all, scope).rev().find_map(|rule| rule.chosen.color(at))
}

/// The styles it chooses.
pub fn marks_in(all: &[ColorsRule], scope: Scope, at: usize) -> Option<Marks> {
    of(all, scope).rev().find_map(|rule| rule.chosen.marks(at))
}

/// Whether the scope chooses anything.
pub fn chooses(all: &[ColorsRule], scope: Scope) -> bool {
    of(all, scope).any(|rule| !rule.chosen.is_empty())
}

/// Puts a rule for `scope` in the file and tells where. One for both sides
/// goes before those of one side, so that these stay over it.
fn new_rule(file: &mut impl Rules, scope: Scope) -> usize {
    let before = file.all().iter().position(|rule| {
        scope.dark.is_none() && rule.dark.is_some() && rule.language == scope.language
    });
    let mut list = file.list();
    list.push(ColorsRule {
        dark: scope.dark,
        language: scope.language,
        chosen: Chosen::default(),
    });
    let mut at = file.all().len() - 1;
    if let Some(to) = before {
        while at > to {
            file.list().swap(at - 1, at);
            at -= 1;
        }
    }
    at
}

/// Takes out of the file the rules of `scope` that choose nothing.
fn drop_empty(file: &mut impl Rules, scope: Scope) {
    for at in (0..file.all().len()).rev() {
        let rule = &file.all()[at];
        if scope.holds(rule) && rule.chosen.is_empty() {
            file.list().remove(at);
        }
    }
}

/// Makes `change` to the entry `at` of `scope`.
pub fn change(file: &mut impl Rules, scope: Scope, at: usize, change: Change) {
    let settings = file.all();
    let same = match change {
        Change::Color(color) => color_in(settings, scope, at) == color,
        Change::Marks(marks) => marks_in(settings, scope, at) == marks,
    };
    if same {
        return;
    }
    let chosen = |chosen: &Chosen| match change {
        Change::Color(_) => chosen.color(at).is_some(),
        Change::Marks(_) => chosen.marks(at).is_some(),
    };
    let write = |rule: &mut ColorsRule| match change {
        Change::Color(color) => rule.chosen.set_color(at, color),
        Change::Marks(marks) => rule.chosen.set_marks(at, marks),
    };
    if matches!(change, Change::Color(None) | Change::Marks(None)) {
        let all = file.all_mut().iter_mut();
        all.filter(|rule| scope.holds(rule)).for_each(write);
        drop_empty(file, scope);
        return;
    }
    // The rule that has it, the last of the scope, or a new one.
    let list = file.all();
    let has = list
        .iter()
        .rposition(|r| scope.holds(r) && chosen(&r.chosen));
    let target = has.or_else(|| list.iter().rposition(|r| scope.holds(r)));
    let target = target.unwrap_or_else(|| new_rule(file, scope));
    write(&mut file.all_mut()[target]);
}

/// Takes away all that `scope` chooses.
pub fn clear(file: &mut impl Rules, scope: Scope) {
    for at in (0..file.all().len()).rev() {
        if scope.holds(&file.all()[at]) {
            file.list().remove(at);
        }
    }
}

#[cfg(test)]
mod tests;
