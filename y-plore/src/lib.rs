//! y-plore: the light file explorer of the suite. The library holds what the
//! app and the spikes share; the app is `src/main.rs` (see
//! `docs/design/phase-1-plan.md`), the spikes `samples/` (see `docs/spikes.md`).

pub mod browser;
pub mod clipfiles;
pub mod complete;
pub mod dark;
pub mod fileops;
pub mod gitstatus;
pub mod icons;
pub mod lister;
pub mod listing;
pub mod metrics;
pub mod model;
pub mod popmenu;
pub mod shellmenu;
pub mod ui;
pub mod watch;
pub mod wsl;
