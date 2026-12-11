//! The `--stats` switch (phase 1, milestone M5): what the app measures about
//! itself, to hold it to the targets of the design ("Goals and targets") with
//! numbers instead of impressions.
//!
//! With `y-plore --stats` the status line ends with the process's memory,
//! refreshed every second, and a log, `y-plore.log` next to the executable,
//! gets one line for each of: the start (the dark-mode exports found or not,
//! the window shown), the first rows reaching the list, each listing (how
//! many entries, the time to the first rows, to read, to sort, to show
//! everything), the memory after each listing, and after F9 (which trims the
//! working set, to see what the process needs once the start-up pages are
//! gone). Without the switch none of this runs and nothing is written.

use std::fmt::Display;
use std::time::{Duration, Instant};

use y_plore::metrics::{self, mb, memory, module_count};

use crate::ui::view::Report;

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

#[derive(Clone, Copy)]
pub struct Stats {
    started: Instant,
}

impl Stats {
    /// Opens the log next to the executable and says it started. `started`
    /// is when `main` began, the zero of "window shown" and "first rows".
    pub fn start(started: Instant) -> Self {
        if let Ok(exe) = std::env::current_exe() {
            let _ = y_core::log::init(&exe.with_extension("log"));
        }
        y_core::log::line("=== y-plore started (--stats)");
        Self { started }
    }

    pub fn since_start(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn log(&self, text: impl Display) {
        y_core::log::line(text);
    }

    /// The memory, for the end of the status line.
    pub fn memory_text(&self) -> String {
        let m = memory();
        format!(
            "private WS {} · WS {} · {} DLLs",
            mb(m.private_working_set),
            mb(m.working_set),
            module_count()
        )
    }

    /// The memory, for the log: in bytes, to be compared exactly.
    pub fn memory_line(&self, label: &str) -> String {
        let m = memory();
        format!(
            "memory {label}: private_ws={} ws={} private_bytes={} dlls={}",
            m.private_working_set,
            m.working_set,
            m.private_bytes,
            module_count()
        )
    }

    /// F9: the working set trimmed, then what the process holds.
    pub fn trim_line(&self) -> String {
        metrics::trim();
        self.memory_line("after trim")
    }
}

/// The log line of one listing.
pub fn listing_line(report: &Report) -> String {
    format!(
        "list dir=\"{}\" entries={} rows={} first_rows_ms={} read_ms={:.1} sort_ms={:.1} shown_ms={:.1} store_bytes={} error={}",
        report.dir,
        report.entries,
        report.rows,
        report
            .first_rows
            .map_or("-".to_string(), |d| format!("{:.1}", ms(d))),
        ms(report.read),
        ms(report.sort),
        ms(report.shown),
        report.store_bytes,
        report.error.as_deref().unwrap_or("-"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report() -> Report {
        Report {
            dir: "C:\\Windows\\System32".into(),
            entries: 5037,
            rows: 4710,
            first_rows: Some(Duration::from_micros(3400)),
            read: Duration::from_micros(12_100),
            sort: Duration::from_micros(400),
            shown: Duration::from_micros(15_200),
            store_bytes: 987_654,
            error: None,
        }
    }

    #[test]
    fn a_listing_is_one_line_with_every_number() {
        assert_eq!(
            listing_line(&report()),
            "list dir=\"C:\\Windows\\System32\" entries=5037 rows=4710 first_rows_ms=3.4 \
read_ms=12.1 sort_ms=0.4 shown_ms=15.2 store_bytes=987654 error=-"
        );
    }

    #[test]
    fn a_failed_listing_says_why_and_may_have_no_first_rows() {
        let mut failed = report();
        failed.first_rows = None;
        failed.error = Some("Access is denied.".into());
        let line = listing_line(&failed);
        assert!(line.contains("first_rows_ms=-"));
        assert!(line.ends_with("error=Access is denied."));
    }
}
