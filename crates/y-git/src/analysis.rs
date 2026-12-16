//! What a repository's own configuration would make git do
//! (`docs/design/git.md`, G18). Looked at **before** git runs on it:
//! this reads files and starts nothing.
//!
//! It reads the configuration of the repository, the files it includes, and
//! the same for every submodule its index lists. The user's own global and
//! system configuration is theirs and is not looked at.
//!
//! **No finding does not mean safe**: the list of settings below comes from
//! git's documentation (read 2026-11-28, `git help config` of 2.56) and is
//! not proved complete. What cannot be looked at is a finding that nobody can
//! accept ([`Risk::Unchecked`]): unsure means no.
//!
//! These calls read the disk: they belong on a worker thread.

use std::collections::HashSet;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use super::gitconfig::{self, Variable};
use super::index;
use y_core::icon::guard;

/// The largest configuration file looked at.
const MAX_CONFIG: u64 = 1024 * 1024;
/// The largest index.
const MAX_INDEX: u64 = 256 * 1024 * 1024;
/// git's own limit of includes within includes.
const MAX_INCLUDES: usize = 10;
/// The most repositories (the one asked for and its submodules).
const MAX_REPOSITORIES: usize = 500;

/// Why a finding matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// A program that can run when the status is read.
    OnStatus,
    /// git reads something outside the repository.
    ReadsOutside,
    /// A program git runs for other commands: not by y-plore, which only
    /// reads the status, but by the user's own git. Said, never blocking.
    OtherCommands,
    /// Something that could not be looked at. Nobody can accept it.
    Unchecked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub risk: Risk,
    /// The file that says it: from the repository's root with `/`, or the
    /// full path of one outside.
    pub file: String,
    /// The setting (`core.fsmonitor`), or what could not be looked at.
    pub key: String,
    pub value: String,
}

impl Finding {
    /// Whether the repository stays blocked until this is accepted.
    pub fn blocks(&self) -> bool {
        self.risk != Risk::OtherCommands
    }

    pub fn can_be_accepted(&self) -> bool {
        self.risk != Risk::Unchecked
    }
}

/// The hook scripts of the repository at `root`, which git runs when it
/// writes; git's samples are not run. Disk work.
pub fn hooks(root: &Path) -> Vec<Finding> {
    let outside = super::refresh::outside_git_folder(root);
    let common = outside.unwrap_or_else(|| root.join(".git"));
    let Ok(entries) = std::fs::read_dir(common.join("hooks")) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| !entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.ends_with(".sample"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| Finding {
            risk: Risk::OtherCommands,
            file: ".git/hooks".into(),
            key: "hook".into(),
            value: name,
        })
        .collect()
}

/// A file as it was when looked at; `None`: it was not there.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    Some((metadata.modified().ok()?, metadata.len()))
}

/// What an analysis found, and the files it came from.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub findings: Vec<Finding>,
    watched: Vec<(PathBuf, Stamp)>,
}

impl Report {
    /// Whether every file looked at (and every one missed) is as it was: by
    /// size and last-write time. When not, analyse again.
    pub fn is_current(&self) -> bool {
        self.watched.iter().all(|(path, seen)| stamp(path) == *seen)
    }
}

/// `path` without `.` and `..`, by its text alone.
pub(super) fn tidy(path: &Path) -> PathBuf {
    let mut tidy = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                tidy.pop();
            }
            part => tidy.push(part),
        }
    }
    tidy
}

fn lower(path: &Path) -> PathBuf {
    PathBuf::from(path.to_string_lossy().to_lowercase())
}

/// Whether `path` is `folder` or under it, by text, case ignored.
pub(super) fn is_within(path: &Path, folder: &Path) -> bool {
    lower(path).starts_with(lower(folder))
}

fn is_network(path: &Path) -> bool {
    let text = path.to_string_lossy().replace('/', "\\");
    let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
    text.starts_with(r"UNC\") || guard::is_remote(text)
}

/// One repository being looked at.
struct Repository {
    /// Its files' folder.
    work: PathBuf,
    /// Its git folder (`.git`, or where a `.git` file points).
    git: PathBuf,
    /// The git folder shared with other worktrees (mostly `git` itself).
    common: PathBuf,
}

struct Analysis {
    /// The root asked for.
    root: PathBuf,
    report: Report,
    seen: HashSet<PathBuf>,
}

/// Why a file is not to be read.
enum NotRead {
    Missing,
    Because(String),
}

impl Analysis {
    /// How a file is named in a finding.
    fn name(&self, path: &Path) -> String {
        match lower(path).strip_prefix(lower(&self.root)) {
            Ok(inside) => {
                let parts = inside.components().count();
                let all: Vec<_> = path.components().collect();
                all[all.len() - parts..]
                    .iter()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            }
            Err(_) => path.to_string_lossy().into_owned(),
        }
    }

    fn find(&mut self, risk: Risk, file: &Path, key: &str, value: &str) {
        let finding = Finding {
            risk,
            file: self.name(file),
            key: key.to_string(),
            value: value.to_string(),
        };
        if !self.report.findings.contains(&finding) {
            self.report.findings.push(finding);
        }
    }

    fn unchecked(&mut self, file: &Path, why: &str) {
        self.find(Risk::Unchecked, file, "cannot be checked", why);
    }

    fn watch(&mut self, path: &Path) {
        if !self.report.watched.iter().any(|(seen, _)| seen == path) {
            self.report.watched.push((path.to_path_buf(), stamp(path)));
        }
    }

    /// Whether a part of `path` below `base` is a link or a junction: what
    /// it leads to is not what its name says.
    fn goes_through_a_link(base: &Path, path: &Path) -> bool {
        let below = path.components().count();
        let mut step = PathBuf::new();
        for (at, part) in path.components().enumerate() {
            step.push(part);
            if at >= base.components().count()
                && at < below
                && std::fs::symlink_metadata(&step).is_ok_and(|m| m.file_type().is_symlink())
            {
                return true;
            }
        }
        false
    }

    /// The bytes of `path`, which is watched whether it is there or not. Below
    /// `folder` and below the root asked for, no part of it may be a link.
    fn read(&mut self, folder: &Path, path: &Path, limit: u64) -> Result<Vec<u8>, NotRead> {
        if is_network(path) {
            return Err(NotRead::Because("it is on the network".into()));
        }
        // The highest of the folders that hold it: every step below is looked at.
        let base = [self.root.as_path(), folder]
            .into_iter()
            .filter(|base| is_within(path, base))
            .min_by_key(|base| base.components().count());
        if base.is_some_and(|base| Self::goes_through_a_link(base, path)) {
            return Err(NotRead::Because("it goes through a link".into()));
        }
        self.watch(path);
        let metadata = std::fs::metadata(path).map_err(|error| match error.kind() {
            ErrorKind::NotFound => NotRead::Missing,
            _ => NotRead::Because(error.to_string()),
        })?;
        if !metadata.is_file() {
            return Err(NotRead::Because("it is not a file".into()));
        }
        if metadata.len() > limit {
            return Err(NotRead::Because("it is too large".into()));
        }
        std::fs::read(path).map_err(|error| NotRead::Because(error.to_string()))
    }

    /// The repository whose files are in `work`: its `.git` folder, or the
    /// one its `.git` file names. `None`: there is none to look at (a
    /// finding says why, when there should be one).
    fn open(&mut self, work: &Path) -> Option<Repository> {
        let dot_git = work.join(".git");
        self.watch(&dot_git);
        let metadata = std::fs::symlink_metadata(&dot_git).ok()?;
        if metadata.file_type().is_symlink() {
            self.unchecked(&dot_git, ".git is a link");
            return None;
        }
        let git = if metadata.is_dir() {
            dot_git.clone()
        } else {
            let text = match self.read(work, &dot_git, MAX_CONFIG) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(_) => {
                    self.unchecked(&dot_git, "it cannot be read");
                    return None;
                }
            };
            let Some(target) = text.trim().strip_prefix("gitdir:") else {
                self.unchecked(&dot_git, "it does not name a git folder");
                return None;
            };
            let target = target.trim();
            let git = tidy(&work.join(target));
            if is_network(&git) {
                self.unchecked(&dot_git, "its git folder is on the network");
                return None;
            }
            // A submodule's is in the repository above; anywhere else is
            // worth saying (a linked worktree's is).
            if !is_within(&git, &self.root) {
                self.find(Risk::ReadsOutside, &dot_git, "gitdir", target);
            }
            git
        };
        let common_file = git.join("commondir");
        let common = match self.read(&git, &common_file, MAX_CONFIG) {
            Ok(bytes) => {
                let common = tidy(&git.join(String::from_utf8_lossy(&bytes).trim()));
                if is_network(&common) {
                    self.unchecked(&common_file, "it points to the network");
                    return None;
                }
                // Above the git folder of a linked worktree is the usual.
                if !is_within(&git, &common) && !is_within(&common, &self.root) {
                    self.find(
                        Risk::ReadsOutside,
                        &common_file,
                        "commondir",
                        &common.to_string_lossy(),
                    );
                }
                common
            }
            Err(NotRead::Missing) => git.clone(),
            Err(NotRead::Because(why)) => {
                self.unchecked(&common_file, &why);
                return None;
            }
        };
        Some(Repository {
            work: work.to_path_buf(),
            git,
            common,
        })
    }

    /// Whether `path` is part of the repository asked for or of `repository`.
    fn belongs(&self, repository: &Repository, path: &Path) -> bool {
        [
            &self.root,
            &repository.work,
            &repository.git,
            &repository.common,
        ]
        .iter()
        .any(|folder| is_within(path, folder))
    }

    /// One configuration file and what it includes. Returns its settings and
    /// theirs.
    fn config(&mut self, repository: &Repository, path: &Path, depth: usize) -> Vec<Variable> {
        let folder = if is_within(path, &repository.git) {
            &repository.git
        } else if is_within(path, &repository.common) {
            &repository.common
        } else {
            &repository.work
        };
        let bytes = match self.read(folder, path, MAX_CONFIG) {
            Ok(bytes) => bytes,
            // git passes over a file that is not there; it is watched.
            Err(NotRead::Missing) => return Vec::new(),
            Err(NotRead::Because(why)) => {
                self.unchecked(path, &why);
                return Vec::new();
            }
        };
        let Ok(text) = String::from_utf8(bytes) else {
            self.unchecked(path, "it is not UTF-8");
            return Vec::new();
        };
        let variables = match gitconfig::parse(&text) {
            Ok(variables) => variables,
            Err(bad) => {
                self.unchecked(path, &format!("line {} is not understood", bad.0));
                return Vec::new();
            }
        };
        let mut all = Vec::new();
        for variable in variables {
            let includes = variable.name == "path"
                && ((variable.section == "include" && variable.subsection.is_none())
                    // Whatever its condition: it counts as met.
                    || (variable.section == "includeif" && variable.subsection.is_some()));
            if includes {
                if let Some(value) = variable.value.as_deref() {
                    all.extend(self.include(repository, path, &variable.key(), value, depth));
                }
            } else {
                self.setting(repository, path, &variable);
                all.push(variable);
            }
        }
        all
    }

    /// The file an `include.path` (said by `from`) names.
    fn include(
        &mut self,
        repository: &Repository,
        from: &Path,
        key: &str,
        value: &str,
        depth: usize,
    ) -> Vec<Variable> {
        let folder = from.parent().unwrap_or(&repository.git);
        let Some(path) = resolve(folder, value) else {
            self.unchecked(from, &format!("{key} = {value}"));
            return Vec::new();
        };
        if is_network(&path) {
            // Its settings would be anybody's, at any time.
            self.unchecked(from, &format!("{key} = {value} (on the network)"));
            return Vec::new();
        }
        if !self.belongs(repository, &path) {
            self.find(Risk::ReadsOutside, from, key, value);
        }
        if depth >= MAX_INCLUDES {
            self.unchecked(from, "too many includes within includes");
            return Vec::new();
        }
        self.config(repository, &path, depth + 1)
    }

    /// What one setting means.
    fn setting(&mut self, repository: &Repository, file: &Path, variable: &Variable) {
        let key = variable.key();
        let value = variable.value.as_deref().unwrap_or("");
        if let Some(risk) = command_risk(variable) {
            self.find(risk, file, &key, value);
        }
        // Paths git reads, and what a relative one is relative to.
        let base = match (variable.section.as_str(), variable.name.as_str()) {
            ("core", "worktree") => &repository.git,
            ("core", "excludesfile" | "attributesfile") => &repository.work,
            ("submodule", "gitdir") => &repository.work,
            _ => return,
        };
        match resolve(base, value) {
            Some(path) if self.belongs(repository, &path) => {}
            _ => self.find(Risk::ReadsOutside, file, &key, value),
        }
    }

    fn repository(&mut self, work: &Path) {
        if !self.seen.insert(lower(work)) {
            return;
        }
        if self.seen.len() > MAX_REPOSITORIES {
            self.unchecked(work, "too many submodules");
            return;
        }
        let Some(repository) = self.open(work) else {
            return;
        };
        let main = repository.common.join("config");
        let mut variables = self.config(&repository, &main, 0);
        // Read by git when the repository asks for it; looked at either way.
        let own = repository.git.join("config.worktree");
        variables.extend(self.config(&repository, &own, 0));

        // Objects kept elsewhere are read from there.
        let alternates = repository.common.join("objects/info/alternates");
        match self.read(&repository.common, &alternates, MAX_CONFIG) {
            Ok(bytes) => {
                for line in String::from_utf8_lossy(&bytes).lines() {
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    let path = tidy(&repository.common.join("objects").join(line));
                    if !self.belongs(&repository, &path) {
                        self.find(Risk::ReadsOutside, &alternates, "alternates", line);
                    }
                }
            }
            Err(NotRead::Missing) => {}
            Err(NotRead::Because(why)) => self.unchecked(&alternates, &why),
        }

        self.submodules(&repository, &variables);
    }

    /// Looks into every submodule of the index that is there.
    fn submodules(&mut self, repository: &Repository, variables: &[Variable]) {
        let sha256 = variables.iter().any(|v| {
            v.key() == "extensions.objectformat"
                && v.value
                    .as_deref()
                    .is_some_and(|v| v.eq_ignore_ascii_case("sha256"))
        });
        let path = repository.git.join("index");
        let bytes = match self.read(&repository.git, &path, MAX_INDEX) {
            Ok(bytes) => bytes,
            // A repository with nothing added yet.
            Err(NotRead::Missing) => return,
            Err(NotRead::Because(why)) => return self.unchecked(&path, &why),
        };
        let found = match index::submodules(&bytes, if sha256 { 32 } else { 20 }) {
            Ok(found) => found,
            Err(index::Unreadable::Split) => {
                return self.unchecked(&path, "it is a split index");
            }
            Err(index::Unreadable::Format) => {
                return self.unchecked(&path, "its format is not understood");
            }
        };
        for submodule in found {
            let relative = Path::new(&submodule);
            // git's paths stay inside; one that does not is not trusted.
            if !relative
                .components()
                .all(|part| matches!(part, Component::Normal(_)))
            {
                self.unchecked(&path, &format!("a submodule at \"{submodule}\""));
                continue;
            }
            let work = tidy(&repository.work.join(relative));
            if Self::goes_through_a_link(&repository.work, &work) {
                // git would follow it; we cannot say where to.
                self.unchecked(&work, "the submodule goes through a link");
                continue;
            }
            self.repository(&work);
        }
    }
}

/// A path as git reads it in a setting: `~/` is the user's folder, a relative
/// one starts at `base`. `None`: a form not resolved here.
fn resolve(base: &Path, value: &str) -> Option<PathBuf> {
    let value = value.strip_prefix(":(optional)").unwrap_or(value);
    if value.is_empty() || value.starts_with("%(") {
        return None;
    }
    if let Some(rest) = value.strip_prefix('~') {
        let rest = rest.strip_prefix(['/', '\\'])?;
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        return Some(tidy(&Path::new(&home).join(rest)));
    }
    // `/usr/…` means something of git's own on Windows.
    if value.starts_with('/') && !value.starts_with("//") {
        return None;
    }
    Some(tidy(&base.join(value.replace('/', "\\"))))
}

/// Whether a value is one of git's words for yes or no.
fn is_yes_or_no(value: Option<&str>) -> bool {
    value.is_none_or(|value| {
        ["yes", "no", "on", "off", "true", "false", "1", "0", ""]
            .iter()
            .any(|word| value.eq_ignore_ascii_case(word))
    })
}

/// Whether the setting names a program to run, and when.
fn command_risk(variable: &Variable) -> Option<Risk> {
    use Risk::{OnStatus, OtherCommands};
    let section = variable.section.as_str();
    let name = variable.name.as_str();
    let value = variable.value.as_deref().unwrap_or("");
    let has_subsection = variable.subsection.is_some();
    let shell = value.starts_with('!');
    // `ext::sh …`: an address that is a command.
    let helper = |text: &str| text.contains("::");
    match (section, name) {
        // "yes" and "no" are git's own monitor, or none.
        ("core", "fsmonitor") => (!is_yes_or_no(variable.value.as_deref())).then_some(OnStatus),
        ("filter", "clean" | "process") => Some(OnStatus),
        // git's configured hooks: which events a status fires is not sure.
        ("hook", "command") => Some(OnStatus),
        ("filter", "smudge") => Some(OtherCommands),
        (
            "core",
            "hookspath"
            | "sshcommand"
            | "pager"
            | "editor"
            | "askpass"
            | "gitproxy"
            | "alternaterefscommand",
        )
        | ("sequence", "editor")
        | ("credential", "helper")
        | ("diff", "external" | "command" | "textconv")
        | ("interactive", "difffilter")
        | ("merge", "driver")
        | ("gpg", "program" | "defaultkeycommand")
        | ("difftool" | "mergetool" | "browser" | "man", "cmd" | "path")
        | ("guitool", "cmd")
        | ("trailer", "cmd" | "command")
        | ("web", "browser")
        | ("help", "browser")
        | ("instaweb", "browser" | "httpd")
        | ("imap", "tunnel")
        | ("sendemail", "sendmailcmd" | "tocmd" | "cccmd" | "headercmd" | "smtpserver")
        | ("gc", "recentobjectshook") => Some(OtherCommands),
        ("remote", "uploadpack" | "receivepack" | "vcs") => Some(OtherCommands),
        ("remote", "url" | "pushurl") | ("submodule", "url") if helper(value) => {
            Some(OtherCommands)
        }
        ("url", "insteadof" | "pushinsteadof")
            if variable.subsection.as_deref().is_some_and(helper) =>
        {
            Some(OtherCommands)
        }
        ("alias", _) if shell => Some(OtherCommands),
        ("submodule", "update") if has_subsection && shell => Some(OtherCommands),
        ("pager", _) if !is_yes_or_no(variable.value.as_deref()) => Some(OtherCommands),
        _ => None,
    }
}

/// Looks at the repository whose root is `root` (a full path).
pub fn analyse(root: &Path) -> Report {
    let root = tidy(root);
    let mut analysis = Analysis {
        root: root.clone(),
        report: Report::default(),
        seen: HashSet::new(),
    };
    if std::fs::symlink_metadata(root.join(".git")).is_err() {
        analysis.unchecked(&root.join(".git"), "there is no .git");
    }
    analysis.repository(&root);
    analysis.report.findings.sort_by_key(|finding| finding.risk);
    analysis.report
}

#[cfg(test)]
mod tests;
