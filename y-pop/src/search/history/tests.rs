use std::path::PathBuf;

use super::*;
use crate::config;
use crate::search::index::Source;
use crate::variables::Variable;

fn tree() -> ConfigTree {
    config::load_str(
        r#"<y-pop>
            <search><group name="Admin"><app name="Regedit" exe="C:\Windows\regedit.exe"/></group></search>
            <group name="Work">
                <app name="Outlook" exe="C:\Office\OUTLOOK.EXE"/>
                <app name="Pad" exe="notepad.exe"/>
                <app name="Calc" app-id="Microsoft.Calc_8wekyb3d8bbwe!App"/>
                <quit/>
            </group>
        </y-pop>"#,
        &mut Vec::<Variable>::new(),
    )
    .unwrap()
}

fn launch(id: &str, last: u64) -> Launch {
    Launch::new(id, 0, last)
}

fn file(name: &str, last: u64) -> RecentFile {
    RecentFile {
        link: PathBuf::from(format!(r"C:\Recent\{name}.lnk")),
        name: name.to_owned(),
        last,
    }
}

fn apps(ids: &[(&str, &str)]) -> HashMap<String, String> {
    ids.iter()
        .map(|(id, name)| (id.to_lowercase(), (*name).to_owned()))
        .collect()
}

/// The names of the rows, newest first.
fn names(listing: &Listing, index: &Index) -> Vec<String> {
    listing
        .recent
        .iter()
        .map(|recent| index.entries()[recent.entry as usize].name().to_owned())
        .collect()
}

#[test]
fn apps_and_files_are_merged_newest_first() {
    let tree = tree();
    let mut index = Index::from_tree(&tree);
    let listing = listing(
        &tree,
        &mut index,
        vec![launch("Foo.Bar!App", 300), launch("Old.App!App", 100)],
        vec![file("report.docx", 200)],
        &apps(&[("Foo.Bar!App", "Foo Bar"), ("Old.App!App", "Old App")]),
        true,
        400,
    );
    assert_eq!(
        names(&listing, &index),
        ["foo bar", "report.docx", "old app"]
    );
    assert_eq!(listing.recent[1].last, 200);
    assert_eq!(
        listing.items[listing.recent[1].item as usize].name,
        "report.docx"
    );
}

#[test]
fn a_launch_outside_the_start_menu_and_the_tree_is_left_out() {
    let tree = tree();
    let mut index = Index::from_tree(&tree);
    let before = index.len();
    let listing = listing(
        &tree,
        &mut index,
        vec![launch(r"C:\Temp\setup.exe", 300)],
        Vec::new(),
        &HashMap::new(),
        true,
        400,
    );
    assert!(listing.recent.is_empty());
    assert_eq!(index.len(), before);
}

#[test]
fn a_launch_of_a_tree_item_is_that_item() {
    let tree = tree();
    let mut index = Index::from_tree(&tree);
    let before = index.len();
    let listing = listing(
        &tree,
        &mut index,
        vec![
            launch(r"c:\office\outlook.exe", 500),
            launch(r"C:\Windows\System32\notepad.exe", 400),
            launch("Microsoft.Calc_8wekyb3d8bbwe!App", 300),
            launch(r"C:\Windows\regedit.exe", 200),
        ],
        Vec::new(),
        // In the Start menu as well: the tree's item still wins.
        &apps(&[(r"c:\office\outlook.exe", "Microsoft Outlook")]),
        true,
        600,
    );
    assert_eq!(
        names(&listing, &index),
        ["outlook", "pad", "calc", "regedit"]
    );
    assert_eq!(index.len(), before, "nothing new to search");
    let sources: Vec<Source> = listing
        .recent
        .iter()
        .map(|recent| index.entries()[recent.entry as usize].source)
        .collect();
    assert_eq!(sources[3], Source::SearchOnly);
}

#[test]
fn the_same_app_twice_is_listed_once_at_its_latest() {
    let tree = tree();
    let mut index = Index::from_tree(&tree);
    let listing = listing(
        &tree,
        &mut index,
        vec![
            launch(r"C:\Office\OUTLOOK.EXE", 500),
            launch(r"C:\Office\OUTLOOK.EXE", 100),
            launch("Foo.Bar!App", 400),
            launch("Foo.Bar!App", 90),
        ],
        Vec::new(),
        &apps(&[("Foo.Bar!App", "Foo Bar")]),
        true,
        600,
    );
    assert_eq!(names(&listing, &index), ["outlook", "foo bar"]);
    assert_eq!(listing.recent[0].last, 500);
    assert!(
        listing.items.iter().all(|item| item.older.len() == 1),
        "the older records are kept, for forgetting"
    );
}

#[test]
fn the_bonus_goes_to_the_tree_item_launched() {
    const DAY: u64 = 24 * 60 * 60;
    let tree = tree();
    let mut index = Index::from_tree(&tree);
    let now = 100 * DAY;
    let listing = listing(
        &tree,
        &mut index,
        vec![launch(r"C:\Office\OUTLOOK.EXE", now - 60)],
        Vec::new(),
        &HashMap::new(),
        true,
        now,
    );
    assert_eq!(listing.bonuses.len(), index.len());
    let bonus_of = |name: &str| {
        let position = index
            .entries()
            .iter()
            .position(|entry| entry.name() == name)
            .unwrap();
        listing.bonuses[position]
    };
    assert_eq!(bonus_of("outlook"), 2 + 20);
    assert_eq!(bonus_of("pad"), 0, "never launched");
}

#[test]
fn without_recent_there_is_only_the_bonus() {
    let tree = tree();
    let mut index = Index::from_tree(&tree);
    let before = index.len();
    let listing = listing(
        &tree,
        &mut index,
        vec![
            launch(r"C:\Office\OUTLOOK.EXE", 300),
            launch("Foo.Bar!App", 200),
        ],
        vec![file("report.docx", 100)],
        &apps(&[("Foo.Bar!App", "Foo Bar")]),
        false,
        400,
    );
    assert!(listing.recent.is_empty() && listing.items.is_empty());
    assert_eq!(index.len(), before);
    assert!(listing.bonuses.iter().any(|&bonus| bonus > 0));
}

#[test]
fn the_list_stops_at_the_cap_keeping_the_newest() {
    let tree = tree();
    let mut index = Index::from_tree(&tree);
    let files: Vec<RecentFile> = (0..CAP as u64 + 10)
        .rev()
        .map(|n| file(&format!("file{n}"), n + 1))
        .collect();
    let listing = listing(
        &tree,
        &mut index,
        Vec::new(),
        files,
        &HashMap::new(),
        true,
        1000,
    );
    assert_eq!(listing.recent.len(), CAP);
    assert_eq!(listing.recent[0].last, CAP as u64 + 10);
    assert_eq!(
        index.len()
            - index
                .entries()
                .iter()
                .filter(|e| e.node().is_some())
                .count(),
        CAP
    );
    assert_eq!(listing.bonuses.len(), index.len());
}

#[test]
fn an_app_or_a_file_says_what_the_shell_opens() {
    let app = Item {
        name: "Foo".to_owned(),
        origin: Origin::App(launch("Foo.Bar_x!App", 1)),
        older: Vec::new(),
    };
    assert_eq!(app.address(), r"shell:AppsFolder\Foo.Bar_x!App");
    assert_eq!(app.detail(), "App");
    let document = Item {
        name: "a.docx".to_owned(),
        origin: Origin::File(file("a.docx", 1)),
        older: Vec::new(),
    };
    assert_eq!(document.address(), r"C:\Recent\a.docx.lnk");
}

#[test]
fn the_entries_say_what_applies_to_them() {
    let tree = tree();
    let mut index = Index::from_tree(&tree);
    listing(
        &tree,
        &mut index,
        vec![launch("Foo.Bar_x!App", 3), launch(r"C:\Tools\tool.exe", 2)],
        vec![file("report.docx", 1)],
        &apps(&[("Foo.Bar_x!App", "Foo"), (r"C:\Tools\tool.exe", "Tool")]),
        true,
        10,
    );
    let facts = |name: &str| {
        index
            .entries()
            .iter()
            .find(|entry| entry.name() == name)
            .map(|entry| (entry.kind, entry.facts.file, entry.facts.store))
            .unwrap()
    };
    assert_eq!(facts("foo"), (Kind::App, false, true));
    assert_eq!(facts("tool"), (Kind::App, true, false));
    assert_eq!(facts("report.docx"), (Kind::File, true, false));
}

#[test]
fn a_file_or_an_app_of_the_history_can_be_opened_without_recording() {
    let app = entry_of(
        &Item {
            name: "Foo".to_owned(),
            origin: Origin::App(launch("Foo.Bar_x!App", 1)),
            older: Vec::new(),
        },
        0,
    );
    assert_eq!(app.facts.recorded, Some(true));
    let document = entry_of(
        &Item {
            name: "a.docx".to_owned(),
            origin: Origin::File(file("a.docx", 1)),
            older: Vec::new(),
        },
        1,
    );
    assert_eq!(document.facts.recorded, Some(true));
}

#[test]
fn the_bonus_grows_with_use_and_fades_with_time_and_is_bounded() {
    const DAY: u64 = 24 * 60 * 60;
    let now = 100 * DAY;
    assert_eq!(bonus(1, now, now), 2 + 20);
    assert_eq!(bonus(0, now, now), 2 + 20, "no count still ran");
    assert_eq!(bonus(1, now - 3 * DAY, now), 2 + 10);
    assert_eq!(bonus(1, now - 30 * DAY, now), 2);
    assert!(bonus(5, now, now) > bonus(1, now, now));
    assert_eq!(bonus(u32::MAX, now, now), MAX_BONUS);
    assert_eq!(bonus(1, now + 5, now), 2 + 20, "a clock that went back");
}
