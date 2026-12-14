//! What the git panel shows (`docs/design/git.md`, G16): the changes of
//! the whole repository in sections, as lines; what stays selected when the
//! status is read again; where a line leads. No window.

use std::path::Path;
use std::sync::Arc;

use super::session::{Seen, branch_text};
use super::status::{Change, RepoStatus, State};
use y_core::text::join_path as join;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Conflicts,
    Staged,
    /// Not staged: modified, deleted, renamed.
    Changes,
    Untracked,
}

impl Section {
    /// In the order shown.
    pub const ALL: [Section; 4] = [
        Section::Conflicts,
        Section::Staged,
        Section::Changes,
        Section::Untracked,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Section::Conflicts => "Conflicts",
            Section::Staged => "Staged",
            Section::Changes => "Changes",
            Section::Untracked => "Untracked",
        }
    }

    /// The state of `change` in this section, if it is in it. A conflict is
    /// in its own only; a file staged and changed again is in two.
    fn state_of(self, change: &Change) -> Option<State> {
        let conflict = [change.staged, change.not_staged].contains(&Some(State::Conflict));
        if conflict {
            return (self == Section::Conflicts).then_some(State::Conflict);
        }
        match self {
            Section::Conflicts => None,
            Section::Staged => change.staged,
            Section::Changes => change
                .not_staged
                .filter(|state| !matches!(state, State::Untracked | State::Ignored)),
            Section::Untracked => change.not_staged.filter(|&state| state == State::Untracked),
        }
    }
}

/// Which sections are folded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Folds([bool; 4]);

impl Folds {
    pub fn is_folded(&self, section: Section) -> bool {
        self.0[section as usize]
    }

    pub fn set(&mut self, section: Section, folded: bool) {
        self.0[section as usize] = folded;
    }
}

/// One line of the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Header {
        section: Section,
        count: usize,
        folded: bool,
    },
    File {
        section: Section,
        /// Its place among the section's.
        index: usize,
    },
}

/// What names a line from one status to the next: its section, and its path
/// (`None`: the section's header).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub section: Section,
    pub path: Option<String>,
}

/// The changes of one status, by section.
#[derive(Debug, Clone)]
pub struct Model {
    status: Arc<RepoStatus>,
    /// For each section, places in the status's changes, by path.
    files: [Vec<u32>; 4],
}

impl Model {
    pub fn new(status: Arc<RepoStatus>) -> Self {
        let changes = status.changes();
        let files = Section::ALL.map(|section| {
            let mut found: Vec<u32> = (0..changes.len() as u32)
                .filter(|&at| section.state_of(&changes[at as usize]).is_some())
                .collect();
            found.sort_by_cached_key(|&at| changes[at as usize].path.to_lowercase());
            found
        });
        Self { status, files }
    }

    /// Whether it is about this very status.
    pub fn is_of(&self, status: &Arc<RepoStatus>) -> bool {
        Arc::ptr_eq(&self.status, status)
    }

    /// The change a file's line shows, and its state in that section.
    pub fn file(&self, section: Section, index: usize) -> Option<(&Change, State)> {
        let at = *self.files[section as usize].get(index)?;
        let change = &self.status.changes()[at as usize];
        Some((change, section.state_of(change)?))
    }

    /// The lines shown: each section that has something, with its files
    /// unless folded.
    pub fn lines(&self, folds: Folds) -> Vec<Line> {
        let mut lines = Vec::new();
        for section in Section::ALL {
            let count = self.files[section as usize].len();
            if count == 0 {
                continue;
            }
            let folded = folds.is_folded(section);
            lines.push(Line::Header {
                section,
                count,
                folded,
            });
            if !folded {
                lines.extend((0..count).map(|index| Line::File { section, index }));
            }
        }
        lines
    }

    pub fn key(&self, line: Line) -> Option<Key> {
        Some(match line {
            Line::Header { section, .. } => Key {
                section,
                path: None,
            },
            Line::File { section, index } => Key {
                section,
                path: Some(self.file(section, index)?.0.path.clone()),
            },
        })
    }

    /// The text of a line: a header's title and count, a file's path from the
    /// root (a folder ends with `\`; a rename says what it was).
    pub fn text(&self, line: Line) -> String {
        match line {
            Line::Header { section, count, .. } => format!("{} ({count})", section.title()),
            Line::File { section, index } => {
                let Some((change, state)) = self.file(section, index) else {
                    return String::new();
                };
                let mut text = windows_path(&change.path);
                if change.is_dir {
                    text.push('\\');
                }
                if state == State::Renamed
                    && let Some(original) = &change.original
                {
                    text += &format!("  ← {}", windows_path(original));
                }
                text
            }
        }
    }

    /// Where `key` is among `lines`: in its section, else its path in another
    /// (a file staged meanwhile).
    pub fn find(&self, lines: &[Line], key: &Key) -> Option<usize> {
        let at = |same_section: bool| {
            lines.iter().position(|&line| {
                self.key(line).is_some_and(|found| {
                    found.path == key.path
                        && (found.section == key.section) == same_section
                        && (same_section || key.path.is_some())
                })
            })
        };
        at(true).or_else(|| at(false))
    }
}

fn windows_path(path: &str) -> String {
    path.replace('/', "\\")
}

/// The full path of `relative` (from the root, with `/`).
pub fn full_path(root: &str, relative: &str) -> String {
    join(root, &windows_path(relative))
}

/// Where the list goes for `relative`: the nearest folder above it that is
/// there, and the name in it that leads to it (which may be gone). **Disk
/// work: on a worker.**
pub fn locate(root: &str, relative: &str) -> (String, Option<String>) {
    let parts: Vec<&str> = relative
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    for depth in (1..parts.len()).rev() {
        let folder = full_path(root, &parts[..depth].join("/"));
        if Path::new(&folder).is_dir() {
            return (folder, Some(parts[depth].to_string()));
        }
    }
    (root.to_string(), parts.first().map(|name| name.to_string()))
}

/// What the panel says at its top.
pub fn title(seen: &Seen) -> String {
    match seen {
        Seen::Ready { status, .. } => branch_text(&status.branch),
        _ => "git".to_string(),
    }
}

/// What the panel says in place of lines: why there are none. `looking`: a
/// look is under way, so "outside a repository" is not known yet. `None`:
/// there are lines.
pub fn empty_text(seen: &Seen, looking: bool) -> Option<[&str; 2]> {
    Some(match seen {
        Seen::Outside if looking => ["", ""],
        Seen::Outside => ["Not a local git repository", ""],
        Seen::Untrusted { .. } => ["This repository is not trusted", "Ctrl+G to trust it"],
        Seen::Blocked { .. } => ["Blocked by its configuration", "Ctrl+G to see why"],
        Seen::Hidden { .. } => ["git is hidden here", "Ctrl+G to show it"],
        Seen::Reading { .. } => ["Reading…", ""],
        Seen::Failed { message, .. } => ["git failed", message.lines().next().unwrap_or("")],
        Seen::Ready { status, .. } => {
            let listed = |change| Section::ALL.iter().any(|s| s.state_of(change).is_some());
            if status.changes().iter().any(listed) {
                return None;
            }
            ["No changes", ""]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Folder;

    fn status(output: &str) -> Arc<RepoStatus> {
        Arc::new(RepoStatus::parse(output.replace('\n', "\0").as_bytes()))
    }

    fn busy() -> Arc<RepoStatus> {
        status(
            "# branch.oid abcdef0123\n# branch.head main\n\
             1 MM N... 1 1 1 a b src/both.rs\n1 .D N... 1 1 1 a b gone\n\
             1 A. N... 1 1 1 a b Added\n\
             2 R. N... 1 1 1 a b R100 docs/new.md\ndocs/old.md\n\
             u UU N... 1 1 1 1 a b c clash\n? zed/\n? apple\n! out.log\n",
        )
    }

    fn texts(model: &Model, folds: Folds) -> Vec<String> {
        model
            .lines(folds)
            .into_iter()
            .map(|line| model.text(line))
            .collect()
    }

    #[test]
    fn the_changes_are_sorted_into_sections_and_empty_ones_left_out() {
        let model = Model::new(busy());
        assert_eq!(
            texts(&model, Folds::default()),
            [
                "Conflicts (1)",
                "clash",
                "Staged (3)",
                "Added",
                "docs\\new.md  ← docs\\old.md",
                "src\\both.rs",
                "Changes (2)",
                "gone",
                "src\\both.rs",
                "Untracked (2)",
                "apple",
                "zed\\",
            ]
        );
        let states: Vec<State> = model
            .lines(Folds::default())
            .into_iter()
            .filter_map(|line| match line {
                Line::File { section, index } => model.file(section, index).map(|(_, s)| s),
                Line::Header { .. } => None,
            })
            .collect();
        use State::{Conflict, Deleted, Modified, Renamed, Staged, Untracked};
        assert_eq!(
            states,
            [
                Conflict, Staged, Renamed, Staged, Deleted, Modified, Untracked, Untracked
            ]
        );
        assert!(
            texts(
                &Model::new(status("# branch.head main\n")),
                Folds::default()
            )
            .is_empty()
        );
    }

    #[test]
    fn a_folded_section_keeps_its_header_only() {
        let model = Model::new(busy());
        let mut folds = Folds::default();
        folds.set(Section::Staged, true);
        folds.set(Section::Changes, true);
        assert_eq!(
            texts(&model, folds),
            [
                "Conflicts (1)",
                "clash",
                "Staged (3)",
                "Changes (2)",
                "Untracked (2)",
                "apple",
                "zed\\",
            ]
        );
    }

    #[test]
    fn the_selection_follows_its_file_even_into_another_section() {
        let before = Model::new(status("? a\n? b\n1 .M N... 1 1 1 a b c\n"));
        let lines = before.lines(Folds::default());
        // Changes (1), c, Untracked (2), a, b.
        let b = before.key(lines[4]).expect("b");
        let header = before.key(lines[2]).expect("Untracked");

        // `b` is staged: it is found there.
        let after = Model::new(status("1 A. N... 1 1 1 a b b\n? a\n"));
        let lines = after.lines(Folds::default());
        assert_eq!(after.find(&lines, &b), Some(1));
        assert_eq!(after.find(&lines, &header), Some(2));

        // Gone altogether; and a header whose section went is not another's.
        let after = Model::new(status("1 .M N... 1 1 1 a b c\n"));
        let lines = after.lines(Folds::default());
        assert_eq!(after.find(&lines, &b), None);
        assert_eq!(after.find(&lines, &header), None);
    }

    #[test]
    fn a_file_staged_and_changed_stays_in_the_section_it_was_picked_in() {
        let model = Model::new(busy());
        let lines = model.lines(Folds::default());
        for at in [5, 8] {
            let key = model.key(lines[at]).expect("both.rs");
            assert_eq!(model.find(&lines, &key), Some(at));
        }
    }

    #[test]
    fn a_line_leads_to_the_nearest_folder_that_is_there() {
        let folder = Folder::new();
        folder.write("a/b/c.txt", "");
        let root = folder.0.to_str().expect("UTF-8");
        let at = |relative: &str| locate(root, relative);
        assert_eq!(
            at("a/b/c.txt"),
            (full_path(root, "a/b"), Some("c.txt".into()))
        );
        // A file gone from a folder that is there, then from one that is not.
        assert_eq!(at("a/gone"), (full_path(root, "a"), Some("gone".into())));
        assert_eq!(
            at("a/old/deeper/x"),
            (full_path(root, "a"), Some("old".into()))
        );
        assert_eq!(at("nowhere/x"), (root.to_string(), Some("nowhere".into())));
        // An untracked folder is selected in its parent.
        assert_eq!(at("a/b/"), (full_path(root, "a"), Some("b".into())));
        assert_eq!(full_path(r"D:\", "x/y"), r"D:\x\y");
    }

    #[test]
    fn the_panel_says_why_it_is_empty() {
        let root = || r"C:\r".to_string();
        fn first(seen: &Seen, looking: bool) -> Option<&str> {
            empty_text(seen, looking).map(|[first, _]| first)
        }
        assert_eq!(first(&Seen::Outside, true), Some(""));
        assert_eq!(
            first(&Seen::Outside, false),
            Some("Not a local git repository")
        );
        assert_eq!(
            first(&Seen::Hidden { root: root() }, false),
            Some("git is hidden here")
        );
        let ready = |output| Seen::Ready {
            root: root(),
            status: status(output),
        };
        assert_eq!(
            first(&ready("# branch.head main\n"), false),
            Some("No changes")
        );
        assert_eq!(first(&ready("? a\n"), false), None);
        assert_eq!(
            title(&ready("# branch.head main\n# branch.ab +2 -0\n")),
            "main ↑2"
        );
        assert_eq!(title(&Seen::Outside), "git");
    }
}
