//! Quick jump (phase 4, slice 9, D4): one fuzzy search over the places one
//! may want to go to, opened with `Ctrl+P`: the open tabs (of every window),
//! the favourites, the shelf, the recent folders, the drives, and what can be
//! brought back (a closed tab, a closed window, a previous session). Each row
//! is tagged with where it comes from.
//!
//! This module is the pure part, with no window and no disk (unit tested):
//! the caller gathers the [`Item`]s, [`Jump::new`] orders them and drops the
//! duplicates, [`Jump::search`] ranks them for what is typed with the matcher
//! of `y-core`. The items are folded once, when the box opens; a key press
//! only scores a few hundred short texts.
//!
//! A folder that is in several sources is **one** row, with the tag of the
//! best source ([`Source`] is in that order): a tab, a favourite, the shelf,
//! a recent folder, a drive. Nothing here checks that a folder exists (that
//! would touch the disk): one that is gone fails when opened.

use y_core::matcher::{Matcher, fold};

use crate::state::shelf::same_folder;

/// Where an item comes from, best first: the order of two rows that match
/// equally, and of the rows of an empty box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    Tab,
    Favourite,
    Shelf,
    Recent,
    Drive,
    ClosedTab,
    ClosedWindow,
    Session,
}

impl Source {
    /// The tag a row wears.
    pub fn tag(self) -> &'static str {
        match self {
            Source::Tab => "Tab",
            Source::Favourite => "Favourite",
            Source::Shelf => "Shelf",
            Source::Recent => "Recent",
            Source::Drive => "Drive",
            Source::ClosedTab => "Closed tab",
            Source::ClosedWindow => "Closed window",
            Source::Session => "Session",
        }
    }

    /// A folder (opened where it is), as opposed to something brought back.
    fn is_folder(self) -> bool {
        matches!(
            self,
            Source::Tab | Source::Favourite | Source::Shelf | Source::Recent | Source::Drive
        )
    }
}

/// What choosing a row does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// Switch to a tab: its window (a handle, as a number) and its place in
    /// that window.
    Tab {
        window: isize,
        index: usize,
    },
    /// Switch to a tab and to its hidden second pane (dual pane).
    SecondPane {
        window: isize,
        index: usize,
    },
    /// Open the folder.
    Folder(String),
    /// Bring back a closed tab of this window, a closed window, a previous
    /// session: its place in the lists of the tab-list menu.
    ClosedTab(usize),
    ClosedWindow(usize),
    Session(usize),
}

/// One row of the box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub source: Source,
    /// What is searched first and shown big: a folder's name, a window's or a
    /// session's label.
    pub name: String,
    /// The folder's path (shown dimmed, searched too); empty for what is
    /// brought back.
    pub folder: String,
    pub target: Target,
}

/// Which sources the box searches (`<quick-jump sources="…">`), by the words
/// the file uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sources {
    pub tabs: bool,
    pub favourites: bool,
    pub shelf: bool,
    pub recent: bool,
    pub drives: bool,
    /// Closed tabs, closed windows and previous sessions.
    pub history: bool,
}

impl Default for Sources {
    fn default() -> Self {
        Sources::ALL
    }
}

impl Sources {
    pub const ALL: Sources = Sources {
        tabs: true,
        favourites: true,
        shelf: true,
        recent: true,
        drives: true,
        history: true,
    };

    /// The words the file uses.
    pub const WORDS: [&'static str; 6] =
        ["tabs", "favourites", "shelf", "recent", "drives", "history"];

    /// Reads `tabs favourites …` (spaces or commas); the error names the
    /// words that are not sources.
    pub fn parse(text: &str) -> Result<Sources, String> {
        let mut sources = Sources {
            tabs: false,
            favourites: false,
            shelf: false,
            recent: false,
            drives: false,
            history: false,
        };
        let mut unknown = Vec::new();
        for word in text.split([' ', ',']).filter(|w| !w.is_empty()) {
            match word.to_ascii_lowercase().as_str() {
                "tabs" => sources.tabs = true,
                "favourites" => sources.favourites = true,
                "shelf" => sources.shelf = true,
                "recent" => sources.recent = true,
                "drives" => sources.drives = true,
                "history" => sources.history = true,
                _ => unknown.push(format!("\"{word}\"")),
            }
        }
        if unknown.is_empty() {
            Ok(sources)
        } else {
            Err(format!(
                "{} not {} of {}",
                unknown.join(", "),
                if unknown.len() == 1 {
                    "one"
                } else {
                    "sources, but"
                },
                Self::WORDS.join(" ")
            ))
        }
    }

    /// Whether items of `source` are searched.
    pub fn has(&self, source: Source) -> bool {
        match source {
            Source::Tab => self.tabs,
            Source::Favourite => self.favourites,
            Source::Shelf => self.shelf,
            Source::Recent => self.recent,
            Source::Drive => self.drives,
            Source::ClosedTab | Source::ClosedWindow | Source::Session => self.history,
        }
    }
}

/// The settings of quick jump (`<quick-jump>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuickJump {
    pub sources: Sources,
    /// How many rows the list shows at most.
    pub max: usize,
}

impl Default for QuickJump {
    fn default() -> Self {
        Self {
            sources: Sources::ALL,
            max: 12,
        }
    }
}

/// A row that matched: which item, how well, and which characters of its
/// name to emphasize.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Index into [`Jump::items`].
    pub item: usize,
    pub score: u32,
    /// Characters of the name that the words matched, ascending.
    pub name_positions: Vec<usize>,
}

/// The items of an open box, folded for matching.
pub struct Jump {
    items: Vec<Item>,
    /// `(name, folder)` of each item, folded.
    folded: Vec<(String, String)>,
    matcher: Matcher,
}

/// What a match in the path is worth next to one in the name: the name is
/// what one types.
fn path_weight(score: u32) -> u32 {
    score / 2
}

impl Jump {
    /// The box over `items`: put in the order of [`Source`] (the caller's
    /// order is kept inside a source: the current window's tabs first), a
    /// folder that comes from several sources kept once, with the best.
    pub fn new(mut items: Vec<Item>) -> Jump {
        items.sort_by_key(|item| item.source);
        let mut kept: Vec<Item> = Vec::with_capacity(items.len());
        for item in items {
            let twice = item.source.is_folder()
                && kept
                    .iter()
                    .any(|k| k.source.is_folder() && same_folder(&k.folder, &item.folder));
            if !twice {
                kept.push(item);
            }
        }
        let folded = kept
            .iter()
            .map(|i| (fold(&i.name), fold(&i.folder)))
            .collect();
        Jump {
            items: kept,
            folded,
            matcher: Matcher::new(),
        }
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    /// Takes the item `index` away (a recent folder the user removed): the
    /// hits of a search before it are stale, search again.
    pub fn remove(&mut self, index: usize) -> Option<Item> {
        if index >= self.items.len() {
            return None;
        }
        self.folded.remove(index);
        Some(self.items.remove(index))
    }

    /// The best `max` rows for `query`, best first. Empty (or only spaces):
    /// the first `max` items, in the order of [`Source`]. Each word of the
    /// query must match the name or the folder; the words' scores add.
    pub fn search(&mut self, query: &str, max: usize) -> Vec<Hit> {
        let words: Vec<Vec<char>> = fold(query)
            .split_whitespace()
            .map(|w| w.chars().collect())
            .collect();
        if words.is_empty() {
            return (0..self.items.len().min(max))
                .map(|item| Hit {
                    item,
                    score: 0,
                    name_positions: Vec::new(),
                })
                .collect();
        }
        let mut hits = Vec::new();
        let mut spots = Vec::new();
        'items: for (index, (name, folder)) in self.folded.iter().enumerate() {
            let mut total = 0;
            let mut positions: Vec<usize> = Vec::new();
            for word in &words {
                let in_name = self.matcher.positions(word, name, &mut spots);
                let by_name = in_name.unwrap_or(0);
                if in_name.is_some() {
                    positions.extend(spots.iter().copied());
                }
                let by_path = self.matcher.score(word, folder).map_or(0, path_weight);
                if in_name.is_none() && by_path == 0 {
                    continue 'items;
                }
                total += by_name.max(by_path);
            }
            positions.sort_unstable();
            positions.dedup();
            hits.push(Hit {
                item: index,
                score: total,
                name_positions: positions,
            });
        }
        // Best score first; a tie goes to the better source (items are in
        // that order already, and the sort is stable), then the shorter name.
        hits.sort_by(|a, b| {
            b.score
                .cmp(&a.score)
                .then_with(|| self.items[a.item].source.cmp(&self.items[b.item].source))
                .then_with(|| {
                    self.items[a.item]
                        .name
                        .len()
                        .cmp(&self.items[b.item].name.len())
                })
        });
        hits.truncate(max);
        hits
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn an_item_taken_away_is_not_found_any_more() {
        let item = |name: &str| Item {
            source: Source::Recent,
            name: name.into(),
            folder: format!(r"C:\{name}"),
            target: Target::Folder(format!(r"C:\{name}")),
        };
        let mut jump = Jump::new(vec![item("alpha"), item("beta")]);
        assert_eq!(jump.search("beta", 5).len(), 1);
        assert_eq!(jump.remove(1).map(|i| i.name), Some("beta".to_string()));
        assert!(jump.search("beta", 5).is_empty());
        assert_eq!(jump.search("alpha", 5).len(), 1);
        assert!(jump.remove(7).is_none());
    }

    use super::*;

    fn folder(source: Source, name: &str, path: &str) -> Item {
        Item {
            source,
            name: name.into(),
            folder: path.into(),
            target: Target::Folder(path.into()),
        }
    }

    fn names(jump: &mut Jump, query: &str) -> Vec<String> {
        jump.search(query, 20)
            .iter()
            .map(|h| jump.items()[h.item].name.clone())
            .collect()
    }

    #[test]
    fn a_folder_in_several_sources_is_one_row_with_the_best_tag() {
        let jump = Jump::new(vec![
            folder(Source::Recent, "ypo-lite", r"C:\Dev\ypo-lite"),
            folder(Source::Favourite, "ypo-lite", r"c:\dev\ypo-lite\"),
            folder(Source::Tab, "ypo-lite", r"C:\Dev\ypo-lite"),
            folder(Source::Drive, "Windows (C:)", r"C:\"),
        ]);
        let tags: Vec<&str> = jump.items().iter().map(|i| i.source.tag()).collect();
        assert_eq!(tags, ["Tab", "Drive"]);
    }

    #[test]
    fn what_is_brought_back_is_never_taken_for_a_duplicate() {
        let jump = Jump::new(vec![
            folder(Source::Tab, "src", r"C:\src"),
            Item {
                source: Source::ClosedTab,
                name: "src".into(),
                folder: r"C:\src".into(),
                target: Target::ClosedTab(0),
            },
            Item {
                source: Source::Session,
                name: "Today 09:00 — 1 window, 2 tabs".into(),
                folder: String::new(),
                target: Target::Session(0),
            },
            Item {
                source: Source::Session,
                name: "Yesterday 18:40 — 2 windows, 9 tabs".into(),
                folder: String::new(),
                target: Target::Session(1),
            },
        ]);
        assert_eq!(jump.items().len(), 4);
    }

    #[test]
    fn an_empty_box_lists_the_sources_in_order_up_to_the_limit() {
        let mut jump = Jump::new(vec![
            folder(Source::Recent, "r1", r"C:\r1"),
            folder(Source::Tab, "t1", r"C:\t1"),
            folder(Source::Recent, "r2", r"C:\r2"),
            folder(Source::Tab, "t2", r"C:\t2"),
            folder(Source::Favourite, "f1", r"C:\f1"),
        ]);
        assert_eq!(
            names(&mut jump, ""),
            ["t1", "t2", "f1", "r1", "r2"],
            "the caller's order inside a source"
        );
        assert_eq!(names(&mut jump, "   "), names(&mut jump, ""));
        assert_eq!(jump.search("", 2).len(), 2);
    }

    #[test]
    fn a_better_kind_of_match_comes_first_and_the_name_beats_the_path() {
        let mut jump = Jump::new(vec![
            folder(Source::Recent, "Documents", r"C:\Users\me\Documents"),
            folder(Source::Recent, "my docs", r"D:\my docs"),
            folder(Source::Recent, "Photos", r"C:\Users\me\Documents\Photos"),
            folder(Source::Recent, "Other", r"C:\Other"),
        ]);
        // A name that starts with it, then a word start, then a path only.
        assert_eq!(names(&mut jump, "doc"), ["Documents", "my docs", "Photos"]);
        assert_eq!(names(&mut jump, "zzz"), Vec::<String>::new());
    }

    #[test]
    fn every_word_must_match_the_name_or_the_path() {
        let mut jump = Jump::new(vec![
            folder(Source::Recent, "src", r"C:\Dev\ypo-lite\src"),
            folder(Source::Recent, "src", r"C:\Other\src"),
            folder(Source::Recent, "docs", r"C:\Dev\ypo-lite\docs"),
        ]);
        let hits = jump.search("ypo src", 20);
        assert_eq!(hits.len(), 1, "the other src is not in ypo-lite");
        assert_eq!(jump.items()[hits[0].item].folder, r"C:\Dev\ypo-lite\src");
        assert_eq!(names(&mut jump, "SRC").len(), 2, "case does not matter");
    }

    #[test]
    fn accents_do_not_matter_and_the_matched_letters_are_given() {
        let mut jump = Jump::new(vec![folder(
            Source::Recent,
            "Photographies",
            r"C:\Été\Photographies",
        )]);
        let hits = jump.search("phot", 5);
        assert_eq!(hits[0].name_positions, [0, 1, 2, 3]);
        assert_eq!(jump.search("ete", 5).len(), 1, "the path, folded");
        let by_path = jump.search("ete", 5);
        assert!(
            by_path[0].name_positions.is_empty(),
            "nothing of the name to emphasize"
        );
    }

    #[test]
    fn equal_scores_go_to_the_better_source_then_the_shorter_name() {
        let mut jump = Jump::new(vec![
            folder(Source::Recent, "abc", r"C:\1"),
            folder(Source::Favourite, "abc", r"C:\2"),
            folder(Source::Recent, "ab", r"C:\3"),
        ]);
        let order: Vec<String> = jump
            .search("ab", 5)
            .iter()
            .map(|h| {
                format!(
                    "{}:{}",
                    jump.items()[h.item].source.tag(),
                    jump.items()[h.item].name
                )
            })
            .collect();
        assert_eq!(order[0], "Recent:ab", "the shorter name covers more of it");
        assert_eq!(
            order,
            ["Recent:ab", "Favourite:abc", "Recent:abc"],
            "a tie goes to the better source"
        );
    }

    #[test]
    fn the_sources_are_read_from_their_words() {
        assert_eq!(
            Sources::parse("tabs favourites shelf recent drives history"),
            Ok(Sources::ALL)
        );
        let some = Sources::parse("tabs, RECENT").unwrap();
        assert!(some.tabs && some.recent && !some.shelf && !some.history);
        assert!(some.has(Source::Tab) && !some.has(Source::Session));
        assert!(
            Sources::parse("tabs history")
                .unwrap()
                .has(Source::ClosedWindow)
        );
        let error = Sources::parse("tabs bookmarks").unwrap_err();
        assert!(
            error.contains("\"bookmarks\"") && error.contains("favourites"),
            "{error}"
        );
        assert_eq!(
            Sources::parse("").unwrap(),
            Sources::parse(" ").unwrap(),
            "none at all"
        );
        assert_eq!(QuickJump::default().max, 12);
    }
}
