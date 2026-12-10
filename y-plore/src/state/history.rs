//! What is kept to be brought back (phase 4, D7 and D10): the previous
//! sessions and the windows closed in this one, how many of each, and how
//! the tab-list menu names them ("Yesterday 18:40 — 2 windows, 9 tabs").
//! No disk, no window: the caller gives the times already in local minutes.

use super::{Session, WindowState};
use crate::model::civil_from_days;

/// How many previous sessions are kept.
pub const KEEP_SESSIONS: usize = 5;
/// How many windows closed in the session are kept.
pub const KEEP_CLOSED_WINDOWS: usize = 10;

/// `session` becomes the latest previous one (without its closed windows:
/// what is brought back of a session is its windows). An empty one is not
/// kept; one that has the latest's folders replaces it (a restart with
/// nothing changed); the oldest go beyond [`KEEP_SESSIONS`].
pub fn push_previous(previous: &mut Vec<Session>, mut session: Session) {
    if session.is_empty() {
        return;
    }
    session.closed.clear();
    if previous
        .first()
        .is_some_and(|latest| same_folders(latest, &session))
    {
        previous[0] = session;
        return;
    }
    previous.insert(0, session);
    previous.truncate(KEEP_SESSIONS);
}

/// Whether two sessions show the same folders in the same windows (where
/// the windows are, what is selected, the history do not count).
fn same_folders(a: &Session, b: &Session) -> bool {
    let folders = |s: &Session| -> Vec<Vec<String>> {
        s.windows
            .iter()
            .map(|w| {
                w.tabs
                    .iter()
                    .map(|e| e.tab.location().to_lowercase())
                    .collect()
            })
            .collect()
    };
    folders(a) == folders(b)
}

/// `window` was closed while others stayed: the latest closed one.
pub fn push_closed(closed: &mut Vec<WindowState>, window: WindowState) {
    if window.tabs.is_empty() {
        return;
    }
    closed.insert(0, window);
    closed.truncate(KEEP_CLOSED_WINDOWS);
}

/// "1 tab", "3 tabs"; "1 window", …
fn count(n: usize, what: &str) -> String {
    if n == 1 {
        format!("1 {what}")
    } else {
        format!("{n} {what}s")
    }
}

/// What a session held: "2 windows, 9 tabs".
pub fn summary(session: &Session) -> String {
    let tabs = session.windows.iter().map(|w| w.tabs.len()).sum();
    format!(
        "{}, {}",
        count(session.windows.len(), "window"),
        count(tabs, "tab")
    )
}

/// What a window held: "3 tabs".
pub fn window_summary(window: &WindowState) -> String {
    count(window.tabs.len(), "tab")
}

/// When something ended, as the menu says it: "Today 18:40",
/// "Yesterday 18:40", else "2026-11-23 18:40" (as the list's dates). Both
/// are local times in minutes since 1601-01-01.
pub fn when(ended: i64, now: i64) -> String {
    let (day, minute) = (ended.div_euclid(1440), ended.rem_euclid(1440));
    let time = format!("{:02}:{:02}", minute / 60, minute % 60);
    match now.div_euclid(1440) - day {
        0 => format!("Today {time}"),
        1 => format!("Yesterday {time}"),
        _ => {
            let (year, month, day) = civil_from_days(day - 134_774); // 1601 → 1970
            format!("{year:04}-{month:02}-{day:02} {time}")
        }
    }
}

/// Seconds since 1970 (UTC) as a `FILETIME` (100 ns since 1601), for the
/// system to turn into local time.
pub fn unix_to_filetime(seconds: u64) -> i64 {
    (seconds as i64 + 11_644_473_600) * 10_000_000
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::{entry, window};

    fn session(tabs_per_window: &[usize]) -> Session {
        Session {
            windows: tabs_per_window
                .iter()
                .map(|&n| {
                    window(
                        (0..n).map(|i| entry(&format!(r"C:\{i}"), false)).collect(),
                        0,
                    )
                })
                .collect(),
            closed: vec![window(vec![entry(r"C:\x", false)], 0)],
            ended: Some(1),
            shelf: Vec::new(),
        }
    }

    #[test]
    fn previous_sessions_are_the_latest_five_without_their_closed_windows() {
        let mut previous = Vec::new();
        push_previous(&mut previous, Session::default());
        assert!(previous.is_empty(), "an empty session is not kept");
        for n in 1..=7 {
            push_previous(&mut previous, session(&[n]));
        }
        assert_eq!(previous.len(), KEEP_SESSIONS);
        assert_eq!(previous[0].windows[0].tabs.len(), 7, "the latest first");
        assert!(previous.iter().all(|s| s.closed.is_empty()));
    }

    #[test]
    fn closed_windows_are_the_latest_ten() {
        let mut closed = Vec::new();
        for n in 1..=12 {
            push_closed(
                &mut closed,
                window(vec![entry(&format!(r"C:\{n}"), false)], 0),
            );
        }
        assert_eq!(closed.len(), KEEP_CLOSED_WINDOWS);
        assert_eq!(closed[0].tabs[0].tab.location(), r"C:\12");
    }

    #[test]
    fn a_session_is_summed_up_in_windows_and_tabs() {
        assert_eq!(summary(&session(&[1])), "1 window, 1 tab");
        assert_eq!(summary(&session(&[4, 5])), "2 windows, 9 tabs");
        assert_eq!(
            window_summary(&window(vec![entry(r"C:\", false)], 0)),
            "1 tab"
        );
    }

    #[test]
    fn recent_days_are_named_and_older_ones_dated() {
        // 2026-11-25 00:00 local, in minutes since 1601.
        let midnight = unix_to_filetime(1_795_564_800) / 600_000_000;
        let now = midnight + 10 * 60;
        assert_eq!(when(midnight + 9 * 60 + 5, now), "Today 09:05");
        assert_eq!(when(midnight - 5 * 60 - 20, now), "Yesterday 18:40");
        assert_eq!(when(midnight - 1440 - 60, now), "2026-11-23 23:00");
    }
}
