//! What a commit box shows before there is a commit: who would sign it, the
//! template, and the last messages. Read from an [`Approved`] repository; none
//! of it runs a program the repository names.

use std::io::Read;
use std::path::Path;
use std::time::Duration;

use y_core::icon::guard;

use super::git::{command_in, run};
use super::trust::Approved;

/// The messages kept to be taken again.
const RECENT: &str = "15";
/// The most read of a template.
const TEMPLATE: u64 = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CommitInfo {
    /// `Name <address>`; empty if git has none to give.
    pub author: String,
    /// `commit.template` without its comments.
    pub template: String,
    /// Whole messages, the last commit's first.
    pub recent: Vec<String>,
}

/// **On a worker thread.** What cannot be read is left empty.
pub fn read(git: &Path, repository: &Approved, timeout: Duration) -> CommitInfo {
    let ask = |args: &[&str]| {
        let mut command = command_in(git, repository.root());
        command.args(args);
        run(command, timeout)
            .map(|output| String::from_utf8_lossy(&output).into_owned())
            .unwrap_or_default()
    };
    let author = ask(&["var", "GIT_AUTHOR_IDENT"]);
    let template = ask(&["config", "--type=path", "--get", "commit.template"]);
    let messages = ask(&[
        "log",
        "-n",
        RECENT,
        "--no-show-signature",
        "--format=%B%x00",
    ]);
    CommitInfo {
        author: identity(&author),
        template: read_template(repository.root(), template.trim()),
        recent: messages
            .split('\0')
            .map(|message| message.trim().to_string())
            .filter(|message| !message.is_empty())
            .collect(),
    }
}

/// `git var` gives the time too.
fn identity(ident: &str) -> String {
    ident
        .rfind('>')
        .map_or("", |end| &ident[..=end])
        .to_string()
}

fn read_template(root: &Path, named: &str) -> String {
    if named.is_empty() {
        return String::new();
    }
    let path = root.join(named);
    if path.to_str().is_none_or(guard::is_remote) {
        return String::new();
    }
    let mut text = String::new();
    let Ok(file) = std::fs::File::open(path) else {
        return text;
    };
    if file.take(TEMPLATE).read_to_string(&mut text).is_err() {
        return String::new();
    }
    without_comments(&text)
}

fn without_comments(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    lines.join("\n").trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_and_the_comments_are_left_out() {
        assert_eq!(identity("A B <a@b> 17 +0100\n"), "A B <a@b>");
        assert_eq!(identity(""), "");
        assert_eq!(without_comments("fix: \n\n# why\r\n"), "fix:");
    }
}
