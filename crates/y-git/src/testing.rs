//! What the tests of this crate share, and `y-plore`'s: small repositories made by the installed
//! git in the temporary folder, without the user's own configuration. Without
//! git on the machine those tests say so and pass.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use super::git::{Failure, find_installed_git, run, status_command};
use super::status::RepoStatus;

pub const LONG: Duration = Duration::from_secs(60);

/// A folder of the temporary folder, removed when dropped.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let path = std::env::temp_dir().join(format!(
            "y-git-test-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("a temporary folder");
        Self(path)
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("its folder");
        }
        std::fs::write(path, text).expect("a test file");
    }

    /// Adds `text` at the end of the file `name`.
    pub fn append(&self, name: &str, text: &str) {
        let before = std::fs::read_to_string(self.0.join(name)).unwrap_or_default();
        self.write(name, &(before + text));
    }
}

impl Default for Folder {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn isolate(command: &mut Command) {
    command
        .env("GIT_CONFIG_GLOBAL", "NUL")
        .env("GIT_CONFIG_NOSYSTEM", "1");
}

pub fn git() -> Option<PathBuf> {
    let git = find_installed_git(None);
    if git.is_none() {
        eprintln!("git.exe is not installed: nothing checked");
    }
    git
}

/// Runs git in `folder` and gives what it wrote.
pub fn git_in(git: &Path, folder: &Path, args: &[&str]) -> Vec<u8> {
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
    run(command, LONG).unwrap_or_else(|error| panic!("git {args:?}: {error:?}"))
}

/// The status as the app reads it, ignored files included.
pub fn status_of(git: &Path, root: &Path) -> Result<RepoStatus, Failure> {
    let mut command = status_command(git, root, true);
    isolate(&mut command);
    run(command, LONG).map(|output| RepoStatus::parse(&output))
}

/// A repository with one commit of a few files.
pub fn repository(git: &Path) -> Folder {
    let folder = Folder::new();
    git_in(git, &folder.0, &["init", "--quiet"]);
    for name in [
        "edited.txt",
        "twice.txt",
        "dir/gone.txt",
        "dir/removed.txt",
        "old name.txt",
        "untracked-later.txt",
    ] {
        folder.write(name, &format!("the contents of {name}\n"));
    }
    folder.write(".gitignore", "*.log\n");
    git_in(git, &folder.0, &["add", "-A"]);
    git_in(git, &folder.0, &["commit", "--quiet", "-m", "first"]);
    folder
}
