use super::*;
use crate::sidebar::places::drives::DriveKind;
use crate::tab::complete::Subfolders;

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// A window's tree with the cache it shows; `asked` is what the last
/// action wanted listed.
#[derive(Default)]
struct Held {
    tree: Tree,
    cache: FolderCache,
    asked: Vec<String>,
    /// What it wanted checked only.
    checked: Vec<String>,
}

impl Held {
    /// What the sidebar does after any change.
    fn refresh(&mut self) {
        self.asked = Vec::new();
        self.checked = Vec::new();
        for ask in self.tree.rebuild(&mut self.cache) {
            match ask {
                Ask::List(path) => self.asked.push(path),
                Ask::Check { path, .. } => self.checked.push(path),
            }
        }
        self.cache.hold(1, self.tree.slots());
        self.cache.sweep(cache::UNUSED_BUDGET);
    }

    fn go(&mut self, current: &str) {
        self.tree.set_current(current, &mut self.cache);
        self.refresh();
    }

    /// Another tab is shown.
    fn tab(&mut self, current: &str, state: TabTree) {
        self.tree.set_state(state);
        self.go(current);
    }

    fn toggle(&mut self, row: usize) -> bool {
        let changed = self.tree.toggle(row, &mut self.cache);
        self.refresh();
        changed
    }

    /// The first row that says `name`.
    fn row(&self, name: &str) -> usize {
        (0..self.tree.rows().len())
            .find(|&i| self.tree.name(i, &self.cache) == name)
            .unwrap_or_else(|| panic!("no row {name} in {:?}", self.shown()))
    }

    fn click(&mut self, name: &str) -> bool {
        let row = self.row(name);
        self.toggle(row)
    }

    /// A worker's listing of `path` arrives (`None`: it failed).
    fn arrives(&mut self, path: &str, found: Option<Subfolders>) {
        let slot = self.cache.listed(path, found.as_ref()).unwrap();
        if found.is_none() {
            self.tree.failed(slot, &mut self.cache);
        }
        self.refresh();
    }

    fn listed(&mut self, path: &str, folders: &[&str]) {
        self.arrives(path, Some(limited(folders, 0)));
    }

    /// The shown rows, indented by their depth.
    fn shown(&self) -> Vec<String> {
        self.tree
            .rows()
            .iter()
            .enumerate()
            .map(|(i, r)| {
                format!(
                    "{}{}",
                    "  ".repeat(usize::from(r.depth)),
                    self.tree.name(i, &self.cache)
                )
            })
            .collect()
    }

    /// What is shown under the drive D:, the last root.
    fn data(&self) -> Vec<String> {
        let at = self.row("Data (D:)");
        self.shown().split_off(at + 1)
    }

    fn open_paths(&self) -> Vec<&str> {
        self.tree
            .state()
            .open
            .iter()
            .map(|b| b.path.as_str())
            .collect()
    }

    fn expander(&self, name: &str) -> Expander {
        self.tree.rows()[self.row(name)].expander
    }
}

/// A listing that found `list`, kept if there are no more than `max`.
fn limited<S: AsRef<str>>(list: &[S], max: usize) -> Subfolders {
    let mut found = Subfolders::default();
    for name in list {
        found.push(&utf16(name.as_ref()), max);
    }
    found
}

fn root(name: &str, path: &str, kind: Kind) -> Root {
    Root {
        name: name.into(),
        path: path.into(),
        kind,
        timeless: false,
    }
}

fn roots() -> Vec<Root> {
    vec![
        root("Home", r"C:\Users\me", Kind::Home),
        root("Windows (C:)", r"C:\", Kind::Drive(DriveKind::Fixed)),
        root("Data (D:)", r"D:\", Kind::Drive(DriveKind::Fixed)),
    ]
}

fn tree() -> Held {
    let mut tree = Held::default();
    tree.tree.set_roots(roots(), &mut tree.cache);
    tree.refresh();
    tree
}

/// A tree with `tree-reveal="path"`.
fn path_tree() -> Held {
    let mut tree = tree();
    tree.tree.set_reveal(Reveal::Path, Reveal::Path);
    tree
}

#[test]
fn the_roots_are_shown_folded_and_nothing_is_listed() {
    let tree = tree();
    assert_eq!(tree.shown(), ["Home", "Windows (C:)", "Data (D:)"]);
    assert_eq!(
        tree.expander("Home"),
        Expander::Collapsed,
        "not known to be empty"
    );
    assert!(tree.asked.is_empty());
}

#[test]
fn opening_a_folder_asks_for_its_listing_once_and_the_tab_keeps_it() {
    let mut tree = tree();
    tree.click("Data (D:)");
    assert_eq!(tree.asked, [r"D:\"]);
    assert_eq!(tree.expander("Data (D:)"), Expander::Expanded);
    assert!(
        tree.data().is_empty(),
        "no ghost on a folder opened by hand"
    );
    assert_eq!(tree.open_paths(), [r"D:\"]);
    tree.refresh();
    assert!(tree.asked.is_empty(), "already asked");
    tree.listed(r"d:\", &["Photos", "docs", "Music 2", "Music 10"]);
    assert_eq!(
        tree.data(),
        ["  docs", "  Music 2", "  Music 10", "  Photos"]
    );
    assert!(tree.asked.is_empty());
}

#[test]
fn a_folder_with_no_folder_in_it_loses_its_expander() {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.listed(r"D:\", &[]);
    assert_eq!(tree.expander("Data (D:)"), Expander::None);
}

#[test]
fn only_the_deepest_open_folders_are_kept_and_folding_keeps_the_one_above() {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.listed(r"D:\", &["a", "z"]);
    tree.click("a");
    assert_eq!(tree.open_paths(), [r"D:\a"], "it implies D:");
    tree.listed(r"D:\a", &["b", "c"]);
    tree.click("b");
    tree.click("c");
    assert_eq!(tree.open_paths(), [r"D:\a\b", r"D:\a\c"]);
    tree.click("b");
    assert_eq!(tree.open_paths(), [r"D:\a\c"]);
    tree.click("c");
    assert_eq!(
        tree.open_paths(),
        [r"D:\a"],
        "its folder was open by hand too"
    );
    assert_eq!(tree.data(), ["  a", "    b", "    c", "  z"]);
    tree.click("a");
    assert_eq!(tree.open_paths(), [r"D:\"]);
    assert_eq!(tree.data(), ["  a", "  z"]);
    tree.click("Data (D:)");
    assert!(tree.open_paths().is_empty());
    assert!(tree.data().is_empty());
}

#[test]
fn with_path_the_way_shows_with_ghosts_without_listing_anything() {
    let mut tree = path_tree();
    tree.go(r"D:\Photos\2026\Trip");
    assert!(tree.asked.is_empty());
    assert_eq!(
        tree.data(),
        [
            "  Photos",
            "    2026",
            "      Trip",
            "      … more folders",
            "    … more folders",
            "  … more folders",
        ]
    );
    let current = tree.tree.current_row(&tree.cache).unwrap();
    assert_eq!(tree.tree.name(current, &tree.cache), "Trip");
    assert!(
        !tree.tree.rows()[current].open,
        "the folder itself stays folded"
    );
    assert_eq!(
        tree.tree.row_of(r"d:\photos\2026\TRIP", &tree.cache),
        Some(current)
    );
    assert!(
        tree.open_paths().is_empty(),
        "none of it is kept by the tab"
    );
    tree.go(r"D:\Music");
    assert_eq!(
        tree.data(),
        ["  Music", "  … more folders"],
        "the rest is gone"
    );
    assert!(tree.cache.lookup(r"D:\Photos").is_none(), "and freed");
}

#[test]
fn the_levels_of_the_way_are_listed_and_filled_in_as_they_arrive() {
    let mut tree = tree();
    tree.go(r"D:\Photos\2026");
    let mut asked = tree.asked.clone();
    asked.sort();
    assert_eq!(
        asked,
        [r"D:\", r"D:\Photos"],
        "not the current folder itself"
    );
    assert_eq!(
        tree.data(),
        ["  Photos", "    2026"],
        "the way at once, no ghost"
    );
    assert!(
        tree.open_paths().is_empty(),
        "none of it is kept by the tab"
    );
    tree.listed(r"D:\", &["Music", "Photos", "Video"]);
    assert!(tree.asked.is_empty());
    tree.listed(r"D:\Photos", &["2025", "2026"]);
    assert_eq!(
        tree.data(),
        ["  Music", "  Photos", "    2025", "    2026", "  Video"]
    );
    // Deeper: only the new level is asked for.
    tree.go(r"D:\Photos\2026\Trip");
    assert_eq!(tree.asked, [r"D:\Photos\2026"]);
    tree.go(r"D:\Music");
    assert!(tree.asked.is_empty(), "D: is still on the way");
    assert_eq!(tree.data(), ["  Music", "  Photos", "  Video"]);
    // Back on a level that was left: from the cache at once, checked.
    tree.go(r"D:\Photos\2025");
    assert!(tree.asked.is_empty());
    assert_eq!(tree.checked, [r"D:\Photos"]);
}

#[test]
fn a_big_level_of_the_way_shows_the_way_and_how_many_more() {
    let mut tree = tree();
    tree.go(r"D:\c");
    tree.arrives(r"D:\", Some(limited(&["a", "b", "c", "d"], 3)));
    assert_eq!(tree.data(), ["  c", "  3 more folders"]);
}

#[test]
fn a_level_of_the_way_that_fails_has_a_ghost_to_try_again() {
    let mut tree = tree();
    tree.go(r"D:\locked\inner");
    tree.listed(r"D:\", &["locked"]);
    tree.arrives(r"D:\locked", None);
    assert!(tree.asked.is_empty(), "not again by itself");
    assert_eq!(tree.data(), ["  locked", "    inner", "    … more folders"]);
    tree.refresh();
    assert!(tree.asked.is_empty());
    tree.click("… more folders");
    assert_eq!(tree.asked, [r"D:\locked"]);
    assert_eq!(tree.data(), ["  locked", "    inner"], "being listed");
    // It fails again: folded as opened by hand, the ghost is back.
    tree.arrives(r"D:\locked", None);
    assert!(tree.asked.is_empty());
    assert_eq!(tree.data().last().unwrap(), "    … more folders");
    // Left and come back to: asked for again.
    tree.go(r"C:\");
    tree.go(r"D:\locked\inner");
    assert!(tree.asked.contains(&r"D:\locked".to_string()));
    assert!(!tree.data().contains(&"    … more folders".to_string()));
}

#[test]
fn with_path_what_the_cache_has_of_a_level_is_not_shown() {
    let mut tree = path_tree();
    tree.click("Data (D:)");
    tree.listed(r"D:\", &["Music", "Photos"]);
    tree.go(r"D:\Photos");
    tree.click("Data (D:)");
    assert!(tree.open_paths().is_empty());
    tree.go(r"D:\Music");
    assert_eq!(tree.data(), ["  Music", "  … more folders"]);
    assert!(tree.asked.is_empty());
}

#[test]
fn a_changed_reveal_lists_what_it_now_shows() {
    let mut tree = path_tree();
    tree.go(r"D:\x");
    tree.tree.set_reveal(Reveal::List, Reveal::List);
    tree.refresh();
    assert_eq!(tree.asked, [r"D:\"]);
    assert_eq!(tree.data(), ["  x"]);
}

#[test]
fn shares_network_drives_and_wsl_follow_their_own_setting() {
    let network = [
        root("Linux", r"\\wsl.localhost\Linux", Kind::Wsl),
        root("Share (Z:)", r"Z:\", Kind::Drive(DriveKind::Network)),
        root("Home", r"\\server\homes\me", Kind::Home),
    ];
    let local = root("Data (D:)", r"D:\", Kind::Drive(DriveKind::Fixed));
    for far in network {
        let under = format!(r"{}\a\b", far.path.trim_end_matches('\\'));
        for (reveal, apart) in [(Reveal::List, Reveal::Path), (Reveal::Path, Reveal::List)] {
            let mut tree = Held::default();
            tree.tree
                .set_roots(vec![far.clone(), local.clone()], &mut tree.cache);
            tree.tree.set_reveal(reveal, apart);
            tree.go(&under);
            assert_eq!(tree.asked.is_empty(), apart == Reveal::Path, "{under}");
            tree.go(r"D:\a\b");
            assert_eq!(tree.asked.is_empty(), reveal == Reveal::Path, "{under}");
        }
    }
}

#[test]
fn a_row_is_found_again_after_rows_came_above_it() {
    let mut tree = tree();
    tree.go(r"D:\Photos");
    let before = tree.tree.rows()[tree.row("Photos")];
    tree.listed(r"D:\", &["Music", "Photos"]);
    assert_eq!(tree.tree.row_like(&before), Some(tree.row("Photos")));
    tree.go(r"C:\");
    assert_eq!(tree.tree.row_like(&before), None, "D: is folded again");
}

#[test]
fn the_longest_root_wins_so_home_comes_before_its_drive() {
    let mut tree = path_tree();
    tree.go(r"C:\Users\me\Documents");
    assert_eq!(
        tree.shown()[..3],
        ["Home", "  Documents", "  … more folders"]
    );
    assert_eq!(tree.tree.current_row(&tree.cache), Some(1));
    assert!(!tree.tree.rows()[tree.row("Windows (C:)")].open);
    tree.go(r"E:\nowhere");
    assert_eq!(tree.shown().len(), 3, "under no root");
    assert_eq!(tree.tree.current_row(&tree.cache), None);
}

#[test]
fn the_ghost_opens_its_folder_by_hand_and_it_stays_open() {
    let mut tree = path_tree();
    tree.go(r"D:\Photos\2026");
    let ghost = tree
        .shown()
        .iter()
        .position(|r| r == "  … more folders")
        .unwrap();
    tree.toggle(ghost);
    assert_eq!(tree.asked, [r"D:\"]);
    tree.listed(r"D:\", &["Music", "Photos", "Video"]);
    assert_eq!(
        tree.data(),
        [
            "  Music",
            "  Photos",
            "    2026",
            "    … more folders",
            "  Video"
        ]
    );
    tree.go(r"C:\Windows");
    assert_eq!(
        tree.data(),
        ["  Music", "  Photos", "  Video"],
        "Photos was only on the way"
    );
}

#[test]
fn a_folder_on_the_way_can_be_folded_until_the_current_folder_changes() {
    let mut tree = path_tree();
    tree.go(r"D:\Photos\2026");
    tree.click("Photos");
    assert_eq!(tree.data(), ["  Photos", "  … more folders"]);
    tree.refresh();
    assert_eq!(tree.data().len(), 2, "still folded");
    tree.click("Photos");
    assert_eq!(
        tree.asked,
        [r"D:\", r"D:\Photos"],
        "opened by hand now, so what is above too"
    );
    assert_eq!(
        tree.data(),
        ["  Photos", "    2026"],
        "no ghost on what is open by hand"
    );
    assert_eq!(tree.open_paths(), [r"D:\Photos"]);
    tree.click("Data (D:)");
    assert!(tree.data().is_empty());
    assert!(tree.open_paths().is_empty());
    tree.go(r"D:\Photos\2025");
    assert_eq!(tree.tree.state().folded, None);
    assert_eq!(tree.data()[0], "  Photos", "the way shows again");
}

#[test]
fn each_tab_has_its_own_open_folders_and_switching_lists_what_comes_to_show() {
    let mut tree = path_tree();
    tree.go(r"D:\x");
    tree.click("Windows (C:)");
    tree.listed(r"C:\", &["Windows"]);
    let first = tree.tree.state().clone();
    // What the sidebar holds for the tab left behind.
    let kept = tab_slots(r"D:\x", &first, &mut tree.cache);
    tree.cache.hold(2, kept);
    tree.tab(r"D:\y", TabTree::default());
    assert_eq!(
        tree.shown(),
        [
            "Home",
            "Windows (C:)",
            "Data (D:)",
            "  y",
            "  … more folders"
        ]
    );
    // Back: the cache has C:, which shows at once and is only checked.
    tree.tab(r"D:\x", first);
    assert_eq!(tree.shown()[2], "  Windows");
    assert!(tree.asked.is_empty());
    assert_eq!(tree.checked, [r"C:\"]);
}

#[test]
fn a_tab_brought_back_lists_the_folders_it_had_open() {
    let mut tree = tree();
    let state = TabTree {
        open: vec![Branch {
            root: r"D:\".into(),
            path: r"D:\a\b".into(),
        }],
        folded: None,
    };
    tree.tab(r"C:\", state);
    let mut asked = tree.asked.clone();
    asked.sort();
    assert_eq!(
        asked,
        [r"D:\", r"D:\a", r"D:\a\b"],
        "it and what is above it"
    );
    assert_eq!(tree.data(), ["  a", "    b"]);
    tree.listed(r"D:\a", &["b", "c"]);
    assert_eq!(tree.data(), ["  a", "    b", "    c"]);
}

#[test]
fn home_and_its_folder_under_the_drive_are_opened_apart() {
    let mut tree = tree();
    tree.click("Home");
    tree.listed(r"C:\Users\me", &["Docs"]);
    tree.click("Windows (C:)");
    assert_eq!(
        tree.shown(),
        ["Home", "  Docs", "Windows (C:)", "Data (D:)"]
    );
    tree.listed(r"C:\", &["Users"]);
    tree.click("Users");
    tree.listed(r"C:\Users", &["me"]);
    assert_eq!(tree.expander("me"), Expander::Collapsed);
    tree.click("me");
    assert_eq!(
        tree.shown()[4..6],
        ["    me", "      Docs"],
        "from the cache, at once"
    );
    assert!(tree.asked.is_empty(), "Home already wants it");
}

#[test]
fn a_folder_opened_again_shows_what_the_cache_has_and_is_listed_again() {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.listed(r"D:\", &["a", "b", "c"]);
    tree.click("Data (D:)");
    tree.click("Data (D:)");
    assert_eq!(tree.asked, [r"D:\"]);
    assert_eq!(tree.data(), ["  a", "  b", "  c"]);
    tree.click("b");
    tree.listed(r"D:\b", &["inner"]);
    tree.listed(r"D:\", &["b", "c", "d"]);
    assert_eq!(tree.data(), ["  b", "    inner", "  c", "  d"]);
    assert_eq!(tree.cache.lookup(r"D:\a"), None);
}

#[test]
fn a_failed_listing_folds_a_folder_opened_by_hand() {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.arrives(r"D:\", None);
    assert_eq!(
        tree.expander("Data (D:)"),
        Expander::Collapsed,
        "to try again"
    );
    assert!(tree.open_paths().is_empty());
    tree.click("Data (D:)");
    assert_eq!(tree.asked, [r"D:\"]);
    // One that went, left open: folded by the failure, its folder stays.
    tree.listed(r"D:\", &["a"]);
    tree.click("a");
    tree.arrives(r"D:\a", None);
    assert_eq!(tree.open_paths(), [r"D:\"]);
    // On the way to the current folder, it still shows the way.
    tree.go(r"D:\gone\deeper");
    tree.arrives(r"D:\gone", None);
    assert!(tree.data().contains(&"    deeper".to_string()));
}

#[test]
fn a_big_folder_shows_only_what_was_gone_into_and_how_many_more() {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.arrives(r"D:\", Some(limited(&["a", "b", "c", "d"], 3)));
    assert_eq!(tree.data(), ["  4 more folders"]);
    assert_eq!(tree.expander("Data (D:)"), Expander::Expanded);
    assert_eq!(tree.expander("4 more folders"), Expander::None);
    assert!(!tree.click("4 more folders"), "the note does nothing");
    tree.go(r"D:\c");
    assert_eq!(tree.data(), ["  c", "  3 more folders"]);
    tree.go(r"D:\a");
    assert_eq!(tree.data(), ["  a", "  3 more folders"]);
    tree.click("a");
    tree.listed(r"D:\a", &[]);
    tree.go(r"D:\b");
    assert_eq!(
        tree.data(),
        ["  a", "  b", "  2 more folders"],
        "a is left open"
    );
    for name in ["c", "d"] {
        tree.go(&format!(r"D:\{name}"));
        tree.click(name);
    }
    tree.go(r"D:\b");
    tree.click("b");
    assert_eq!(
        tree.data(),
        ["  a", "  b", "  c", "  d"],
        "all shown: no row for the rest"
    );
}

#[test]
fn a_hidden_dot_folder_shows_only_while_it_is_gone_into_or_open() {
    let mut tree = path_tree();
    tree.tree.set_hide_dots(true);
    tree.click("Data (D:)");
    tree.listed(r"D:\", &["src"]);
    tree.go(r"D:\.git\objects");
    assert_eq!(
        tree.data(),
        ["  .git", "    objects", "    … more folders", "  src"]
    );
    tree.go(r"D:\.git");
    assert_eq!(tree.data(), ["  .git", "  src"]);
    tree.go(r"D:\src");
    assert_eq!(tree.data(), ["  src"], "gone once left");
    tree.go(r"D:\.git");
    tree.click(".git");
    tree.listed(r"D:\.git", &["hooks"]);
    tree.go(r"D:\src");
    assert_eq!(
        tree.data(),
        ["  .git", "    hooks", "  src"],
        "opened by hand"
    );
    tree.click(".git");
    assert_eq!(tree.data(), ["  src"]);
}

#[test]
fn a_hidden_dot_folder_is_not_counted_off_a_big_folder() {
    let mut tree = tree();
    tree.tree.set_hide_dots(true);
    tree.click("Data (D:)");
    tree.arrives(r"D:\", Some(limited(&["a", "b", "c"], 2)));
    tree.go(r"D:\.config");
    assert_eq!(tree.data(), ["  .config", "  3 more folders"]);
    tree.go(r"D:\a");
    assert_eq!(tree.data(), ["  a", "  2 more folders"]);
}

#[test]
fn a_huge_level_is_built_quickly_without_doubles() {
    let mut tree = tree();
    tree.go(r"C:\Windows\winsxs\x86_f00");
    let mut folders: Vec<String> = (0..30_000).map(|i| format!("x86_f{i:03}")).collect();
    folders.push("WinSxS".into());
    let started = std::time::Instant::now();
    tree.arrives(r"C:\Windows", Some(limited(&folders, 0)));
    assert!(started.elapsed().as_secs() < 10, "{:?}", started.elapsed());
    let shown = tree.shown();
    assert_eq!(
        shown
            .iter()
            .filter(|r| r.trim().eq_ignore_ascii_case("WinSxS"))
            .count(),
        1
    );
    assert!(tree.tree.current_row(&tree.cache).is_some());
}

/// D: open and listed, then looked at again.
fn looked_at_again(set: impl Fn(&mut Held)) -> Held {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.listed(r"D:\", &["a"]);
    set(&mut tree);
    tree.tree.recheck();
    tree.refresh();
    tree
}

#[test]
fn what_stayed_shown_is_checked_when_looked_at_again_but_not_in_a_burst() {
    let mut tree = looked_at_again(|_| {});
    assert!(tree.asked.is_empty());
    assert_eq!(tree.checked, [r"D:\"]);
    tree.tree.recheck();
    tree.refresh();
    assert!(tree.checked.is_empty(), "just done");
    tree.refresh();
    assert!(tree.checked.is_empty());
}

#[test]
fn what_is_being_listed_or_failed_is_not_asked_for_by_a_recheck() {
    let mut tree = tree();
    tree.go(r"D:\locked\inner");
    tree.tree.recheck();
    tree.refresh();
    assert!(tree.asked.is_empty() && tree.checked.is_empty());
    tree.arrives(r"D:\", None);
    tree.tree.recheck();
    tree.refresh();
    assert!(tree.asked.is_empty() && tree.checked.is_empty());
}

#[test]
fn outdated_listings_and_those_without_times_are_made_again() {
    let tree = looked_at_again(|tree| tree.cache.outdate());
    assert_eq!(tree.asked, [r"D:\"]);
    let tree = looked_at_again(|tree| {
        let mut timeless = roots();
        timeless[2].timeless = true;
        tree.tree.set_roots(timeless, &mut tree.cache);
    });
    assert_eq!(tree.asked, [r"D:\"]);
    assert!(tree.checked.is_empty());
}

#[test]
fn with_path_a_network_folder_is_never_checked_but_opening_it_lists_it() {
    let mut tree = Held::default();
    let share = root("Share (Z:)", r"Z:\", Kind::Drive(DriveKind::Network));
    tree.tree.set_roots(vec![share], &mut tree.cache);
    tree.tree.set_reveal(Reveal::List, Reveal::Path);
    tree.refresh();
    tree.click("Share (Z:)");
    tree.listed(r"Z:\", &["a"]);
    tree.tree.recheck();
    tree.refresh();
    assert!(tree.asked.is_empty() && tree.checked.is_empty());
    assert!(
        tree.tree.to_verify(&[], &tree.cache).is_empty(),
        "nor by F5's last step"
    );
    tree.click("Share (Z:)");
    tree.click("Share (Z:)");
    assert_eq!(tree.asked, [r"Z:\"]);
}

#[test]
fn f5_lists_what_is_shown_then_verifies_the_rest_parents_first() {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.listed(r"D:\", &["a", "b"]);
    tree.listed(r"D:\b\deeper", &[]);
    tree.listed(r"D:\b", &["deeper"]);
    tree.listed(r"C:\x", &["y"]);
    let shown = tree.tree.shown_folders(&tree.cache);
    assert_eq!(shown, [r"D:\"]);
    let rest: Vec<String> = tree
        .tree
        .to_verify(&shown, &tree.cache)
        .into_iter()
        .map(|f| f.path)
        .collect();
    assert_eq!(rest, [r"C:\x", r"D:\b", r"D:\b\deeper"]);
}

#[test]
fn a_probe_says_whether_to_list() {
    assert_eq!(after_probe(5, Probe::Written(5)), Verdict::Same);
    assert_eq!(after_probe(5, Probe::Written(6)), Verdict::List);
    assert_eq!(after_probe(0, Probe::Written(6)), Verdict::Stamp(6));
    assert_eq!(after_probe(5, Probe::Written(0)), Verdict::List);
    assert_eq!(after_probe(5, Probe::Gone), Verdict::Gone);
    assert_eq!(after_probe(5, Probe::Unreadable), Verdict::Unknown);
}

#[test]
fn a_folder_that_went_is_not_open_any_more_and_its_folder_stays() {
    let branch = |root: &str, path: &str| Branch {
        root: root.into(),
        path: path.into(),
    };
    let mut tab = TabTree {
        open: vec![
            branch(r"D:\", r"D:\a\b\c"),
            branch(r"D:\", r"D:\a\Bee"),
            branch(r"C:\", r"C:\a\b"),
        ],
        folded: None,
    };
    assert!(!tab.drop_gone(r"D:\other"));
    assert!(tab.drop_gone(r"d:\A\B"));
    assert_eq!(
        tab.open,
        [branch(r"D:\", r"D:\a\Bee"), branch(r"C:\", r"C:\a\b")],
        "d:\\A is implied by what stays"
    );
    assert!(tab.drop_gone(r"C:\a"));
    assert_eq!(tab.open[1], branch(r"C:\", r"C:\"));
    // The root itself: nothing above it is opened.
    assert!(tab.drop_gone(r"C:\"));
    assert_eq!(tab.open, [branch(r"D:\", r"D:\a\Bee")]);
}

#[test]
fn roots_that_stay_keep_what_is_open_and_one_that_returns_too() {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.listed(r"D:\", &["Photos"]);
    tree.tree
        .set_roots(vec![roots().remove(0)], &mut tree.cache);
    tree.refresh();
    assert_eq!(tree.shown(), ["Home"]);
    assert_eq!(tree.open_paths(), [r"D:\"], "the tab still has it");
    tree.tree.set_roots(roots(), &mut tree.cache);
    tree.refresh();
    assert!(tree.tree.rows()[tree.row("Data (D:)")].open);
}

#[test]
fn two_windows_take_the_same_listing_from_the_cache() {
    let mut first = tree();
    let mut other = Tree::new();
    other.set_roots(roots(), &mut first.cache);
    other.rebuild(&mut first.cache);
    assert!(other.toggle(2, &mut first.cache));
    assert_eq!(other.rebuild(&mut first.cache), [Ask::List(r"D:\".into())]);
    first.cache.hold(2, other.slots());
    first.click("Data (D:)");
    first.listed(r"D:\", &["a"]);
    other.rebuild(&mut first.cache);
    first.cache.hold(2, other.slots());
    assert_eq!(other.rows().len(), 4);
    // One lets go: the other's folders stay, in a cache with no budget.
    first.click("Data (D:)");
    first.cache.sweep(0);
    assert_eq!(other.path(3, &first.cache), r"D:\a");
}

#[test]
fn a_tree_not_shown_has_no_row_and_lists_again_when_it_is_back() {
    let mut tree = tree();
    tree.click("Data (D:)");
    tree.listed(r"D:\", &["a"]);
    tree.tree.clear();
    assert!(tree.tree.rows().is_empty());
    tree.refresh();
    assert_eq!(tree.checked, [r"D:\"]);
    assert_eq!(tree.data(), ["  a"]);
}

#[test]
fn files_come_after_the_folders_and_only_when_asked_for() {
    let mut tree = tree();
    tree.tree.set_show_files(true);
    tree.click("Data (D:)");
    // The worker sends the files first, then the folders.
    let slot = tree.cache.slot(r"D:\").unwrap();
    tree.tree
        .files_read(slot, vec!["b.txt".into(), "a.rs".into()], 3);
    tree.listed(r"D:\", &["docs", "Music"]);
    assert_eq!(
        tree.data(),
        ["  docs", "  Music", "  b.txt", "  a.rs", "  3 more files"]
    );
    let row = tree.row("a.rs");
    assert_eq!(tree.tree.path(row, &tree.cache), r"D:\a.rs");
    assert!(!tree.toggle(row), "a file does not open");
    assert_eq!(tree.expander("Data (D:)"), Expander::Expanded);

    // Off: the same folder shows its folders only.
    tree.tree.set_show_files(false);
    tree.refresh();
    assert_eq!(tree.data(), ["  docs", "  Music"]);
}

#[test]
fn a_folder_with_files_only_keeps_its_expander() {
    let mut tree = tree();
    tree.tree.set_show_files(true);
    tree.click("Data (D:)");
    let slot = tree.cache.slot(r"D:\").unwrap();
    tree.tree.files_read(slot, vec!["a.txt".into()], 0);
    tree.listed(r"D:\", &[]);
    assert_eq!(tree.expander("Data (D:)"), Expander::Expanded);
    assert_eq!(tree.data(), ["  a.txt"]);
}
