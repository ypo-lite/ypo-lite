//! The background threads that list folders for a window.
//!
//! **One thread per request.** A listing can block inside the kernel for a long
//! time (a dead network share, a WSL distribution that has to start), and
//! nothing can interrupt it. With one long-lived thread per window, such a
//! request would hold up every later one: navigating to a local folder would
//! wait for the share to time out. So each request gets its own thread; a
//! newer request makes an older one stop at its next entry, and one that is
//! stuck in the kernel is simply abandoned (it ends when the call returns,
//! and its results are ignored: they carry an older generation).
//!
//! The threads share one [`IconIndex`] (the shell's answers per extension are
//! kept across folders) and post their results to the window in batches: a
//! first small one so the top of the list paints at once, then bigger ones.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use y_core::window::{post_box, take_box};

use crate::icons::IconIndex;
use crate::listing::{Listing, Method, describe, enumerate};

pub use crate::msgs::WM_LISTED;

/// What a thread posts, boxed, in the message's `LPARAM`.
pub enum Update {
    Batch(Listing),
    Done {
        /// From the request to the last entry, icons included.
        elapsed: Duration,
        /// From the request to the first batch posted.
        first_batch: Option<Duration>,
        error: Option<String>,
        /// The folder's last-write time, read before its content; 0 if
        /// unknown. For the folder tree.
        written: i64,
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
    window: isize,
    message: u32,
    generation: Arc<AtomicU64>,
    icons: Arc<Mutex<IconIndex>>,
}

const FIRST_BATCH: usize = 200;
const BATCH: usize = 4096;
const BATCH_TIME: Duration = Duration::from_millis(40);

/// Reads one folder and posts what it finds; runs on its own thread.
fn run(
    window: isize,
    message: u32,
    current: Arc<AtomicU64>,
    icons: Arc<Mutex<IconIndex>>,
    request: Request,
) {
    // SAFETY: once, on this thread, before any shell call (the icon lookups
    // want COM).
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    // A window gone meanwhile: the update is dropped.
    let post = |generation: u64, update: Update| {
        let _ = post_box(
            HWND(window as _),
            message,
            WPARAM(generation as usize),
            update,
        );
    };
    let superseded = || current.load(Ordering::Relaxed) != request.generation;

    let started = Instant::now();
    let mut first_batch = None;
    let mut batch = Listing::default();
    let mut last_post = Instant::now();
    let dir = request.dir.clone();
    let written = crate::complete::last_write(&dir);
    let result = enumerate(
        &request.dir,
        request.method,
        &mut |name, attributes, size, modified| {
            if superseded() {
                return false;
            }
            batch.push(name, attributes, size, modified);
            let last = batch.len() - 1;
            if let Ok(mut icons) = icons.lock() {
                batch.entry_mut(last).icon = icons.index(&dir, name, attributes);
            }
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
    if !superseded() {
        if !batch.is_empty() {
            first_batch.get_or_insert_with(|| started.elapsed());
            post(request.generation, Update::Batch(batch));
        }
        let (icon_types, icon_file_lookups) = icons
            .lock()
            .map_or((0, 0), |icons| (icons.distinct(), icons.file_lookups));
        post(
            request.generation,
            Update::Done {
                elapsed: started.elapsed(),
                first_batch,
                error: result.err().map(|error| describe(&error)),
                written,
                icon_types,
                icon_file_lookups,
            },
        );
    }
    if com {
        // SAFETY: balances the initialisation above.
        unsafe { CoUninitialize() };
    }
}

impl Lister {
    /// Results arrive at `window` as `message`, with the generation in
    /// `WPARAM` and a `Box<Update>` in `LPARAM` (take it back with [`take`]).
    pub fn new(window: HWND, message: u32, per_file_icons: bool) -> Self {
        Self {
            window: window.0 as isize,
            message,
            generation: Arc::new(AtomicU64::new(0)),
            icons: Arc::new(Mutex::new(IconIndex::new(per_file_icons))),
        }
    }

    /// Asks for `dir` and returns the generation its updates will carry. Any
    /// listing still going on stops at its next entry.
    pub fn list(&self, dir: &[u16], method: Method) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let request = Request {
            generation,
            dir: dir.to_vec(),
            method,
        };
        let (window, message) = (self.window, self.message);
        let current = self.generation.clone();
        let icons = self.icons.clone();
        std::thread::spawn(move || run(window, message, current, icons, request));
        generation
    }
}

/// Takes back the update a [`Lister`] posted.
///
/// # Safety
///
/// `lparam` must come from a message the lister posted, and be taken once.
pub unsafe fn take(lparam: LPARAM) -> Box<Update> {
    // SAFETY: by the contract above; posted with `post_box`.
    unsafe { take_box(lparam) }
}
