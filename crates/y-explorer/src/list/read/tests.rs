use super::*;

fn sorted(names: &[&str]) -> Vec<String> {
    let mut words: Vec<Vec<u16>> = names.iter().map(|n| n.encode_utf16().collect()).collect();
    words.sort_by(|a, b| natural_cmp(a, b));
    words.iter().map(|w| String::from_utf16_lossy(w)).collect()
}

#[test]
fn a_name_is_found_ignoring_case_and_its_row_is_known() {
    let mut listing = Listing::default();
    for name in ["Zed", "alpha", "Beta"] {
        let name: Vec<u16> = name.encode_utf16().collect();
        listing.push(&name, 0, 0, 0);
    }
    listing.sort(SortKey::Name, false, Collation::Fast);
    let index = listing.find_name("ALPHA").unwrap();
    assert_eq!(
        listing.name(index),
        "alpha".encode_utf16().collect::<Vec<_>>()
    );
    assert_eq!(listing.row_of(index), Some(0));
    assert_eq!(listing.find_name("gamma"), None);
}

fn ghost(name: &str, is_dir: bool) -> (String, bool, i32) {
    (name.to_string(), is_dir, 0)
}

#[test]
fn a_deleted_row_is_shown_and_never_given_to_an_action() {
    let mut listing = filled(&["b", "d"]);
    listing.set_ghosts(&[ghost("c", false), ghost("a", false)]);
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(names_of(&listing), ["a", "b", "c", "d"], "among the others");
    let on_disk: Vec<bool> = (0..4).map(|row| listing.disk_row(row).is_some()).collect();
    assert_eq!(on_disk, [false, true, false, true]);
    assert_eq!(listing.ghost_rows(), (2, 2));
    // Its name is free; it can still be selected by it.
    assert_eq!(listing.find_name("A"), None);
    assert!(listing.find_shown_name("A").is_some());
    let prefix: Vec<u16> = "c".encode_utf16().collect();
    assert_eq!(listing.find_prefix(0, &prefix), Some(2), "found by typing");
}

#[test]
fn a_name_on_disk_comes_before_the_deleted_one() {
    let mut listing = filled(&["Same"]);
    listing.set_ghosts(&[ghost("same", false)]);
    assert_eq!(listing.find_shown_name("same"), listing.find_name("same"));
}

#[test]
fn deleted_rows_are_replaced_and_the_others_keep_their_places() {
    let mut listing = filled(&["b", "d"]);
    let before = (listing.find_name("b"), listing.find_name("d"));
    listing.set_filter("a");
    listing.set_ghosts(&[ghost("a1", false), ghost("zz", true)]);
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(names_of(&listing), ["a1"], "through the filter");
    assert_eq!(listing.ghost_rows(), (1, 2));
    listing.set_ghosts(&[ghost("c", false)]);
    listing.sort(SortKey::Name, false, Collation::Fast);
    listing.set_filter("");
    assert_eq!(names_of(&listing), ["b", "c", "d"]);
    assert_eq!((listing.find_name("b"), listing.find_name("d")), before);
    listing.set_ghosts(&[]);
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!((listing.len(), listing.rows()), (2, 2));
    assert_eq!(listing.ghosts().count(), 0);
}

#[test]
fn a_deleted_folder_sorts_with_the_folders() {
    let mut listing = filled(&["a.txt"]);
    listing.set_ghosts(&[ghost("zed", true), ghost("old.txt", false)]);
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(names_of(&listing), ["zed", "a.txt", "old.txt"]);
    let ghosts: Vec<(String, bool)> = listing.ghosts().collect();
    assert_eq!(ghosts, [("zed".into(), true), ("old.txt".into(), false)]);
}

#[test]
fn a_long_shared_prefix_does_not_change_the_order() {
    let p = "amd64_microsoft-windows-shell_31bf3856ad364e35_";
    let names = [
        format!("{p}10.0.1"),
        format!("{p}10.0.10"),
        format!("{p}10.0.2"),
        format!("{p}010.0.2"),
        format!("{p}Zeta"),
        format!("{p}alpha"),
        p.to_string(),
    ];
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let got = sorted(&refs);
    assert_eq!(got[0], p);
    assert_eq!(got[1], format!("{p}10.0.1"));
    assert_eq!(got[2], format!("{p}010.0.2"));
    assert_eq!(got[3], format!("{p}10.0.2"));
    assert_eq!(got[4], format!("{p}10.0.10"));
    assert_eq!(got[5], format!("{p}alpha"));
    assert_eq!(got[6], format!("{p}Zeta"));
}

#[test]
fn digit_runs_compare_by_value() {
    assert_eq!(
        sorted(&["file10", "file2", "file1"]),
        ["file1", "file2", "file10"]
    );
    assert_eq!(sorted(&["a010", "a10", "a9"]), ["a9", "a010", "a10"]);
    assert_eq!(sorted(&["x_019b", "x_19d"]), ["x_019b", "x_19d"]);
    assert_eq!(
        sorted(&["mrt100", "mrt_map", "he-IL", "HealthA"]),
        ["HealthA", "he-IL", "mrt_map", "mrt100"]
    );
}

#[test]
fn case_is_ignored_then_used_as_a_tie_breaker() {
    assert_eq!(sorted(&["b", "A", "a", "B"]), ["A", "a", "B", "b"]);
    assert_eq!(sorted(&["Éa", "éb"]), ["Éa", "éb"]);
}

#[test]
fn type_ahead_finds_the_next_name_from_the_start_row_and_wraps() {
    let mut listing = Listing::default();
    for name in ["Alpha", "beta", "Bravo", "charlie"] {
        let name: Vec<u16> = name.encode_utf16().collect();
        listing.push(&name, 0, 0, 0);
    }
    let find = |start: usize, text: &str| {
        let text: Vec<u16> = text.encode_utf16().collect();
        listing.find_prefix(start, &text)
    };
    assert_eq!(
        find(0, "b"),
        Some(1),
        "case ignored, first match from row 0"
    );
    assert_eq!(find(2, "b"), Some(2), "a match on the start row itself");
    assert_eq!(find(3, "b"), Some(1), "wraps around to the top");
    assert_eq!(find(0, "br"), Some(2));
    assert_eq!(find(0, "x"), None);
    assert_eq!(find(0, ""), None);
}

fn names_of(listing: &Listing) -> Vec<String> {
    (0..listing.rows())
        .map(|row| String::from_utf16_lossy(listing.name(listing.row(row).unwrap().0)))
        .collect()
}

fn filled(names: &[&str]) -> Listing {
    let mut listing = Listing::default();
    for name in names {
        listing.push(&name.encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
    }
    listing.sort(SortKey::Name, false, Collation::Fast);
    listing
}

#[test]
fn a_filter_keeps_the_names_that_contain_it_in_the_lists_order() {
    let mut listing = filled(&[
        "Report.txt",
        "notes.md",
        "REPORT final.doc",
        "Résumé.pdf",
        "x.rs",
    ]);
    assert_eq!((listing.rows(), listing.total_rows()), (5, 5));
    assert!(listing.set_filter("rep"));
    assert_eq!(
        names_of(&listing),
        ["REPORT final.doc", "Report.txt"],
        "case ignored, order kept"
    );
    assert_eq!((listing.rows(), listing.total_rows()), (2, 5));
    assert!(
        !listing.set_filter("REP"),
        "the same filter: nothing changes"
    );
    assert!(listing.set_filter(".md"));
    assert_eq!(
        names_of(&listing),
        ["notes.md"],
        "anywhere in the name, not only the start"
    );
    assert!(listing.set_filter("é"));
    assert_eq!(names_of(&listing), ["Résumé.pdf"]);
    assert!(listing.set_filter("zzz"));
    assert_eq!((listing.rows(), listing.total_rows()), (0, 5));
    assert!(listing.set_filter(""));
    assert_eq!(
        listing.rows(),
        5,
        "all of them again, nothing sorted or read"
    );
    assert!(listing.filter().is_empty());
}

#[test]
fn a_filter_widens_again_when_the_text_is_shortened() {
    let mut listing = filled(&["abc", "abd", "xbc"]);
    listing.set_filter("abc");
    assert_eq!(listing.rows(), 1);
    listing.set_filter("ab");
    assert_eq!(names_of(&listing), ["abc", "abd"]);
    listing.set_filter("b");
    assert_eq!(listing.rows(), 3);
}

#[test]
fn a_sort_or_new_entries_go_through_the_filter() {
    let mut listing = filled(&["b1", "a1", "a2", "c"]);
    listing.set_filter("1");
    assert_eq!(names_of(&listing), ["a1", "b1"]);
    // Sorted the other way: the filter is a view of the new order.
    listing.sort(SortKey::Name, true, Collation::Fast);
    assert_eq!(names_of(&listing), ["b1", "a1"]);
    assert_eq!(listing.total_rows(), 4);
    // A batch arriving while filtered: only what matches is shown, all are
    // there when the filter goes.
    let mut batch = Listing::default();
    batch.push(&"z1".encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
    batch.push(&"z9".encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
    listing.append(batch);
    listing.push(&"q1".encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
    assert_eq!(
        (listing.rows(), listing.total_rows()),
        (4, 7),
        "z9 does not match"
    );
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(names_of(&listing), ["a1", "b1", "q1", "z1"]);
    listing.set_filter("");
    assert_eq!(listing.rows(), 7);
}

#[test]
fn the_git_sort_follows_the_ranks_given_then_the_names() {
    let mut listing = filled(&["d", "c", "b", "a"]);
    listing.set_ranks(|name, _| match char::from_u32(u32::from(name[0])) {
        Some('c' | 'd') => 0,
        Some('b') => 1,
        _ => 7,
    });
    listing.sort(SortKey::Git, false, Collation::Fast);
    assert_eq!(names_of(&listing), ["c", "d", "b", "a"]);
    listing.sort(SortKey::Git, true, Collation::Fast);
    assert_eq!(names_of(&listing), ["a", "b", "d", "c"]);
    // What came after the ranks has none: last.
    listing.push(&"0".encode_utf16().collect::<Vec<_>>(), 0, 0, 0);
    listing.sort(SortKey::Git, false, Collation::Fast);
    assert_eq!(names_of(&listing), ["c", "d", "b", "a", "0"]);
}

#[test]
fn folders_come_first_unless_they_are_sorted_among_the_files() {
    const DIRECTORY: u32 = 0x10;
    let name = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    let mut listing = Listing::default();
    for (text, attributes) in [
        ("b.txt", 0),
        ("a", DIRECTORY),
        ("c", DIRECTORY),
        ("a.txt", 0),
    ] {
        listing.push(&name(text), attributes, 0, 0);
    }
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(
        names_of(&listing),
        ["a", "c", "a.txt", "b.txt"],
        "the default"
    );
    listing.sort(SortKey::Name, true, Collation::Fast);
    assert_eq!(
        names_of(&listing),
        ["c", "a", "b.txt", "a.txt"],
        "folders stay first"
    );
    listing.set_folders_first(false);
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(
        names_of(&listing),
        ["a", "a.txt", "b.txt", "c"],
        "among the files"
    );
    listing.set_folders_first(true);
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(names_of(&listing), ["a", "c", "a.txt", "b.txt"]);
}

#[test]
fn a_filter_never_shows_what_is_hidden() {
    const HIDDEN: u32 = 0x2;
    let name = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    let mut listing = Listing::default();
    listing.set_hide_hidden(true);
    listing.push(&name("keep.txt"), 0, 0, 0);
    listing.push(&name(".keep-secret"), HIDDEN, 0, 0);
    listing.set_filter("keep");
    assert_eq!(listing.rows(), 1);
    assert_eq!(
        listing.total_rows(),
        1,
        "the hidden one is not among the rows"
    );
    listing.set_hide_hidden(false);
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(listing.rows(), 2, "shown, and it matches");
}

#[test]
fn a_star_or_a_question_mark_makes_the_filter_a_pattern_for_the_whole_name() {
    let mut listing = filled(&[
        "notes.md",
        "Notes.MD.bak",
        "readme.md",
        "report 2026.txt",
        "report-final 2026",
        "a.mdx",
        "md",
        "x",
    ]);
    // Without a star: contained, anywhere.
    listing.set_filter(".md");
    assert_eq!(
        names_of(&listing),
        ["a.mdx", "notes.md", "Notes.MD.bak", "readme.md"]
    );
    // With one: the whole name, so `*.md` ends with `.md`.
    listing.set_filter("*.md");
    assert_eq!(names_of(&listing), ["notes.md", "readme.md"]);
    listing.set_filter("*.MD*");
    assert_eq!(
        names_of(&listing),
        ["a.mdx", "notes.md", "Notes.MD.bak", "readme.md"],
        "a star on each side contains"
    );
    listing.set_filter("report*2026*");
    assert_eq!(names_of(&listing), ["report 2026.txt", "report-final 2026"]);
    listing.set_filter("report*2026");
    assert_eq!(
        names_of(&listing),
        ["report-final 2026"],
        "it must end there"
    );
    listing.set_filter("n*");
    assert_eq!(
        names_of(&listing),
        ["notes.md", "Notes.MD.bak"],
        "starts with"
    );
    listing.set_filter("?");
    assert_eq!(
        names_of(&listing),
        ["x"],
        "any one character, the whole name"
    );
    listing.set_filter("m?");
    assert_eq!(names_of(&listing), ["md"]);
    listing.set_filter("*");
    assert_eq!(listing.rows(), 8, "everything");
    listing.set_filter("");
    assert_eq!(listing.rows(), 8);
}

#[test]
fn a_glob_is_matched_whole_with_backtracking_and_case_ignored() {
    let name = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    let folded = |s: &str| s.encode_utf16().map(fold_unit).collect::<Vec<_>>();
    let matches = |text: &str, pattern: &str| glob_folded(&name(text), &folded(pattern));
    assert!(matches("aXbXc", "a*c"));
    assert!(
        matches("abcabc", "*abc"),
        "the first star must give back what it took"
    );
    assert!(matches("mississippi", "m*iss*pi"));
    assert!(!matches("mississippi", "m*iss*pp"));
    assert!(matches("", "*"));
    assert!(matches("", "**"));
    assert!(!matches("", "?"));
    assert!(matches("ÉTÉ", "été"), "case, accents as given");
    assert!(!matches("abc", "ab"), "whole name");
    assert!(!matches("ab", "abc*d"));
    assert!(
        filter_matches(&name("notes.md"), &folded(".md")),
        "no wildcard: contains"
    );
    assert!(!filter_matches(&name("notes.md"), &folded(".m?x")));
}

#[test]
fn the_filter_costs_no_memory_when_it_is_off() {
    let mut listing = filled(&["a", "b"]);
    let before = listing.heap_bytes();
    listing.set_filter("a");
    assert!(
        listing.heap_bytes() > before - 1,
        "the unfiltered order is held while it is on"
    );
    listing.set_filter("");
    listing.shrink();
    assert!(listing.heap_bytes() <= before, "and given back");
}

#[test]
fn hidden_and_system_entries_are_kept_but_not_shown_when_hidden() {
    const HIDDEN: u32 = 0x2;
    const SYSTEM: u32 = 0x4;
    let name = |s: &str| s.encode_utf16().collect::<Vec<_>>();
    let mut listing = Listing::default();
    listing.set_hide_hidden(true);
    listing.push(&name("a"), 0, 0, 0);
    listing.push(&name(".git"), HIDDEN, 0, 0);
    let mut batch = Listing::default();
    batch.push(&name("b"), 0, 0, 0);
    batch.push(&name("pagefile.sys"), HIDDEN | SYSTEM, 0, 0);
    listing.append(batch);
    assert_eq!((listing.len(), listing.rows()), (4, 2), "kept, not shown");

    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(listing.rows(), 2);
    assert_eq!(listing.name(listing.row(1).unwrap().0), name("b"));

    listing.set_hide_hidden(false);
    listing.sort(SortKey::Name, false, Collation::Fast);
    assert_eq!(listing.rows(), 4, "shown again, nothing re-read");
    assert_eq!(listing.find_prefix(0, &name(".g")), Some(0));
}

#[test]
fn a_prefix_comes_first() {
    assert_eq!(sorted(&["readme.md", "readme"]), ["readme", "readme.md"]);
}

#[test]
fn the_extended_path_handles_drives_unc_and_slashes() {
    let ext =
        |p: &str| String::from_utf16_lossy(&extended_path(&p.encode_utf16().collect::<Vec<_>>()));
    assert_eq!(ext("C:/Dev/x/"), r"\\?\C:\Dev\x");
    assert_eq!(ext(r"\\server\share"), r"\\?\UNC\server\share");
    assert_eq!(ext(r"\\?\C:\a"), r"\\?\C:\a");
}

#[test]
fn a_drive_root_lists() {
    // The system drive: always there, never needs admin to list.
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    for dir in [format!("{drive}\\"), drive.clone()] {
        let dir: Vec<u16> = dir.encode_utf16().collect();
        let mut count = 0;
        let result = enumerate(&dir, &mut |_, _, _, _| {
            count += 1;
            true
        });
        assert!(result.is_ok(), "{result:?}");
        assert!(count > 0, "nothing listed");
    }
}

#[test]
fn append_keeps_names_and_order() {
    let mut first = Listing::default();
    first.push(&"b".encode_utf16().collect::<Vec<_>>(), 0, 1, 0);
    let mut second = Listing::default();
    second.push(&"a".encode_utf16().collect::<Vec<_>>(), 0, 2, 0);
    first.append(second);
    first.sort(SortKey::Name, false, Collation::Fast);
    let (index, entry) = first.row(0).unwrap();
    assert_eq!(first.name(index), "a".encode_utf16().collect::<Vec<_>>());
    assert_eq!(entry.size, 2);
}
