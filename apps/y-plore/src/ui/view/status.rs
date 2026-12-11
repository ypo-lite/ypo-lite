//! What the status line says of the list: the count, the selection and its
//! size, the listing's progress and failure.

use super::*;

impl View {
    /// How many rows are selected, and their size when there are not too many
    /// to add up.
    pub(super) fn selection(&self) -> (usize, Option<u64>) {
        let count = self.list.selected_count();
        if count == 0 || count > SUM_LIMIT {
            return (count, None);
        }
        let (mut on_disk, mut total) = (0, 0u64);
        let rows = self.model.borrow();
        for row in self.selected_rows() {
            if let Some((_, entry)) = rows.listing.disk_row(row) {
                on_disk += 1;
                if !entry.is_dir() {
                    total += entry.size;
                }
            }
        }
        (on_disk, Some(total))
    }

    /// The numbers of the listing that just ended, once.
    pub fn take_report(&mut self) -> Option<Report> {
        self.report.take()
    }

    /// How many rows are shown now.
    pub fn rows(&self) -> usize {
        self.model.borrow().listing.rows()
    }

    /// Whether the folder is still being read.
    pub fn is_loading(&self) -> bool {
        matches!(self.state, State::Loading)
    }

    /// Why the folder could not be read, once the listing is over.
    pub fn failure(&self) -> Option<&str> {
        match &self.state {
            State::Failed(error) => Some(error),
            _ => None,
        }
    }

    /// The status line in its parts, for a status bar that gives some up
    /// when narrow: the line (items, deleted, hidden), what is selected (`3
    /// selected`), and its size.
    pub fn status_parts(&self) -> (String, Option<String>, Option<String>) {
        match &self.state {
            State::Loading => {
                // A slow place (a share, a distribution starting) says how
                // long it has been, and that going elsewhere cancels.
                let seconds = self.requested.elapsed().as_secs();
                let waiting = if seconds >= 2 {
                    format!(" {seconds} s · go elsewhere to cancel")
                } else {
                    String::new()
                };
                let count = self.rows();
                let line = if count == 0 {
                    format!("Reading the folder…{waiting}")
                } else {
                    format!(
                        "Reading… {} items so far{waiting}",
                        group_digits(count as u64)
                    )
                };
                return (line, None, None);
            }
            State::Failed(error) => {
                return (format!("Cannot read this folder: {error}"), None, None);
            }
            State::Done => {}
        }
        // What is deleted is counted apart.
        let (ghosts, rows, total, hidden) = {
            let listing = &self.model.borrow().listing;
            let (ghosts, all_ghosts) = listing.ghost_rows();
            (
                ghosts,
                listing.rows() - ghosts,
                listing.total_rows() - all_ghosts,
                listing.len() - listing.total_rows(),
            )
        };
        let mut line = if self.filter.is_empty() {
            match rows {
                1 => "1 item".to_string(),
                n => format!("{} items", group_digits(n as u64)),
            }
        } else {
            format!(
                "{} of {} shown (Esc clears the filter)",
                group_digits(rows as u64),
                group_digits(total as u64)
            )
        };
        if ghosts > 0 {
            line += &format!(" · {} deleted", group_digits(ghosts as u64));
        }
        if hidden > 0 {
            line += &format!(
                " · {} hidden (Ctrl+H shows them)",
                group_digits(hidden as u64)
            );
        } else if !self.hide_hidden {
            line += " · hidden files shown (Ctrl+H hides them)";
        }
        let (count, size) = self.selection();
        if count == 0 {
            return (line, None, None);
        }
        (
            line,
            Some(format!("{} selected", group_digits(count as u64))),
            size.map(format_size),
        )
    }
}
