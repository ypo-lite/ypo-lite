//! What a window keeps of its panes: y-plore writes it to the session.

/// A window's sidebar: shown or not, and its width in device-independent
/// pixels (so it keeps its look on another DPI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pane {
    pub shown: bool,
    pub width: u16,
    /// The Folders view (the folder tree) is the one shown, not the Places.
    pub folders: bool,
    /// The git panel, at the right: whether it is open, and its width.
    pub git_shown: bool,
    pub git_width: u16,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            shown: true,
            width: 220,
            folders: false,
            git_shown: false,
            git_width: 300,
        }
    }
}
