//! Running a typed query over the [`Index`].
//!
//! A query is split into words; **every word must match** (`work rem`), each
//! against whichever field of the entry scores best, weighted by
//! [`Field::weight`]. The entry's score is the average of its words'. A query
//! that reads as a hotkey (`win+n`, [`KeyCombo::is_query`]) is also compared
//! with the entry's hotkeys as a set of keys, and the better of the two
//! counts.
//!
//! Ties keep configuration order: entries are visited in index order and the
//! sort is by score alone, descending, then by position. Commands are scored
//! at half, so they sit below an app that matches as well.

use crate::model::NodeId;

use super::hotkey::KeyCombo;
use super::index::{Entry, Field, Index, Kind, Source};
use super::matcher::{Matcher, fold};

/// What was typed, folded and split once per keystroke.
#[derive(Debug, Default)]
pub struct Query {
    words: Vec<Vec<char>>,
    combo: Option<KeyCombo>,
}

impl Query {
    pub fn new(text: &str) -> Self {
        let words = fold(text)
            .split_whitespace()
            .map(|word| word.chars().collect())
            .collect();

        let compact: String = text.split_whitespace().collect();
        let combo = KeyCombo::is_query(&compact)
            .then(|| KeyCombo::parse(&compact))
            .flatten();

        Self { words, combo }
    }

    /// Whether the query has no word: everything matches.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
}

/// Which entries a query looks at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Scope {
    #[default]
    All,
    /// What is under this group, at any depth (the group itself excluded):
    /// the box after `Tab` on a group.
    Within(NodeId),
    /// Only the tray menus: not the search-only groups, not (later) the Start
    /// menu.
    Menus,
    /// Only what has a hotkey: the list of `#`.
    Hotkeys,
    /// Only the files of browsed folders: the list of `/`.
    Files,
}

/// One result: an entry of the index, how well it matched, and by what.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hit {
    /// Position in [`Index::entries`].
    pub entry: u32,
    pub score: u32,
    /// [`Field::Name`] when the name alone explained the match; otherwise the
    /// first field that had to help.
    pub matched: Field,
}

/// Owns the scratch space and the result buffer, both reused from one
/// keystroke to the next.
#[derive(Default)]
pub struct Searcher {
    matcher: Matcher,
    hits: Vec<Hit>,
    /// Added to an entry's score, by position in the index: what history
    /// makes of it. Empty means none. Set once per opening, so the order of
    /// results does not shift between keystrokes.
    bonuses: Vec<u32>,
}

impl Searcher {
    pub fn new() -> Self {
        Self::default()
    }

    /// How well `text` (already folded) matches every word of `query`, or
    /// `None`: for the few rows that are not entries, like the `>` commands.
    pub fn score_text(&mut self, query: &Query, text: &str) -> Option<u32> {
        if query.words.is_empty() {
            return Some(0);
        }
        let mut total = 0;
        for word in &query.words {
            total += self.matcher.score(word, text)?;
        }
        Some(total / query.words.len() as u32)
    }

    /// What history adds to each entry's score, by position in the index.
    pub fn set_bonuses(&mut self, bonuses: Vec<u32>) {
        self.bonuses = bonuses;
    }

    /// The hits for `query`, best first. Empty for an empty query: what the
    /// box shows then (Recent, the sections) is not a search.
    pub fn search(&mut self, index: &Index, query: &Query, scope: Scope) -> &[Hit] {
        self.hits.clear();
        if query.is_empty() {
            return &self.hits;
        }
        for (position, entry) in index.entries().iter().enumerate() {
            let outside = match scope {
                Scope::All => {
                    entry.left_out || matches!(entry.source, Source::BrowsedFile | Source::Column)
                }
                Scope::Within(group) => !entry.ancestors.contains(&group),
                Scope::Menus => entry.left_out || entry.source != Source::Menu,
                Scope::Hotkeys => entry.hotkeys().is_empty(),
                Scope::Files => entry.source != Source::BrowsedFile,
            };
            if outside {
                continue;
            }
            if let Some((score, matched)) = self.score(entry, query) {
                let score = score + self.bonuses.get(position).copied().unwrap_or(0);
                self.hits.push(Hit {
                    entry: position as u32,
                    score,
                    matched,
                });
            }
        }
        // Positions are unique, so an unstable sort is still a total order.
        self.hits
            .sort_unstable_by(|a, b| b.score.cmp(&a.score).then(a.entry.cmp(&b.entry)));
        &self.hits
    }

    fn score(&mut self, entry: &Entry, query: &Query) -> Option<(u32, Field)> {
        let by_text = self.score_words(entry, query);
        let by_key = query.combo.as_ref().and_then(|combo| {
            entry
                .hotkeys()
                .iter()
                .filter_map(|key| combo.match_score(key))
                .max()
        });

        let (score, matched) = match (by_text, by_key) {
            (Some(text), Some(key)) if key > text.0 => (key, Field::Hotkey),
            (Some(text), _) => text,
            (None, Some(key)) => (key, Field::Hotkey),
            (None, None) => return None,
        };
        let score = if entry.kind == Kind::Command {
            (score / 2).max(1)
        } else {
            score
        };
        Some((score, matched))
    }

    /// Every word of the query against the best field for it.
    fn score_words(&mut self, entry: &Entry, query: &Query) -> Option<(u32, Field)> {
        let mut total = 0;
        let mut matched = Field::Name;
        let mut helped = false;
        for word in &query.words {
            let mut best: Option<(u32, Field)> = None;
            for (field, text) in entry.fields() {
                let Some(score) = self.matcher.score(word, text) else {
                    continue;
                };
                let score = score * field.weight() / 1000;
                if best.is_none_or(|(top, _)| score > top) {
                    best = Some((score, field));
                }
            }
            let (score, field) = best?;
            total += score;
            if field != Field::Name && !helped {
                (matched, helped) = (field, true);
            }
        }
        Some((total / query.words.len() as u32, matched))
    }

    /// The character positions of `entry`'s name that the query's words
    /// matched, ascending, for emphasizing them. Meant for the rows on
    /// screen only — it allocates.
    pub fn highlight(&mut self, entry: &Entry, query: &Query, positions: &mut Vec<usize>) {
        positions.clear();
        let mut found = Vec::new();
        for word in &query.words {
            if self
                .matcher
                .positions(word, entry.name(), &mut found)
                .is_some()
            {
                positions.extend(&found);
            }
        }
        positions.sort_unstable();
        positions.dedup();
    }
}

#[cfg(test)]
mod tests;
