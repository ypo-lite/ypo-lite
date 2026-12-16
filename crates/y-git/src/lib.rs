//! git for the suite, no window: taken out of `y-plore` so that `y-code` reads
//! a repository the same way. Design: `apps/y-plore/docs/design/git.md`.
//!
//! `commit` reads what a commit starts from; `diff` reads a difference git wrote and `patch` cuts a smaller
//! one of it, `write` changes a repository; `trust` says where git may run, after `analysis` has looked at a
//! repository's configuration (`gitconfig`, `index`); `git` runs it and
//! `status` holds what it says; `session` is what a window knows of it, with
//! `onscreen`, `refresh`, `watch`, `panel`, `ask` and `trustfile` around it. `wsl` splits WSL paths.
//! With the `libgit2` feature, `libgit` reads in git's place when there is
//! none.
//!
//! How the states **look** is not here: it goes with the file list.

pub mod analysis;
pub mod ask;
pub mod commit;
pub mod diff;
pub mod git;
pub mod gitconfig;
pub mod index;
#[cfg(feature = "libgit2")]
pub mod libgit;
pub mod onscreen;
pub mod panel;
pub mod patch;
pub mod refresh;
pub mod session;
pub mod status;
#[cfg(any(test, feature = "testing"))]
pub mod testing;
pub mod trust;
pub mod trustfile;
pub mod watch;
pub mod write;
pub mod wsl;
