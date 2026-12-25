//! The go-to box in the bar ([`PathBox`]): opening and closing it, and what
//! it says to the window, which quick jump may be the one to answer.

use super::*;

impl NavBar {
    /// Opens the box on the tab's folder.
    pub fn open_from_location(&mut self) {
        self.jump = None;
        self.path.open();
        self.invalidate();
    }

    /// Opens the box on `text` (a folder ending with `\`).
    pub(super) fn open_box(&mut self, text: &str) {
        self.jump = None;
        self.path.open_at(text);
        self.invalidate();
    }

    /// Closes the box; `refocus` gives the focus back to the list (not when
    /// the focus already went elsewhere).
    pub fn close_box(&mut self, refocus: bool) {
        let (was_go, was_jump) = (self.path.is_open(), self.jump.take().is_some());
        if !was_go && !was_jump {
            return;
        }
        self.path.close();
        if refocus && !self.refocus.is_invalid() {
            y_core::window::focus(self.refocus);
        }
        self.invalidate();
    }

    /// The edit notified a change (posted as [`WM_NAV_CHANGED`]).
    pub fn on_changed(&mut self) {
        if self.jump.is_some() {
            self.retype_jump();
        } else {
            self.path.changed();
        }
    }

    /// A click on a suggestion goes into that folder, or chooses quick jump's
    /// row.
    pub fn on_pick(&mut self, row: usize) {
        if let Some(jump) = &mut self.jump {
            jump.selected = row.min(jump.hits.len().saturating_sub(1));
            self.confirm_jump(false);
            return;
        }
        self.path.pick(row);
    }

    /// A key from the box ([`WM_NAV_KEY`]); whether it was handled here.
    pub fn on_key(&mut self, key: usize, is_char: bool) -> bool {
        if self.jump.is_some() {
            return self.on_jump_key(key, is_char);
        }
        match self.path.on_key(key, is_char) {
            Reply::Ignored => false,
            Reply::Handled => true,
            Reply::Close => {
                self.close_box(true);
                true
            }
        }
    }

    /// What the box listed on the way to where it went; none for a
    /// [`Event::GoTo`] that is not the box's.
    pub fn take_listings(&mut self) -> Vec<(String, Vec<Folder>)> {
        std::mem::take(&mut self.listings)
    }

    /// A worker's result ([`WM_NAV_RESULT`]); an event if Enter's target
    /// turned out to be a folder.
    pub fn on_result(&mut self, lparam: LPARAM) -> Option<Event> {
        let answer = self.path.on_result(lparam)?;
        self.listings = answer.listings;
        self.close_box(true);
        Some(Event::GoTo(answer.path))
    }
}
