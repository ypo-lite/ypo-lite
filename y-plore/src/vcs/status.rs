//! What a repository's status says about each path (`docs/design/git-plan.md`,
//! "The model"): the output of `git status --porcelain=v2 --branch -z` turned
//! into a [`RepoStatus`] that answers, for a path, which states it has on the
//! **staged** and on the **not staged** side. No window, no disk, no process.
//!
//! A status lists what differs: a path it does not know is clean (or ignored,
//! when ignored files were not asked for). Folder totals are added up once,
//! here, so that a lookup (one per painted row) never walks the changes.

use std::collections::HashMap;

/// What happened to a path. `clean` is not one: it is the absence of any.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum State {
    /// Unmerged.
    Conflict,
    Deleted,
    /// Changed, not staged.
    Modified,
    /// Renamed or copied.
    Renamed,
    /// Added or changed in the index.
    Staged,
    Untracked,
    /// Excluded by the ignore rules (only listed when asked for).
    Ignored,
}

impl State {
    /// Every state, in the default order of urgency.
    pub const ALL: [State; 7] = [
        State::Conflict,
        State::Deleted,
        State::Modified,
        State::Renamed,
        State::Staged,
        State::Untracked,
        State::Ignored,
    ];

    fn index(self) -> usize {
        self as usize
    }
}

/// Where a change is: in the index, or in the files only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Staged,
    NotStaged,
}

impl Side {
    pub const BOTH: [Side; 2] = [Side::Staged, Side::NotStaged];
}

/// Which state wins where only one can be shown (G3): the most urgent first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Priority {
    order: [State; 7],
    /// A bit for each state not to be shown, by its place in [`State`].
    hidden: u8,
}

impl Default for Priority {
    fn default() -> Self {
        Self {
            order: State::ALL,
            hidden: 0,
        }
    }
}

impl Priority {
    /// `first` in its order (a state named twice counts once), then the states
    /// it leaves out, in the default order.
    pub fn new(first: &[State]) -> Self {
        let mut order = State::ALL;
        let mut filled = 0;
        for &state in first.iter().chain(State::ALL.iter()) {
            if !order[..filled].contains(&state) {
                order[filled] = state;
                filled += 1;
            }
        }
        Self { order, hidden: 0 }
    }

    pub fn order(&self) -> &[State] {
        &self.order
    }

    /// The same, `state` passed over: it keeps its place, and never wins.
    pub fn hiding(mut self, state: State) -> Self {
        self.hidden |= 1 << state.index();
        self
    }

    /// The states that can win, the most urgent first.
    pub fn shown(&self) -> impl Iterator<Item = State> + '_ {
        self.order
            .iter()
            .copied()
            .filter(|state| self.hidden & (1 << state.index()) == 0)
    }
}

/// How many paths have each state on each side: what one row says. A file
/// counts once per side it changed on; a folder adds up what is under it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Totals([[u32; 7]; 2]);

impl Totals {
    pub fn count(&self, side: Side, state: State) -> u32 {
        self.0[side as usize][state.index()]
    }

    fn add(&mut self, side: Side, state: State) {
        self.0[side as usize][state.index()] += 1;
    }

    /// The state the status column shows on `side`.
    pub fn most_urgent(&self, side: Side, priority: &Priority) -> Option<State> {
        priority.shown().find(|&state| self.count(side, state) > 0)
    }

    /// The state the badge on the icon shows: both sides together.
    pub fn badge(&self, priority: &Priority) -> Option<State> {
        priority
            .shown()
            .find(|&state| Side::BOTH.iter().any(|&side| self.count(side, state) > 0))
    }
}

/// One path the status lists.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    /// From the repository's root, with `/`, without a trailing one.
    pub path: String,
    /// An untracked or ignored folder, listed once for all it holds.
    pub is_dir: bool,
    pub staged: Option<State>,
    pub not_staged: Option<State>,
    /// The path before a rename or a copy.
    pub original: Option<String>,
}

impl Change {
    pub fn on(&self, side: Side) -> Option<State> {
        match side {
            Side::Staged => self.staged,
            Side::NotStaged => self.not_staged,
        }
    }

    fn totals(&self) -> Totals {
        let mut totals = Totals::default();
        for side in Side::BOTH {
            if let Some(state) = self.on(side) {
                totals.add(side, state);
            }
        }
        totals
    }
}

/// The branch the repository is on.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Branch {
    /// `None` when `HEAD` is detached.
    pub name: Option<String>,
    /// The commit of `HEAD`; `None` before the first commit.
    pub commit: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

/// One repository's status. Paths are matched ignoring case, as the folder
/// looks are: two names that differ in case only share their states.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct RepoStatus {
    pub branch: Branch,
    /// libgit2 read it, git not being used: the status bar says so.
    pub fallback: bool,
    changes: Vec<Change>,
    /// Folded path to its place in `changes`.
    paths: HashMap<String, usize>,
    /// Folded folder path (`""`: the root) to what is under it.
    folders: HashMap<String, Totals>,
}

/// The form paths are looked up in.
fn fold(path: &str) -> String {
    path.to_lowercase()
}

impl RepoStatus {
    /// The same model from changes already told apart (libgit2): for each,
    /// the path with `/` (a folder's ending with one), its two sides, and the
    /// path before a rename.
    pub fn from_changes(
        branch: Branch,
        changes: impl IntoIterator<Item = (String, Option<State>, Option<State>, Option<String>)>,
    ) -> Self {
        let mut status = Self {
            branch,
            ..Self::default()
        };
        for (path, staged, not_staged, original) in changes {
            status.add(&path, staged, not_staged, original);
        }
        status.add_up();
        status
    }

    /// Reads the output of `git status --porcelain=v2 --branch -z`. Records
    /// end with NUL; a rename or copy is followed by one more, its original
    /// path. A record that is not understood is left out.
    pub fn parse(output: &[u8]) -> Self {
        let mut status = Self::default();
        let mut records = output
            .split(|&byte| byte == 0)
            .filter(|record| !record.is_empty());
        while let Some(record) = records.next() {
            let text = String::from_utf8_lossy(record);
            let Some((kind, rest)) = text.split_once(' ') else {
                continue;
            };
            match kind {
                "#" => status.header(rest),
                // XY sub mH mI mW hH hI path
                "1" => {
                    if let Some((letters, path)) = fields(rest, 7) {
                        status.tracked(letters, path, None);
                    }
                }
                // XY sub mH mI mW hH hI score path, then the original path
                "2" => {
                    let original = records
                        .next()
                        .map(|record| String::from_utf8_lossy(record).into_owned());
                    if let Some((letters, path)) = fields(rest, 8) {
                        status.tracked(letters, path, original);
                    }
                }
                // XY sub m1 m2 m3 mW h1 h2 h3 path
                "u" => {
                    if let Some((_, path)) = fields(rest, 9) {
                        status.add(path, None, Some(State::Conflict), None);
                    }
                }
                "?" => status.add(rest, None, Some(State::Untracked), None),
                "!" => status.add(rest, None, Some(State::Ignored), None),
                _ => {}
            }
        }
        status.add_up();
        status
    }

    fn header(&mut self, header: &str) {
        let Some((key, value)) = header.split_once(' ') else {
            return;
        };
        match key {
            "branch.oid" => {
                self.branch.commit = (value != "(initial)").then(|| value.to_string());
            }
            "branch.head" => {
                self.branch.name = (value != "(detached)").then(|| value.to_string());
            }
            "branch.upstream" => self.branch.upstream = Some(value.to_string()),
            "branch.ab" => {
                let mut counts = value
                    .split(' ')
                    .map(|count| count.trim_start_matches(['+', '-']).parse().unwrap_or(0));
                self.branch.ahead = counts.next().unwrap_or(0);
                self.branch.behind = counts.next().unwrap_or(0);
            }
            _ => {}
        }
    }

    /// A record of a tracked path, with its two letters.
    fn tracked(&mut self, letters: &str, path: &str, original: Option<String>) {
        let mut letters = letters.chars();
        let staged = match letters.next() {
            Some('M' | 'T' | 'A') => Some(State::Staged),
            Some('D') => Some(State::Deleted),
            Some('R' | 'C') => Some(State::Renamed),
            _ => None,
        };
        let not_staged = match letters.next() {
            Some('M' | 'T') => Some(State::Modified),
            Some('D') => Some(State::Deleted),
            Some('R' | 'C') => Some(State::Renamed),
            // Only announced to git (`git add -N`): new, nothing staged.
            Some('A') => Some(State::Untracked),
            _ => None,
        };
        self.add(path, staged, not_staged, original);
    }

    /// One path can come twice (`git rm --cached` gives a staged deletion and
    /// an untracked file): the two records make one change.
    fn add(
        &mut self,
        path: &str,
        staged: Option<State>,
        not_staged: Option<State>,
        original: Option<String>,
    ) {
        let (path, is_dir) = match path.strip_suffix('/') {
            Some(folder) => (folder, true),
            None => (path, false),
        };
        if path.is_empty() || (staged.is_none() && not_staged.is_none()) {
            return;
        }
        match self.paths.entry(fold(path)) {
            std::collections::hash_map::Entry::Occupied(at) => {
                let change = &mut self.changes[*at.get()];
                change.staged = change.staged.or(staged);
                change.not_staged = change.not_staged.or(not_staged);
                change.is_dir |= is_dir;
                if change.original.is_none() {
                    change.original = original;
                }
            }
            std::collections::hash_map::Entry::Vacant(free) => {
                free.insert(self.changes.len());
                self.changes.push(Change {
                    path: path.to_string(),
                    is_dir,
                    staged,
                    not_staged,
                    original,
                });
            }
        }
    }

    /// The totals of every folder above a change. Ignored paths are not passed
    /// up: a folder is not "ignored" for holding one.
    fn add_up(&mut self) {
        for (path, &at) in &self.paths {
            let change = &self.changes[at];
            let passed: Vec<(Side, State)> = Side::BOTH
                .into_iter()
                .filter_map(|side| change.on(side).map(|state| (side, state)))
                .filter(|&(_, state)| state != State::Ignored)
                .collect();
            if passed.is_empty() {
                continue;
            }
            for folder in above(path) {
                // Most folders are there already: no new key for those.
                if !self.folders.contains_key(folder) {
                    self.folders.insert(folder.to_string(), Totals::default());
                }
                if let Some(totals) = self.folders.get_mut(folder) {
                    for &(side, state) in &passed {
                        totals.add(side, state);
                    }
                }
            }
        }
    }

    /// Every path listed, in git's order.
    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    /// The change listed for exactly this path.
    pub fn change(&self, path: &str) -> Option<&Change> {
        self.paths.get(&fold(path)).map(|&at| &self.changes[at])
    }

    /// What is under the whole repository, ignored paths apart.
    pub fn totals(&self) -> Totals {
        self.folders.get("").copied().unwrap_or_default()
    }

    /// What `path` says **of itself**: its own change, or an untracked or
    /// ignored folder's it is in; nothing of what is under it
    /// (`folders="no"`).
    pub fn own_row(&self, path: &str) -> Option<Totals> {
        let listed = self.change(path).is_some() || !self.folders.contains_key(&fold(path));
        listed.then(|| self.row(path)).flatten()
    }

    /// What the row of `path` (from the root, with `/`) says; `None` when
    /// nothing does. In turn: the path itself, what is under it, and an
    /// untracked or ignored folder above it, whose state it has.
    pub fn row(&self, path: &str) -> Option<Totals> {
        let path = fold(path);
        if let Some(&at) = self.paths.get(&path) {
            return Some(self.changes[at].totals());
        }
        if let Some(totals) = self.folders.get(&path) {
            return Some(*totals);
        }
        above(&path)
            .filter_map(|folder| self.paths.get(folder))
            .map(|&at| &self.changes[at])
            .find(|change| {
                change.is_dir
                    && matches!(change.not_staged, Some(State::Untracked | State::Ignored))
            })
            .map(|change| {
                let mut totals = Totals::default();
                if let Some(state) = change.not_staged {
                    totals.add(Side::NotStaged, state);
                }
                totals
            })
    }
}

/// `letters` (the first field) and the path that follows `before_path` fields
/// in all. The path is the rest of the record, spaces included.
fn fields(record: &str, before_path: usize) -> Option<(&str, &str)> {
    let mut parts = record.splitn(before_path + 1, ' ');
    let letters = parts.next()?;
    let path = parts.nth(before_path - 1)?;
    Some((letters, path))
}

/// The folders above `path`, the nearest first, ending with the root (`""`).
fn above(path: &str) -> impl Iterator<Item = &str> {
    let mut rest = path;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        rest = rest.rfind('/').map_or("", |at| &rest[..at]);
        Some(rest)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record of kind `1` with these letters.
    fn one(letters: &str, path: &str) -> String {
        format!("1 {letters} N... 100644 100644 100644 aaa bbb {path}\0")
    }

    fn parse(records: &[String]) -> RepoStatus {
        RepoStatus::parse(records.concat().as_bytes())
    }

    /// The two places of the status column.
    fn column(status: &RepoStatus, path: &str) -> (Option<State>, Option<State>) {
        let priority = Priority::default();
        let totals = status.row(path).unwrap_or_default();
        (
            totals.most_urgent(Side::Staged, &priority),
            totals.most_urgent(Side::NotStaged, &priority),
        )
    }

    #[test]
    fn each_letter_lands_on_its_side() {
        use State::*;
        let status = parse(&[
            one(".M", "m"),
            one("M.", "staged"),
            one("A.", "added"),
            one("MM", "both"),
            one(".D", "gone"),
            one("D.", "removed"),
            one("AD", "added-then-gone"),
            one(".T", "type"),
            one(".A", "announced"),
        ]);
        assert_eq!(column(&status, "m"), (None, Some(Modified)));
        assert_eq!(column(&status, "staged"), (Some(Staged), None));
        assert_eq!(column(&status, "added"), (Some(Staged), None));
        assert_eq!(column(&status, "both"), (Some(Staged), Some(Modified)));
        assert_eq!(column(&status, "gone"), (None, Some(Deleted)));
        assert_eq!(column(&status, "removed"), (Some(Deleted), None));
        assert_eq!(
            column(&status, "added-then-gone"),
            (Some(Staged), Some(Deleted))
        );
        assert_eq!(column(&status, "type"), (None, Some(Modified)));
        assert_eq!(column(&status, "announced"), (None, Some(Untracked)));
        assert_eq!(status.row("unlisted"), None);
    }

    #[test]
    fn a_rename_keeps_its_original_path_and_the_next_record_is_read() {
        let status = parse(&[
            "2 R. N... 100644 100644 100644 aaa bbb R100 new name.txt\0old name.txt\0".to_string(),
            one(".M", "after.txt"),
        ]);
        let renamed = status.change("new name.txt").expect("listed");
        assert_eq!(renamed.staged, Some(State::Renamed));
        assert_eq!(renamed.original.as_deref(), Some("old name.txt"));
        assert_eq!(status.change("old name.txt"), None);
        assert!(status.change("after.txt").is_some());
    }

    #[test]
    fn a_conflict_and_paths_with_spaces_and_accents_are_read() {
        let status = parse(&[
            "u UU N... 100644 100644 100644 100644 a b c dir name/é t é.rs\0".to_string(),
            "? a  b.txt\0".to_string(),
        ]);
        assert_eq!(
            column(&status, "dir name/é t é.rs"),
            (None, Some(State::Conflict))
        );
        assert_eq!(column(&status, "a  b.txt"), (None, Some(State::Untracked)));
    }

    #[test]
    fn the_headers_give_the_branch() {
        let status = RepoStatus::parse(
            b"# branch.oid abc123\0# branch.head main\0# branch.upstream origin/main\0\
# branch.ab +2 -1\0# stash 3\0",
        );
        assert_eq!(
            status.branch,
            Branch {
                name: Some("main".into()),
                commit: Some("abc123".into()),
                upstream: Some("origin/main".into()),
                ahead: 2,
                behind: 1,
            }
        );
        let fresh = RepoStatus::parse(b"# branch.oid (initial)\0# branch.head (detached)\0");
        assert_eq!(fresh.branch, Branch::default());
        assert!(fresh.changes().is_empty());
        assert_eq!(fresh.totals(), Totals::default());
    }

    #[test]
    fn a_folder_adds_up_what_is_under_it_on_each_side() {
        use State::*;
        let status = parse(&[
            one(".M", "src/ui/a.rs"),
            one(".M", "src/ui/b.rs"),
            one("M.", "src/c.rs"),
            one(".D", "src/ui/old.rs"),
            "? src/new.rs\0".to_string(),
        ]);
        let src = status.row("src").expect("it holds changes");
        assert_eq!(src.count(Side::NotStaged, Modified), 2);
        assert_eq!(src.count(Side::NotStaged, Untracked), 1);
        assert_eq!(src.count(Side::NotStaged, Deleted), 1);
        assert_eq!(src.count(Side::Staged, Staged), 1);
        assert_eq!(column(&status, "src"), (Some(Staged), Some(Deleted)));
        assert_eq!(column(&status, "src/ui"), (None, Some(Deleted)));
        assert_eq!(status.totals(), src);
        assert_eq!(status.row("docs"), None);
    }

    #[test]
    fn the_priority_picks_the_badge_across_both_sides_and_can_be_changed() {
        use State::*;
        let status = parse(&[one("M.", "d/a"), "? d/b\0".to_string(), one(".M", "d/c")]);
        let folder = status.row("d").expect("changes");
        assert_eq!(folder.badge(&Priority::default()), Some(Modified));
        let untracked_first = Priority::new(&[Untracked, Untracked]);
        assert_eq!(folder.badge(&untracked_first), Some(Untracked));
        assert_eq!(untracked_first.order().len(), State::ALL.len());
        assert_eq!(untracked_first.order()[1], Conflict);
        assert_eq!(Totals::default().badge(&Priority::default()), None);
    }

    #[test]
    fn what_is_under_an_untracked_or_ignored_folder_has_its_state() {
        let status = parse(&["? new/\0".to_string(), "! target/\0".to_string()]);
        for path in ["new", "new/a.txt", "new/deep/b.txt"] {
            assert_eq!(
                column(&status, path),
                (None, Some(State::Untracked)),
                "{path}"
            );
        }
        assert_eq!(
            column(&status, "target/debug/x"),
            (None, Some(State::Ignored))
        );
        assert_eq!(status.row("newer"), None);
        assert!(status.change("new").expect("listed").is_dir);
    }

    #[test]
    fn ignored_paths_are_not_passed_up_to_folders() {
        let status = parse(&["! src/gen/\0".to_string(), "! src/a.log\0".to_string()]);
        assert_eq!(status.row("src"), None);
        assert_eq!(status.totals(), Totals::default());
        assert_eq!(column(&status, "src/a.log"), (None, Some(State::Ignored)));
    }

    #[test]
    fn paths_are_matched_ignoring_case() {
        let status = parse(&[one(".M", "Docs/ReadMe.md")]);
        assert!(status.row("docs/readme.MD").is_some());
        assert!(status.row("DOCS").is_some());
        assert_eq!(status.changes()[0].path, "Docs/ReadMe.md", "kept as given");
    }

    #[test]
    fn the_two_records_of_one_path_make_one_change() {
        // `git rm --cached file`
        let status = parse(&[one("D.", "kept.txt"), "? kept.txt\0".to_string()]);
        assert_eq!(status.changes().len(), 1);
        assert_eq!(
            column(&status, "kept.txt"),
            (Some(State::Deleted), Some(State::Untracked))
        );
        assert_eq!(status.totals().count(Side::NotStaged, State::Untracked), 1);
    }

    #[test]
    fn what_is_not_understood_is_left_out() {
        let status = parse(&[
            "x something\0".to_string(),
            "1 .M too short\0".to_string(),
            "nospace\0".to_string(),
            one(".M", "ok"),
        ]);
        assert_eq!(status.changes().len(), 1);
    }
}
