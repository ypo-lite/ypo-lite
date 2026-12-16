//! Who has the keys, and who holds the mouse: each is said once, here, so
//! that no two parts of the window can have them at the same time.

use windows::Win32::Foundation::HWND;
use y_core::window;

use super::App;
use super::host_input::Holds;

/// Where typing goes. In a split, whether the document's keys are the
/// editor's or the preview's is `PreviewPane::clicked_last`: it stays while a panel has
/// them.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum Focus {
    #[default]
    Document,
    /// The list of the internal clipboard.
    Clipboard,
    /// The host's panel.
    HostPanel,
}

/// What the held left button drags, when it is not the strip's (the frame
/// has its own).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Grab {
    /// The line between the editor and the preview.
    Divider,
    /// The left edge of the clipboard panel.
    ClipboardEdge,
    /// A selection, the scrollbar or a picture of the preview.
    Preview,
    /// A selection or a scrollbar of the editor.
    Editor,
    /// The host's panel or tab.
    Host(Holds),
}

impl App {
    /// The keys leave `from`, for the document. `false` if it had not got
    /// them.
    pub(super) fn leave_focus(&mut self, from: Focus) -> bool {
        let had = self.focus == from;
        if had {
            self.focus = Focus::Document;
        }
        had
    }

    /// The mouse is held for `grab` until the button goes up.
    pub(super) fn hold(&mut self, hwnd: HWND, grab: Grab) {
        self.grab = Some(grab);
        window::capture_mouse(hwnd);
    }

    /// Nothing is held any more.
    pub(super) fn release_grab(&mut self) {
        if self.grab.take().is_some() {
            window::release_capture();
        }
    }
}
