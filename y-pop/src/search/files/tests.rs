use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::*;
use crate::config;
use crate::search::index::{Source, Target};
use crate::search::query::{Query, Scope, Searcher};
use crate::variables::Variable;

/// A throwaway directory, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("y-pop-files-test-{name}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> String {
        self.0.display().to_string()
    }

    fn touch(&self, name: &str) {
        std::fs::write(self.0.join(name), b"").expect("create file");
    }

    fn mkdir(&self, name: &str) {
        std::fs::create_dir(self.0.join(name)).expect("create subdir");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn tree(xml: &str) -> ConfigTree {
    let tree = config::load_str(xml, &mut Vec::<Variable>::new()).expect("valid");
    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    tree
}

fn browsed(dir: &str, attributes: &str) -> String {
    format!(r#"<app name="Scripts" exe="{dir}" browse="true" {attributes}/>"#)
}

/// Everything listed, the thread having finished.
fn listed(files: &mut Files, index: &mut Index) {
    files.start(|| {});
    let deadline = Instant::now() + Duration::from_secs(20);
    while files.progress().listing {
        assert!(Instant::now() < deadline, "the thread did not finish");
        files.take(index);
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn found_names(index: &Index) -> Vec<&str> {
    let mut names: Vec<&str> = index
        .entries()
        .iter()
        .filter(|entry| entry.source == Source::BrowsedFile)
        .map(Entry::name)
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn folders_are_told_from_network_shares() {
    assert!(is_network(r"\\host\share"));
    assert!(is_network("//host/share"));
    assert!(is_network(r"\\?\UNC\host\share"));
    assert!(is_network(r"\\?\unc\host\share"));
    assert!(!is_network(r"C:\Scripts"));
    assert!(!is_network(r"\\?\C:\Scripts"));
    assert!(!is_network(r"\\.\C:\Scripts"));
    assert!(!is_network("Z:"));
}

#[test]
fn a_network_folder_is_skipped_unless_it_asks_to_be_indexed() {
    let tree = tree(
        r#"<y-pop>
            <app name="Share" exe="\\host\one" browse="true"/>
            <app name="Other" exe="\\host\two" browse="true" index="true"/>
            <app name="Local" exe="C:\Scripts" browse="true"/>
        </y-pop>"#,
    );
    let index = Index::from_tree(&tree);
    let files = Files::of(&tree, &index);
    assert_eq!(files.progress().skipped, 1);
    assert_eq!(files.progress().folders, 2);
    let dirs: Vec<&str> = files.folders.iter().map(|f| f.dir.as_str()).collect();
    assert_eq!(dirs, [r"\\host\two", r"C:\Scripts"]);
}

#[test]
fn a_folder_browsed_twice_and_a_search_only_one_are_all_covered() {
    let tree = tree(
        r#"<y-pop>
            <search><app name="Notes" exe="C:\Notes" browse="true"/></search>
            <group name="Work">
                <app name="Scripts" exe="C:\Scripts" browse="true"/>
                <app name="Again" exe="c:\scripts" browse="true"/>
                <app name="Mail" exe="mail.exe"/>
            </group>
        </y-pop>"#,
    );
    let index = Index::from_tree(&tree);
    let files = Files::of(&tree, &index);
    let dirs: Vec<&str> = files.folders.iter().map(|f| f.dir.as_str()).collect();
    assert_eq!(dirs, [r"C:\Scripts", r"C:\Notes"]);
}

#[test]
fn the_listing_follows_the_folders_rules_and_lands_in_the_index() {
    let dir = TempDir::new("rules");
    dir.touch("deploy.ps1");
    dir.touch("readme.txt");
    dir.touch("Tool.exe");
    dir.mkdir("sub");
    std::fs::write(dir.0.join("sub").join("inner.ps1"), b"").unwrap();
    std::fs::create_dir(dir.0.join("sub").join("deeper")).unwrap();
    std::fs::write(dir.0.join("sub").join("deeper").join("out.ps1"), b"").unwrap();

    let tree = tree(&format!(
        "<y-pop>{}</y-pop>",
        browsed(&dir.path(), r#"depth="1" filter="ps1,exe""#)
    ));
    let mut index = Index::from_tree(&tree);
    let before = index.len();
    let mut files = Files::of(&tree, &index);
    assert_eq!(index.len(), before, "nothing is listed in advance");

    listed(&mut files, &mut index);
    assert_eq!(
        found_names(&index),
        ["deeper", "deploy.ps1", "inner.ps1", "sub", "tool"],
        "filtered, `.exe` hidden; a folder past `depth` is found, not entered"
    );
    assert_eq!(files.progress().found, index.len() - before);
    assert!(!files.progress().capped);
}

#[test]
fn a_file_is_opened_like_the_tray_menu_opens_it_and_a_folder_in_explorer() {
    let dir = TempDir::new("open");
    dir.touch("deploy.ps1");
    dir.mkdir("sub");
    let tree = tree(&format!(
        "<y-pop>{}</y-pop>",
        browsed(&dir.path(), r#"depth="1" elevate="true" shell="false""#)
    ));
    let mut index = Index::from_tree(&tree);
    let mut files = Files::of(&tree, &index);
    listed(&mut files, &mut index);

    let number = |name: &str| {
        let entry = index.entries().iter().find(|e| e.name() == name).unwrap();
        match entry.target {
            Target::File(number) => number,
            other => panic!("{other:?}"),
        }
    };
    let file = files.app(number("deploy.ps1"));
    assert_eq!(file.shell, Some(false), "inherited from the folder");
    assert!(file.elevate);
    assert_eq!(
        file.exe.as_deref(),
        Some(dir.0.join("deploy.ps1").to_str().unwrap())
    );
    assert_eq!(files.detail(number("deploy.ps1")), dir.path());

    let folder = files.app(number("sub"));
    assert_eq!(folder.shell, Some(true), "only the shell opens a folder");
    assert!(!folder.elevate);
}

#[test]
fn the_listing_stops_at_the_cap_and_says_so() {
    let dir = TempDir::new("cap");
    let folders = [Folder {
        name: "Many".to_owned(),
        dir: dir.path(),
        browse: Browse {
            filter: None,
            depth: 0,
            open_folder: Default::default(),
            index: false,
        },
        shell: None,
        elevate: false,
        recorded: None,
        network: false,
    }];
    for n in 0..CAP + 3 {
        dir.touch(&format!("{n}.txt"));
    }

    let found = std::cell::RefCell::new((0, None));
    walk(&folders, |message| {
        let mut found = found.borrow_mut();
        match message {
            Found::Files(files) => found.0 += files.len(),
            Found::Done { capped } => found.1 = Some(capped),
        }
        true
    });
    assert_eq!(*found.borrow(), (CAP, Some(true)));
}

#[test]
fn nobody_listening_stops_the_walk() {
    let (a, b) = (TempDir::new("stop-a"), TempDir::new("stop-b"));
    a.touch("one.txt");
    b.touch("two.txt");
    let folder = |dir: &TempDir| Folder {
        name: String::new(),
        dir: dir.path(),
        browse: Browse {
            filter: None,
            depth: 0,
            open_folder: Default::default(),
            index: false,
        },
        shell: None,
        elevate: false,
        recorded: None,
        network: false,
    };
    let sends = std::cell::Cell::new(0);
    walk(&[folder(&a), folder(&b)], |_| {
        sends.set(sends.get() + 1);
        false
    });
    assert_eq!(sends.get(), 1);
}

#[test]
fn files_are_searched_only_through_their_own_scope() {
    let dir = TempDir::new("scope");
    dir.touch("deploy.ps1");
    let tree = tree(&format!("<y-pop>{}</y-pop>", browsed(&dir.path(), "")));
    let mut index = Index::from_tree(&tree);
    let mut files = Files::of(&tree, &index);
    listed(&mut files, &mut index);

    let mut searcher = Searcher::new();
    let query = Query::new("deploy");
    assert!(searcher.search(&index, &query, Scope::All).is_empty());
    assert!(searcher.search(&index, &query, Scope::Menus).is_empty());
    assert_eq!(searcher.search(&index, &query, Scope::Files).len(), 1);
    // The folder's name narrows too.
    let query = Query::new("scripts dep");
    assert_eq!(searcher.search(&index, &query, Scope::Files).len(), 1);
}

#[test]
fn a_name_keeps_its_ampersand_so_the_letters_line_up() {
    let dir = TempDir::new("ampersand");
    dir.touch("R&D notes.txt");
    let tree = tree(&format!("<y-pop>{}</y-pop>", browsed(&dir.path(), "")));
    let mut index = Index::from_tree(&tree);
    let mut files = Files::of(&tree, &index);
    listed(&mut files, &mut index);
    assert_eq!(found_names(&index), ["r&d notes.txt"]);
}

/// `entry`'s listing for a column, the thread having finished.
fn column(files: &mut Files, tree: &ConfigTree, index: &mut Index, entry: u32) -> Vec<u32> {
    assert!(files.list_column(tree, index, entry, || {}));
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some((folder, items)) = files.take_column(index) {
            assert_eq!(folder, entry);
            return items;
        }
        assert!(Instant::now() < deadline, "the thread did not finish");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_column_lists_one_level_and_each_folder_only_when_asked() {
    let dir = TempDir::new("column");
    dir.touch("top.txt");
    dir.mkdir("Sub");
    std::fs::write(dir.0.join("Sub").join("inner.txt"), b"").unwrap();
    let tree = tree(&format!(
        "<y-pop>{}</y-pop>",
        browsed(&dir.path(), r#"depth="1""#)
    ));
    let mut index = Index::from_tree(&tree);
    let mut files = Files::of(&tree, &index);

    let items = column(&mut files, &tree, &mut index, 0);
    let names = |index: &Index, items: &[u32]| -> Vec<String> {
        items
            .iter()
            .map(|&item| index.entries()[item as usize].name().to_owned())
            .collect()
    };
    assert_eq!(names(&index, &items), ["sub", "top.txt"], "folders first");
    let sub = &index.entries()[items[0] as usize];
    assert_eq!(sub.source, Source::Column);
    assert!(sub.facts.browsable);
    assert!(!index.entries()[items[1] as usize].facts.browsable);

    let inner = column(&mut files, &tree, &mut index, items[0]);
    assert_eq!(names(&index, &inner), ["inner.txt"]);
    assert_eq!(files.progress().found, 0, "not what / counts");
}

#[test]
fn a_columns_files_open_like_the_tray_menus_and_stay_out_of_every_search() {
    let dir = TempDir::new("column-search");
    dir.touch("deploy.ps1");
    let tree = tree(&format!(
        "<y-pop>{}</y-pop>",
        browsed(&dir.path(), r#"shell="false""#)
    ));
    let mut index = Index::from_tree(&tree);
    let mut files = Files::of(&tree, &index);
    let items = column(&mut files, &tree, &mut index, 0);

    let Target::File(number) = index.entries()[items[0] as usize].target else {
        panic!("a file of the opening")
    };
    assert_eq!(files.app(number).shell, Some(false), "the folder's own");

    let mut searcher = Searcher::new();
    let query = Query::new("deploy");
    for scope in [Scope::All, Scope::Menus, Scope::Files] {
        assert!(
            searcher.search(&index, &query, scope).is_empty(),
            "{scope:?}"
        );
    }
}

#[test]
fn a_column_lists_a_network_folder_that_slash_skips() {
    let dir = TempDir::new("column-network");
    dir.touch("a.txt");
    let tree = tree(&format!(
        r#"<y-pop><app name="Share" exe="\\server\share" browse="true"/>{}</y-pop>"#,
        browsed(&dir.path(), "")
    ));
    let mut index = Index::from_tree(&tree);
    let mut files = Files::of(&tree, &index);
    assert_eq!(files.progress().skipped, 1);

    // The folder after the skipped one: its number follows `/`'s folders.
    let items = column(&mut files, &tree, &mut index, 1);
    let Target::File(number) = index.entries()[items[0] as usize].target else {
        panic!("a file of the opening")
    };
    assert_eq!(
        files.app(number).exe.as_deref(),
        Some(files.get(number).path.as_str())
    );
}

#[test]
fn a_later_column_replaces_the_listing_it_was_waiting_for() {
    let (one, two) = (TempDir::new("column-one"), TempDir::new("column-two"));
    one.touch("one.txt");
    two.touch("two.txt");
    let tree = tree(&format!(
        "<y-pop>{}{}</y-pop>",
        browsed(&one.path(), ""),
        browsed(&two.path(), "")
    ));
    let mut index = Index::from_tree(&tree);
    let mut files = Files::of(&tree, &index);
    assert!(files.list_column(&tree, &index, 0, || {}));
    let items = column(&mut files, &tree, &mut index, 1);
    assert_eq!(index.entries()[items[0] as usize].name(), "two.txt");
}

#[test]
fn something_that_is_no_folder_is_refused() {
    let tree = tree(r#"<y-pop><app name="Plain" exe="p.exe"/></y-pop>"#);
    let index = Index::from_tree(&tree);
    let mut files = Files::of(&tree, &index);
    assert!(!files.list_column(&tree, &index, 0, || {}));
}

#[test]
fn what_is_worth_a_row() {
    let idle = Progress::default();
    assert!(!idle.worth_a_row(), "/ was not typed");
    let done = Progress {
        started: true,
        folders: 2,
        found: 10,
        ..idle
    };
    assert!(!done.worth_a_row(), "nothing to report");
    for progress in [
        Progress {
            listing: true,
            ..done
        },
        Progress {
            capped: true,
            ..done
        },
        Progress { skipped: 1, ..done },
        Progress { folders: 0, ..done },
    ] {
        assert!(progress.worth_a_row(), "{progress:?}");
    }
}
