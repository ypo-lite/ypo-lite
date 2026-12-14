//! The worker of a search: it gets a copy of the text, answers as it goes,
//! and stops when its [`Search`] is dropped.

use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};

use y_text::buffer::Buffer;
use y_text::search::{self, Match, Query};

/// *Replace all* does not take more matches than this: each is two pieces of
/// the text from then on.
pub(crate) const REPLACE_MAX: usize = 100_000;

/// What to look for. A `scope` of `None` is the whole text.
pub(crate) enum Job {
    /// The match at or after `from`, or before it, then how many there are.
    Find {
        query: Query,
        scope: Option<(u64, u64)>,
        from: u64,
        backward: bool,
    },
    /// Where a line starts.
    Line { number: u64, column: usize },
    /// Every match, to replace them.
    All {
        query: Query,
        scope: Option<(u64, u64)>,
    },
    /// Every match of a regular expression with its own replacement: `with`,
    /// and the text's line break.
    Each {
        query: Query,
        scope: Option<(u64, u64)>,
        with: String,
        newline: &'static str,
    },
}

pub(crate) enum Answer {
    Found {
        found: Option<(u64, u64)>,
        /// The search went past the end (or the start) and round again.
        wrapped: bool,
    },
    Counted {
        ordinal: u64,
        total: u64,
    },
    Line {
        start: u64,
        column: usize,
    },
    /// `None`: more than [`REPLACE_MAX`].
    All(Option<Vec<Match>>),
    /// The same, for [`Job::Each`].
    Each(Option<Vec<(u64, u64, Vec<u8>)>>),
}

/// A search that runs.
pub(crate) struct Search {
    pub answers: Receiver<Answer>,
    cancel: Arc<AtomicBool>,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Runs `job` on `text` on a thread of its own; `wake` is called after each
/// answer.
///
/// # Errors
///
/// The thread cannot be started.
pub(crate) fn start(
    text: Buffer,
    job: Job,
    wake: impl Fn() + Send + 'static,
) -> io::Result<Search> {
    let (sender, answers) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = cancel.clone();
    std::thread::Builder::new()
        .name(format!("{} search", crate::identity::names::get().name))
        .spawn(move || {
            run(text, job, &stop, &sender, &wake);
        })?;
    Ok(Search { answers, cancel })
}

/// `None` when cancelled, or when nobody listens any more.
fn run(
    mut text: Buffer,
    job: Job,
    cancel: &AtomicBool,
    sender: &Sender<Answer>,
    wake: &impl Fn(),
) -> Option<()> {
    let send = |answer| {
        sender.send(answer).ok()?;
        wake();
        Some(())
    };
    let whole = (0, text.len());
    match job {
        Job::Find {
            query,
            scope,
            from,
            backward,
        } => {
            let range = scope.unwrap_or(whole);
            let found = if backward {
                search::find_previous(&mut text, &query, range, from, cancel)?
            } else {
                search::find_next(&mut text, &query, range, from, cancel)?
            };
            let wrapped = found.is_some_and(|(start, _)| {
                if backward {
                    start >= from
                } else {
                    start < from
                }
            });
            send(Answer::Found { found, wrapped })?;
            if let Some((start, _)) = found {
                let (ordinal, total) = search::count(&mut text, &query, range, start, cancel)?;
                send(Answer::Counted { ordinal, total })?;
            }
        }
        Job::Line { number, column } => {
            let start = search::line_start(&mut text, number, cancel)?;
            send(Answer::Line { start, column })?;
        }
        Job::All { query, scope } => {
            let range = scope.unwrap_or(whole);
            let all = search::all(&mut text, &query, range, REPLACE_MAX, cancel)?;
            send(Answer::All(all))?;
        }
        Job::Each {
            query,
            scope,
            with,
            newline,
        } => {
            let range = scope.unwrap_or(whole);
            let with = (with.as_str(), newline);
            let each = search::replacements(&mut text, &query, range, with, REPLACE_MAX, cancel)?;
            send(Answer::Each(each))?;
        }
    }
    Some(())
}
