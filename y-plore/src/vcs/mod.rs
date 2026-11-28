//! Git and WSL access.
//!
//! The app's git reading (`docs/design/git-plan.md`): `trust` says where git
//! may run, after `analysis` has looked at a repository's configuration
//! (`gitconfig`, `index`); `git` runs it and `status` holds what it says.
//! With the `libgit2` feature, `libgit` reads in git's place when there is
//! none.
//! `gitstatus` is what the spikes S6 and S7 were written against, kept with
//! them.

pub mod analysis;
pub mod ask;
pub mod badge;
pub mod git;
pub mod gitconfig;
pub mod gitstatus;
pub mod index;
#[cfg(feature = "libgit2")]
pub mod libgit;
pub mod marks;
pub mod panel;
pub mod refresh;
pub mod session;
pub mod status;
pub mod style;
#[cfg(test)]
pub(crate) mod testing;
pub mod trust;
pub mod wsl;
