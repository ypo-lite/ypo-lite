//! What the sidebar asks of the application around it. Kept for the UI
//! thread, which all of its windows run on; until it is said, an application
//! has no other window, an empty shelf and no look of its own.

use std::cell::Cell;

use windows::Win32::Foundation::HWND;

use crate::look::Look;

/// The application's answers.
#[derive(Clone, Copy)]
pub struct Answers {
    /// Its windows that have a sidebar: each is told what another read.
    pub windows: fn() -> Vec<HWND>,
    /// The folders on its shelf, in order.
    pub shelf: fn() -> Vec<String>,
    /// The look a folder has.
    pub look_for: fn(&str) -> Look,
}

thread_local! {
    static ANSWERS: Cell<Answers> = const {
        Cell::new(Answers {
            windows: Vec::new,
            shelf: Vec::new,
            look_for: |_| Look::default(),
        })
    };
}

/// The application says what it answers.
pub fn answers(given: Answers) {
    ANSWERS.set(given);
}

pub(super) fn windows() -> Vec<HWND> {
    (ANSWERS.get().windows)()
}

pub(super) fn shelf() -> Vec<String> {
    (ANSWERS.get().shelf)()
}

pub(super) fn look_for(folder: &str) -> Look {
    (ANSWERS.get().look_for)(folder)
}
