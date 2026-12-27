//! Whether the folders of `y-plore-folders.xml` are still there
//! (`apps/y-plore-config/docs/design/architecture.md`, D6 and Phase 9). No window: disk
//! work, to run on a worker.
//!
//! A folder that is not there may only be on a disk that is not plugged in or
//! a share that does not answer, so there are three answers: **there**, **not
//! found** (its drive or share answers, and the folder is not in it), and
//! **cannot be reached**, with what was tried. The root of each path (a drive,
//! a share, a WSL distribution) is tried first and **once**: a missing disk is
//! one wait, not one per entry. Each root is tried on a thread of its own, so a
//! share that hangs costs the time limit and nothing else; that thread is left
//! to end when Windows gives up.

use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use y_explorer::threads;

/// What was found of one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderState {
    There,
    NotFound,
    /// Its root did not answer, or refused: why, for people.
    Unreachable(String),
}

/// Where a path starts: what is tried first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Root {
    /// `C:` (the letter, upper case).
    Drive(char),
    /// `\\server\share`.
    Share(String),
    /// `\\wsl$\Ubuntu` or `\\wsl.localhost\Ubuntu`: the distribution.
    Wsl(String, String),
}

impl Root {
    /// The folder tried.
    pub fn path(&self) -> String {
        match self {
            Root::Drive(letter) => format!("{letter}:\\"),
            Root::Share(share) => format!("{share}\\"),
            Root::Wsl(share, _) => format!("{share}\\"),
        }
    }

    /// How two paths are found to share a root.
    fn key(&self) -> String {
        self.path().to_lowercase()
    }

    /// Why the folders under it cannot be reached, when trying it gave
    /// `error` (a time out is [`Root::silent`]'s).
    fn refused(&self, error: std::io::ErrorKind) -> String {
        match (self, error) {
            (_, std::io::ErrorKind::PermissionDenied) => {
                format!("access to {} is refused", self.path())
            }
            (Root::Drive(letter), _) => format!("drive {letter}: is not connected"),
            (Root::Share(share), _) => format!("{share} cannot be reached"),
            (Root::Wsl(_, name), _) => format!("the WSL distribution {name} is not there"),
        }
    }

    fn silent(&self, limit: Duration) -> String {
        let seconds = limit.as_secs().max(1);
        match self {
            Root::Drive(letter) => format!("drive {letter}: did not answer within {seconds} s"),
            Root::Share(share) => format!("{share} did not answer within {seconds} s"),
            Root::Wsl(_, name) => {
                format!("the WSL distribution {name} did not answer within {seconds} s")
            }
        }
    }
}

/// The root of `path`, if it has one this module knows.
pub fn root_of(path: &str) -> Option<Root> {
    let path = path.trim().replace('/', "\\");
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Some(Root::Drive(char::from(bytes[0]).to_ascii_uppercase()));
    }
    let rest = path.strip_prefix(r"\\")?;
    if rest.starts_with(r"?\") || rest.starts_with(r".\") {
        return None;
    }
    let mut parts = rest.split('\\').filter(|part| !part.is_empty());
    let (server, share) = (parts.next()?, parts.next()?);
    let both = format!(r"\\{server}\{share}");
    if server.eq_ignore_ascii_case("wsl$") || server.eq_ignore_ascii_case("wsl.localhost") {
        Some(Root::Wsl(both, share.to_owned()))
    } else {
        Some(Root::Share(both))
    }
}

/// The state of a folder whose root answered, from what asking for it gave.
pub fn state_of(found: std::io::Result<bool>) -> FolderState {
    match found {
        Ok(true) => FolderState::There,
        // A file where the folder was: the folder is not there.
        Ok(false) => FolderState::NotFound,
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => {
            FolderState::Unreachable("access refused".to_owned())
        }
        Err(_) => FolderState::NotFound,
    }
}

fn is_folder(path: &str) -> std::io::Result<bool> {
    std::fs::metadata(Path::new(path)).map(|meta| meta.is_dir())
}

enum Answer {
    /// The root of the group: `Ok`, or what trying it gave.
    Root(usize, Result<(), std::io::ErrorKind>),
    /// The group's folders, in its order.
    Folders(usize, Vec<FolderState>),
}

/// The state of each of `paths`, in their order. Each root gets `limit` to
/// answer, and then `limit` again for its folders. Disk work: on a worker.
pub fn check(paths: &[String], limit: Duration) -> Vec<FolderState> {
    let mut states = vec![FolderState::NotFound; paths.len()];
    // The paths by root, in the order of their first one.
    let mut groups: Vec<(Option<Root>, Vec<usize>)> = Vec::new();
    for (at, path) in paths.iter().enumerate() {
        let root = root_of(path);
        let key = root.as_ref().map(Root::key);
        match groups
            .iter_mut()
            .find(|(other, _)| other.as_ref().map(Root::key) == key)
        {
            Some((_, members)) => members.push(at),
            None => groups.push((root, vec![at])),
        }
    }
    let (send, receive) = mpsc::channel();
    for (group, (root, members)) in groups.iter().enumerate() {
        let root_path = root.as_ref().map(Root::path);
        let folders: Vec<String> = members.iter().map(|&at| paths[at].clone()).collect();
        let send = send.clone();
        // One that cannot start answers nothing: its folders are unreachable.
        threads::spawn("folder-check", move || {
            if let Some(root_path) = root_path {
                let answer = std::fs::metadata(&root_path)
                    .map(|_| ())
                    .map_err(|error| error.kind());
                let refused = answer.is_err();
                if send.send(Answer::Root(group, answer)).is_err() || refused {
                    return;
                }
            }
            let found = folders
                .iter()
                .map(|path| state_of(is_folder(path)))
                .collect();
            let _ = send.send(Answer::Folders(group, found));
        });
    }
    drop(send);

    let mut roots: Vec<Option<Result<(), std::io::ErrorKind>>> = groups
        .iter()
        .map(|(root, _)| root.is_none().then_some(Ok(())))
        .collect();
    let mut done = vec![false; groups.len()];
    let started = Instant::now();
    while done.iter().any(|d| !d) {
        // `limit` for the roots, then `limit` again for their folders.
        let waiting_roots = roots.iter().any(Option::is_none);
        let deadline = started + if waiting_roots { limit } else { limit * 2 };
        let left = deadline.saturating_duration_since(Instant::now());
        match receive.recv_timeout(left) {
            Ok(Answer::Root(group, answer)) => {
                if let (Err(error), Some(root)) = (answer, &groups[group].0) {
                    for &at in &groups[group].1 {
                        states[at] = FolderState::Unreachable(root.refused(error));
                    }
                    done[group] = true;
                }
                roots[group] = Some(answer);
            }
            Ok(Answer::Folders(group, found)) => {
                for (&at, state) in groups[group].1.iter().zip(found) {
                    states[at] = state;
                }
                done[group] = true;
            }
            Err(_) => {
                // Out of time (or every thread gone): what has not answered
                // cannot be reached.
                for (group, (root, members)) in groups.iter().enumerate() {
                    if done[group] {
                        continue;
                    }
                    let why = match (root, &roots[group]) {
                        (Some(root), None) => root.silent(limit),
                        _ => "the folder did not answer".to_owned(),
                    };
                    for &at in members {
                        states[at] = FolderState::Unreachable(why.clone());
                    }
                    done[group] = true;
                }
            }
        }
    }
    states
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_root_of_a_path() {
        assert_eq!(root_of(r"c:\Dev"), Some(Root::Drive('C')));
        assert_eq!(root_of("E:"), Some(Root::Drive('E')));
        assert_eq!(
            root_of(r"\\nas\photos\2024"),
            Some(Root::Share(r"\\nas\photos".into()))
        );
        assert_eq!(
            root_of(r"\\wsl.localhost\Ubuntu\home"),
            Some(Root::Wsl(r"\\wsl.localhost\Ubuntu".into(), "Ubuntu".into()))
        );
        assert_eq!(root_of(r"\\nas"), None, "a server alone has no share");
        assert_eq!(root_of(r"\\?\C:\Dev"), None);
        assert_eq!(root_of("relative"), None);
        assert_eq!(
            Root::Drive('E').refused(std::io::ErrorKind::NotFound),
            "drive E: is not connected"
        );
        assert!(
            Root::Share(r"\\nas\x".into())
                .silent(Duration::from_secs(5))
                .contains("did not answer within 5 s")
        );
    }

    #[test]
    fn a_folder_is_there_not_found_or_refused() {
        assert_eq!(state_of(Ok(true)), FolderState::There);
        assert_eq!(state_of(Ok(false)), FolderState::NotFound);
        let refused = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(matches!(
            state_of(Err(refused)),
            FolderState::Unreachable(_)
        ));
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(state_of(Err(missing)), FolderState::NotFound);
    }

    #[test]
    fn the_folders_of_a_temp_folder_are_checked_in_their_order() {
        let dir = std::env::temp_dir().join(format!("y-plore-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("here")).unwrap();
        std::fs::write(dir.join("file"), "x").unwrap();
        let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let states = check(
            &[path("here"), path("gone"), path("file")],
            Duration::from_secs(5),
        );
        assert_eq!(
            states,
            [
                FolderState::There,
                FolderState::NotFound,
                FolderState::NotFound
            ]
        );
        assert!(check(&[], Duration::from_secs(1)).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
