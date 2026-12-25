//! Where a window other than the first keeps its unsaved text: a folder of its
//! own ([`y_core::home`]), with its session and its backups. The first window
//! takes in the tabs of those whose window is gone.

use std::path::PathBuf;

pub(crate) use y_core::home::{Home, abandoned};

/// The folder of the windows' own.
pub(crate) fn root() -> PathBuf {
    super::workspace::get().map_or_else(
        || crate::config::state_path("windows"),
        |ours| ours.state.join("windows"),
    )
}

pub(crate) fn sessions_file(home: &Home) -> PathBuf {
    home.folder().join("sessions.xml")
}

pub(crate) fn backup_folder(home: &Home) -> PathBuf {
    home.folder().join("backup")
}
