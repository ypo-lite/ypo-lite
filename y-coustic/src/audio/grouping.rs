//! From audio sessions to applications, and from a window to its application.
//! Pure: no COM, no Win32, every rule tested with fixtures.
//!
//! Core Audio knows *sessions*: one per process (more, on several devices) that
//! opened a stream. A user knows *applications*, and a window's process is often
//! not the one playing: Chrome and Discord hold their session in a helper
//! process, a Store app's window belongs to `ApplicationFrameHost`. So:
//!
//! * sessions are grouped by **executable path**, which folds a browser's audio
//!   helper and its main process into one row, and the same application playing
//!   on two output devices into one row too;
//! * system sounds are one row, a session of no single process (pid 0, not
//!   system sounds) is a row of its own;
//! * a window finds its application by **the same executable**, then by a
//!   session **descended from the window's process**.
//!
//! An application's level is its loudest session's, and it is muted only when
//! every session is.

use std::collections::HashMap;

use y_coustic::model::{Action, Change, Kind, Level, State};

/// What Core Audio says about one session, with nothing of COM left in it.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionInfo {
    pub pid: u32,
    /// The full path of the owning process's executable, `None` when it could
    /// not be read (an elevated process) or there is no single process.
    pub exe: Option<String>,
    pub is_system: bool,
    /// The name the session gave itself; only for a row with no executable.
    pub display_name: String,
    pub level: Level,
    pub muted: bool,
    /// Windows is about to forget it: never shown, never written.
    pub expired: bool,
}

/// What makes sessions one application.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum AppKey {
    /// The same executable, compared without regard to case.
    Exe(String),
    /// An owner whose executable is unknown: the process alone.
    Pid(u32),
    /// The system sounds of every device.
    System,
    /// A session of no single process, one row each (its index in the list).
    Session(usize),
}

/// One row: the sessions that make up an application.
#[derive(Debug, Clone, PartialEq)]
pub struct Application {
    pub key: AppKey,
    /// Indices into the session list this was grouped from.
    pub members: Vec<usize>,
    /// The first member's executable path, as written, for the icon and name.
    pub exe: Option<String>,
    /// The first member's own name: what a row with no executable is called.
    pub display_name: String,
    /// The loudest member.
    pub level: Level,
    /// Every member is muted.
    pub muted: bool,
}

impl Application {
    pub fn is_system(&self) -> bool {
        self.key == AppKey::System
    }
}

/// The applications of `sessions`, in order of first appearance. Expired
/// sessions are left out.
pub fn group(sessions: &[SessionInfo]) -> Vec<Application> {
    let mut applications: Vec<Application> = Vec::new();
    let mut index_of: HashMap<AppKey, usize> = HashMap::new();

    for (position, session) in sessions.iter().enumerate() {
        if session.expired {
            continue;
        }
        let key = key_of(position, session);
        let slot = *index_of.entry(key.clone()).or_insert_with(|| {
            applications.push(Application {
                key,
                members: Vec::new(),
                exe: session.exe.clone(),
                display_name: session.display_name.clone(),
                level: 0.0,
                muted: true,
            });
            applications.len() - 1
        });
        applications[slot].members.push(position);
    }

    for application in &mut applications {
        application.level = application
            .members
            .iter()
            .map(|&member| sessions[member].level)
            .fold(0.0, f32::max);
        application.muted = application
            .members
            .iter()
            .all(|&member| sessions[member].muted);
    }
    applications
}

fn key_of(position: usize, session: &SessionInfo) -> AppKey {
    if session.is_system {
        AppKey::System
    } else if let Some(exe) = &session.exe {
        AppKey::Exe(exe.to_lowercase())
    } else if session.pid != 0 {
        AppKey::Pid(session.pid)
    } else {
        AppKey::Session(position)
    }
}

/// The process a window stands for, as far as the window can tell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowProcess {
    pub pid: u32,
    pub exe: Option<String>,
}

/// How far up the process tree a descendant check climbs: a guard against a
/// loop made by a reused pid, not a limit anyone reaches.
const MAX_DEPTH: usize = 32;

/// Whether `pid` is `ancestor` or has it somewhere above in `parents`.
fn descends_from(pid: u32, ancestor: u32, parents: &HashMap<u32, u32>) -> bool {
    let mut current = pid;
    for _ in 0..MAX_DEPTH {
        if current == ancestor {
            return true;
        }
        match parents.get(&current) {
            Some(&parent) if parent != current && parent != 0 => current = parent,
            _ => return false,
        }
    }
    false
}

/// The application a window belongs to: the one with the window's executable,
/// else the first with a session descended from the window's process. System
/// sounds never answer: no window is the system sounds.
pub fn for_window(
    applications: &[Application],
    sessions: &[SessionInfo],
    window: &WindowProcess,
    parents: &HashMap<u32, u32>,
) -> Option<usize> {
    if let Some(exe) = &window.exe {
        let wanted = AppKey::Exe(exe.to_lowercase());
        let found = applications
            .iter()
            .position(|application| application.key == wanted);
        if found.is_some() {
            return found;
        }
    }
    if window.pid == 0 {
        return None;
    }
    applications.iter().position(|application| {
        !application.is_system()
            && application.members.iter().any(|&member| {
                let pid = sessions[member].pid;
                pid != 0 && descends_from(pid, window.pid, parents)
            })
    })
}

/// What to write to each session of `application` for `change`, as
/// `(session index, new state)`. Each session steps on its own, so levels
/// keep their relation; a mute is one decision for the whole application
/// (mute all if any is audible, else unmute all), so sessions cannot diverge.
pub fn apply(
    application: &Application,
    sessions: &[SessionInfo],
    change: Change,
    step_pct: f32,
) -> Vec<(usize, State)> {
    let mute_all = application
        .members
        .iter()
        .any(|&member| !sessions[member].muted);

    application
        .members
        .iter()
        .map(|&member| {
            let before = State {
                level: sessions[member].level,
                muted: sessions[member].muted,
            };
            let after = match change {
                Change::Action(Action::Mute) => State {
                    muted: mute_all,
                    ..before
                },
                other => other.apply(Kind::App, before, step_pct),
            };
            (member, after)
        })
        .collect()
}

#[cfg(test)]
mod tests;
