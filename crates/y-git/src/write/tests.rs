//! Partial staging against a real git (spike K1): line endings, a missing
//! final newline, text that is not UTF-8.

use super::*;
use crate::diff::{Kind, parse};
use crate::patch::build;
use crate::testing::{Folder, LONG, git, git_in, isolate};

/// A repository holding `x` as `before`, then changed to `after`.
fn changed(git: &Path, before: &[u8], after: &[u8], autocrlf: bool) -> Folder {
    let folder = Folder::new();
    git_in(git, &folder.0, &["init", "--quiet"]);
    let setting = if autocrlf { "true" } else { "false" };
    git_in(git, &folder.0, &["config", "core.autocrlf", setting]);
    std::fs::write(folder.0.join("x"), before).unwrap();
    // Added as it is: the helper turns autocrlf off.
    git_in(git, &folder.0, &["add", "x"]);
    git_in(git, &folder.0, &["commit", "--quiet", "-m", "first"]);
    std::fs::write(folder.0.join("x"), after).unwrap();
    folder
}

fn make(git: &Path, folder: &Folder, op: Op) {
    perform(git, &folder.0, &op, |mut command| {
        isolate(&mut command);
        run(command, LONG).map(drop)
    })
    .unwrap_or_else(|error| panic!("{op:?}: {error:?}"));
}

fn diff_of(git: &Path, folder: &Folder, args: &[&str]) -> Vec<u8> {
    let mut all = vec!["diff", "--unified=3"];
    all.extend(args);
    let mut command = command_in(git, &folder.0);
    command.args(all);
    isolate(&mut command);
    run(command, LONG).expect("a diff")
}

fn index(git: &Path, folder: &Folder) -> Vec<u8> {
    git_in(git, &folder.0, &["cat-file", "blob", ":x"])
}

/// The patch of the changed lines whose text is one of `texts`.
fn of(raw: &[u8], texts: &[&str], reverse: bool) -> Vec<u8> {
    let lines = parse(raw).lines;
    let chosen =
        |at: usize| lines[at].kind != Kind::Context && texts.contains(&lines[at].text.as_str());
    build(raw, chosen, reverse).expect("a patch")
}

#[test]
fn one_change_of_two_is_staged_unstaged_and_discarded() {
    let Some(git) = git() else { return };
    // LF, CRLF, no final newline, and a byte that is not UTF-8.
    for (before, after, staged) in [
        (&b"a\nb\nc\n"[..], &b"A\nb\nC\n"[..], &b"A\nb\nc\n"[..]),
        (b"a\r\nb\r\nc\r\n", b"A\r\nb\r\nC\r\n", b"A\r\nb\r\nc\r\n"),
        (b"a\nb\nc", b"A\nb\nc", b"A\nb\nc"),
        (b"a\n\xe9\nc\n", b"A\n\xe9\nC\n", b"A\n\xe9\nc\n"),
    ] {
        let folder = changed(&git, before, after, false);
        let raw = diff_of(&git, &folder, &[]);
        let patch = of(&raw, &["a", "A"], false);
        make(
            &git,
            &folder,
            Op::Patch {
                patch,
                cached: true,
                reverse: false,
            },
        );
        assert_eq!(index(&git, &folder), staged, "{before:?}");

        let raw = diff_of(&git, &folder, &["--cached"]);
        let patch = of(&raw, &["a", "A"], true);
        make(
            &git,
            &folder,
            Op::Patch {
                patch,
                cached: true,
                reverse: true,
            },
        );
        assert_eq!(index(&git, &folder), before, "{before:?}");

        let raw = diff_of(&git, &folder, &[]);
        let patch = of(&raw, &["a", "A"], true);
        make(
            &git,
            &folder,
            Op::Patch {
                patch,
                cached: false,
                reverse: true,
            },
        );
        let now = std::fs::read(folder.0.join("x")).unwrap();
        let undone = [&before[..1], &after[1..]].concat();
        assert_eq!(now, undone, "{before:?}");
    }
}

#[test]
fn a_line_is_staged_and_discarded_with_autocrlf() {
    let Some(git) = git() else { return };
    let folder = changed(&git, b"a\nb\nc\n", b"A\r\nb\r\nC\r\n", true);
    let raw = diff_of(&git, &folder, &[]);
    let patch = of(&raw, &["a", "A"], false);
    make(
        &git,
        &folder,
        Op::Patch {
            patch,
            cached: true,
            reverse: false,
        },
    );
    assert_eq!(index(&git, &folder), b"A\nb\nc\n");

    let raw = diff_of(&git, &folder, &["--cached"]);
    let unstage = |patch| Op::Patch {
        patch,
        cached: true,
        reverse: true,
    };
    make(&git, &folder, unstage(of(&raw, &["a", "A"], true)));
    assert_eq!(index(&git, &folder), b"a\nb\nc\n");
    let raw = diff_of(&git, &folder, &[]);
    make(
        &git,
        &folder,
        Op::Patch {
            patch: of(&raw, &["a", "A"], false),
            cached: true,
            reverse: false,
        },
    );

    let raw = diff_of(&git, &folder, &[]);
    let patch = of(&raw, &["c", "C"], true);
    make(
        &git,
        &folder,
        Op::Patch {
            patch,
            cached: false,
            reverse: true,
        },
    );
    let now = std::fs::read(folder.0.join("x")).unwrap();
    assert_eq!(now, b"A\r\nb\r\nc\r\n");
}

#[test]
fn a_commit_takes_its_message_and_amend_takes_its_place() {
    let Some(git) = git() else { return };
    let folder = changed(&git, b"a\n", b"b\n", false);
    for (key, value) in [("user.name", "test"), ("user.email", "test@localhost")] {
        git_in(&git, &folder.0, &["config", key, value]);
    }
    let commit = |message: &str, amend| Op::Commit {
        message: message.into(),
        amend,
        sign_off: false,
        skip_hooks: false,
    };
    make(&git, &folder, Op::Stage(vec!["x".into()]));
    make(&git, &folder, commit("#1 second\r\n\r\nbody\r\n", false));
    let log = |git: &Path| git_in(git, &folder.0, &["log", "--format=%B|"]);
    assert_eq!(log(&git), b"#1 second\n\nbody\n|\nfirst\n|\n");
    make(&git, &folder, commit("again", true));
    assert_eq!(log(&git), b"again\n|\nfirst\n|\n");
}

#[test]
fn whole_files_are_staged_unstaged_and_restored() {
    let Some(git) = git() else { return };
    let folder = changed(&git, b"a\n", b"b\n", false);
    let x = || vec!["x".to_string()];
    make(&git, &folder, Op::Stage(x()));
    assert_eq!(index(&git, &folder), b"b\n");
    make(&git, &folder, Op::Unstage(x()));
    assert_eq!(index(&git, &folder), b"a\n");
    make(&git, &folder, Op::Discard(x()));
    assert_eq!(std::fs::read(folder.0.join("x")).unwrap(), b"a\n");
}
