//! What an application adds around the editor, and how the two talk: the
//! [`Host`] the window calls, the [`Room`] it takes of it, and the tabs of its
//! own. `y-dit`, the editor alone, is [`NoHost`]. The window's side of it is
//! `app/host_window.rs`.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::HDC;
use y_core::frame::{Frame, Palette};
use y_textedit::{Area, LineChange};

/// What the editor calls on the application around it. Every method may be
/// left out.
pub trait Host {
    /// The command line's argument, before there is a window: `true` if it is
    /// the host's to open (a project's folder). It is then not opened as a
    /// file, and this start gets a window of its own instead of handing over
    /// to a running one.
    fn argument(&mut self, _path: &Path) -> bool {
        false
    }

    /// The folder the window is for, once [`Host::argument`] was asked: it
    /// then keeps a session of its own, and a second start for the same folder
    /// shows this window.
    fn workspace(&self) -> Option<PathBuf> {
        None
    }

    /// The window is closing for good: the time to write what is its own,
    /// in `state` if the window is for a folder.
    fn closing(&mut self, _state: Option<&Path>) {}

    /// The settings were read (at the start, and again when the file
    /// changes): its own sections, [`crate::identity::names::Names::host_sections`].
    fn settings(&mut self, _cx: &mut Cx, _sections: &[crate::config::HostSection]) {}

    /// The window exists.
    fn created(&mut self, _cx: &mut Cx) {}

    /// A message of its own ([`crate::identity::HOST_MESSAGES`]), or of a
    /// shared component it put in the window
    /// ([`crate::identity::SHARED_MESSAGES`]).
    fn message(&mut self, _cx: &mut Cx, _msg: u32, _wparam: usize, _lparam: isize) {}

    /// A timer of its own, one of [`crate::identity::HOST_TIMERS`].
    fn timer(&mut self, _cx: &mut Cx, _id: usize) {}

    /// Paints its panel, [`Room::panel`] wide: all of `area`, in one go (from
    /// a buffer). The editor draws nothing there.
    fn paint_panel(&mut self, _cx: &mut Cx, _hdc: HDC, _area: Area) {}

    /// The mouse on its panel, or held by it.
    fn panel_mouse(&mut self, _cx: &mut Cx, _mouse: Mouse) {}

    /// A key while its panel has the keys ([`Cx::has_keys`]) that no command
    /// took. `false` if it does nothing with it.
    fn panel_key(&mut self, _cx: &mut Cx, _key: u16) -> bool {
        false
    }

    /// A character typed there.
    fn panel_character(&mut self, _cx: &mut Cx, _unit: u16) {}

    /// Part `place` of [`Room::parts`] was clicked.
    fn status_click(&mut self, _cx: &mut Cx, _place: usize) {}

    /// What the margin of the file at `path` marks as changed; asked at
    /// each paint, so it answers from what it has. `hwnd` is the window to
    /// paint again once it knows more.
    fn line_changes(&mut self, _hwnd: HWND, _path: &Path) -> Option<Rc<[LineChange]>> {
        None
    }

    /// Whether its command `place` (see `Names::commands`) has something to
    /// act on.
    fn can_run(&self, _place: u16) -> bool {
        true
    }

    /// Its command `place` was asked for.
    fn run(&mut self, _cx: &mut Cx, _place: u16) {}
}

/// An editor alone.
pub struct NoHost;

impl Host for NoHost {}

/// A tab of the host's: what it shows where the text would be, drawn by it or
/// held in child windows of the editor's.
///
/// Its methods take `&self` (it keeps what changes in cells): a child window
/// sends messages while the tab is being called, and they come back to it.
pub trait HostTab {
    /// Which icon the strip shows (see `FrameIdentity::tab_icon`).
    fn icon_key(&self) -> u64;

    /// Draws the tab: all of `area`, as [`Host::paint_panel`] does, but for
    /// what its child windows cover.
    fn paint(&self, cx: &mut Cx, hdc: HDC, area: Area);

    /// The mouse on it, or held by it.
    fn mouse(&self, _cx: &mut Cx, _area: Area, _mouse: Mouse) {}

    /// A key that no command took. `false` if it does nothing with it.
    fn key(&self, _cx: &mut Cx, _key: u16) -> bool {
        false
    }

    /// A character typed on it.
    fn character(&self, _cx: &mut Cx, _unit: u16) {}

    /// It is the one shown, in `area`: its child windows are made or placed
    /// there. Called again when the area changes.
    fn shown(&self, _cx: &mut Cx, _area: Area) {}

    /// Another tab is shown, or it is closing: its child windows are hidden.
    /// What it owns is destroyed when it is dropped.
    fn hidden(&self, _cx: &mut Cx) {}

    /// The editor's window has the keyboard while this tab is shown: a child
    /// window that is to have it takes it.
    fn focus(&self, _cx: &mut Cx) {}

    /// A `WM_NOTIFY` that is not the editor's, with its `lparam`; `None` if
    /// it is from none of the tab's child windows. Asked of every tab of the
    /// host's, shown or not.
    fn notify(&self, _cx: &mut Cx, _lparam: isize) -> Option<isize> {
        None
    }

    /// A menu was asked for on a child window (`WM_CONTEXTMENU`), with what
    /// the message carried.
    fn context_menu(&self, _cx: &mut Cx, _wparam: usize, _lparam: isize) {}
}

/// What the mouse did, in the window's pixels. From `Down` to `Up` or `Lost`
/// whoever was pressed on holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    /// The pointer moved.
    Move {
        /// From the window's left.
        x: i32,
        /// From the window's top.
        y: i32,
    },
    /// The left button went down.
    Down {
        /// From the window's left.
        x: i32,
        /// From the window's top.
        y: i32,
    },
    /// The left button went up.
    Up {
        /// From the window's left.
        x: i32,
        /// From the window's top.
        y: i32,
    },
    /// The right button went up.
    RightUp {
        /// From the window's left.
        x: i32,
        /// From the window's top.
        y: i32,
    },
    /// The wheel turned over it.
    Wheel {
        /// From the window's left.
        x: i32,
        /// From the window's top.
        y: i32,
        /// As Windows gives it: 120 a notch, positive away from the user.
        delta: i16,
    },
    /// The pointer went elsewhere.
    Leave,
    /// Another window took the mouse.
    Lost,
}

/// A side of the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Side {
    /// The left.
    #[default]
    Left,
    /// The right.
    Right,
}

/// What the application around the editor takes of the window.
#[derive(Default)]
pub struct Room {
    /// The width of its panel, between the strip and the status bar, in
    /// device-independent pixels.
    pub panel: f32,
    /// The side its panel is on.
    pub side: Side,
    /// Its parts of the status bar, before the document's.
    pub parts: Vec<String>,
}

/// What the host asks of the editor, done when its call returns.
pub enum Ask {
    /// Show this file, in its tab or a new one.
    OpenFile(PathBuf),
    /// A new tab of its own, shown.
    OpenTab {
        /// What the strip shows.
        title: String,
        /// What the tab's tooltip says.
        path: String,
        /// What the tab shows.
        tab: Rc<dyn HostTab>,
        /// First, and neither closed, unpinned nor moved: a project's own
        /// tab, which also previews files ([`Ask::Preview`]). There is one: a second takes its place. Shown only if
        /// there is nothing else to show.
        fixed: bool,
    },
    /// Close the window if it has nothing of the user's: no document but an
    /// untouched "Untitled", and tabs of the host's.
    CloseIfIdle,
    /// A card to choose a file of the host's, empty until [`Ask::Files`]
    /// fills it; the keys of its command `opener` close it.
    ChooseFile {
        /// The place of the command in `Names::commands`.
        opener: u16,
    },
    /// The files of the card [`Ask::ChooseFile`] opened, if it is still
    /// there: paths from `root`. The one chosen is shown.
    Files {
        /// The folder the paths are from.
        root: PathBuf,
        /// What is listed, in this order while nothing is typed.
        files: Vec<String>,
    },
    /// Show the fixed tab, if there is one, with the host's content.
    ShowFixedTab,
    /// Show this file in the fixed tab, or in its own tab if it has one. The
    /// keys stay where they are. An edit, or [`Ask::OpenFile`], keeps it.
    Preview(PathBuf),
    /// Show a file with a stretch of its text selected: in the fixed tab, as
    /// [`Ask::Preview`], or in its own.
    ShowMatch {
        /// The file.
        path: PathBuf,
        /// From and to where, in bytes of its text in UTF-8, without a mark.
        place: (u64, u64),
        /// In a tab of its own, with the keys.
        open: bool,
    },
    /// What the fixed tab is called while it has the host's content.
    TitleFixedTab {
        /// What the strip shows.
        title: String,
        /// What the tab's tooltip says.
        path: String,
    },
    /// Said in the status bar until the next key.
    Notice(String),
    /// Its panel takes the keys, from the text or the clipboard's list.
    FocusPanel,
    /// Its panel gives them back, if it has them.
    FocusText,
}

/// What a call gives the host. A change to the room is shown once it asks the
/// window to paint.
pub struct Cx<'a> {
    /// The editor's window.
    pub hwnd: HWND,
    /// Where what is the workspace's own is kept, if the window is for one
    /// ([`Host::workspace`]). The folder may not be there yet.
    pub state: Option<PathBuf>,
    /// Physical pixels per device-independent one.
    pub scale: f32,
    /// The window's colours.
    pub colors: Palette,
    /// What the host takes of the window, to change.
    pub room: &'a mut Room,
    has_keys: bool,
    asks: Vec<Ask>,
}

impl<'a> Cx<'a> {
    pub(crate) fn new(hwnd: HWND, frame: &Frame, room: &'a mut Room, has_keys: bool) -> Self {
        Self {
            hwnd,
            state: crate::session::workspace::get().map(|ours| ours.state.clone()),
            scale: frame.scale(),
            colors: frame.palette(),
            room,
            has_keys,
            asks: Vec::new(),
        }
    }

    /// Whether the host's panel has the keys: a press on it gives it them,
    /// and it can ask for them or give them back ([`Ask`]).
    #[must_use]
    pub fn has_keys(&self) -> bool {
        self.has_keys
    }

    /// What the host asked, for the editor to do now that the call is over.
    pub(crate) fn into_asks(self) -> Vec<Ask> {
        self.asks
    }

    /// Asks `ask` of the editor.
    pub fn ask(&mut self, ask: Ask) {
        self.asks.push(ask);
    }
}
