//! libgit2 beside git, on small repositories in the temporary folder: they
//! must say the same, and libgit2 must run nothing and write nothing. Without
//! git on the machine those tests say so and pass.

use std::path::Path;
use std::process::Command;
use std::sync::Once;

use super::*;
use crate::vcs::git::read_status as git_status;
use crate::vcs::status::Change;
use crate::vcs::testing::{Folder, LONG, git, git_in, isolate, repository, status_of};
use crate::vcs::trust::{self, Entry, TrustList, Verdict};

/// libgit2 reads no configuration of the user's or the machine's, as the git
/// of these tests. For the whole process: only these tests use libgit2.
fn isolated() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        use git2::ConfigLevel::{Global, ProgramData, System, XDG};
        for level in [ProgramData, System, XDG, Global] {
            // SAFETY: before any repository is opened by these tests, which
            // all come through here first.
            unsafe { git2::opts::set_search_path(level, "") }.expect("no search path");
        }
    });
}

fn sorted(status: &RepoStatus) -> Vec<Change> {
    let mut changes = status.changes().to_vec();
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    changes
}

/// Both engines read `folder`: the same branch and the same changes.
fn the_same(git: &Path, folder: &Path) -> Vec<Change> {
    isolated();
    // libgit2 first: git may be the one to refresh the index.
    let ours = read(folder, true).expect("libgit2 reads it");
    let theirs = status_of(git, folder).expect("git reads it");
    assert_eq!(sorted(&ours), sorted(&theirs), "the changes");
    assert_eq!(ours.branch, theirs.branch, "the branch");
    sorted(&ours)
}

/// Runs git, whether it succeeds or not (a merge with a conflict does not).
fn try_git(git: &Path, folder: &Path, args: &[&str]) {
    let mut command = Command::new(git);
    command.arg("-C").arg(folder).args([
        "-c",
        "user.name=test",
        "-c",
        "user.email=test@localhost",
        "-c",
        "core.autocrlf=false",
    ]);
    command.args(args);
    isolate(&mut command);
    let _ = command.output();
}

fn commit_all(git: &Path, folder: &Folder, message: &str) {
    git_in(git, &folder.0, &["add", "-A"]);
    git_in(git, &folder.0, &["commit", "--quiet", "-m", message]);
}

#[test]
fn every_kind_of_change_is_said_as_git_says_it() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    folder.append("edited.txt", "more\n");
    folder.append("twice.txt", "one\n");
    git_in(&git, &folder.0, &["add", "twice.txt"]);
    folder.append("twice.txt", "two\n");
    std::fs::remove_file(folder.0.join("dir/gone.txt")).expect("removed");
    git_in(&git, &folder.0, &["rm", "--quiet", "dir/removed.txt"]);
    git_in(&git, &folder.0, &["mv", "old name.txt", "new name é.txt"]);
    git_in(
        &git,
        &folder.0,
        &["rm", "--quiet", "--cached", "untracked-later.txt"],
    );
    folder.write("added.txt", "new and staged\n");
    git_in(&git, &folder.0, &["add", "added.txt"]);
    folder.write("loose/a.txt", "a\n");
    folder.write("loose/deeper/b.txt", "b\n");
    folder.write("naïve file.txt", "x\n");
    folder.write("noise.log", "ignored\n");
    let changes = the_same(&git, &folder.0);
    assert!(changes.len() >= 9, "{changes:#?}");
}

#[test]
fn a_clean_repository_a_new_one_and_a_detached_head() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    assert!(the_same(&git, &folder.0).is_empty());
    git_in(&git, &folder.0, &["checkout", "--quiet", "--detach"]);
    the_same(&git, &folder.0);

    let new = Folder::new();
    git_in(&git, &new.0, &["init", "--quiet"]);
    the_same(&git, &new.0);
    new.write("first.txt", "x\n");
    git_in(&git, &new.0, &["add", "first.txt"]);
    the_same(&git, &new.0);
}

#[test]
fn ahead_and_behind_the_upstream() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    git_in(&git, &folder.0, &["branch", "base"]);
    git_in(&git, &folder.0, &["checkout", "--quiet", "-b", "work"]);
    folder.write("one.txt", "1\n");
    commit_all(&git, &folder, "one");
    folder.write("two.txt", "2\n");
    commit_all(&git, &folder, "two");
    git_in(&git, &folder.0, &["checkout", "--quiet", "base"]);
    folder.write("other.txt", "3\n");
    commit_all(&git, &folder, "other");
    git_in(&git, &folder.0, &["checkout", "--quiet", "work"]);
    git_in(&git, &folder.0, &["branch", "--quiet", "-u", "base"]);
    the_same(&git, &folder.0);
    let ours = read(&folder.0, false).expect("read");
    assert_eq!((ours.branch.ahead, ours.branch.behind), (2, 1));
}

#[test]
fn a_conflict_and_a_linked_worktree() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    git_in(&git, &folder.0, &["checkout", "--quiet", "-b", "theirs"]);
    folder.write("edited.txt", "theirs\n");
    commit_all(&git, &folder, "theirs");
    git_in(&git, &folder.0, &["checkout", "--quiet", "-"]);
    folder.write("edited.txt", "ours\n");
    commit_all(&git, &folder, "ours");

    let other = Folder::new();
    let tree = other.0.join("tree");
    let tree_text = tree.to_str().expect("UTF-8");
    git_in(
        &git,
        &folder.0,
        &["worktree", "add", "--quiet", "--detach", tree_text],
    );
    std::fs::write(tree.join("in-the-tree.txt"), "x\n").expect("written");
    the_same(&git, &tree);

    try_git(&git, &folder.0, &["merge", "--quiet", "theirs"]);
    let changes = the_same(&git, &folder.0);
    assert!(
        changes
            .iter()
            .any(|change| change.not_staged == Some(State::Conflict)),
        "{changes:#?}"
    );
}

/// What a repository's configuration can name, git runs on a status (shown
/// first, so that the test means something); libgit2 does not.
#[test]
fn libgit2_runs_nothing_the_configuration_names() {
    let Some(git) = git() else { return };
    isolated();
    let folder = repository(&git);
    folder.write(".git/info/attributes", "edited.txt filter=mark\n");
    git_in(
        &git,
        &folder.0,
        &["config", "filter.mark.clean", "echo x>ran-filter; cat"],
    );
    git_in(
        &git,
        &folder.0,
        &["config", "core.fsmonitor", "echo x>ran-monitor"],
    );
    let ran = || ["ran-filter", "ran-monitor"].map(|name| folder.0.join(name).exists());
    // Written again, the same: its content has to be compared.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    folder.write("edited.txt", "the contents of edited.txt\n");
    read(&folder.0, false).expect("libgit2 reads it");
    assert_eq!(ran(), [false, false], "libgit2 ran a program");
    let _ = status_of(&git, &folder.0);
    assert_eq!(ran(), [true, true], "git runs both: the test is a real one");
}

/// So what an external filter does (Git LFS's, say) libgit2 does not know.
#[test]
fn a_file_kept_through_an_external_filter_looks_modified_to_libgit2() {
    let Some(git) = git() else { return };
    isolated();
    let folder = repository(&git);
    folder.write(".git/info/attributes", "*.up filter=upper\n");
    git_in(
        &git,
        &folder.0,
        &["config", "filter.upper.clean", "tr a-z A-Z"],
    );
    folder.write("word.up", "abc\n");
    commit_all(&git, &folder, "kept in capitals");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    folder.write("word.up", "abc\n");
    let ours = read(&folder.0, false).expect("read");
    assert_eq!(
        ours.change("word.up").and_then(|change| change.not_staged),
        Some(State::Modified)
    );
    let theirs = status_of(&git, &folder.0).expect("git reads it");
    assert!(theirs.change("word.up").is_none(), "clean for git");
}

#[test]
fn the_index_is_never_written() {
    let Some(git) = git() else { return };
    isolated();
    let folder = repository(&git);
    // Times that no longer match the index's: what a refresh would save.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    folder.write("edited.txt", "the contents of edited.txt\n");
    let index = folder.0.join(".git/index");
    let state = || {
        let written = std::fs::metadata(&index).and_then(|m| m.modified());
        (
            std::fs::read(&index).expect("read"),
            written.expect("a time"),
        )
    };
    let before = state();
    read(&folder.0, true).expect("read");
    assert!(state() == before, "the index was written");
}

#[test]
fn only_the_repository_at_the_folder_is_read() {
    let Some(git) = git() else { return };
    isolated();
    let folder = repository(&git);
    // No `.git`, then one that is not valid: the parent's is not taken.
    folder.write("plain/file.txt", "x\n");
    assert!(read(&folder.0.join("plain"), false).is_err());
    std::fs::create_dir_all(folder.0.join("broken/.git")).expect("made");
    assert!(read(&folder.0.join("broken"), false).is_err());
    // A folder laid out as a bare repository, with a `.git` that is nothing.
    let bare = Folder::new();
    git_in(&git, &bare.0, &["init", "--quiet", "--bare"]);
    std::fs::create_dir_all(bare.0.join(".git")).expect("made");
    assert!(read(&bare.0, false).is_err());
}

#[test]
fn an_approved_repository_is_read_and_a_changed_or_busy_one_is_not() {
    let Some(git) = git() else { return };
    isolated();
    let folder = repository(&git);
    folder.write("new.txt", "x\n");
    let root = folder.0.to_str().expect("UTF-8").to_string();
    // The temporary folder may be a link: its real path is trusted too.
    let real = std::fs::canonicalize(&folder.0).expect("there");
    let real = real.to_str().expect("UTF-8").trim_start_matches(r"\\?\");
    let list = TrustList(
        [root.as_str(), real]
            .map(|path| Entry {
                path: path.to_string(),
                trust: Some(true),
                ..Entry::default()
            })
            .to_vec(),
    );
    let Verdict::Approved(approved) = trust::check(&list, &root) else {
        panic!("a clean repository, trusted");
    };
    let status = read_status(&approved, false, LONG).expect("read");
    assert!(status.change("new.txt").is_some());
    let by_git = git_status(&git, &approved, false, LONG).expect("git too");
    assert_eq!(sorted(&status), sorted(&by_git));

    let turn = Turn::claim(approved.root()).expect("free");
    assert_eq!(
        read_status(&approved, false, LONG),
        Err(Failure::StillRunning)
    );
    drop(turn);
    assert!(read_status(&approved, false, LONG).is_ok());

    folder.append(".git/config", "[core]\n\tfsmonitor = x.sh\n");
    assert_eq!(read_status(&approved, false, LONG), Err(Failure::Changed));
}

#[test]
fn one_run_has_a_repository_s_turn_at_a_time() {
    let first = Turn::claim(Path::new(r"C:\turn\a")).expect("free");
    assert!(Turn::claim(Path::new(r"c:\TURN\A")).is_none());
    let other = Turn::claim(Path::new(r"C:\turn\b")).expect("another repository");
    drop(first);
    assert!(Turn::claim(Path::new(r"C:\turn\a")).is_some());
    drop(other);
}
