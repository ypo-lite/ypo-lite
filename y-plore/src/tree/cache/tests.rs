use super::*;

fn found(names: &[&str], max: usize) -> Subfolders {
    let mut found = Subfolders::default();
    for name in names {
        found.push(&name.encode_utf16().collect::<Vec<_>>(), max);
    }
    found
}

fn list(cache: &mut FolderCache, path: &str, names: &[&str]) -> u32 {
    cache.listed(path, Some(&found(names, 0))).unwrap()
}

fn names(cache: &FolderCache, slot: u32) -> Vec<String> {
    cache
        .children(slot)
        .iter()
        .map(|&c| String::from_utf16_lossy(cache.name(c)))
        .collect()
}

#[test]
fn a_folder_that_went_leaves_its_parent_and_takes_what_was_under_it() {
    let mut cache = FolderCache::new();
    let drive = list(&mut cache, r"D:\", &["a", "b"]);
    list(&mut cache, r"D:\a", &["inner"]);
    list(&mut cache, r"D:\a\inner", &["deeper"]);
    let held = cache.slot(r"D:\a\inner").unwrap();
    cache.hold(1, vec![drive, held]);
    cache.gone(r"d:\A");
    assert_eq!(names(&cache, drive), ["b"]);
    assert_eq!(
        cache.state(held),
        State::Unlisted,
        "held: kept, but forgotten"
    );
    assert_eq!(cache.lookup(r"D:\a\inner\deeper"), None);
    cache.hold(1, vec![drive]);
    cache.sweep(UNUSED_BUDGET);
    assert_eq!(cache.lookup(r"D:\a"), None);
    cache.gone(r"E:\never");
}

#[test]
fn a_check_is_not_repeated_at_once_and_a_listing_can_be_outdated() {
    let mut cache = FolderCache::new();
    let drive = list(&mut cache, r"D:\", &["a"]);
    let now = Instant::now();
    assert!(cache.due(drive, now));
    assert!(!cache.due(drive, now + CHECK_EVERY / 2));
    assert!(cache.due(drive, now + CHECK_EVERY));
    cache.stamp(r"D:\", 7);
    assert_eq!(cache.written(drive), 7);
    cache.stamp(r"D:\", 8);
    assert_eq!(cache.written(drive), 7, "only a time not known");
    cache.outdate();
    assert!(cache.is_outdated(drive));
    list(&mut cache, r"D:\", &["a"]);
    assert!(!cache.is_outdated(drive));
    let child = cache.slot(r"D:\a").unwrap();
    assert_eq!(cache.listings().collect::<Vec<_>>(), [drive]);
    assert!(!cache.is_outdated(child));
    cache.stamp(r"D:\a", 9);
    assert_eq!(cache.written(child), 0, "no listing to give it to");
}

#[test]
fn the_top_of_a_path_is_its_drive_or_share() {
    assert_eq!(top_of(r"D:\a\b").as_deref(), Some(r"D:\"));
    assert_eq!(
        top_of(r"\\server\share\a").as_deref(),
        Some(r"\\server\share")
    );
    assert_eq!(top_of(""), None);
}

#[test]
fn a_path_is_one_slot_whatever_its_case_and_is_built_back() {
    let mut cache = FolderCache::new();
    let trip = cache.slot(r"D:\Photos\Trip").unwrap();
    assert_eq!(cache.slot(r"d:\photos\TRIP\"), Some(trip));
    assert_eq!(cache.lookup(r"D:\PHOTOS\trip"), Some(trip));
    assert_eq!(cache.lookup(r"D:\Photos\Other"), None);
    assert_eq!(cache.path(trip), r"D:\Photos\Trip", "as first spelt");
    let drive = cache.slot(r"D:\").unwrap();
    assert_eq!(cache.path(drive), r"D:\", "a drive keeps its separator");
    assert!(cache.is_within(trip, drive) && !cache.is_within(drive, trip));
    let share = cache.slot(r"\\wsl.localhost\Ubuntu\home").unwrap();
    let top = cache.parent(share).unwrap();
    assert_eq!(
        cache.path(top),
        r"\\wsl.localhost\Ubuntu",
        "server and share are one"
    );
    assert_eq!(cache.parent(top), None);
    assert_eq!(cache.path(share), r"\\wsl.localhost\Ubuntu\home");
    assert_eq!(cache.slot(""), None);
}

#[test]
fn a_listing_is_kept_in_natural_order_with_the_disks_spelling() {
    let mut cache = FolderCache::new();
    let photos = cache.slot(r"D:\photos").unwrap();
    let drive = list(&mut cache, r"D:\", &["Music 10", "Photos", "Music 2"]);
    assert_eq!(cache.state(drive), State::Listed);
    assert_eq!(names(&cache, drive), ["Music 2", "Music 10", "Photos"]);
    assert_eq!(
        cache.children(drive)[2],
        photos,
        "the slot made from a path"
    );
    assert_eq!(cache.path(photos), r"D:\Photos");
    list(&mut cache, r"D:\", &["a", "A"]);
    assert_eq!(
        cache.children(drive).len(),
        1,
        "names that differ in case only are one"
    );
}

#[test]
fn a_listing_made_again_keeps_what_is_still_there_and_what_is_under_it() {
    let mut cache = FolderCache::new();
    let drive = list(&mut cache, r"D:\", &["a", "b"]);
    let b = cache.children(drive)[1];
    list(&mut cache, r"D:\b", &["inner"]);
    list(&mut cache, r"D:\", &["b", "c"]);
    assert_eq!(names(&cache, drive), ["b", "c"]);
    assert_eq!(cache.children(drive)[0], b);
    assert_eq!(names(&cache, b), ["inner"]);
    assert_eq!(cache.lookup(r"D:\a"), None, "gone, and nobody used it");
}

#[test]
fn a_big_or_failed_listing_keeps_no_name() {
    let mut cache = FolderCache::new();
    let drive = list(&mut cache, r"D:\", &["a", "b"]);
    cache.listed(r"D:\", Some(&found(&["a", "b", "c"], 2)));
    assert_eq!(cache.state(drive), State::Big(3));
    assert!(cache.children(drive).is_empty());
    assert_eq!(cache.lookup(r"D:\a"), None);
    cache.listed(r"D:\", None);
    assert_eq!(cache.state(drive), State::Unlisted);
}

#[test]
fn a_sweep_keeps_what_is_held_and_its_parents() {
    let mut cache = FolderCache::new();
    let deep = cache.slot(r"C:\a\b\c").unwrap();
    cache.slot(r"C:\other\leaf").unwrap();
    cache.hold(1, vec![deep]);
    cache.sweep(0);
    assert_eq!(cache.lookup(r"C:\a\b\c"), Some(deep));
    assert_eq!(cache.lookup(r"C:\other"), None, "nobody uses it");
    assert_eq!(
        cache.stats(),
        Stats {
            folders: 4,
            in_use: 4,
            bytes: cache.stats().bytes
        }
    );
    cache.release(1);
    cache.sweep(0);
    assert_eq!(
        cache.stats(),
        Stats {
            folders: 0,
            in_use: 0,
            bytes: 0
        }
    );
}

#[test]
fn two_windows_share_a_folder_until_both_let_it_go() {
    let mut cache = FolderCache::new();
    let drive = list(&mut cache, r"D:\", &["a"]);
    cache.hold(1, vec![drive]);
    cache.hold(2, vec![drive]);
    cache.release(1);
    cache.sweep(0);
    assert_eq!(
        names(&cache, drive),
        ["a"],
        "listed child kept with its folder in use"
    );
    cache.release(2);
    cache.sweep(0);
    assert_eq!(cache.stats().folders, 0);
}

#[test]
fn unused_listings_are_kept_within_the_budget_the_oldest_going_first() {
    let mut cache = FolderCache::new();
    let many: Vec<String> = (0..50).map(|i| format!("folder {i}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    for drive in [r"C:\", r"D:\", r"E:\"] {
        // Used once, in this order, then let go.
        let slot = list(&mut cache, drive, &many);
        cache.hold(1, vec![slot]);
        cache.sweep(usize::MAX);
    }
    cache.release(1);
    cache.sweep(usize::MAX);
    let all = cache.stats().bytes;
    cache.sweep(all);
    assert_eq!(cache.stats().folders, 3 * 51, "all within the budget");
    cache.sweep(all * 2 / 3);
    assert_eq!(cache.lookup(r"C:\"), None, "the oldest went");
    assert!(cache.lookup(r"D:\").is_some() && cache.lookup(r"E:\").is_some());
    assert!(cache.stats().bytes <= all * 2 / 3);
    cache.sweep(0);
    assert_eq!(cache.stats().folders, 0);
}

#[test]
fn freed_slots_and_the_arena_are_reused() {
    let mut cache = FolderCache::new();
    let many: Vec<String> = (0..2000)
        .map(|i| format!("a long folder name {i}"))
        .collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    list(&mut cache, r"C:\", &many);
    let (slots, arena) = (cache.slots.len(), cache.names.len());
    cache.sweep(0);
    assert!(cache.names.len() < arena / 2, "compacted");
    let drive = list(&mut cache, r"C:\", &many);
    assert_eq!(cache.slots.len(), slots);
    assert_eq!(cache.children(drive).len(), 2000);
    assert!(cache.lookup(r"C:\a long folder name 1999").is_some());
}
