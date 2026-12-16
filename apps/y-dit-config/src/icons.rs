//! The `<icon>`s of `<tab-icons>`: what a rule is for, what is typed for it,
//! and how it is changed. A rule is always one the reader takes: it is for
//! something no other rule is for, and it gives a symbol, a colour or both.

use std::path::Path;

use y_editor::config::tabicons::{IconRule, Look, Rules, Target};
use y_editor::config::{Settings, SettingsFile};
use y_textedit::Language;

/// What a rule is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Language,
    Extension,
    Name,
}

impl Kind {
    pub fn of(rule: &IconRule) -> Self {
        match rule.on.first() {
            Some(Target::Extension(_)) => Self::Extension,
            Some(Target::Name(_)) => Self::Name,
            _ => Self::Language,
        }
    }
}

/// A change to one rule; `None` leaves the symbol or the colour to the
/// language's.
#[derive(Clone, Debug, PartialEq)]
pub enum IconChange {
    Kind(Kind),
    Language(Language),
    /// The extensions or the name, as typed.
    Text(String),
    Symbol(Option<String>),
    Color(Option<String>),
}

/// What is offered when a rule becomes one for extensions or for a name.
const EXTENSIONS: [&str; 6] = ["log", "bak", "tmp", "old", "csv", "dat"];
const NAMES: [&str; 5] = [
    "readme.md",
    "license",
    "makefile",
    "changelog.md",
    "notes.txt",
];

/// The targets typed for a rule of `kind`.
fn typed(kind: Kind, text: &str) -> Vec<Target> {
    let mut targets: Vec<Target> = Vec::new();
    match kind {
        Kind::Extension => {
            for word in text.split_whitespace() {
                let extension = word.trim_start_matches('.').to_lowercase();
                let target = Target::Extension(extension.clone());
                if !extension.is_empty() && !targets.contains(&target) {
                    targets.push(target);
                }
            }
        }
        Kind::Name => {
            let name = text.trim().to_lowercase();
            if !name.is_empty() {
                targets.push(Target::Name(name));
            }
        }
        Kind::Language => {}
    }
    targets
}

/// Whether a rule other than `except` is for `target`.
fn taken(rules: &[IconRule], except: usize, target: &Target) -> bool {
    let others = rules.iter().enumerate().filter(|&(at, _)| at != except);
    others
        .flat_map(|(_, rule)| &rule.on)
        .any(|own| own == target)
}

/// Why what is typed is not the rule's yet, if it is not.
pub fn problem(settings: &Settings, at: usize, kind: Kind, text: &str) -> Option<String> {
    let targets = typed(kind, text);
    if targets.is_empty() {
        return Some("Type at least one; until then the rule keeps what it had.".to_owned());
    }
    let other = targets
        .iter()
        .find(|target| taken(&settings.icon_rules, at, target))?;
    let (Target::Extension(word) | Target::Name(word)) = other else {
        return None;
    };
    Some(format!("Another rule is for {word:?} already."))
}

/// The text of a rule's extensions or name, to start typing from.
pub fn text_of(rule: &IconRule) -> String {
    let words: Vec<&str> = rule
        .on
        .iter()
        .filter_map(|target| match target {
            Target::Extension(word) | Target::Name(word) => Some(word.as_str()),
            Target::Language(_) => None,
        })
        .collect();
    words.join(" ")
}

/// The languages a rule at `at` may be for.
pub fn free_languages(settings: &Settings, at: usize) -> impl Iterator<Item = Language> + '_ {
    Language::all().filter(move |&own| !taken(&settings.icon_rules, at, &Target::Language(own)))
}

/// What a rule for `kind` starts with: something no other rule is for.
fn first_free(settings: &Settings, at: usize, kind: Kind) -> Option<Target> {
    let free = |target: &Target| !taken(&settings.icon_rules, at, target);
    match kind {
        Kind::Language => free_languages(settings, at).next().map(Target::Language),
        Kind::Extension => EXTENSIONS
            .iter()
            .map(|e| Target::Extension((*e).to_owned()))
            .find(free),
        Kind::Name => NAMES
            .iter()
            .map(|n| Target::Name((*n).to_owned()))
            .find(free),
    }
}

/// Adds a rule, for the first language without one; nothing if all have one.
pub fn add(file: &mut SettingsFile) {
    // A place no rule is at: none is left out of what is taken.
    let at = file.settings.icon_rules.len();
    if let Some(target) = first_free(&file.settings, at, Kind::Language) {
        file.icons().push(IconRule {
            on: vec![target],
            symbol: Some("star".to_owned()),
            color: None,
        });
    }
}

pub fn change(file: &mut SettingsFile, at: usize, change: IconChange) {
    let settings = &file.settings;
    let Some(rule) = settings.icon_rules.get(at) else {
        return;
    };
    let mut now = rule.clone();
    match change {
        IconChange::Kind(kind) => {
            if kind != Kind::of(rule)
                && let Some(target) = first_free(settings, at, kind)
            {
                now.on = vec![target];
            }
        }
        IconChange::Language(own) => {
            let target = Target::Language(own);
            if !taken(&settings.icon_rules, at, &target) {
                now.on = vec![target];
            }
        }
        IconChange::Text(text) => {
            let targets = typed(Kind::of(rule), &text);
            let free = |target: &Target| !taken(&settings.icon_rules, at, target);
            if !targets.is_empty() && targets.iter().all(free) {
                now.on = targets;
            }
        }
        IconChange::Symbol(symbol) => {
            if symbol.is_some() || now.color.is_some() {
                now.symbol = symbol;
            }
        }
        IconChange::Color(color) => {
            if color.is_some() || now.symbol.is_some() {
                now.color = color;
            }
        }
    }
    file.settings.icon_rules[at] = now;
}

/// How a tab the rule is for looks, with every rule of the settings.
pub fn look(settings: &Settings, rule: &IconRule) -> Look {
    let rules = Rules::new(&settings.icon_rules);
    match rule.on.first() {
        Some(Target::Language(own)) => rules.look(None, *own),
        Some(Target::Extension(extension)) => {
            let name = format!("file.{extension}");
            let path = Path::new(&name);
            rules.look(Some(path), Language::of(path))
        }
        Some(Target::Name(name)) => {
            let path = Path::new(name);
            rules.look(Some(path), Language::of(path))
        }
        None => rules.look(None, Language::PLAIN),
    }
}

#[cfg(test)]
mod tests;
