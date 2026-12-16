//! What the palette lists: the rows that match what is typed, their order, and
//! the one that is selected. No window.

use std::cmp::Reverse;

use y_core::matcher::{Matcher, fold};

use crate::commands::Command;

/// The most rows seen at once.
pub(super) const VISIBLE: usize = 12;
/// Scores up to this are of letters found here and there
/// (`y_core::matcher`): not enough to put a recent command before a better
/// match.
const SCATTERED_TOP: u32 = 300;

/// A command as the palette shows it.
pub(crate) struct Row {
    pub command: Command,
    /// "Lines: Sort".
    pub title: String,
    /// Its keys, empty if it has none.
    pub hint: String,
    pub enabled: bool,
}

impl Row {
    /// A row to choose that has no key of its own.
    pub(crate) fn new(command: Command, title: String) -> Self {
        Self {
            command,
            title,
            hint: String::new(),
            enabled: true,
        }
    }
}

/// A row that matches.
pub(crate) struct Shown {
    /// Its place in [`List::rows`].
    pub row: usize,
    /// The characters of the title that matched, ascending.
    pub matched: Vec<usize>,
}

pub(crate) struct List {
    rows: Vec<Row>,
    /// Their titles folded for the matcher, one char for one char.
    folded: Vec<String>,
    /// What was run from the palette, the latest first.
    recent: Vec<Command>,
    pub shown: Vec<Shown>,
    /// In [`List::shown`]; `None` if nothing there can be run.
    pub selected: Option<usize>,
    /// The first row of [`List::shown`] in sight.
    pub top: usize,
    /// A row for what is typed: what it does with it, and its command.
    offered: Option<(&'static str, Command)>,
}

impl List {
    pub(crate) fn new(rows: Vec<Row>, recent: Vec<Command>) -> Self {
        let folded = rows.iter().map(|row| fold(&row.title)).collect();
        let mut list = Self {
            rows,
            folded,
            recent,
            shown: Vec::new(),
            selected: None,
            top: 0,
            offered: None,
        };
        list.filter("");
        list
    }

    /// Adds, over the matches, a row `verb "what is typed"` while that is no
    /// row's title.
    pub(crate) fn offer(&mut self, verb: &'static str, command: Command) {
        self.offered = Some((verb, command));
    }

    pub(crate) fn row(&self, shown: &Shown) -> &Row {
        &self.rows[shown.row]
    }

    /// Lists what matches every word of `query`: the commands run lately
    /// first, the latest leading, then the others, the best match leading.
    pub(crate) fn filter(&mut self, query: &str) {
        let words: Vec<Vec<char>> = fold(query)
            .split_whitespace()
            .map(|word| word.chars().collect())
            .collect();
        // The offered row of the query before goes.
        self.rows.truncate(self.folded.len());
        let mut matcher = Matcher::new();
        let mut positions = Vec::new();
        let mut found = Vec::new();
        for (index, text) in self.folded.iter().enumerate() {
            let mut matched = Vec::new();
            let mut weakest = u32::MAX;
            let all = words.iter().all(|word| {
                let score = matcher.positions(word, text, &mut positions);
                weakest = weakest.min(score.unwrap_or(0));
                matched.extend_from_slice(&positions);
                score.is_some()
            });
            if !all {
                continue;
            }
            matched.sort_unstable();
            matched.dedup();
            let command = self.rows[index].command;
            let age = self
                .recent
                .iter()
                .position(|&c| c == command)
                .filter(|_| words.is_empty() || weakest > SCATTERED_TOP)
                .unwrap_or(usize::MAX);
            let score = if words.is_empty() { 0 } else { weakest };
            found.push((
                (age, Reverse(score), index),
                Shown {
                    row: index,
                    matched,
                },
            ));
        }
        found.sort_unstable_by_key(|(key, _)| *key);
        self.shown = found.into_iter().map(|(_, shown)| shown).collect();
        let typed = query.trim();
        if let Some((verb, command)) = self.offered
            && !typed.is_empty()
            && !self.rows.iter().any(|row| row.title == typed)
        {
            self.rows.push(Row {
                command,
                title: format!("{verb} \u{201C}{typed}\u{201D}"),
                hint: String::new(),
                enabled: true,
            });
            let row = self.rows.len() - 1;
            self.shown.insert(
                0,
                Shown {
                    row,
                    matched: Vec::new(),
                },
            );
        }
        self.top = 0;
        self.selected = (0..self.shown.len()).find(|&i| self.usable(i));
        self.reveal();
    }

    fn usable(&self, shown: usize) -> bool {
        self.shown
            .get(shown)
            .is_some_and(|s| self.rows[s.row].enabled)
    }

    /// Moves the selection `by` usable rows, down if positive; one step goes
    /// round at the ends, a longer move stops there.
    pub(crate) fn step(&mut self, by: isize) {
        let usable: Vec<usize> = (0..self.shown.len()).filter(|&i| self.usable(i)).collect();
        let Some(at) = self
            .selected
            .and_then(|s| usable.iter().position(|&i| i == s))
        else {
            return;
        };
        let count = usable.len() as isize;
        let next = at as isize + by;
        let next = if by.abs() == 1 {
            next.rem_euclid(count)
        } else {
            next.clamp(0, count - 1)
        };
        self.selected = Some(usable[next as usize]);
        self.reveal();
    }

    /// Selects the row `shown`, if it can be run.
    pub(crate) fn select(&mut self, shown: usize) {
        if self.usable(shown) {
            self.selected = Some(shown);
        }
    }

    /// The command of the selected row.
    pub(crate) fn chosen(&self) -> Option<Command> {
        let shown = self.shown.get(self.selected?)?;
        Some(self.row(shown).command)
    }

    /// Turns the list under its window, leaving the selection.
    pub(crate) fn scroll(&mut self, by: isize) {
        let last = self.shown.len().saturating_sub(VISIBLE);
        self.top = self.top.saturating_add_signed(by).min(last);
    }

    /// Scrolls so that the selection is in sight.
    fn reveal(&mut self) {
        let Some(selected) = self.selected else {
            return;
        };
        if selected < self.top {
            self.top = selected;
        } else if selected >= self.top + VISIBLE {
            self.top = selected + 1 - VISIBLE;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use y_textedit::Command as Editing;

    fn list(recent: Vec<Command>) -> List {
        let row = |command: Command, enabled| {
            let (group, label) = command.title();
            Row {
                command,
                title: format!("{group}: {label}"),
                hint: String::new(),
                enabled,
            }
        };
        let edit = Command::Edit;
        List::new(
            vec![
                row(Command::Save, true),
                row(edit(Editing::Undo), false),
                row(edit(Editing::SortLines), true),
                row(edit(Editing::RemoveDuplicateLines), true),
                row(Command::WordWrap, true),
            ],
            recent,
        )
    }

    fn commands(list: &List) -> Vec<Command> {
        list.shown.iter().map(|s| list.row(s).command).collect()
    }

    #[test]
    fn recent_commands_come_first_the_latest_leading() {
        let sort = Command::Edit(Editing::SortLines);
        let list = list(vec![Command::WordWrap, sort]);
        assert_eq!(
            commands(&list)[..3],
            [Command::WordWrap, sort, Command::Save]
        );
        assert_eq!(list.chosen(), Some(Command::WordWrap));
    }

    #[test]
    fn every_word_typed_has_to_match() {
        let mut list = list(Vec::new());
        list.filter("lines sort");
        assert_eq!(commands(&list), [Command::Edit(Editing::SortLines)]);
        list.filter("rdl");
        assert_eq!(
            list.chosen(),
            Some(Command::Edit(Editing::RemoveDuplicateLines))
        );
        list.filter("zzz");
        assert_eq!((list.shown.len(), list.chosen()), (0, None));
    }

    #[test]
    fn a_recent_command_matched_by_stray_letters_does_not_lead() {
        // "so": the start of "Sort", only scattered letters in "Word wrap".
        let mut list = list(vec![Command::WordWrap, Command::Save]);
        list.filter("so");
        assert_eq!(commands(&list)[0], Command::Edit(Editing::SortLines));
    }

    #[test]
    fn the_selection_passes_over_what_cannot_run_and_goes_round() {
        let mut list = list(Vec::new());
        list.step(1);
        assert_eq!(list.chosen(), Some(Command::Edit(Editing::SortLines)));
        list.step(-1);
        list.step(-1);
        assert_eq!(list.chosen(), Some(Command::WordWrap));
        list.select(1);
        assert_eq!(list.chosen(), Some(Command::WordWrap));
    }
}
