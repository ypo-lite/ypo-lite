//! The background thread that lists folders for a window (spike S1).
//!
//! One long-lived thread per window, fed through a channel. It initialises
//! COM once (the shell's icon lookups want it), keeps its [`IconIndex`]
//! across folders, and posts its results to the window in batches: a first
//! small one so the top of the list paints at once, then bigger ones. Each
//! request carries a generation; a newer request makes the thread drop the
//! older one at its next entry, and the window ignores batches of an older
//! generation still in its queue.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::icons::IconIndex;
use crate::listing::{Listing, Method, describe, enumerate};

/// What the thread posts, boxed, in the message's `LPARAM`.
pub enum Update {
    Batch(Listing),
    Done {
        /// From the request to the last entry, icons included.
        elapsed: Duration,
        /// From the request to the first batch posted.
        first_batch: Option<Duration>,
        error: Option<String>,
        icon_types: usize,
        icon_file_lookups: u32,
    },
}

struct Request {
    generation: u64,
    dir: Vec<u16>,
    method: Method,
}

pub struct Lister {
    sender: Sender<Request>,
    generation: Arc<AtomicU64>,
}

const FIRST_BATCH: usize = 200;
const BATCH: usize = 4096;
const BATCH_TIME: Duration = Duration::from_millis(40);

impl Lister {
    /// Starts the thread; results arrive at `window` as `message`, with the
    /// generation in `WPARAM` and a `Box<Update>` in `LPARAM` (take it back
    /// with [`take`]).
    pub fn new(window: HWND, message: u32, per_file_icons: bool) -> Self {
        let (sender, receiver) = channel::<Request>();
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        let window = window.0 as isize;

        std::thread::spawn(move || {
            // SAFETY: once, on this thread, before any shell call.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            let mut icons = IconIndex::new(per_file_icons);
            let post = |generation: u64, update: Update| {
                let update = Box::into_raw(Box::new(update));
                // SAFETY: posting to a window; if it is gone, take the box back.
                let posted = unsafe {
                    PostMessageW(
                        Some(HWND(window as _)),
                        message,
                        WPARAM(generation as usize),
                        LPARAM(update as isize),
                    )
                };
                if posted.is_err() {
                    // SAFETY: never handed over.
                    drop(unsafe { Box::from_raw(update) });
                }
            };

            while let Ok(mut request) = receiver.recv() {
                // Only the latest of several queued requests matters.
                while let Ok(newer) = receiver.try_recv() {
                    request = newer;
                }
                let started = Instant::now();
                let mut first_batch = None;
                let mut batch = Listing::default();
                let mut last_post = Instant::now();
                let dir = request.dir.clone();
                let result = enumerate(
                    &request.dir,
                    request.method,
                    &mut |name, attributes, size, modified| {
                        if current.load(Ordering::Relaxed) != request.generation {
                            return false;
                        }
                        batch.push(name, attributes, size, modified);
                        let last = batch.len() - 1;
                        batch.entry_mut(last).icon = icons.index(&dir, name, attributes);
                        let wanted = if first_batch.is_none() {
                            FIRST_BATCH
                        } else {
                            BATCH
                        };
                        if batch.len() >= wanted || last_post.elapsed() >= BATCH_TIME {
                            first_batch.get_or_insert_with(|| started.elapsed());
                            post(
                                request.generation,
                                Update::Batch(std::mem::take(&mut batch)),
                            );
                            last_post = Instant::now();
                        }
                        true
                    },
                );
                if current.load(Ordering::Relaxed) != request.generation {
                    continue;
                }
                if !batch.is_empty() {
                    first_batch.get_or_insert_with(|| started.elapsed());
                    post(request.generation, Update::Batch(batch));
                }
                post(
                    request.generation,
                    Update::Done {
                        elapsed: started.elapsed(),
                        first_batch,
                        error: result.err().map(|error| describe(&error)),
                        icon_types: icons.distinct(),
                        icon_file_lookups: icons.file_lookups,
                    },
                );
            }
        });

        Self { sender, generation }
    }

    /// Asks for `dir` and returns the generation its updates will carry.
    pub fn list(&self, dir: &[u16], method: Method) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.sender.send(Request {
            generation,
            dir: dir.to_vec(),
            method,
        });
        generation
    }
}

/// Takes back the update a [`Lister`] posted.
///
/// # Safety
///
/// `lparam` must come from a message the lister posted, and be taken once.
pub unsafe fn take(lparam: LPARAM) -> Box<Update> {
    unsafe { Box::from_raw(lparam.0 as *mut Update) }
}
