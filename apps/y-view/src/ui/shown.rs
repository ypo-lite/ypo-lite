//! The way to the decoder, and what came back from it.

use std::path::PathBuf;

use windows::Win32::Foundation::{HWND, WPARAM};
use y_core::window;
use y_view::ahead::Ahead;
use y_view::decode::{Reply, Setting, Worker};

#[derive(Default)]
pub(super) struct Shown {
    /// Started by the first picture asked for, so that an empty window has
    /// no thread and no codec.
    worker: Option<Worker>,
    pub ahead: Ahead,
}

impl Shown {
    /// Asks for `files`, the one to be seen first; each answer comes to
    /// `hwnd` as `message`, a boxed [`Reply`].
    pub fn want(&mut self, hwnd: HWND, message: u32, wanted: Vec<(PathBuf, Setting)>) {
        let missing = self.ahead.want(wanted);
        if self.worker.is_none() {
            if missing.is_empty() {
                return;
            }
            let window = hwnd.0 as isize;
            let started = Worker::start(move |reply: Reply| {
                // Undelivered, it is dropped: the window is gone.
                let _ = window::post_box(HWND(window as _), message, WPARAM(0), reply);
            });
            match started {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => self.ahead.error = Some(format!("Cannot show this file: {error}")),
            }
        }
        if let Some(worker) = &self.worker {
            // Even when empty: what was asked before is no longer wanted.
            worker.ask(missing);
        }
    }
}
