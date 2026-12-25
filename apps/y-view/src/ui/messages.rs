//! Every private message of the window, numbered from `WM_APP_FIRST`. **A new
//! one goes here**: two of the same number make one be read as the other, and
//! a boxed value then be freed as another type, which corrupts the heap.
//!
//! The shared controls have their own, below `WM_APP_FIRST`.
//!
//! The ids of the window's child controls are here too: `WM_COMMAND` tells
//! them apart by these alone.

use y_core::ids::WM_APP_FIRST;

/// Declares the messages, and lists them for the test.
macro_rules! messages {
    ($($(#[$doc:meta])* $name:ident = $at:literal;)*) => {
        $($(#[$doc])* pub(super) const $name: u32 = WM_APP_FIRST + $at;)*

        #[cfg(test)]
        const ALL: &[(&str, u32)] = &[$((stringify!($name), $name)),*];
    };
}

messages! {
    /// The file the window is started with: a boxed `PathBuf` in `lParam`.
    WM_OPEN_FIRST = 0;
    /// The command chosen in the context menu, in `wParam`.
    WM_CHOSEN = 1;
    /// The decoder's answer: a boxed `Reply` in `lParam`.
    WM_DECODED = 2;
    /// The folder's reader: see `y_explorer::list::read::lister`.
    WM_LISTED = 3;
    /// A thumbnail: a boxed `Reply` in `lParam`.
    WM_THUMB = 4;
    /// A tab of another window over the strip (see the frame's identity).
    WM_TAB_HOVER = 5;
    /// What was chosen for a tab, in `wParam`.
    WM_TAB_CHOSEN = 6;
    /// A path another process handed over: a boxed `PathBuf` in `lParam`.
    WM_OPEN_TAB = 7;
    /// The tab the window is started with: a boxed `Page` and the file of its
    /// unsaved picture, if it has one, in `lParam`.
    WM_TAKE_TAB = 8;
    /// A folder of the sidebar to open in a tab: a boxed `String` in `lParam`.
    WM_SIDE_OPEN_TAB = 9;
    /// A folder of the breadcrumb's overflow menu: a boxed `PathBuf` in
    /// `lParam`.
    WM_GO_FOLDER = 10;
    /// The watcher saw a change.
    WM_FOLDER_CHANGED = 11;
    /// What the View popup now shows: a boxed `ViewChoices` in `lParam`.
    WM_VIEW_CHOSEN = 12;
    /// The status bar's popup is closed.
    WM_VIEW_CLOSED = 13;
    /// A file operation is over: a boxed `fileops::Outcome` in `lParam`.
    WM_FILE_DONE = 14;
    /// The picture to copy, decoded: a boxed `Whole` in `lParam`.
    WM_WHOLE = 15;
    /// What the zoom popup now shows: a boxed `ZoomChoices` in `lParam`.
    WM_ZOOM_CHOSEN = 16;
    /// The clipboard has been read: a boxed `ClipboardRead` in `lParam`.
    WM_CLIPBOARD_READ = 17;
    /// An unsaved picture is not to be saved: a boxed `Discard` in `lParam`.
    WM_DISCARD = 18;
    /// Where to save it: a boxed `Save` in `lParam`.
    WM_SAVE_TO = 19;
    /// It is written, or not: a boxed `Saved` in `lParam`.
    WM_SAVED = 20;
    /// A new window has, or has not, taken a tab's unsaved picture: a boxed
    /// `Moved` in `lParam`.
    WM_MOVED = 21;
    /// What the disk says a path is: a boxed `Answer` in `lParam`.
    WM_PATH_KIND = 22;
    /// What the window starts with: a boxed `Restored` in `lParam`.
    WM_RESTORE = 23;
}

/// The filter box of the toolbar.
pub(super) const FILTER_ID: i32 = 201;
/// The box a path is typed in.
pub(super) const PATH_ID: i32 = 202;
/// The box a file is renamed in.
pub(super) const RENAME_ID: i32 = 203;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_two_messages_have_the_same_number() {
        for (at, (name, message)) in ALL.iter().enumerate() {
            let twin = ALL[at + 1..].iter().find(|(_, other)| other == message);
            assert_eq!(twin, None, "the number of {name} is taken twice");
        }
    }

    #[test]
    fn no_two_controls_have_the_same_id() {
        let ids = [FILTER_ID, PATH_ID, RENAME_ID];
        for (at, id) in ids.iter().enumerate() {
            assert!(!ids[at + 1..].contains(id), "{id} is taken twice");
        }
    }
}
