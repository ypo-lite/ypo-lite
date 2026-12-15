#[test]
fn a_new_tab_goes_last_and_a_folder_opened_in_a_tab_next_to_its_own() {
    let mut tabs = TabSet::new(Tab::new(r"C:\a"));
    tabs.open(Tab::new(r"C:\b"), false);
    tabs.open(Tab::new(r"C:\c"), false);
    // a, c, b: each opened next to the active one, a.
    assert_eq!(tabs.active_index(), 0);
    let at = tabs.open_last(Tab::new(r"C:\new"));
    assert_eq!(at, 3);
    assert_eq!(tabs.active_index(), 3);
    assert_eq!(tabs.active().location(), r"C:\new");
}

use super::text::CARRY_HEADER;
use super::*;

fn set(names: &[&str]) -> TabSet {
    let mut tabs = TabSet::new(Tab::new(names[0]));
    for name in &names[1..] {
        let at = tabs.len() - 1;
        tabs.activate(at);
        tabs.open(Tab::new(name), true);
    }
    tabs
}

fn places(tabs: &TabSet) -> Vec<String> {
    tabs.entries()
        .iter()
        .map(|e| e.tab.location().to_string())
        .collect()
}

#[test]
fn a_new_tab_opens_after_the_active_one_and_may_take_over() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(0);
    let at = tabs.open(Tab::new(r"C:\x"), false);
    assert_eq!(at, 1);
    assert_eq!(tabs.active_index(), 0, "opened in the background");
    assert_eq!(places(&tabs), [r"C:\a", r"C:\x", r"C:\b", r"C:\c"]);
    tabs.open(Tab::new(r"C:\y"), true);
    assert_eq!(tabs.active_index(), 1);
    assert_eq!(tabs.active().location(), r"C:\y");
}

#[test]
fn closing_the_active_tab_shows_its_right_neighbour_else_the_left() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(1);
    assert_eq!(tabs.close(1), Closed::Tab(1));
    assert_eq!(tabs.active().location(), r"C:\c");
    assert_eq!(tabs.close(1), Closed::Tab(0), "the last one: the left");
    assert_eq!(tabs.active().location(), r"C:\a");
}

#[test]
fn closing_another_tab_keeps_the_active_one() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(2);
    assert_eq!(tabs.close(0), Closed::Tab(1));
    assert_eq!(tabs.active().location(), r"C:\c");
    assert_eq!(tabs.close(0), Closed::Tab(0));
    assert_eq!(tabs.active().location(), r"C:\c");
}

#[test]
fn the_last_tab_closes_the_window() {
    let mut tabs = set(&[r"C:\a"]);
    assert_eq!(tabs.close(0), Closed::Window);
    assert_eq!(tabs.len(), 1, "nothing was removed: the window goes");
}

#[test]
fn a_closed_tab_comes_back_where_it_was_with_what_it_remembered() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.memory_mut(1).unwrap().selected = vec!["file.txt".into()];
    tabs.close(1);
    assert!(tabs.can_reopen());
    assert_eq!(tabs.reopen(), Some(1));
    assert_eq!(tabs.active().location(), r"C:\b");
    assert_eq!(tabs.entries()[1].memory.selected, ["file.txt"]);
    assert!(!tabs.can_reopen());
    assert_eq!(tabs.reopen(), None);
}

#[test]
fn only_the_latest_closed_tabs_are_kept() {
    let mut tabs = set(&[r"C:\a"]);
    for n in 0..KEEP_CLOSED + 5 {
        tabs.open(Tab::new(&format!(r"C:\t{n}")), true);
        tabs.close(tabs.active_index());
    }
    let mut count = 0;
    while tabs.reopen().is_some() {
        count += 1;
    }
    assert_eq!(count, KEEP_CLOSED);
}

#[test]
fn ctrl_tab_wraps_and_numbers_pick_a_tab() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(0);
    assert!(tabs.step(true));
    assert_eq!(tabs.active_index(), 2, "back from the first wraps");
    assert!(tabs.step(false));
    assert_eq!(tabs.active_index(), 0);
    assert!(tabs.activate_number(2));
    assert_eq!(tabs.active_index(), 1);
    assert!(tabs.activate_number(9), "Ctrl+9 is the last");
    assert_eq!(tabs.active_index(), 2);
    assert!(!tabs.activate_number(3), "already there");
    assert!(!set(&[r"C:\a"]).step(false), "one tab: nowhere to go");
}

#[test]
fn ids_are_never_reused() {
    let mut tabs = set(&[r"C:\a", r"C:\b"]);
    let first = tabs.entries()[1].id;
    tabs.close(1);
    tabs.open(Tab::new(r"C:\c"), true);
    assert_ne!(tabs.entries()[1].id, first);
}

#[test]
fn two_folders_with_the_same_name_show_their_parent() {
    let places: Vec<String> = [r"C:\Dev\y-snap\src", r"C:\Dev\y-pop\src", r"C:\Dev\docs"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(
        display_titles(&places),
        ["src · y-snap", "src · y-pop", "docs"]
    );
}

#[test]
fn tabs_on_the_same_folder_keep_the_plain_name() {
    let places: Vec<String> = [r"C:\Dev\src", r"c:\dev\SRC"]
        .iter()
        .map(|s| s.to_string())
        .collect();
    assert_eq!(display_titles(&places), ["src", "SRC"]);
}

#[test]
fn a_root_has_no_parent_to_show() {
    let places: Vec<String> = [r"C:\", r"D:\"].iter().map(|s| s.to_string()).collect();
    assert_eq!(display_titles(&places), [r"C:\", r"D:\"]);
}

#[test]
fn closing_the_others_keeps_one_which_becomes_active() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
    tabs.activate(0);
    tabs.close_others(2);
    assert_eq!(places(&tabs), [r"C:\c"]);
    assert_eq!(tabs.active_index(), 0);
    assert_eq!(tabs.active().location(), r"C:\c");
    // The last one closed comes back first, as near its place as there is room.
    assert_eq!(tabs.reopen(), Some(1));
    assert_eq!(tabs.active().location(), r"C:\d");
}

#[test]
fn a_lone_tab_has_no_others_to_close() {
    let mut tabs = set(&[r"C:\a"]);
    tabs.close_others(0);
    assert_eq!(tabs.len(), 1);
    assert!(!tabs.can_reopen());
}

#[test]
fn closing_to_the_right_leaves_the_tabs_up_to_the_chosen_one() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
    tabs.activate(3);
    tabs.close_right(1);
    assert_eq!(places(&tabs), [r"C:\a", r"C:\b"]);
    assert_eq!(tabs.active_index(), 1, "the active one was closed");
    tabs.close_right(1);
    assert_eq!(tabs.len(), 2, "nothing to the right");
    assert_eq!(tabs.reopen(), Some(2));
}

#[test]
fn closing_to_the_right_keeps_an_active_tab_on_the_left() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(0);
    tabs.close_right(0);
    assert_eq!(tabs.active_index(), 0);
    assert_eq!(tabs.active_id(), tabs.entries()[0].id);
}

#[test]
fn a_duplicate_has_the_history_and_memory_and_takes_over() {
    let mut tabs = set(&[r"C:\a", r"C:\b"]);
    tabs.activate(0);
    tabs.active_mut().go_to(r"C:\a\x");
    tabs.memory_mut(0).unwrap().selected = vec!["f".into()];
    let original = tabs.entries()[0].id;
    assert_eq!(tabs.duplicate(0), Some(1));
    assert_eq!(tabs.active_index(), 1);
    assert_ne!(tabs.active_id(), original);
    assert_eq!(tabs.active().location(), r"C:\a\x");
    assert!(tabs.active().can_go_back(), "the history came with it");
    assert_eq!(tabs.entries()[1].memory.selected, ["f"]);
    assert_eq!(tabs.entries()[2].tab.location(), r"C:\b");
    assert_eq!(tabs.duplicate(9), None);
}

#[test]
fn a_pinned_tab_moves_to_the_end_of_the_pinned_group() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
    tabs.activate(3);
    assert_eq!(tabs.pin(2), Some(0));
    assert_eq!(places(&tabs), [r"C:\c", r"C:\a", r"C:\b", r"C:\d"]);
    assert_eq!(tabs.active().location(), r"C:\d", "the active tab is kept");
    assert_eq!(tabs.pin(3), Some(1));
    assert_eq!(places(&tabs), [r"C:\c", r"C:\d", r"C:\a", r"C:\b"]);
    assert_eq!(tabs.pinned_count(), 2);
    assert_eq!(tabs.pin(0), None, "already pinned");
    assert_eq!(tabs.active().location(), r"C:\d");
}

#[test]
fn unpinning_puts_the_tab_first_among_the_others() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pin(1);
    tabs.pin(2);
    assert_eq!(places(&tabs), [r"C:\b", r"C:\c", r"C:\a"]);
    assert_eq!(tabs.unpin(0), Some(1));
    assert_eq!(places(&tabs), [r"C:\c", r"C:\b", r"C:\a"]);
    assert_eq!(tabs.pinned_count(), 1);
    assert_eq!(tabs.unpin(2), None, "not pinned");
}

#[test]
fn a_pinned_tab_is_not_closed_and_new_tabs_open_after_the_pinned_ones() {
    let mut tabs = set(&[r"C:\a", r"C:\b"]);
    tabs.pin(0);
    tabs.activate(0);
    assert_eq!(tabs.close(0), Closed::Pinned);
    assert_eq!(tabs.len(), 2);
    // From a pinned tab, a new tab goes after the pinned group.
    let at = tabs.open(Tab::new(r"C:\x"), true);
    assert_eq!(at, 1);
    assert_eq!(places(&tabs), [r"C:\a", r"C:\x", r"C:\b"]);
}

#[test]
fn closing_the_others_or_those_to_the_right_spares_the_pinned_tabs() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
    tabs.pin(0);
    tabs.pin(3);
    assert_eq!(places(&tabs), [r"C:\a", r"C:\d", r"C:\b", r"C:\c"]);
    tabs.activate(3);
    tabs.close_right(2);
    assert_eq!(places(&tabs), [r"C:\a", r"C:\d", r"C:\b"]);
    assert_eq!(
        tabs.active().location(),
        r"C:\b",
        "the active one was closed"
    );
    tabs.close_others(2);
    assert_eq!(places(&tabs), [r"C:\a", r"C:\d", r"C:\b"]);
    tabs.close_right(0);
    assert_eq!(
        places(&tabs),
        [r"C:\a", r"C:\d"],
        "from a pinned tab: the others go"
    );
}

#[test]
fn a_duplicate_of_a_pinned_tab_is_not_pinned_and_a_reopened_tab_stays_out_of_the_group() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pin(2);
    let at = tabs.duplicate(0).unwrap();
    assert_eq!(at, 1);
    assert!(!tabs.entries()[1].pinned);
    tabs.close(2);
    tabs.close(1);
    tabs.pin(0);
    assert_eq!(tabs.reopen(), Some(1), "after the pinned group, not before");
}

#[test]
fn a_tab_moves_within_its_group_and_the_active_one_is_kept() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
    tabs.activate(1);
    assert!(tabs.move_tab(1, 3));
    assert_eq!(places(&tabs), [r"C:\a", r"C:\c", r"C:\d", r"C:\b"]);
    assert_eq!(tabs.active().location(), r"C:\b");
    assert!(tabs.move_tab(0, 1));
    assert_eq!(tabs.active().location(), r"C:\b", "another moved past it");
    assert!(!tabs.move_tab(2, 2), "nowhere");
    assert!(!tabs.move_tab(0, 9), "out of range");
}

#[test]
fn a_tab_does_not_cross_into_the_other_group() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pin(0);
    assert!(!tabs.move_tab(0, 2), "pinned stays among the pinned");
    assert!(!tabs.move_tab(2, 0), "and the others stay out");
    assert_eq!(places(&tabs), [r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pin(1);
    assert!(tabs.move_tab(1, 0));
    assert_eq!(places(&tabs), [r"C:\b", r"C:\a", r"C:\c"]);
}

#[test]
fn a_copy_is_left_where_the_tab_was_grabbed() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(0);
    tabs.active_mut().go_to(r"C:\a\x");
    tabs.move_tab(0, 2);
    let moved = tabs.active_index();
    assert_eq!(moved, 2);
    assert_eq!(tabs.insert_copy(moved, 0), Some(0));
    assert_eq!(places(&tabs), [r"C:\a\x", r"C:\b", r"C:\c", r"C:\a\x"]);
    assert_eq!(
        tabs.active_index(),
        3,
        "the tab that was dragged stays active"
    );
    assert!(
        tabs.entries()[0].tab.can_go_back(),
        "the copy has the history"
    );
    assert_eq!(tabs.insert_copy(9, 0), None);
}

#[test]
fn a_tab_taken_out_leaves_the_active_one_or_its_neighbour() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(2);
    let taken = tabs.take(0).unwrap();
    assert_eq!(taken.tab.location(), r"C:\a");
    assert_eq!(tabs.active().location(), r"C:\c");
    assert!(!tabs.can_reopen(), "moved, not closed");
    tabs.take(1);
    assert_eq!(
        tabs.active().location(),
        r"C:\b",
        "the active one went: the left"
    );
    assert!(
        tabs.take(0).is_none(),
        "the only tab stays: its window goes instead"
    );
    assert!(tabs.take(5).is_none());
}

#[test]
fn an_adopted_tab_goes_in_its_group_and_takes_over() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pin(0);
    let mut other = set(&[r"C:\x", r"C:\y"]);
    let entry = other.take(1).unwrap();
    assert_eq!(tabs.adopt(entry.clone(), 0), 1, "not among the pinned ones");
    assert_eq!(tabs.active().location(), r"C:\y");
    assert_eq!(tabs.adopt(entry, 99), 4, "at most the end");
    let mut pinned = other.entries()[0].clone();
    pinned.pinned = true;
    assert_eq!(
        tabs.adopt(pinned, 3),
        1,
        "a pinned one at the end of the pinned group"
    );
    let ids: Vec<u64> = tabs.entries().iter().map(|e| e.id).collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "every tab has its own id");
}

#[test]
fn a_new_window_holds_the_tab_it_was_given() {
    let mut other = set(&[r"C:\x"]);
    other.active_mut().go_to(r"C:\x\y");
    other.memory_mut(0).unwrap().top = Some(7);
    let tabs = TabSet::from_entry(other.entries()[0].clone());
    assert_eq!(tabs.len(), 1);
    assert_eq!(tabs.active().location(), r"C:\x\y");
    assert!(tabs.active().can_go_back());
    assert_eq!(tabs.entries()[0].memory.top, Some(7));
}

#[test]
fn a_carried_tab_keeps_its_history_sort_selection_and_pin() {
    let mut tabs = set(&[r"C:\a"]);
    tabs.active_mut().go_to(r"C:\a\b");
    tabs.active_mut().go_to(r"C:\a\b\c");
    tabs.active_mut().go_back();
    tabs.active_mut().sort_by(SortKey::Size);
    let normal = Display::default().with_spacing(super::super::display::Spacing::Normal);
    tabs.active_mut().set_display(normal);
    tabs.memory_mut(0).unwrap().selected = vec!["one.txt".into(), "two words".into()];
    tabs.memory_mut(0).unwrap().top = Some(12);
    tabs.pin(0);
    tabs.open(Tab::new(r"\\srv\share\dir"), false);
    tabs.active_mut().set_folders_first(false);
    let text = encode(-1200, tabs.entries());
    let (x, carried) = decode(&text).unwrap();
    assert_eq!(x, -1200);
    assert_eq!(carried.len(), 2);
    let first = &carried[0];
    assert!(first.pinned);
    assert_eq!(first.tab.location(), r"C:\a\b");
    assert_eq!(first.tab.back_steps(), [r"C:\a"]);
    assert_eq!(first.tab.forward_steps(), [r"C:\a\b\c"]);
    assert_eq!(first.tab.sort(), (SortKey::Size, true));
    assert_eq!(first.tab.display(), normal);
    assert_eq!(carried[1].tab.display(), Display::default());
    assert!(!first.tab.folders_first(), "mixed is carried");
    assert!(
        carried[1].tab.folders_first(),
        "folders first is not written, and is the default"
    );
    assert_eq!(first.memory.selected, ["one.txt", "two words"]);
    assert_eq!(first.memory.top, Some(12));
    assert_eq!(carried[1].memory.top, None, "never scrolled: none carried");
    let second = &carried[1];
    assert!(!second.pinned);
    assert_eq!(second.tab.location(), r"\\srv\share\dir");
    assert!(!second.tab.can_go_back());
    assert!(
        second.memory.selected.is_empty(),
        "nothing of the first one leaks"
    );
}

#[test]
fn dropped_folders_open_tabs_and_files_open_their_folder_selected() {
    let items: Vec<(String, bool)> = [
        (r"C:\Dev\src", true),
        (r"C:\Dev\a.txt", false),
        (r"D:\x\one.md", false),
        (r"c:\dev\b.txt", false),
        (r"C:\", true),
    ]
    .iter()
    .map(|(p, d)| (p.to_string(), *d))
    .collect();
    let tabs = tabs_for_drop(&items);
    let shown: Vec<(&str, Vec<String>)> = tabs
        .iter()
        .map(|e| (e.tab.location(), e.memory.selected.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            (r"C:\Dev\src", vec![]),
            (r"C:\Dev", vec!["a.txt".to_string(), "b.txt".to_string()]),
            (r"D:\x", vec!["one.md".to_string()]),
            (r"C:\", vec![]),
        ]
    );
    assert!(
        tabs.iter().all(|e| e.memory.top.is_none()),
        "scrolled to the selection"
    );
    assert!(tabs_for_drop(&[]).is_empty());
}

#[test]
fn what_is_not_carried_tabs_is_refused() {
    assert!(decode("").is_none());
    assert!(decode("something else\nx 0\ntab\nat C:\\\n").is_none());
    assert!(
        decode(&format!("{CARRY_HEADER}\nx 0\n")).is_none(),
        "no tab"
    );
    let unknown = format!("{CARRY_HEADER}\nx 0\ntab\nwhat is this\nat C:\\\n");
    assert!(decode(&unknown).is_some(), "an unknown line is skipped");
}

#[test]
fn any_closed_tab_can_be_reopened_not_only_the_latest() {
    let mut set = TabSet::new(Tab::new(r"C:\a"));
    set.open(Tab::new(r"C:\b"), true);
    set.open(Tab::new(r"C:\c"), true);
    set.close(1);
    set.close(1);
    let closed: Vec<&str> = set.closed_tabs().map(|e| e.tab.location()).collect();
    assert_eq!(closed, [r"C:\c", r"C:\b"], "the latest first");
    assert_eq!(set.reopen_closed(1), Some(1));
    assert_eq!(set.active().location(), r"C:\b");
    assert_eq!(set.reopen_closed(1), None);
    assert_eq!(set.reopen(), Some(1));
    assert_eq!(set.active().location(), r"C:\c");
    assert!(!set.can_reopen());
}

#[test]
fn restored_tabs_get_ids_and_keep_the_pinned_ones_first() {
    let entry = |path: &str, pinned: bool| Entry {
        pinned,
        ..Entry::new(Tab::new(path))
    };
    assert!(TabSet::restored(Vec::new(), 0).is_none());
    let set = TabSet::restored(
        vec![
            entry(r"C:\a", true),
            entry(r"C:\b", false),
            entry(r"C:\c", true),
        ],
        2,
    )
    .unwrap();
    assert_eq!(set.active_index(), 2);
    assert_eq!(
        set.pinned_count(),
        1,
        "a pinned tab after an unpinned one is not"
    );
    let ids: Vec<u64> = set.entries().iter().map(|e| e.id).collect();
    assert_eq!(ids, [1, 2, 3]);
    let set = TabSet::restored(vec![entry(r"C:\a", false)], 7).unwrap();
    assert_eq!(
        set.active_index(),
        0,
        "an active index out of range is the first"
    );
}

// --- Pairs (dual pane) -------------------------------------------------

/// The location of each tab's partner, `-` for none, in the list's order.
fn partners(tabs: &TabSet) -> Vec<String> {
    (0..tabs.len())
        .map(|i| {
            tabs.partner(i)
                .map_or("-".into(), |p| p.tab.location().to_string())
        })
        .collect()
}

#[test]
fn a_partner_displayed_keeps_its_tab_and_one_moved_in_leaves_the_list() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(0);
    assert!(tabs.pair(0, 2, false));
    assert_eq!(places(&tabs), [r"C:\a", r"C:\b", r"C:\c"]);
    assert_eq!(partners(&tabs), [r"C:\c", "-", "-"]);
    assert_eq!(tabs.partner_index(0), Some(2));
    assert_eq!(tabs.owner_of(2), Some(0));
    // Moved in: b leaves the list, a stays the tab shown.
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.activate(2);
    assert!(tabs.pair(2, 1, true));
    assert_eq!(places(&tabs), [r"C:\a", r"C:\c"]);
    assert_eq!(tabs.active().location(), r"C:\c", "the same tab, now at 1");
    assert_eq!(partners(&tabs), ["-", r"C:\b"]);
    assert_eq!(tabs.partner_index(1), None, "moved in: not in the list");
}

#[test]
fn a_tab_is_in_one_pair_at_most() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    assert!(tabs.pair(0, 2, false));
    assert!(!tabs.pair(0, 0, false), "not itself");
    assert!(!tabs.pair(0, 2, true), "its partner already");
    assert!(!tabs.pair(1, 0, false), "an owner is not a partner");
    assert!(!tabs.pair(2, 1, false), "a partner has no partner");
    // Chosen again, a partner moves: its old owner has one pane.
    assert!(tabs.pair(1, 2, false));
    assert_eq!(partners(&tabs), ["-", r"C:\c", "-"]);
    // A new partner for an owner: the old one is a tab of its own again.
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    assert!(tabs.pair(0, 1, true));
    assert!(tabs.pair(0, 1, true), "c, now at 1");
    assert_eq!(places(&tabs), [r"C:\a", r"C:\b"]);
    assert_eq!(partners(&tabs), [r"C:\c", "-"]);
}

#[test]
fn closing_a_pair_follows_dp4() {
    // A displayed partner closed: the pair ends.
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(0, 2, false);
    tabs.close(2);
    assert_eq!(partners(&tabs), ["-", "-"]);
    assert_eq!(tabs.reopen(), Some(2));
    assert_eq!(partners(&tabs), ["-", "-", "-"], "back as a tab of its own");
    // The owner closed: a displayed partner stays, plain.
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(0, 2, false);
    tabs.close(0);
    assert_eq!(places(&tabs), [r"C:\b", r"C:\c"]);
    tabs.reopen();
    assert_eq!(partners(&tabs), ["-", "-", "-"], "reopened alone");
    // The owner closed with a partner moved in: one closed tab, the pair.
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(0, 2, true);
    tabs.close(0);
    assert_eq!(places(&tabs), [r"C:\b"]);
    assert_eq!(tabs.closed_tabs().count(), 1);
    assert_eq!(tabs.reopen(), Some(0));
    assert_eq!(places(&tabs), [r"C:\a", r"C:\b"]);
    assert_eq!(partners(&tabs), [r"C:\c", "-"], "still moved in");
}

#[test]
fn closing_other_tabs_takes_a_moved_in_partner_along_with_its_owner() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
    tabs.pair(0, 1, true); // a holds b
    tabs.pair(1, 2, false); // c shows d
    tabs.close_others(1);
    assert_eq!(places(&tabs), [r"C:\c"]);
    assert_eq!(partners(&tabs), ["-"], "its displayed partner was closed");
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(2, 1, true); // c holds b
    tabs.close_others(1);
    assert_eq!(places(&tabs), [r"C:\c"]);
    assert_eq!(partners(&tabs), [r"C:\b"], "kept with its owner");
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(0, 2, false);
    tabs.close_right(0);
    assert_eq!(partners(&tabs), ["-"]);
}

#[test]
fn a_partner_moves_in_and_out_and_keeps_its_id() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    let id = tabs.entries()[2].id;
    tabs.activate(2);
    tabs.pair(0, 2, false);
    assert!(tabs.hide_partner_tab(0));
    assert_eq!(places(&tabs), [r"C:\a", r"C:\b"]);
    assert_eq!(tabs.active_index(), 0, "it was shown: its owner is now");
    assert!(!tabs.hide_partner_tab(0), "moved in already");
    assert!(tabs.show_partner_tab(0));
    assert_eq!(places(&tabs), [r"C:\a", r"C:\c", r"C:\b"], "right after it");
    assert_eq!(tabs.entries()[1].id, id);
    assert_eq!(tabs.partner_index(0), Some(1));
    // Split: two plain tabs.
    tabs.hide_partner_tab(0);
    assert!(tabs.split_pair(0));
    assert_eq!(places(&tabs), [r"C:\a", r"C:\c", r"C:\b"]);
    assert_eq!(partners(&tabs), ["-", "-", "-"]);
    assert!(!tabs.split_pair(0));
}

#[test]
fn switching_the_second_pane_off_splits_every_pair_into_tabs() {
    let mut tabs = set(&[r"C:", r"C:", r"C:\c", r"C:\d"]);
    tabs.pair(0, 1, true);
    tabs.pair(1, 2, false);
    assert_eq!(places(&tabs), [r"C:", r"C:\c", r"C:\d"]);
    assert!(tabs.split_all());
    assert_eq!(places(&tabs), [r"C:", r"C:", r"C:\c", r"C:\d"]);
    assert_eq!(partners(&tabs), ["-", "-", "-", "-"]);
    assert!(!tabs.split_all());
}

#[test]
fn closing_the_second_pane_closes_a_moved_in_partner_only() {
    let mut tabs = set(&[r"C:\a", r"C:\b"]);
    tabs.pair(0, 1, true);
    assert!(tabs.close_second(0));
    assert_eq!(places(&tabs), [r"C:\a"]);
    assert_eq!(tabs.reopen(), Some(1), "back as a tab of its own");
    assert_eq!(partners(&tabs), ["-", "-"]);
    let mut tabs = set(&[r"C:\a", r"C:\b"]);
    tabs.pair(0, 1, false);
    assert!(tabs.close_second(0));
    assert_eq!(places(&tabs), [r"C:\a", r"C:\b"], "a displayed one stays");
    assert!(!tabs.can_reopen());
}

#[test]
fn a_second_pane_opened_here_shows_the_same_folder() {
    let mut tabs = set(&[r"C:\a", r"C:\b"]);
    tabs.activate(0);
    tabs.active_mut().go_to(r"C:\a\sub");
    assert!(tabs.open_second_here(0));
    assert_eq!(places(&tabs), [r"C:\a\sub", r"C:\b"]);
    assert_eq!(partners(&tabs), [r"C:\a\sub", "-"]);
    assert!(!tabs.open_second_here(0), "it has one");
    tabs.partner_mut(0).unwrap().tab.go_to(r"C:\x");
    assert_eq!(
        partners(&tabs),
        [r"C:\x", "-"],
        "the partner is its own tab"
    );
    assert_eq!(tabs.active().location(), r"C:\a\sub");
}

#[test]
fn a_pinned_owner_brings_its_partner_out_pinned_and_a_copy_has_one_pane() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(0, 2, true);
    tabs.pin(0);
    tabs.show_partner_tab(0);
    assert_eq!(places(&tabs), [r"C:\a", r"C:\c", r"C:\b"]);
    assert_eq!(tabs.pinned_count(), 2);
    let copy = tabs.duplicate(0).unwrap();
    assert!(
        tabs.partner(copy).is_none(),
        "a copy of an owner has one pane"
    );
}

#[test]
fn a_tab_taken_to_another_window_takes_only_a_moved_in_partner() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(0, 1, true);
    let taken = tabs.take(0).unwrap();
    assert!(matches!(taken.second, Some(Second::Inside(_))));
    let mut other = set(&[r"C:\z"]);
    let at = other.adopt(taken, 1);
    let ids: Vec<u64> = [other.entries()[at].id, other.partner(at).unwrap().id].into();
    assert_ne!(ids[0], ids[1], "both get ids of the window");
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(0, 1, false);
    let taken = tabs.take(0).unwrap();
    assert_eq!(taken.second, None, "a displayed partner stays");
    assert_eq!(places(&tabs), [r"C:\b", r"C:\c"]);
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c"]);
    tabs.pair(0, 1, false);
    tabs.take(1);
    assert_eq!(
        partners(&tabs),
        ["-", "-"],
        "its partner gone, the pair ends"
    );
}

#[test]
fn pairs_are_carried_and_written_and_read_back() {
    let mut tabs = set(&[r"C:\a", r"C:\b", r"C:\c", r"C:\d"]);
    tabs.pair(0, 1, true); // a holds b
    tabs.pair(1, 2, false); // c shows d
    tabs.set_split(1, 640);
    assert!(tabs.set_second_off(1, true));
    assert!(!tabs.set_second_off(3, true), "no second pane");
    // Carried: the moved-in partner travels, the displayed one does not.
    let (_, carried) = decode(&encode(0, tabs.entries())).unwrap();
    assert_eq!(carried.len(), 3);
    assert_eq!(
        carried[0]
            .second
            .as_ref()
            .map(|s| matches!(s, Second::Inside(p) if p.tab.location() == r"C:\b")),
        Some(true)
    );
    assert_eq!(carried[1].second, None);
    // Written for the session, read back, restored.
    let mut out = String::new();
    write_entries(&mut out, tabs.entries());
    let mut reader = EntryReader::default();
    let mut read = Vec::new();
    for line in out.lines() {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        if let TabLine::Done(entry) = reader.line(key, value) {
            read.push(*entry);
        }
    }
    number_read(&mut read);
    let restored = TabSet::restored(read, 0).unwrap();
    assert_eq!(places(&restored), [r"C:\a", r"C:\c", r"C:\d"]);
    assert_eq!(partners(&restored), [r"C:\b", r"C:\d", "-"]);
    assert_eq!(restored.partner_index(1), Some(2));
    assert_eq!(restored.entries()[1].split, 640);
    assert!(restored.entries()[1].second_off);
    assert!(!restored.entries()[0].second_off);
    let mut ids: Vec<u64> = restored.entries().iter().map(|e| e.id).collect();
    ids.push(restored.partner(0).unwrap().id);
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 4, "every tab, moved in too, has its own id");
}

#[test]
fn a_restored_pair_without_its_partner_is_dropped() {
    let mut owner = Entry::new(Tab::new(r"C:\a"));
    owner.id = 1;
    owner.second = Some(Second::Shown(9));
    let mut other = Entry::new(Tab::new(r"C:\b"));
    other.id = 2;
    let set = TabSet::restored(vec![owner, other], 0).unwrap();
    assert_eq!(partners(&set), ["-", "-"]);
    // A chain (b shows c, a shows b) keeps only what DP1 allows.
    let mut a = Entry::new(Tab::new(r"C:\a"));
    a.id = 1;
    a.second = Some(Second::Shown(2));
    let mut b = Entry::new(Tab::new(r"C:\b"));
    b.id = 2;
    b.second = Some(Second::Shown(3));
    let mut c = Entry::new(Tab::new(r"C:\c"));
    c.id = 3;
    let set = TabSet::restored(vec![a, b, c], 0).unwrap();
    let paired = (0..3).filter(|&i| set.partner(i).is_some()).count();
    assert_eq!(paired, 1, "one pair left");
}
