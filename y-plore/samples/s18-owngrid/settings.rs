//! What the trial list shows now. No window.

use crate::groups::Key;
use crate::order::{Folders, SortKey};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Details,
    Content,
    Grid,
    List,
}

impl Layout {
    pub fn name(self) -> &'static str {
        match self {
            Layout::Details => "Details",
            Layout::Content => "Content",
            Layout::Grid => "Grid",
            Layout::List => "List",
        }
    }

    /// The pictures' sizes at 100 %.
    pub fn sizes(self) -> &'static [i32] {
        match self {
            Layout::Details => &[16, 20, 24, 32, 48],
            Layout::Content => &[32, 48, 64],
            Layout::Grid => &[48, 64, 96, 128, 192, 256],
            Layout::List => &[16, 20, 24, 32],
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub layout: Layout,
    /// Each layout remembers its size.
    sizes: [usize; 4],
    pub compact: bool,
    pub dark: bool,
    pub grouping: Key,
    pub sort: SortKey,
    pub descending: bool,
    pub folders: Folders,
}

impl Default for Settings {
    /// As the screenshots: dark, grouped by date, newest first.
    fn default() -> Self {
        Self {
            layout: Layout::Details,
            sizes: [0; 4],
            compact: false,
            dark: true,
            grouping: Key::Modified,
            sort: SortKey::Modified,
            descending: true,
            folders: Folders::First,
        }
    }
}

impl Settings {
    pub fn size(&self) -> i32 {
        self.layout.sizes()[self.sizes[self.layout as usize]]
    }

    pub fn resize(&mut self, up: bool) {
        let last = self.layout.sizes().len() - 1;
        let at = &mut self.sizes[self.layout as usize];
        *at = if up {
            (*at + 1).min(last)
        } else {
            at.saturating_sub(1)
        };
    }

    /// A click on a column: the same one turns the direction over; another
    /// starts ascending, but dates and sizes with the newest and largest.
    pub fn sort_by(&mut self, key: SortKey) {
        if self.sort == key {
            self.descending = !self.descending;
        } else {
            self.sort = key;
            self.descending = matches!(key, SortKey::Modified | SortKey::Size);
        }
    }
}
