//! Git and WSL access (`y_git`), and how git's states look in the list:
//! `style` (symbols and colours, as `<git>` says), `marks` (the states of the
//! rows of a folder) and `badge` (the pixels drawn on an icon).

pub use y_explorer::vcs::{badge, marks, style};

#[cfg(feature = "libgit2")]
pub use y_git::libgit;
pub use y_git::{analysis, ask, git, gitconfig, index, onscreen, panel, refresh, session, status};
pub use y_git::{trust, wsl};
