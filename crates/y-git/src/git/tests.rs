use std::ffi::OsString;
use std::time::Instant;

use super::*;
use crate::status::{Priority, Side, State};
use crate::testing::{Folder, LONG, git, git_in, isolate, repository, status_of};

#[test]
fn git_comes_from_the_full_path_folders_only() {
    let variable = OsString::from(r".;tools;C:\one;C:\two");
    let has = |wanted: &'static str| move |path: &Path| path == Path::new(wanted);
    assert_eq!(
        find_git(None, Some(&variable), has(r"C:\two\git.exe")),
        Some(PathBuf::from(r"C:\two\git.exe"))
    );
    // `.` and `tools` have it: they are relative, so not asked.
    assert_eq!(
        find_git(None, Some(&variable), |path| path.is_relative()),
        None
    );
    assert_eq!(find_git(None, None, |_| true), None);
}

#[test]
fn a_program_that_is_set_is_the_only_one_tried() {
    let variable = OsString::from(r"C:\one");
    let there = |path: &Path| path != Path::new(r"C:\gone\git.exe");
    assert_eq!(
        find_git(Some(r"D:\git\git.exe"), Some(&variable), there),
        Some(PathBuf::from(r"D:\git\git.exe"))
    );
    assert_eq!(
        find_git(Some(r"C:\gone\git.exe"), Some(&variable), there),
        None
    );
    assert_eq!(find_git(Some("git.exe"), Some(&variable), there), None);
    assert_eq!(
        find_git(Some("  "), Some(&variable), there),
        Some(PathBuf::from(r"C:\one\git.exe"))
    );
}

#[test]
fn the_status_command_never_saves_the_index_nor_leaves_the_repository() {
    let command = status_command(Path::new(r"C:\git.exe"), Path::new(r"C:\a\repo"), false);
    let args: Vec<_> = command.get_args().map(|a| a.to_string_lossy()).collect();
    assert!(args.contains(&"--no-optional-locks".into()));
    assert!(args.contains(&"safe.bareRepository=explicit".into()));
    assert!(args.contains(&"--ignored=no".into()));
    assert!(!args.iter().any(|a| a.contains("safe.directory")));
    let variables: Vec<_> = command.get_envs().collect();
    let value = |name: &str| {
        variables
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| *value)
    };
    assert_eq!(value("GIT_DIR"), Some(None), "removed");
    assert_eq!(
        value("GIT_CEILING_DIRECTORIES"),
        Some(Some(std::ffi::OsStr::new(r"C:\a")))
    );
}

#[test]
fn the_version_is_read_and_old_ones_are_below_the_minimum() {
    let version = |text| parse_version(text);
    assert_eq!(
        version(
            "git version 2.54.0.windows.1
"
        ),
        Some(Version(2, 54))
    );
    assert_eq!(version("git version 2.38.0"), Some(MINIMUM));
    assert!(version("git version 2.37.9").is_some_and(|v| v < MINIMUM));
    assert!(version("git version 3.0.0-rc1").is_some_and(|v| v > MINIMUM));
    assert_eq!(version("hg 6.0"), None);
    assert_eq!(MINIMUM.to_string(), "2.38");
}

#[test]
fn a_process_that_takes_too_long_is_ended() {
    let system = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    // About thirty seconds, to this machine only.
    let mut command = Command::new(format!(r"{system}\System32\ping.exe"));
    command.args(["-n", "30", "127.0.0.1"]);
    let started = Instant::now();
    assert_eq!(
        run(command, Duration::from_millis(300)),
        Err(Failure::TimedOut)
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_program_that_is_not_there_is_not_started() {
    let result = run(Command::new(r"C:\no\such\git.exe"), LONG);
    assert!(matches!(result, Err(Failure::NotStarted(_))), "{result:?}");
}

// The tests below run the installed git (see `testing`).

/// What git says without our protections: shows that a test of one tests
/// something.
fn unprotected_status(git: &Path, root: &Path) -> Result<Vec<u8>, Failure> {
    let mut command = Command::new(git);
    command
        .arg("-C")
        .arg(root)
        .args(["status", "--porcelain=v2"]);
    isolate(&mut command);
    run(command, LONG)
}

#[test]
fn a_real_status_gives_each_state_on_its_side() {
    use State::*;
    let Some(git) = git() else { return };
    let folder = repository(&git);
    folder.write("edited.txt", "changed\n");
    folder.write("twice.txt", "staged\n");
    git_in(&git, &folder.0, &["add", "twice.txt"]);
    folder.write("twice.txt", "and changed again\n");
    std::fs::remove_file(folder.0.join("dir/gone.txt")).expect("delete");
    git_in(&git, &folder.0, &["rm", "--quiet", "dir/removed.txt"]);
    git_in(&git, &folder.0, &["mv", "old name.txt", "né w.txt"]);
    git_in(
        &git,
        &folder.0,
        &["rm", "--quiet", "--cached", "untracked-later.txt"],
    );
    folder.write("new/deep/file.txt", "new\n");
    folder.write("trace.log", "ignored\n");

    let status = status_of(&git, &folder.0).expect("a status");
    let priority = Priority::default();
    let column = |path: &str| {
        let totals = status.row(path).unwrap_or_default();
        (
            totals.most_urgent(Side::Staged, &priority),
            totals.most_urgent(Side::NotStaged, &priority),
        )
    };
    assert!(status.branch.name.is_some() && status.branch.commit.is_some());
    assert_eq!(column("edited.txt"), (None, Some(Modified)));
    assert_eq!(column("twice.txt"), (Some(Staged), Some(Modified)));
    assert_eq!(column("dir/gone.txt"), (None, Some(Deleted)));
    assert_eq!(column("dir/removed.txt"), (Some(Deleted), None));
    assert_eq!(column("dir"), (Some(Deleted), Some(Deleted)));
    assert_eq!(column("né w.txt"), (Some(Renamed), None));
    assert_eq!(
        status
            .change("né w.txt")
            .and_then(|c| c.original.as_deref()),
        Some("old name.txt")
    );
    assert_eq!(
        column("untracked-later.txt"),
        (Some(Deleted), Some(Untracked))
    );
    assert_eq!(column("new/deep/file.txt"), (None, Some(Untracked)));
    assert_eq!(column("trace.log"), (None, Some(Ignored)));
    assert_eq!(status.row(".gitignore"), None, "unchanged");
}

#[test]
fn a_real_merge_conflict_is_a_conflict() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    let commit = |text: &str| {
        folder.write("edited.txt", text);
        git_in(&git, &folder.0, &["commit", "--quiet", "-am", "change"]);
    };
    git_in(&git, &folder.0, &["checkout", "--quiet", "-b", "other"]);
    commit("theirs\n");
    git_in(&git, &folder.0, &["checkout", "--quiet", "-"]);
    commit("ours\n");
    // The merge fails, which is the point.
    let mut merge = Command::new(&git);
    merge.arg("-C").arg(&folder.0).args([
        "-c",
        "user.name=test",
        "-c",
        "user.email=test@localhost",
        "merge",
        "other",
    ]);
    isolate(&mut merge);
    assert!(run(merge, LONG).is_err());

    let status = status_of(&git, &folder.0).expect("a status");
    let change = status.change("edited.txt").expect("listed");
    assert_eq!(
        (change.staged, change.not_staged),
        (None, Some(State::Conflict))
    );
    assert_eq!(status.totals().count(Side::NotStaged, State::Conflict), 1);
}

/// Both keep their git folder elsewhere: the protections must let them be.
#[test]
fn a_submodule_and_a_linked_worktree_are_read() {
    let Some(git) = git() else { return };
    let library = repository(&git);
    let folder = repository(&git);
    let from = library.0.to_str().expect("a UTF-8 path");
    git_in(
        &git,
        &folder.0,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            from,
            "lib",
        ],
    );
    git_in(&git, &folder.0, &["commit", "--quiet", "-m", "lib"]);
    folder.write("lib/edited.txt", "changed in the submodule\n");

    // Seen from the repository above.
    let status = status_of(&git, &folder.0).expect("with a submodule");
    let lib = status.change("lib").expect("the submodule is listed");
    assert_eq!(lib.not_staged, Some(State::Modified));
    // And from inside it, where `.git` is a file.
    let inside = status_of(&git, &folder.0.join("lib")).expect("the submodule");
    assert!(inside.change("edited.txt").is_some());

    let parent = Folder::new();
    let tree = parent.0.join("tree");
    let to = tree.to_str().expect("a UTF-8 path");
    git_in(
        &git,
        &folder.0,
        &["worktree", "add", "--quiet", "-b", "side", to],
    );
    std::fs::write(tree.join("edited.txt"), "changed in the worktree\n").expect("write");
    let linked = status_of(&git, &tree).expect("the linked worktree");
    assert_eq!(linked.branch.name.as_deref(), Some("side"));
    assert!(linked.change("edited.txt").is_some());
}

#[test]
fn reading_a_status_does_not_write_the_index() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    // The same contents written again: git would save the new file times.
    std::thread::sleep(Duration::from_millis(20));
    folder.write("edited.txt", "the contents of edited.txt\n");
    let index = folder.0.join(".git/index");
    let before = std::fs::read(&index).expect("the index");
    let status = status_of(&git, &folder.0).expect("a status");
    assert!(status.changes().is_empty(), "{:?}", status.changes());
    assert_eq!(std::fs::read(&index).expect("the index"), before);
}

#[test]
fn git_does_not_go_up_to_a_parent_repository() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    // A `.git` that is not one, inside a repository.
    let inner = folder.0.join("inner");
    std::fs::create_dir_all(inner.join(".git")).expect("an empty .git");
    let unprotected = unprotected_status(&git, &inner);
    assert!(unprotected.is_ok(), "it goes up: {unprotected:?}");
    let result = status_of(&git, &inner);
    assert!(matches!(result, Err(Failure::Refused(_))), "{result:?}");
}

#[test]
fn a_folder_that_looks_like_a_bare_repository_is_refused() {
    let Some(git) = git() else { return };
    let folder = Folder::new();
    git_in(&git, &folder.0, &["init", "--quiet", "--bare"]);
    // Even one that says it has files.
    git_in(&git, &folder.0, &["config", "core.bare", "false"]);
    git_in(&git, &folder.0, &["config", "core.worktree", "."]);
    let unprotected = unprotected_status(&git, &folder.0);
    assert!(unprotected.is_ok(), "git takes it: {unprotected:?}");
    let result = status_of(&git, &folder.0);
    assert!(matches!(result, Err(Failure::Refused(_))), "{result:?}");
}

#[test]
fn the_hunks_are_read_from_their_headers() {
    let diff = b"diff --git a/x b/x\n@@ -1 +1,2 @@ fn a\n-a\n+b\n+c\n@@ -5,3 +5,0 @@\n-d\n";
    let hunk = |removed, start, added| Hunk {
        removed,
        start,
        added,
    };
    assert_eq!(hunks(diff), [hunk(1, 1, 2), hunk(3, 5, 0)]);
}
