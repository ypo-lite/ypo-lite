//! Where git may run (`docs/design/git.md`, G7 and G19). **Nowhere, by
//! default.** A repository is read once it is trusted **and** everything its
//! configuration asks for that blocks has been accepted.
//!
//! [`Approved`] is the proof: only this module makes one, and
//! [`read_status`](super::git::read_status) takes nothing else.

use std::path::{Path, PathBuf};

use super::analysis::{self, Finding, Report};

/// A finding the user accepted, for one repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowed {
    /// Where it is said, as [`Finding::file`] names it: the same setting in
    /// another file is another finding.
    pub file: String,
    pub key: String,
    pub value: String,
}

impl Allowed {
    pub fn of(finding: &Finding) -> Self {
        Self {
            file: finding.file.clone(),
            key: finding.key.clone(),
            value: finding.value.clone(),
        }
    }

    /// The value exactly: a changed one is a new finding.
    fn covers(&self, finding: &Finding) -> bool {
        self.file.to_lowercase() == finding.file.to_lowercase()
            && self.key == finding.key
            && self.value == finding.value
    }
}

/// What the settings say of one folder.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    /// A full path, with `\`.
    pub path: String,
    /// `None`: as the folder above says.
    pub trust: Option<bool>,
    /// Whether `trust` and `show` hold for the folders under it too.
    pub subfolders: bool,
    /// Whether git is shown here by default. `None`: as the folder above.
    pub show: Option<bool>,
    /// Accepted findings, of the repository **at this very folder** only.
    pub allow: Vec<Allowed>,
}

/// One change to where git may run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// This folder's entry is to be this one.
    Set(Entry),
    /// This folder is to have none.
    Remove(String),
}

/// A path as two are compared.
fn compared(path: &str) -> String {
    path.trim_end_matches('\\').to_lowercase()
}

pub fn same_folder(a: &str, b: &str) -> bool {
    compared(a) == compared(b)
}

impl Entry {
    fn covers(&self, path: &str) -> bool {
        let (own, path) = (compared(&self.path), compared(path));
        path == own
            || (self.subfolders
                && path
                    .strip_prefix(&own)
                    .is_some_and(|rest| rest.starts_with('\\')))
    }
}

/// The folders the settings speak of.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TrustList(pub Vec<Entry>);

impl TrustList {
    /// What the closest entry that covers `path` and says something says.
    fn closest(&self, path: &str, says: impl Fn(&Entry) -> Option<bool>) -> Option<bool> {
        self.0
            .iter()
            .filter(|entry| entry.covers(path))
            .filter_map(|entry| says(entry).map(|said| (compared(&entry.path).len(), said)))
            .max_by_key(|&(length, _)| length)
            .map(|(_, said)| said)
    }

    pub fn is_trusted(&self, path: &str) -> bool {
        self.closest(path, |entry| entry.trust).unwrap_or(false)
    }

    /// Whether git is shown by default at `path`: no, unless said.
    pub fn is_shown(&self, path: &str) -> bool {
        self.closest(path, |entry| entry.show).unwrap_or(false)
    }

    /// The entry of this very folder.
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        self.0.iter().find(|entry| same_folder(&entry.path, path))
    }
}

/// A repository git may read, as long as what was analysed has not changed.
#[derive(Debug, Clone)]
pub struct Approved {
    root: PathBuf,
    report: Report,
}

impl Approved {
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What was found, accepted or never blocking.
    pub fn findings(&self) -> &[Finding] {
        &self.report.findings
    }

    /// Whether the files analysed are as they were. When not, [`check`]
    /// again. A change of the **settings** is for the caller to notice: check
    /// again then too.
    pub fn is_current(&self) -> bool {
        self.report.is_current()
    }
}

#[derive(Debug)]
pub enum Verdict {
    /// Nothing says it is trusted. Nothing of it was read.
    Untrusted,
    /// Trusted, and its configuration asks for something not accepted.
    Blocked {
        report: Report,
        /// The findings in the way.
        waiting: Vec<Finding>,
    },
    Approved(Approved),
}

/// The verdict on an analysis of the trusted repository at `root`: the
/// findings `blocks` says are in the way until accepted.
fn judge(
    list: &TrustList,
    root: &str,
    report: Report,
    blocks: impl Fn(&Finding) -> bool,
) -> Verdict {
    let accepted = list.entry(root).map_or(&[][..], |entry| &entry.allow);
    let waiting: Vec<Finding> = report
        .findings
        .iter()
        .filter(|finding| {
            blocks(finding)
                && !(finding.can_be_accepted()
                    && accepted.iter().any(|allowed| allowed.covers(finding)))
        })
        .cloned()
        .collect();
    if waiting.is_empty() {
        Verdict::Approved(Approved {
            root: PathBuf::from(root),
            report,
        })
    } else {
        Verdict::Blocked { report, waiting }
    }
}

/// `path` with its links and junctions resolved, written the usual way.
pub fn real_path(path: &str) -> Option<String> {
    let real = std::fs::canonicalize(path).ok()?;
    let text = real.to_str()?;
    Some(match text.strip_prefix(r"\\?\UNC\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(text).to_string(),
    })
}

/// Whether git may read the repository whose root is `root`. Untrusted, its
/// files are not looked at. Disk work: on a worker.
pub fn check(list: &TrustList, root: &str) -> Verdict {
    match looked_at(list, root) {
        Some(report) => judge(list, root, report, Finding::blocks),
        None => Verdict::Untrusted,
    }
}

/// Whether git may **change** that repository: everything it names must be
/// accepted, the programs for other commands and the hook scripts with it.
pub fn check_write(list: &TrustList, root: &str) -> Verdict {
    match looked_at(list, root) {
        Some(mut report) => {
            report.findings.extend(analysis::hooks(Path::new(root)));
            judge(list, root, report, |_| true)
        }
        None => Verdict::Untrusted,
    }
}

/// The analysis of a trusted repository; `None`: it is not.
fn looked_at(list: &TrustList, root: &str) -> Option<Report> {
    if !list.is_trusted(root) {
        return None;
    }
    // A link into a trusted folder does not lend its trust: where it leads
    // must be trusted too.
    if !real_path(root).is_some_and(|real| list.is_trusted(&real)) {
        return None;
    }
    Some(analysis::analyse(Path::new(root)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{Failure, read_status};
    use crate::testing::{Folder, LONG, git, repository};

    fn entry(path: &str, trust: Option<bool>, subfolders: bool) -> Entry {
        Entry {
            path: path.to_string(),
            trust,
            subfolders,
            ..Entry::default()
        }
    }

    #[test]
    fn nothing_is_trusted_unless_said_and_the_closest_entry_wins() {
        assert!(!TrustList::default().is_trusted(r"C:\Dev\a"));
        let list = TrustList(vec![
            entry(r"C:\Dev\", Some(true), true),
            entry(r"C:\Dev\downloads", Some(false), true),
            entry(r"C:\Dev\downloads\mine", Some(true), false),
            Entry {
                show: Some(true),
                ..entry(r"C:\Dev\tools", None, true)
            },
        ]);
        for (path, trusted) in [
            (r"C:\Dev", true),
            (r"c:\dev\App\", true),
            (r"C:\Devious", false),
            (r"C:\", false),
            (r"C:\Dev\downloads", false),
            (r"C:\Dev\downloads\x\y", false),
            (r"C:\Dev\downloads\mine", true),
            (r"C:\Dev\downloads\mine\under", false),
            (r"C:\Dev\tools\z", true),
        ] {
            assert_eq!(list.is_trusted(path), trusted, "{path}");
        }
        assert!(list.is_shown(r"C:\Dev\tools\z"));
        assert!(!list.is_shown(r"C:\Dev\App"), "not shown unless said");
    }

    #[test]
    fn a_folder_alone_does_not_speak_for_those_under_it() {
        let list = TrustList(vec![entry(r"C:\Dev", Some(true), false)]);
        assert!(list.is_trusted(r"C:\Dev"));
        assert!(!list.is_trusted(r"C:\Dev\a"));
    }

    /// A repository in the temporary folder, and a list trusting the folder
    /// above it (by its real path too, the temporary folder may be a link).
    fn trusted(folder: &Folder) -> (String, TrustList) {
        let root = folder.0.to_str().expect("a UTF-8 path").to_string();
        let real = real_path(&root).expect("it is there");
        let parents = [&root, &real].map(|path| {
            let above = Path::new(path).parent().expect("a parent");
            entry(above.to_str().expect("UTF-8"), Some(true), true)
        });
        (root, TrustList(parents.to_vec()))
    }

    /// Adds an entry for the repository itself, accepting `findings`.
    fn accept(list: &mut TrustList, root: &str, findings: &[Finding]) {
        list.0.push(Entry {
            allow: findings.iter().map(Allowed::of).collect(),
            ..entry(root, None, false)
        });
    }

    #[test]
    fn a_finding_blocks_until_accepted_and_a_change_blocks_again() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        let (root, mut list) = trusted(&folder);
        assert!(matches!(
            check(&TrustList::default(), &root),
            Verdict::Untrusted
        ));
        let Verdict::Approved(approved) = check(&list, &root) else {
            panic!("a clean repository under a trusted folder");
        };
        assert!(approved.is_current());

        // Something new appears: no record of it, so it is new.
        folder.append(".git/config", "[core]\n\tfsmonitor = one.sh\n");
        assert!(!approved.is_current());
        let Verdict::Blocked { waiting, .. } = check(&list, &root) else {
            panic!("the parent's trust accepts nothing");
        };
        assert_eq!(waiting.len(), 1);
        accept(&mut list, &root, &waiting);
        assert!(matches!(check(&list, &root), Verdict::Approved(_)));

        // The same key with another value is not what was accepted.
        folder.append(".git/config", "[core]\n\tfsmonitor = two.sh\n");
        let Verdict::Blocked { waiting, .. } = check(&list, &root) else {
            panic!("a changed value");
        };
        assert_eq!(waiting[0].value, "two.sh");
    }

    #[test]
    fn the_runner_refuses_an_approval_that_is_out_of_date() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        let (root, list) = trusted(&folder);
        let Verdict::Approved(approved) = check(&list, &root) else {
            panic!("clean");
        };
        folder.append(".git/config", "[core]\n\tfsmonitor = one.sh\n");
        assert_eq!(
            read_status(&git, &approved, false, LONG).map(|_| ()),
            Err(Failure::Changed)
        );
    }

    #[test]
    fn what_is_harmless_here_or_gone_does_not_block() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        let (root, mut list) = trusted(&folder);
        folder.append(
            ".git/config",
            "[core]\n\thooksPath = h\n[remote \"o\"]\n\turl = https://example.invalid/\n",
        );
        let Verdict::Approved(approved) = check(&list, &root) else {
            panic!("a program for other commands only is said, not blocking");
        };
        assert_eq!(approved.findings().len(), 1);
        // Something accepted and no longer there is no event.
        list.0.push(Entry {
            allow: vec![Allowed {
                file: ".git/config".into(),
                key: "core.fsmonitor".into(),
                value: "old.sh".into(),
            }],
            ..entry(&root, None, false)
        });
        assert!(matches!(check(&list, &root), Verdict::Approved(_)));
    }

    #[test]
    fn what_cannot_be_checked_cannot_be_accepted() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        let (root, mut list) = trusted(&folder);
        folder.append(".git/config", "[core]\n\tbad = \"open\n");
        let Verdict::Blocked { waiting, .. } = check(&list, &root) else {
            panic!("unreadable");
        };
        accept(&mut list, &root, &waiting);
        assert!(matches!(check(&list, &root), Verdict::Blocked { .. }));
    }

    #[test]
    fn an_excluded_folder_under_a_trusted_one_is_not_looked_at() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        let (root, mut list) = trusted(&folder);
        list.0.push(entry(&root, Some(false), true));
        assert!(matches!(check(&list, &root), Verdict::Untrusted));
    }
}
