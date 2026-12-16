//! What changes a repository: the index, and with a discard the files. Only an
//! [`Approved`] repository, checked with
//! [`check_write`](crate::trust::check_write). git does it all; a lock another
//! git holds is git's to report, and never removed.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use super::git::{Failure, command_in, run};
use super::trust::Approved;

/// A write ended part way would leave git's lock behind: it is waited for.
pub const TIME: Duration = Duration::from_secs(600);
/// Paths given to one run: the command line has a limit.
const AT_ONCE: usize = 100;

/// Paths are from the repository's root, with `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    Stage(Vec<String>),
    /// A rename: both its names.
    Unstage(Vec<String>),
    /// The working tree takes the index's version: **what was changed is
    /// lost**.
    Discard(Vec<String>),
    /// The index, committed. With `amend` it takes the last commit's place.
    Commit {
        message: String,
        amend: bool,
        sign_off: bool,
        skip_hooks: bool,
    },
    /// Part of a file ([`crate::patch::build`]): `cached`, the index only.
    Patch {
        patch: Vec<u8>,
        cached: bool,
        reverse: bool,
    },
}

/// The runs that make `op`. A patch or a message is read from `file`.
fn commands(git: &Path, root: &Path, op: &Op, file: &Path) -> Vec<Command> {
    let (args, paths): (&[&str], &[String]) = match op {
        Op::Stage(paths) => (&["add", "-A"], paths),
        Op::Unstage(paths) => (&["reset", "--quiet"], paths),
        Op::Discard(paths) => (&["restore", "--worktree"], paths),
        Op::Commit {
            amend,
            sign_off,
            skip_hooks,
            ..
        } => {
            let mut command = command_in(git, root);
            command.args(["commit", "--quiet"]).arg("--file").arg(file);
            let options = [
                (amend, "--amend"),
                (sign_off, "--signoff"),
                (skip_hooks, "--no-verify"),
            ];
            command.args(options.iter().filter(|(on, _)| **on).map(|(_, name)| name));
            return vec![command];
        }
        Op::Patch {
            cached, reverse, ..
        } => {
            let mut command = command_in(git, root);
            command.args(["apply", "--whitespace=nowarn"]);
            if *cached {
                command.arg("--cached");
            }
            if *reverse {
                command.arg("--reverse");
            }
            command.arg(file);
            return vec![command];
        }
    };
    paths
        .chunks(AT_ONCE)
        .map(|some| {
            let mut command = command_in(git, root);
            command
                .arg("--literal-pathspecs")
                .args(args)
                .arg("--")
                .args(some);
            command
        })
        .collect()
}

/// A file for a patch or a message, in the temporary folder.
fn input_file() -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("y-git-{}-{count}.tmp", std::process::id()))
}

/// Makes `op` with `run_one`, which runs a command.
fn perform(
    git: &Path,
    root: &Path,
    op: &Op,
    mut run_one: impl FnMut(Command) -> Result<(), Failure>,
) -> Result<(), Failure> {
    let file = input_file();
    let input = match op {
        Op::Patch { patch, .. } => Some(patch.as_slice()),
        Op::Commit { message, .. } => Some(message.as_bytes()),
        _ => None,
    };
    if let Some(input) = input {
        std::fs::write(&file, input).map_err(|e| Failure::NotStarted(e.to_string()))?;
    }
    let done = commands(git, root, op, &file)
        .into_iter()
        .try_for_each(&mut run_one);
    let _ = std::fs::remove_file(&file);
    done
}

/// Makes `op`. **On a worker thread.**
pub fn apply(git: &Path, repository: &Approved, op: &Op) -> Result<(), Failure> {
    if !repository.is_current() {
        return Err(Failure::Changed);
    }
    perform(git, repository.root(), op, |command| {
        run(command, TIME).map(drop)
    })
}

#[cfg(test)]
mod tests;
