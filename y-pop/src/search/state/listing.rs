//! The rows of the list for what is typed: recent launches, sections, a place, a prefix.

use super::{Place, Recent, Row, SectionRow, State};
use crate::model::{MenusBrowse, ResultsLayout};
use crate::search::commands::{Command, Line, PREFIXES};
use crate::search::hotkey::KeyCombo;
use crate::search::index::{Field, Index, Source};
use crate::search::matcher::fold;
use crate::search::query::{Hit, Query, Scope};
use crate::search::results::{self, Heading};

impl State {
    /// Searches for the text as it is now and rebuilds the rows, the best
    /// result selected.
    ///
    /// With nothing typed and nothing entered the rows are the **Recent**
    /// launches, if there are any, then the **Browse** sections. Inside a place,
    /// an empty box lists what it holds, in file order.
    pub(super) fn refresh(&mut self, index: &Index) {
        // The rows are about to go: a column keeps its selection for later.
        if let Some(columns) = self.columns.as_mut().filter(|columns| columns.showing) {
            columns.focused_mut().selected = self.selected.unwrap_or(0);
            columns.showing = false;
        }
        self.letters.clear();
        self.menu = None;
        self.query = Query::new(self.input.text());
        self.rows.clear();
        if self.folded {
            self.selected = None;
            return;
        }

        self.check = None;
        if let Some(prefix) = self.prefix() {
            let rest = self.input.text()[prefix.len_utf8()..].trim().to_owned();
            self.query = Query::new(&rest);
            self.list_prefixed(index, prefix, &rest);
            self.selected = self.first_selectable();
            return;
        }

        if self.query.is_empty() {
            let listed = |keep: &dyn Fn(&crate::search::index::Entry) -> bool| -> Vec<Row> {
                index
                    .entries()
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| keep(entry))
                    .map(|(position, _)| {
                        Row::Result(Hit {
                            entry: position as u32,
                            score: 0,
                            matched: Field::Name,
                        })
                    })
                    .collect()
            };
            match self.scopes.last().copied() {
                // The empty box: the last launches, then the sections.
                None => {
                    let shown = self.recent.len().min(self.recent_shown);
                    if !self.recent.is_empty() {
                        self.rows.push(Row::Header(Heading::Recent));
                        self.rows
                            .extend(self.recent[..shown].iter().map(Self::recent_result));
                    }
                    if self.recent.len() > shown {
                        self.rows.push(Row::Section(SectionRow {
                            place: Place::Recent,
                            apps: self.recent.len(),
                        }));
                    }
                    if !self.sections.is_empty() {
                        self.rows.push(Row::Header(Heading::Browse));
                        self.rows
                            .extend(self.sections.iter().copied().map(Row::Section));
                    }
                    self.rows.push(Row::Prefixes);
                }
                Some(Place::Menus) if self.columns.is_some() => {
                    self.list_column();
                    return;
                }
                Some(Place::Menus) if self.menus_browse == MenusBrowse::AZ => {
                    self.list_a_to_z(index);
                }
                // The tray icons; a group is entered as a chip, like anywhere.
                Some(Place::Menus) => self.rows.extend(listed(&|entry| {
                    entry.source == Source::Menu && entry.ancestors.is_empty() && !entry.left_out
                })),
                Some(Place::Group(group)) => self
                    .rows
                    .extend(listed(&|entry| entry.ancestors.last() == Some(&group))),
                Some(Place::Recent) => self
                    .rows
                    .extend(self.recent.iter().map(Self::recent_result)),
            }
        } else {
            let mut hits = self
                .searcher
                .search(index, &self.query, self.scope())
                .to_vec();
            // All of it, in one list: nobody came here for the five best.
            let layout = if self.scopes.last() == Some(&Place::Recent) {
                let recent = &self.recent;
                hits.retain(|hit| recent.iter().any(|row| row.entry == hit.entry));
                ResultsLayout::Flat
            } else {
                self.layout
            };
            for group in results::arrange(index, &hits, layout) {
                if group.heading != Heading::All {
                    self.rows.push(Row::Header(group.heading));
                }
                self.rows.extend(group.hits.into_iter().map(Row::Result));
            }
        }
        self.selected = self.first_selectable();
    }

    /// The focused column as the rows, at its own selection.
    pub(super) fn list_column(&mut self) {
        let Some(columns) = self.columns.as_mut() else {
            return;
        };
        columns.showing = true;
        let pane = columns.focused();
        self.rows.extend(pane.items.iter().map(|&entry| {
            Row::Result(Hit {
                entry,
                score: 0,
                matched: Field::Name,
            })
        }));
        let last = pane.items.len().checked_sub(1);
        self.selected = last.map(|last| pane.selected.min(last));
    }

    pub(super) fn recent_result(recent: &Recent) -> Row {
        Row::Result(Hit {
            entry: recent.entry,
            score: 0,
            matched: Field::Name,
        })
    }

    /// The rows of a list a prefix asked for (spec §2.7): `rest` is what was
    /// typed after it.
    pub(super) fn list_prefixed(&mut self, index: &Index, prefix: char, rest: &str) {
        match prefix {
            '>' => {
                let mut scored: Vec<(u32, Command)> = Vec::new();
                for command in Command::ALL {
                    let by_label = self
                        .searcher
                        .score_text(&self.query, &fold(command.label()));
                    // Words that are not in the label count for less.
                    let by_words = self
                        .searcher
                        .score_text(&self.query, &fold(command.keywords()))
                        .map(|score| score * 6 / 10);
                    if let Some(score) = by_label.max(by_words) {
                        scored.push((score, command));
                    }
                }
                scored.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
                if !scored.is_empty() {
                    self.rows.push(Row::Header(Heading::Commands));
                    self.rows.extend(
                        scored
                            .into_iter()
                            .map(|(_, command)| Row::Line(Line::Command(command))),
                    );
                }
            }
            '#' => self.list_hotkeys(index, rest),
            '/' => {
                let hits = if rest.is_empty() {
                    index
                        .entries()
                        .iter()
                        .enumerate()
                        .filter(|(_, entry)| entry.source == Source::BrowsedFile)
                        .map(|(position, _)| Hit {
                            entry: position as u32,
                            score: 0,
                            matched: Field::Name,
                        })
                        .collect()
                } else {
                    self.searcher
                        .search(index, &self.query, Scope::Files)
                        .to_vec()
                };
                if !hits.is_empty() {
                    self.rows.push(Row::Header(Heading::Files));
                    self.rows.extend(hits.into_iter().map(Row::Result));
                }
                // Last: the rows above it do not move when it goes.
                if self.scan.worth_a_row() {
                    self.rows.push(Row::Line(Line::Scan));
                }
            }
            '?' => {
                let mut lines = Vec::new();
                for info in PREFIXES {
                    let text = fold(&format!(
                        "{} {} {}",
                        info.prefix, info.name, info.description
                    ));
                    if self.searcher.score_text(&self.query, &text).is_some() {
                        lines.push(Row::Line(Line::Prefix(info.prefix)));
                    }
                }
                if !lines.is_empty() {
                    self.rows.push(Row::Header(Heading::Prefixes));
                    self.rows.extend(lines);
                }
            }
            _ => {}
        }
    }

    /// `#`: every binding of the file (the search hotkey too), filtered by what
    /// follows; and, for a whole combination that nothing in the file uses, one
    /// more row that asks the system whether it is free (spec §2.14).
    pub(super) fn list_hotkeys(&mut self, index: &Index, rest: &str) {
        let compact: String = rest.split_whitespace().collect();
        let typed = KeyCombo::is_query(&compact)
            .then(|| KeyCombo::parse(&compact))
            .flatten();
        let mut rows = Vec::new();

        if rest.is_empty() {
            if self.search_hotkey.is_some() {
                rows.push(Row::Line(Line::SearchHotkey));
            }
            rows.extend(
                index
                    .entries()
                    .iter()
                    .enumerate()
                    .filter(|(_, entry)| !entry.hotkeys().is_empty())
                    .map(|(position, _)| {
                        Row::Result(Hit {
                            entry: position as u32,
                            score: 0,
                            matched: Field::Hotkey,
                        })
                    }),
            );
        } else {
            let own = typed.as_ref().zip(self.search_hotkey.as_ref());
            if own.is_some_and(|(typed, own)| typed.match_score(own).is_some()) {
                rows.push(Row::Line(Line::SearchHotkey));
            }
            let hits = self
                .searcher
                .search(index, &self.query, Scope::Hotkeys)
                .to_vec();
            rows.extend(hits.into_iter().map(Row::Result));

            if let Some(combo) = typed
                && y_core::hotkey::Hotkey::parse(rest).is_some()
            {
                let used = self.search_hotkey.as_ref() == Some(&combo)
                    || index
                        .entries()
                        .iter()
                        .any(|entry| entry.hotkeys().contains(&combo));
                if !used {
                    self.check = Some(rest.to_owned());
                    rows.push(Row::Line(Line::Check));
                }
            }
        }

        if !rows.is_empty() {
            self.rows.push(Row::Header(Heading::Hotkeys));
            self.rows.extend(rows);
        }
    }
}

/// The header a name goes under in an A–Z list. Names are folded already.
pub(super) fn letter_of(name: &str) -> char {
    name.chars()
        .next()
        .filter(|c| c.is_alphabetic())
        .map_or('#', |c| c.to_uppercase().next().unwrap_or(c))
}
