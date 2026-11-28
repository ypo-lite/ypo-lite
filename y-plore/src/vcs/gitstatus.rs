//! `git status` as the git column will need it (spikes S6 and S7): one
//! `git status --porcelain=v2 --branch -z` per repository, run as a child
//! process, timed, and its output reduced to a [`Summary`].
//!
//! Every command here is **read-only**: `--no-optional-locks` stops `git
//! status` from refreshing (writing) the index behind the user's back.

use std::os::windows::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A finished child process.
pub struct Run {
    pub elapsed: Duration,
    pub stdout: Vec<u8>,
    pub success: bool,
    /// The first line of stderr, or why the process could not start.
    pub error: Option<String>,
}

/// Runs `command` to the end without a console window, timing it.
pub fn run(mut command: Command) -> Run {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    let started = Instant::now();
    match command.output() {
        Ok(output) => {
            let error = String::from_utf8_lossy(&output.stderr)
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_string);
            Run {
                elapsed: started.elapsed(),
                stdout: output.stdout,
                success: output.status.success(),
                error,
            }
        }
        Err(error) => Run {
            elapsed: started.elapsed(),
            stdout: Vec::new(),
            success: false,
            error: Some(error.to_string()),
        },
    }
}

fn status_args(command: &mut Command, untracked: bool, trust: bool) {
    if trust {
        // The user asked for it: Windows git refuses repositories owned by
        // another user (a distribution's files, over `\\wsl.localhost`).
        command.args(["-c", "safe.directory=*"]);
    }
    command.args([
        "--no-optional-locks",
        "status",
        "--porcelain=v2",
        "--branch",
        "-z",
    ]);
    if !untracked {
        command.arg("-uno");
    }
}

/// `git.exe` on a folder (a local path or a `\\wsl.localhost` one).
pub fn git_status(repo: &str, untracked: bool, trust: bool) -> Command {
    let mut command = Command::new("git.exe");
    command.arg("-C").arg(repo);
    status_args(&mut command, untracked, trust);
    command
}

/// `git` run inside a WSL distribution, in the Linux folder `linux_path`.
pub fn wsl_git_status(distribution: &str, linux_path: &str, untracked: bool) -> Command {
    let mut command = Command::new("wsl.exe");
    command.args(["-d", distribution, "--cd", linux_path, "--", "git"]);
    status_args(&mut command, untracked, false);
    command
}

#[cfg(feature = "libgit2")]
/// One `status` by libgit2 (`git2`), in-process: the alternative to running
/// `git.exe`, compared in spikes S6 and S7.
pub struct Git2Run {
    /// `Repository::open`: reading the config, finding the index and HEAD.
    pub open: Duration,
    /// `statuses()` alone, on an already open repository.
    pub status: Duration,
    pub summary: Summary,
}

#[cfg(feature = "libgit2")]
fn git2_options(untracked: bool) -> git2::StatusOptions {
    let mut options = git2::StatusOptions::new();
    // What `git status` does by default: untracked folders shown as one entry,
    // renames detected, ignored files left out.
    options
        .include_untracked(untracked)
        .recurse_untracked_dirs(false)
        .include_ignored(false)
        .renames_head_to_index(true)
        .renames_index_to_workdir(true);
    options
}

#[cfg(feature = "libgit2")]
/// Opens `repo` (a repository root) and runs one status on it. `trust`
/// switches libgit2's owner check off for the process (the same check as git's
/// `safe.directory`, which refuses a distribution's files).
pub fn git2_status(repo: &str, untracked: bool, trust: bool) -> Result<Git2Run, String> {
    let (open, repository) = git2_open(repo, trust)?;
    let mut run = git2_status_on(&repository, untracked)?;
    run.open = open;
    Ok(run)
}

#[cfg(feature = "libgit2")]
/// [`git2_status`] when the handle is kept: returns the repository and the
/// time `open` took, for reuse with [`git2_status_on`].
pub fn git2_open(repo: &str, trust: bool) -> Result<(Duration, git2::Repository), String> {
    if trust {
        // SAFETY: a process-wide libgit2 option, set before any repository is used.
        let _ = unsafe { git2::opts::set_verify_owner_validation(false) };
    }
    let started = Instant::now();
    let opened = git2::Repository::open(repo).map_err(|e| e.message().to_string())?;
    Ok((started.elapsed(), opened))
}

#[cfg(feature = "libgit2")]
pub fn git2_status_on(repository: &git2::Repository, untracked: bool) -> Result<Git2Run, String> {
    let started = Instant::now();
    let statuses = repository
        .statuses(Some(&mut git2_options(untracked)))
        .map_err(|e| e.message().to_string())?;
    let status = started.elapsed();
    let mut summary = Summary {
        head: repository
            .head()
            .ok()
            .and_then(|head| head.shorthand().ok().map(str::to_string))
            .unwrap_or_default(),
        ..Summary::default()
    };
    let changed = git2::Status::INDEX_NEW
        | git2::Status::INDEX_MODIFIED
        | git2::Status::INDEX_DELETED
        | git2::Status::INDEX_RENAMED
        | git2::Status::INDEX_TYPECHANGE
        | git2::Status::WT_MODIFIED
        | git2::Status::WT_DELETED
        | git2::Status::WT_TYPECHANGE
        | git2::Status::WT_RENAMED;
    for entry in statuses.iter() {
        let flags = entry.status();
        if flags.contains(git2::Status::CONFLICTED) {
            summary.unmerged += 1;
        } else if flags.intersects(changed) {
            summary.changed += 1;
        } else if flags.contains(git2::Status::WT_NEW) {
            summary.untracked += 1;
        }
    }
    Ok(Git2Run {
        open: Duration::ZERO,
        status,
        summary,
    })
}

/// What the status bar and the git column need from one `status`.
#[derive(Default, Debug, PartialEq)]
pub struct Summary {
    pub head: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Changed tracked paths, renames and copies included.
    pub changed: usize,
    pub unmerged: usize,
    pub untracked: usize,
    pub ignored: usize,
}

/// Reduces the output of `git status --porcelain=v2 --branch -z`. Records are
/// NUL-separated; a rename or copy (`2 …`) is followed by one more record,
/// its original path.
pub fn parse_porcelain_v2(output: &[u8]) -> Summary {
    let mut summary = Summary::default();
    let mut records = output.split(|&b| b == 0).filter(|r| !r.is_empty());
    while let Some(record) = records.next() {
        let text = String::from_utf8_lossy(record);
        if let Some(header) = text.strip_prefix("# ") {
            if let Some(head) = header.strip_prefix("branch.head ") {
                summary.head = head.to_string();
            } else if let Some(upstream) = header.strip_prefix("branch.upstream ") {
                summary.upstream = Some(upstream.to_string());
            } else if let Some(counts) = header.strip_prefix("branch.ab ") {
                let mut parts = counts.split_whitespace();
                summary.ahead = parts
                    .next()
                    .and_then(|a| a.trim_start_matches('+').parse().ok())
                    .unwrap_or(0);
                summary.behind = parts
                    .next()
                    .and_then(|b| b.trim_start_matches('-').parse().ok())
                    .unwrap_or(0);
            }
            continue;
        }
        match text.as_bytes().first() {
            Some(b'1') => summary.changed += 1,
            Some(b'2') => {
                summary.changed += 1;
                records.next(); // the original path
            }
            Some(b'u') => summary.unmerged += 1,
            Some(b'?') => summary.untracked += 1,
            Some(b'!') => summary.ignored += 1,
            _ => {}
        }
    }
    summary
}

/// The repository root above `start`: the first folder holding `.git` (a
/// folder, or a file for worktrees and submodules). One `stat` per level.
pub fn find_root(start: &std::path::Path) -> Option<std::path::PathBuf> {
    start
        .ancestors()
        .find(|folder| folder.join(".git").exists())
        .map(std::path::Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_is_reduced_to_its_counts() {
        let output = b"# branch.oid abc\0# branch.head main\0# branch.upstream origin/main\0\
# branch.ab +2 -1\0\
1 .M N... 100644 100644 100644 a b src/lib.rs\0\
2 R. N... 100644 100644 100644 a b R100 new.rs\0old.rs\0\
u UU N... 1 2 3 4 a b c conflict.rs\0\
? new-file.txt\0? other.txt\0! target/\0";
        assert_eq!(
            parse_porcelain_v2(output),
            Summary {
                head: "main".into(),
                upstream: Some("origin/main".into()),
                ahead: 2,
                behind: 1,
                changed: 2,
                unmerged: 1,
                untracked: 2,
                ignored: 1,
            }
        );
    }

    #[test]
    fn a_clean_repository_without_upstream_has_nothing() {
        let summary = parse_porcelain_v2(b"# branch.oid abc\0# branch.head main\0");
        assert_eq!(summary.head, "main");
        assert_eq!(summary.upstream, None);
        assert_eq!(summary.changed + summary.untracked, 0);
    }
}
