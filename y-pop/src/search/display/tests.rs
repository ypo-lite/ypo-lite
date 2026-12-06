use super::*;
use crate::config;
use crate::search::index::Index;
use crate::variables::Variable;

fn tree() -> ConfigTree {
    let mut builtins: Vec<Variable> = Vec::new();
    let tree = config::load_str(
        r#"<y-pop>
            <search><group name="Admin"><app name="Regedit" exe="C:\Windows\regedit.exe"/></group></search>
            <group name="Work">
                <app name="Outlook" exe="C:\Office\OUTLOOK.EXE" keywords="mail email" tooltip="Mail client">
                    <hotkey key="Win+O"/>
                </app>
                <group name="Servers"><app name="Remote Desktop" exe="mstsc.exe"/></group>
                <app name="Store thing" app-id="Pub.App_x!App"/>
                <quit/>
            </group>
        </y-pop>"#,
        &mut builtins,
    )
    .unwrap();
    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    tree
}

fn entry<'a>(index: &'a Index, name: &str) -> &'a Entry {
    index
        .entries()
        .iter()
        .find(|entry| entry.name() == name)
        .unwrap()
}

#[test]
fn the_details_say_where_it_is_what_it_runs_and_what_opens_it() {
    let tree = tree();
    let index = Index::from_tree(&tree);
    assert_eq!(
        details(&tree, entry(&index, "outlook")),
        ["Work", r"C:\Office\OUTLOOK.EXE", "Win+O", "Mail client"]
    );
    assert_eq!(
        details(&tree, entry(&index, "remote desktop")),
        ["Work › Servers", "mstsc.exe"]
    );
    assert_eq!(details(&tree, entry(&index, "quit")), ["Work", "Command"]);
}

#[test]
fn the_details_of_a_browsed_folder_say_it_has_not_been_read() {
    let mut builtins: Vec<Variable> = Vec::new();
    let tree = config::load_str(
        r#"<y-pop><app name="Scripts" exe="C:\Scripts" browse="true"/></y-pop>"#,
        &mut builtins,
    )
    .unwrap();
    let index = Index::from_tree(&tree);
    assert_eq!(
        details(&tree, &index.entries()[0]),
        [r"C:\Scripts", FOLDER_HINT]
    );
}

#[test]
fn runs_alternate_between_plain_and_matched() {
    assert_eq!(
        runs("Outlook", &[0, 1, 2]),
        [
            Run {
                units: 0..3,
                matched: true
            },
            Run {
                units: 3..7,
                matched: false
            },
        ]
    );
    assert_eq!(
        runs("Open Utility Tool", &[0, 5, 13]),
        [
            Run {
                units: 0..1,
                matched: true
            },
            Run {
                units: 1..5,
                matched: false
            },
            Run {
                units: 5..6,
                matched: true
            },
            Run {
                units: 6..13,
                matched: false
            },
            Run {
                units: 13..14,
                matched: true
            },
            Run {
                units: 14..17,
                matched: false
            },
        ]
    );
    assert_eq!(
        runs("abc", &[]),
        [Run {
            units: 0..3,
            matched: false
        }]
    );
    assert_eq!(runs("", &[]), []);
}

#[test]
fn runs_count_utf16_units_not_characters() {
    // 😀 is one character, two units: the `x` after it starts at unit 3.
    let found = runs("a😀x", &[2]);
    assert_eq!(
        found,
        [
            Run {
                units: 0..3,
                matched: false
            },
            Run {
                units: 3..4,
                matched: true
            },
        ]
    );
}

#[test]
fn every_heading_but_the_flat_one_has_a_caption() {
    for heading_ in [
        Heading::Recent,
        Heading::Browse,
        Heading::Hotkeys,
        Heading::Prefixes,
        Heading::TopHit,
        Heading::Apps,
        Heading::StartMenu,
        Heading::MenusAndGroups,
        Heading::Folders,
        Heading::Commands,
    ] {
        assert!(!heading(heading_).is_empty());
    }
    assert_eq!(heading(Heading::All), "");
}

#[test]
fn a_line_says_what_it_is_and_what_state_it_is_in() {
    let context = LineContext::default();
    let reload = line_text(Line::Command(Command::Reload), &context);
    assert_eq!(reload.title, "Reload configuration");
    assert_eq!(reload.trailing, None);

    let start = |on| LineContext {
        startup: on,
        ..LineContext::default()
    };
    let startup = Line::Command(Command::StartWithWindows);
    assert_eq!(
        line_text(startup, &start(true)).trailing.as_deref(),
        Some("On")
    );
    assert_eq!(
        line_text(startup, &start(false)).trailing.as_deref(),
        Some("Off")
    );

    let own = LineContext {
        search_hotkey: Some("Alt+Space"),
        ..LineContext::default()
    };
    assert_eq!(
        line_text(Line::SearchHotkey, &own).trailing.as_deref(),
        Some("Alt+Space")
    );
    assert_eq!(line_text(Line::Prefix('#'), &context).title, "#  hotkeys");
}

#[test]
fn a_key_check_answers_free_reserved_or_taken_in_the_keys_own_spelling() {
    let check = |availability| LineContext {
        check: Some(("ctrl+alt+x", availability)),
        ..LineContext::default()
    };
    assert_eq!(
        line_text(Line::Check, &check(Some(Availability::Free))).title,
        "Ctrl+Alt+X is free"
    );
    assert_eq!(
        line_text(Line::Check, &check(Some(Availability::Taken))).title,
        "Ctrl+Alt+X is taken"
    );
    let reserved = LineContext {
        check: Some((
            "win+e",
            Some(Availability::Reserved("File Explorer (Windows)")),
        )),
        ..LineContext::default()
    };
    assert_eq!(
        line_text(Line::Check, &reserved).title,
        "Win+E is taken by File Explorer (Windows)"
    );
    assert!(
        line_text(Line::Check, &check(None))
            .title
            .starts_with("Checking")
    );
}
#[test]
fn the_listing_says_how_it_is_going_and_what_it_left_out() {
    let say = |scan: Progress| {
        line_text(
            Line::Scan,
            &LineContext {
                scan,
                ..LineContext::default()
            },
        )
    };
    let base = Progress {
        started: true,
        folders: 2,
        ..Progress::default()
    };
    let listing = say(Progress {
        listing: true,
        found: 12,
        skipped: 1,
        ..base
    });
    assert_eq!(listing.title, "Listing folders… 12 found");
    assert!(listing.subtitle.starts_with("1 network folder skipped"));

    assert_eq!(
        say(Progress {
            capped: true,
            ..base
        })
        .title,
        format!("Only the first {CAP} files are searched")
    );
    assert_eq!(
        say(Progress { skipped: 2, ..base }).title,
        "2 network folders skipped"
    );
    assert_eq!(
        say(Progress { folders: 0, ..base }).title,
        "No browsed folders"
    );
}

#[test]
fn how_long_ago_is_said_in_a_few_words() {
    assert_eq!(ago(0), "just now");
    assert_eq!(ago(59), "just now");
    assert_eq!(ago(60), "1 min ago");
    assert_eq!(ago(2 * 60 + 30), "2 min ago");
    assert_eq!(ago(3 * 3600), "3 h ago");
    assert_eq!(ago(30 * 3600), "yesterday");
    assert_eq!(ago(5 * 86_400 + 100), "5 days ago");
}

#[test]
fn by_name_the_second_line_says_where_it_is() {
    let tree = tree();
    let index = Index::from_tree(&tree);

    assert_eq!(
        subtitle(&tree, entry(&index, "outlook"), Field::Name),
        r"Work · C:\Office\OUTLOOK.EXE"
    );
    assert_eq!(
        subtitle(&tree, entry(&index, "remote desktop"), Field::Name),
        "Work › Servers · mstsc.exe"
    );
    assert_eq!(
        subtitle(&tree, entry(&index, "store thing"), Field::Name),
        "Work · Pub.App_x!App"
    );
    assert_eq!(
        subtitle(&tree, entry(&index, "work"), Field::Name),
        "4 items"
    );
    assert_eq!(
        subtitle(&tree, entry(&index, "servers"), Field::Name),
        "Work · 1 item"
    );
    assert_eq!(
        subtitle(&tree, entry(&index, "quit"), Field::Name),
        "Work · Command"
    );
    assert_eq!(
        subtitle(&tree, entry(&index, "regedit"), Field::Name),
        r"Only in search · Admin · C:\Windows\regedit.exe"
    );
}

#[test]
fn the_path_to_copy_is_the_program_the_folder_or_the_store_address() {
    let tree = tree();
    let index = Index::from_tree(&tree);

    assert_eq!(
        target(&tree, entry(&index, "outlook")).as_deref(),
        Some(r"C:\Office\OUTLOOK.EXE")
    );
    assert_eq!(
        target(&tree, entry(&index, "store thing")).as_deref(),
        Some(r"shell:AppsFolder\Pub.App_x!App")
    );
    assert_eq!(target(&tree, entry(&index, "work")), None, "a group");
    assert_eq!(target(&tree, entry(&index, "quit")), None, "a command");
}

#[test]
fn only_a_file_can_be_shown_in_explorer() {
    let tree = tree();
    let index = Index::from_tree(&tree);

    assert_eq!(
        file_of(&tree, entry(&index, "outlook")).as_deref(),
        Some(r"C:\Office\OUTLOOK.EXE")
    );
    assert_eq!(
        file_of(&tree, entry(&index, "remote desktop")).as_deref(),
        Some("mstsc.exe"),
        "a bare name: the caller looks it up"
    );
    assert_eq!(file_of(&tree, entry(&index, "store thing")), None);
    assert_eq!(file_of(&tree, entry(&index, "servers")), None);
}

#[test]
fn found_by_something_else_it_says_what_matched() {
    let tree = tree();
    let index = Index::from_tree(&tree);
    let outlook = entry(&index, "outlook");

    assert_eq!(
        subtitle(&tree, outlook, Field::Keywords),
        "Keywords: mail email"
    );
    assert_eq!(subtitle(&tree, outlook, Field::Exe), "Program: OUTLOOK.EXE");
    assert_eq!(subtitle(&tree, outlook, Field::Tooltip), "Mail client");
    assert_eq!(subtitle(&tree, outlook, Field::Hotkey), "Hotkey: Win+O");
    assert_eq!(
        subtitle(&tree, outlook, Field::Path),
        subtitle(&tree, outlook, Field::Name),
        "the path is part of the default line"
    );
    // Nothing to say about a field the node does not have: the default.
    let remote = entry(&index, "remote desktop");
    assert_eq!(
        subtitle(&tree, remote, Field::Keywords),
        subtitle(&tree, remote, Field::Name)
    );
}
