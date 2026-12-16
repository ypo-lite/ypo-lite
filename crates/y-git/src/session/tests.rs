use super::*;
use crate::testing::{Folder, git, git_in, repository};
use crate::trust::Entry;

fn status(output: &str) -> RepoStatus {
    RepoStatus::parse(output.replace('\n', "\0").as_bytes())
}

#[test]
fn the_summary_says_the_branch_and_what_changed() {
    let clean = status("# branch.oid abcdef0123\n# branch.head main\n");
    assert_eq!(summary(&clean), "main · clean");
    let busy = status(
        "# branch.oid abcdef0123\n# branch.head (detached)\n# branch.ab +1 -2\n\
             1 M. N... 1 1 1 a b s\n1 MM N... 1 1 1 a b both\n1 .D N... 1 1 1 a b gone\n\
             ? new\n",
    );
    assert_eq!(
        summary(&busy),
        "abcdef0 (detached) ↑1 ↓2 · 2 staged · 1 deleted · 1 modified · 1 untracked"
    );
    assert_eq!(
        summary(&status(
            "# branch.oid (initial)\n# branch.head (detached)\n"
        )),
        "(no commit) · clean"
    );
}

#[test]
fn ctrl_g_asks_shows_or_hides_as_things_are() {
    let root = || r"C:\r".to_string();
    assert_eq!(toggle(false, &Seen::Hidden { root: root() }), Toggle::Off);
    assert_eq!(toggle(true, &Seen::Outside), Toggle::NoRepository);
    assert_eq!(
        toggle(true, &Seen::Untrusted { root: root() }),
        Toggle::Ask(root())
    );
    assert_eq!(
        toggle(true, &Seen::Blocked { root: root() }),
        Toggle::Ask(root())
    );
    assert_eq!(
        toggle(true, &Seen::Hidden { root: root() }),
        Toggle::Show(root())
    );
    assert_eq!(
        toggle(true, &Seen::Reading { root: root() }),
        Toggle::Hide(root())
    );
}

#[test]
fn what_is_seen_covers_the_root_and_what_is_under_it() {
    let seen = Seen::Hidden {
        root: r"C:\Dev\App".into(),
    };
    assert!(seen.covers(r"c:\dev\app\") && seen.covers(r"C:\Dev\App\src"));
    assert!(!seen.covers(r"C:\Dev\Apple") && !seen.covers(r"C:\Dev"));
    assert!(!Seen::Outside.covers(r"C:\"));
}

#[test]
fn a_choice_wins_over_the_settings_until_taken_back() {
    let list = TrustList(vec![Entry {
        path: r"C:\r".into(),
        show: Some(true),
        ..Entry::default()
    }]);
    let mut choices = Choices::default();
    assert!(choices.is_shown(&list, r"C:\r"));
    choices.set(r"C:\R\", Some(false));
    assert!(!choices.is_shown(&list, r"C:\r"));
    choices.set(r"C:\r", None);
    assert!(choices.is_shown(&list, r"C:\r"));
}

#[test]
fn libgit2_reads_when_asked_for_or_when_git_is_not_found() {
    use EngineChoice::{Auto, Git, Libgit2};
    for (choice, program, found, taken) in [
        (Auto, "", true, false),
        (Auto, "", false, true),
        // A wrong `program` is said, not worked around.
        (Auto, r"C:\no\git.exe", false, false),
        (Git, "", false, false),
        (Libgit2, "", true, true),
    ] {
        assert_eq!(
            takes_libgit2(choice, program, found),
            taken,
            "{choice:?} {program} {found}"
        );
    }
}

#[cfg(not(feature = "libgit2"))]
#[test]
fn a_build_without_libgit2_says_so_when_it_is_asked_for() {
    let said = engine(EngineChoice::Libgit2, "").err();
    assert!(
        said.as_ref().is_some_and(|s| s.contains("not built into")),
        "{said:?}"
    );
}

#[cfg(feature = "libgit2")]
#[test]
fn a_look_can_be_made_by_libgit2_and_says_so() {
    let Some(git_path) = git() else { return };
    let folder = repository(&git_path);
    folder.write("new.txt", "x\n");
    let root = folder.0.to_str().expect("UTF-8").to_string();
    let real = std::fs::canonicalize(&folder.0).expect("it is there");
    let real = real.to_str().expect("UTF-8").trim_start_matches(r"\\?\");
    let list = TrustList(
        [root.as_str(), real]
            .map(|path| Entry {
                path: path.to_string(),
                trust: Some(true),
                show: Some(true),
                ..Entry::default()
            })
            .to_vec(),
    );
    let mut request = Request {
        folder: root,
        list,
        choices: Choices::default(),
        program: String::new(),
        engine: EngineChoice::Libgit2,
        ignored: false,
        timeout: TIMEOUT,
    };
    let seen = look(&request, |_| ()).seen;
    let Seen::Ready { status, .. } = &seen else {
        panic!("{seen:?}");
    };
    assert!(status.fallback && status.row("new.txt").is_some());
    assert!(
        seen.status_text()
            .is_some_and(|t| t.ends_with("read by libgit2"))
    );
    // The same trust: nothing is read without it.
    request.list = TrustList::default();
    let seen = look(&request, |_| panic!("nothing runs")).seen;
    assert!(matches!(seen, Seen::Untrusted { .. }));
}

#[cfg(feature = "libgit2")]
#[test]
fn libgit2_s_failures_say_so_and_keep_its_words() {
    let of = |failure| describe_libgit2(&failure, Duration::from_secs(7));
    assert_eq!(of(Failure::TimedOut), "libgit2 took more than 7 s");
    assert_eq!(
        of(Failure::Refused("a git thing failed".into())),
        "libgit2: a git thing failed"
    );
    assert_eq!(
        of(Failure::StillRunning),
        "libgit2: the last read is still running"
    );
}

#[test]
fn one_look_runs_and_one_waits() {
    let mut turns = Turns::default();
    assert!(turns.want());
    assert!(!turns.want() && !turns.want());
    assert!(turns.ended(), "the wait starts");
    assert!(!turns.ended());
    assert!(turns.want());
}

#[test]
fn a_look_goes_as_far_as_trust_and_the_choice_allow() {
    let Some(git_path) = git() else { return };
    let folder = repository(&git_path);
    folder.write("dir/new.txt", "x\n");
    let root = folder.0.to_str().expect("UTF-8").to_string();
    let mut request = Request {
        folder: folder.0.join("dir").to_str().expect("UTF-8").to_string(),
        list: TrustList::default(),
        choices: Choices::default(),
        program: String::new(),
        engine: EngineChoice::Auto,
        ignored: false,
        timeout: TIMEOUT,
    };
    let looked = look(&request, |_| panic!("nothing runs"));
    assert!(matches!(&looked.seen, Seen::Untrusted { root: r } if *r == root));
    assert!(looked.checked.is_none(), "not even analysed");

    // The whole temporary folder, by its real path too.
    let real = std::fs::canonicalize(&folder.0).expect("it is there");
    let real = real.to_str().expect("UTF-8").trim_start_matches(r"\\?\");
    for path in [root.as_str(), real] {
        request.list.0.push(Entry {
            path: path.to_string(),
            trust: Some(true),
            ..Entry::default()
        });
    }
    let looked = look(&request, |_| panic!("not shown: nothing runs"));
    assert!(matches!(looked.seen, Seen::Hidden { .. }));

    request.choices.set(&root, Some(true));
    let mut told = false;
    let looked = look(&request, |r| told = r == root);
    let Seen::Ready { status, .. } = &looked.seen else {
        panic!("{:?}", looked.seen);
    };
    assert!(told && status.row("dir/new.txt").is_some());

    git_in(&git_path, &folder.0, &["config", "core.fsmonitor", "x.sh"]);
    let looked = look(&request, |_| panic!("blocked: nothing runs"));
    assert!(matches!(looked.seen, Seen::Blocked { .. }));

    request.program = r"C:\no\git.exe".into();
    git_in(
        &git_path,
        &folder.0,
        &["config", "--unset", "core.fsmonitor"],
    );
    let looked = look(&request, |_| panic!("no git"));
    assert!(
        matches!(&looked.seen, Seen::Failed { message, .. } if message.contains("not there")),
        "{:?}",
        looked.seen
    );
}

#[test]
fn outside_a_repository_there_is_nothing() {
    let folder = Folder::new();
    // The temporary folder itself is in no repository.
    let request = Request {
        folder: folder.0.to_str().expect("UTF-8").to_string(),
        list: TrustList::default(),
        choices: Choices::default(),
        program: String::new(),
        engine: EngineChoice::Auto,
        ignored: false,
        timeout: TIMEOUT,
    };
    assert!(look(&request, |_| ()).seen.status_text().is_none());
}

#[test]
fn the_files_of_a_folder_of_the_repository_are_told_from_it() {
    let files: Vec<String> = ["apps/a.rs", "apps/x/b.rs", "appsmore/c.rs", "d.rs"]
        .map(String::from)
        .to_vec();
    assert_eq!(under(files.clone(), "Apps"), ["a.rs", "x/b.rs"]);
    assert_eq!(under(files.clone(), ""), files);
}
