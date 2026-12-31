//! The windows of the process (phase 2, slice 6): opening one, keeping the
//! list of them (the process ends with the last), and telling ours apart.
//! Every window runs on the one UI thread, with its own [`App`].
//!
//! The list is also the session (phase 4, slice 1): each window reports what
//! it holds when that changes ([`changed`]), and the state is handed to the
//! state file's writer. A window closed while others stay leaves the
//! session and is kept as a closed window (slice 2); the last one stays in
//! it, so the next start brings it back. *Exit* (Ctrl+Shift+Q) closes every
//! window and keeps them all; so does the end of the Windows session
//! (`WM_ENDSESSION`: the state is written at once, see [`flush`]). The
//! closed windows and the previous sessions are kept here too, for the
//! tab-list menu to offer.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, GetClassNameW, GetWindowPlacement, GetWindowRect, IsIconic, IsWindowVisible,
    IsZoomed, SHOW_WINDOW_CMD, SW_SHOW, SW_SHOWMAXIMIZED, SendMessageW, WINDOW_EX_STYLE,
    WINDOWPLACEMENT, WM_CLOSE, WPF_RESTORETOMAXIMIZED, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW,
};
use windows::core::Result;
use y_core::resources::{IconSize, app_icon_or_stock};
use y_core::window::{self, WindowIcons, WindowSpec, post_box};
use y_plore::look::{Look, Looks};
use y_plore::model::history::{Second, TabSet};
use y_plore::msgs::{WM_GIT_CHOICES, WM_RECENT, WM_SELECT_NAME, WM_STATE_FAILED};
use y_plore::settings::{Favourite, Loaded};
use y_plore::state::store::Writer;
use y_plore::state::{Pane, Place, Session, State, WindowState, history, recent, shelf};
use y_plore::vcs::session::Choices;

use crate::ui::app::App;
use crate::ui::settings_watch::{self, WM_SETTINGS_APPLY};
use crate::ui::sidebar;
use crate::ui::stats::Stats;

/// The class of a y-plore window: how a dragged tab finds a strip to drop on,
/// in this process or another.
pub const CLASS: &str = y_plore::ipc::CLASS;

/// The windows open and what each last reported, the most recently active
/// last; the windows closed in the session; the previous sessions; the
/// recent folders; the writer of the state file.
struct Registry {
    /// A window already gone while exiting has a null handle: it stays in
    /// the session.
    windows: Vec<(HWND, Option<WindowState>)>,
    closed: Vec<WindowState>,
    previous: Vec<Session>,
    recent: Vec<String>,
    /// `<recent keep>`.
    recent_keep: usize,
    /// The shelf: one for the whole process (D5), kept with the session.
    shelf: Vec<String>,
    /// The folders given a look of their own (D11), and the looks the
    /// favourites have, which come first: both from `y-plore-folders.xml`.
    looks: Looks,
    favourite_looks: Vec<(String, Look)>,
    /// The columns of the file list the user hid (the header's menu), by
    /// their word: one choice for every window.
    hidden_columns: Vec<String>,
    /// `<start-page>`: its tab's title and look.
    start_title: String,
    start_look: Look,
    writer: Option<Writer>,
    /// git shown or hidden by `Ctrl+G` and the menu, for as long as the
    /// program runs.
    git_choices: Choices,
    /// `<session tree="yes">`: the state file has what each tab had open in
    /// the folder tree.
    keep_trees: bool,
    /// Exit was asked (Ctrl+Shift+Q): every window closes and stays in the
    /// session.
    exiting: bool,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = const {
        RefCell::new(Registry {
            windows: Vec::new(),
            closed: Vec::new(),
            previous: Vec::new(),
            recent: Vec::new(),
            recent_keep: 0,
            shelf: Vec::new(),
            looks: Looks { list: Vec::new() },
            favourite_looks: Vec::new(),
            hidden_columns: Vec::new(),
            start_title: String::new(),
            start_look: Look { icon: None, color: None },
            writer: None,
            git_choices: Choices::new(),
            keep_trees: false,
            exiting: false,
        })
    };
}

/// Now, in seconds since 1970 (UTC).
fn now() -> Option<u64> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs())
}

impl Registry {
    /// Hands the state to the writer (if the session is kept), the session
    /// marked as changed now.
    fn save(&self) {
        let Some(writer) = &self.writer else { return };
        // Who hears of it if the write fails: the most recently active.
        if let Some((hwnd, _)) = self.windows.iter().rev().find(|(w, _)| !w.0.is_null()) {
            TOLD.store(hwnd.0 as isize, Ordering::Relaxed);
        }
        let windows = self
            .windows
            .iter()
            .filter_map(|(_, state)| state.clone())
            .collect();
        let mut state = State {
            session: Session {
                windows,
                closed: self.closed.clone(),
                ended: now(),
                shelf: self.shelf.clone(),
            },
            previous: self.previous.clone(),
            recent: self.recent.clone(),
            hidden_columns: self.hidden_columns.clone(),
        };
        if !self.keep_trees {
            state.session.drop_trees();
            state.previous.iter_mut().for_each(Session::drop_trees);
        }
        writer.save(state);
    }
}

/// The window a failed write of the state file is told to.
static TOLD: AtomicIsize = AtomicIsize::new(0);

/// The writer of the state file could not write it, `why`; called on its
/// thread.
pub fn state_failed(why: String) {
    let hwnd = HWND(TOLD.load(Ordering::Relaxed) as _);
    if !hwnd.0.is_null() {
        // The window is gone: nobody to tell.
        let _ = post_box(hwnd, WM_STATE_FAILED, WPARAM(0), why);
    }
}

/// The session starts: from `state` (what [`y_plore::state::at_start`]
/// kept), written by `writer`, with `recent_keep` recent folders at most.
/// Before any window opens. Without it (never called) nothing is written.
pub fn begin_session(state: State, recent_keep: usize, writer: Writer) {
    REGISTRY.with_borrow_mut(|r| {
        r.closed = state.session.closed;
        r.shelf = state.session.shelf;
        r.hidden_columns = state.hidden_columns;
        r.previous = state.previous;
        r.recent = state.recent;
        r.recent.truncate(recent_keep);
        r.recent_keep = recent_keep;
        r.writer = Some(writer);
    });
}

/// A window shows `folder` (its listing ended well, and it was not already
/// what that window showed): the latest recent folder.
pub fn visited(folder: &str) {
    let changed = REGISTRY.with_borrow_mut(|r| {
        if r.recent_keep == 0
            || r.recent
                .first()
                .is_some_and(|f| f.eq_ignore_ascii_case(folder))
        {
            return false;
        }
        let keep = r.recent_keep;
        recent::visit(&mut r.recent, folder, keep);
        r.save();
        true
    });
    if changed {
        recent_changed();
    }
}

/// `folder` could not be opened: it leaves the recent folders.
pub fn unreachable(folder: &str) {
    forget_recent(folder);
}

/// `folder` leaves the recent folders (it failed, or the user removed it:
/// the start page's menu, `Shift+Delete` in quick jump).
pub fn forget_recent(folder: &str) {
    let changed = REGISTRY.with_borrow_mut(|r| {
        let before = r.recent.len();
        recent::forget(&mut r.recent, folder);
        let changed = r.recent.len() != before;
        if changed {
            r.save();
        }
        changed
    });
    if changed {
        recent_changed();
    }
}

/// No recent folder any more (the start page's menu); written at once.
pub fn clear_recent() {
    let changed = REGISTRY.with_borrow_mut(|r| {
        let changed = !r.recent.is_empty();
        r.recent.clear();
        if changed {
            r.save();
        }
        changed
    });
    if changed {
        recent_changed();
    }
}

/// `<recent keep>` as the settings say now: fewer are kept at once, and 0
/// stops remembering and forgets them all.
pub fn set_recent_keep(keep: usize) {
    let changed = REGISTRY.with_borrow_mut(|r| {
        r.recent_keep = keep;
        let changed = r.recent.len() > keep;
        if changed {
            r.recent.truncate(keep);
            r.save();
        }
        changed
    });
    if changed {
        recent_changed();
    }
}

/// Whether folders are remembered (`<recent keep>` above 0).
pub fn remembers_folders() -> bool {
    REGISTRY.with_borrow(|r| r.recent_keep > 0)
}

/// Every window is told that the recent folders changed.
fn recent_changed() {
    for window in windows() {
        y_core::window::post(window, WM_RECENT, WPARAM(0), LPARAM(0));
    }
}

/// `<start-page>` as the settings say now: its tab's title and look.
/// Whether that changed anything (the tabs are then drawn again).
pub fn set_start_page(title: &str, look: &Look) -> bool {
    let changed = REGISTRY.with_borrow_mut(|r| {
        let changed = r.start_title != title || r.start_look != *look;
        r.start_title = title.to_string();
        r.start_look = look.clone();
        changed
    });
    if changed {
        looks_changed();
    }
    changed
}

/// The text of a tab on `location`: the start page's title for it, else
/// the folder's (see `display_titles`).
pub fn start_title() -> String {
    REGISTRY.with_borrow(|r| {
        if r.start_title.is_empty() {
            "Start".to_string()
        } else {
            r.start_title.clone()
        }
    })
}

pub use y_plore::msgs::WM_LOOKS;

/// What a look draws may have changed: every window repaints.
pub fn looks_changed() {
    for window in windows() {
        y_core::window::post(window, WM_LOOKS, WPARAM(0), LPARAM(0));
    }
}

/// The columns of the file list the user hid, by their word (`size`).
pub fn hidden_columns() -> Vec<String> {
    REGISTRY.with_borrow(|r| r.hidden_columns.clone())
}

/// The user hid or showed a column (the header's menu): kept in the state
/// file, and every window's list follows (`WM_LOOKS`).
pub fn set_hidden_columns(hidden: Vec<String>) {
    let changed = REGISTRY.with_borrow_mut(|r| {
        let changed = r.hidden_columns != hidden;
        if changed {
            r.hidden_columns = hidden;
            r.save();
        }
        changed
    });
    if changed {
        looks_changed();
    }
}

/// The look `folder` has: the one it has as a favourite, else its own, else
/// none (the default look).
pub fn look_for(folder: &str) -> Look {
    REGISTRY.with_borrow(|r| {
        if y_plore::model::is_start(folder) {
            return r.start_look.clone();
        }
        r.favourite_looks
            .iter()
            .find(|(f, _)| shelf::same_folder(f, folder))
            .map(|(_, look)| look.clone())
            .or_else(|| r.looks.get(folder).cloned())
            .unwrap_or_default()
    })
}

/// The looks [`look_for`] would give the folders directly in `dir`, by name
/// in ASCII lower case: what the file list asks, once for all its rows.
pub fn looks_in(dir: &str) -> std::collections::HashMap<String, Look> {
    REGISTRY.with_borrow(|r| {
        y_plore::look::looks_in(dir, r.favourite_looks.iter().chain(&r.looks.list))
    })
}

/// `folder` (not a favourite) given `look` at once, before the folders'
/// file says so (the picker's click shows without waiting for the write and
/// the watcher). The windows are told.
pub fn set_look(folder: &str, look: Look) -> bool {
    let changed = REGISTRY.with_borrow_mut(|r| r.looks.set(folder, look));
    if changed {
        looks_changed();
    }
    changed
}

/// The favourite `folder` given `look` at once (before the file says so: the
/// picker's click shows without waiting for the write and the watcher).
pub fn set_favourite_look(folder: &str, look: Look) {
    let changed = REGISTRY.with_borrow_mut(|r| {
        let at = r
            .favourite_looks
            .iter()
            .position(|(f, _)| shelf::same_folder(f, folder));
        match (at, look.is_default()) {
            (Some(at), true) => {
                r.favourite_looks.remove(at);
                true
            }
            (Some(at), false) if r.favourite_looks[at].1 != look => {
                r.favourite_looks[at].1 = look;
                true
            }
            (None, false) => {
                r.favourite_looks.push((folder.to_string(), look));
                true
            }
            _ => false,
        }
    });
    if changed {
        looks_changed();
    }
}

/// `<session tree>` as the settings give it now: for what is written from
/// here on.
pub fn set_keep_trees(keep: bool) {
    REGISTRY.with_borrow_mut(|r| {
        if r.keep_trees != keep {
            r.keep_trees = keep;
            r.save();
        }
    });
}

/// The looks of the folders that are not favourites, as the folders' file
/// gives them now (see `settings_watch`): the windows are told if one
/// changed.
pub fn set_folder_looks(looks: &Looks) {
    let changed = REGISTRY.with_borrow_mut(|r| {
        let changed = r.looks != *looks;
        r.looks = looks.clone();
        changed
    });
    if changed {
        looks_changed();
    }
}

/// The looks of the favourites, as the settings give them now (see
/// `settings_watch`): the windows are told if one changed.
pub fn set_favourite_looks(favourites: &[Favourite]) {
    let looks: Vec<(String, Look)> = favourites
        .iter()
        .filter(|f| !f.look.is_default())
        .map(|f| (f.path.clone(), f.look.clone()))
        .collect();
    let changed = REGISTRY.with_borrow_mut(|r| {
        let changed = r.favourite_looks != looks;
        r.favourite_looks = looks;
        changed
    });
    if changed {
        looks_changed();
    }
}

/// The recent folders, the latest first.
pub fn recent() -> Vec<String> {
    REGISTRY.with_borrow(|r| r.recent.clone())
}

/// The tabs of the windows other than `me`, as each last reported them
/// (their folders, in order): the most recently active window first.
pub fn other_tabs(me: HWND) -> Vec<(HWND, Vec<String>)> {
    REGISTRY.with_borrow(|r| {
        r.windows
            .iter()
            .rev()
            .filter(|(hwnd, _)| *hwnd != me && shown(*hwnd))
            .filter_map(|(hwnd, state)| {
                let state = state.as_ref()?;
                let folders = state
                    .tabs
                    .iter()
                    .map(|e| e.tab.location().to_string())
                    .collect();
                Some((*hwnd, folders))
            })
            .collect()
    })
}

/// The second panes hidden from the strips of the windows other than `me`
/// (moved in, dual pane): the window, the owner's index, the owner's folder,
/// the second pane's folder.
pub fn other_hidden_seconds(me: HWND) -> Vec<(HWND, usize, String, String)> {
    REGISTRY.with_borrow(|r| {
        let mut found = Vec::new();
        for (hwnd, state) in r.windows.iter().rev() {
            if *hwnd == me || !shown(*hwnd) {
                continue;
            }
            let Some(state) = state else { continue };
            for (index, entry) in state.tabs.iter().enumerate() {
                if let Some(Second::Inside(partner)) = &entry.second {
                    found.push((
                        *hwnd,
                        index,
                        entry.tab.location().to_string(),
                        partner.tab.location().to_string(),
                    ));
                }
            }
        }
        found
    })
}

/// The shelf, in order.
pub fn shelf() -> Vec<String> {
    REGISTRY.with_borrow(|r| r.shelf.clone())
}

/// Whether `folder` is on the shelf.
pub fn is_shelved(folder: &str) -> bool {
    REGISTRY.with_borrow(|r| shelf::contains(&r.shelf, folder))
}

/// Changes the shelf with `change` (true: it changed), kept with the
/// session. The caller tells the windows (`sidebar::shelf_changed`).
fn change_shelf(change: impl FnOnce(&mut Vec<String>) -> bool) -> bool {
    REGISTRY.with_borrow_mut(|r| {
        let changed = change(&mut r.shelf);
        if changed {
            r.save();
        }
        changed
    })
}

/// `folder` put on the shelf (last). False if it was there.
pub fn shelve(folder: &str) -> bool {
    change_shelf(|shelf| shelf::put(shelf, folder))
}

/// `folder` taken off the shelf. False if it was not there.
pub fn unshelve(folder: &str) -> bool {
    change_shelf(|shelf| shelf::take(shelf, folder))
}

/// Shelf entry `from` moved to stand at `to`.
pub fn reorder_shelf(from: usize, to: usize) -> bool {
    change_shelf(|shelf| shelf::move_to(shelf, from, to))
}

/// What can be brought back, for the tab-list menu: the windows closed in
/// this session and the previous sessions, the latest first of each.
pub fn history() -> (Vec<WindowState>, Vec<Session>) {
    REGISTRY.with_borrow(|r| (r.closed.clone(), r.previous.clone()))
}

/// Takes closed window `nth` out of the history, to open it again.
pub fn take_closed(nth: usize) -> Option<WindowState> {
    REGISTRY.with_borrow_mut(|r| {
        (nth < r.closed.len()).then(|| {
            let window = r.closed.remove(nth);
            r.save();
            window
        })
    })
}

/// Takes previous session `nth` out of the history, to bring its windows
/// back (they join this session).
pub fn take_previous(nth: usize) -> Option<Session> {
    REGISTRY.with_borrow_mut(|r| {
        (nth < r.previous.len()).then(|| {
            let session = r.previous.remove(nth);
            // Its shelf joins this one (what is missing is added).
            shelf::merge(&mut r.shelf, &session.shelf);
            r.save();
            session
        })
    })
}

/// The session ends (after the message loop): what is still to be written
/// is written before this returns.
pub fn end_session() {
    let writer = REGISTRY.with_borrow_mut(|r| r.writer.take());
    drop(writer);
}

/// A window was created (`WM_CREATE`).
pub fn opened(hwnd: HWND) {
    REGISTRY.with_borrow_mut(|r| r.windows.push((hwnd, None)));
}

/// What window `hwnd` holds now. Written (later) if it changed.
pub fn changed(hwnd: HWND, state: WindowState) {
    REGISTRY.with_borrow_mut(|r| {
        let Some(slot) = r.windows.iter_mut().find(|(h, _)| *h == hwnd) else {
            return;
        };
        if slot.1.as_ref() != Some(&state) {
            slot.1 = Some(state);
            r.save();
        }
    });
}

/// Window `hwnd` became the active one: it is the most recent (opened last
/// at the next start, so it comes out on top).
pub fn activated(hwnd: HWND) {
    REGISTRY.with_borrow_mut(|r| {
        // While exiting, the windows left are activated in turn as the
        // others close: the order of the session stays as it was.
        if r.exiting {
            return;
        }
        if let Some(at) = r.windows.iter().position(|(h, _)| *h == hwnd) {
            let window = r.windows.remove(at);
            r.windows.push(window);
        }
    });
}

/// A window is gone (`WM_DESTROY`, after its last [`changed`]): whether it
/// was the last. The last one stays in the session; another leaves it, and
/// is remembered as closed if `remember` (not when its only tab went to
/// another window).
pub fn closed(hwnd: HWND, remember: bool) -> bool {
    REGISTRY.with_borrow_mut(|r| {
        if r.exiting {
            // It stays in the session; the process ends with the last.
            if let Some(slot) = r.windows.iter_mut().find(|(h, _)| *h == hwnd) {
                slot.0 = HWND::default();
            }
            r.save();
            return r.windows.iter().all(|(h, _)| h.is_invalid());
        }
        // Null handles: windows gone in an exit that was then called off.
        if r.windows.iter().filter(|(h, _)| !h.is_invalid()).count() <= 1 {
            r.save();
            return true;
        }
        if let Some(at) = r.windows.iter().position(|(h, _)| *h == hwnd) {
            let (_, state) = r.windows.remove(at);
            if let Some(state) = state.filter(|_| remember) {
                history::push_closed(&mut r.closed, state);
            }
        }
        r.save();
        false
    })
}

/// Whether a window is on screen (minimized too): false for one hidden
/// until its file operations end.
fn shown(hwnd: HWND) -> bool {
    // SAFETY: a plain query; a null or dead handle is not visible.
    unsafe { IsWindowVisible(hwnd) }.as_bool()
}

/// A window waiting to close is wanted again: an exit under way is off.
pub fn kept() {
    REGISTRY.with_borrow_mut(|r| r.exiting = false);
}

/// The most recently active window still open: one on screen, else one
/// waiting to close.
pub fn most_recent() -> Option<HWND> {
    REGISTRY.with_borrow(|r| {
        let open = || r.windows.iter().rev().map(|(h, _)| *h);
        open()
            .find(|&h| shown(h))
            .or_else(|| open().find(|h| !h.is_invalid()))
    })
}

/// `y-plore.xml` was read again (see `settings_watch`): what is the
/// process's is set here, and every window gets the settings
/// (`WM_SETTINGS_APPLY`); what is wrong is said by the most recently active
/// one only. A file that cannot be parsed changes nothing: it is only said.
pub fn settings_read(mut loaded: Loaded) {
    let front = most_recent();
    if !loaded.malformed {
        settings_watch::apply_process_wide(&mut loaded);
    }
    for hwnd in windows() {
        let mine = Loaded {
            warnings: if Some(hwnd) == front {
                std::mem::take(&mut loaded.warnings)
            } else {
                Vec::new()
            },
            ..loaded.clone()
        };
        let _ = post_box(hwnd, WM_SETTINGS_APPLY, WPARAM(0), mine);
    }
    // The favourites are checked again (a new one may not be a folder).
    if let Some(front) = front
        && !loaded.malformed
    {
        sidebar::refresh(front);
    }
}

/// The open windows.
pub fn windows() -> Vec<HWND> {
    REGISTRY.with_borrow(|r| {
        r.windows
            .iter()
            .map(|(h, _)| *h)
            .filter(|h| !h.is_invalid())
            .collect()
    })
}

/// What was chosen of showing git.
pub fn git_choices() -> Choices {
    REGISTRY.with_borrow(|r| r.git_choices.clone())
}

/// git shown or hidden for the repository at `root` (`None`: as the settings
/// say again), in every window.
pub fn set_git_choice(root: &str, shown: Option<bool>) {
    REGISTRY.with_borrow_mut(|r| r.git_choices.set(root, shown));
    for hwnd in windows() {
        y_core::window::post(hwnd, WM_GIT_CHOICES, WPARAM(0), LPARAM(0));
    }
}

/// How many windows are on screen.
pub fn count() -> usize {
    REGISTRY.with_borrow(|r| r.windows.iter().filter(|(h, _)| shown(*h)).count())
}

/// Exit (Ctrl+Shift+Q, the system menu): every window closes, and all of
/// them stay in the session (closing them one by one would keep only the
/// last), as a browser's Quit does.
pub fn exit() {
    let windows: Vec<HWND> = REGISTRY.with_borrow_mut(|r| {
        r.exiting = true;
        r.windows
            .iter()
            .map(|(h, _)| *h)
            .filter(|h| !h.is_invalid())
            .collect()
    });
    for hwnd in windows {
        y_core::window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
    }
}

/// Windows is ending the session (`WM_ENDSESSION`): the state is written
/// now, not after the usual delay, since the process may be ended as soon
/// as the message is answered. Each window calls it after its last
/// [`changed`].
pub fn flush() {
    REGISTRY.with_borrow(|r| {
        r.save();
        if let Some(writer) = &r.writer {
            writer.flush();
        }
    });
}

/// Where window `hwnd` is, for the session. `normal` is its last rectangle
/// neither maximized nor minimized, kept by the caller: updated here when
/// the window is so, used when it is not.
pub fn place(hwnd: HWND, normal: &mut Option<RECT>) -> Option<Place> {
    // SAFETY: queries on our own window.
    let (zoomed, iconic) = unsafe { (IsZoomed(hwnd).as_bool(), IsIconic(hwnd).as_bool()) };
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: our own window, a sized structure.
    let _ = unsafe { GetWindowPlacement(hwnd, &mut placement) };
    if !zoomed && !iconic {
        let mut rect = RECT::default();
        // SAFETY: our own window.
        if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
            *normal = Some(rect);
        }
    }
    // Before the first normal rectangle (a window opened maximized), the
    // one Windows keeps, in workspace coordinates: near enough.
    let rect = normal.unwrap_or(placement.rcNormalPosition);
    let maximized = zoomed || (iconic && placement.flags.contains(WPF_RESTORETOMAXIMIZED));
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    (w > 0 && h > 0).then_some(Place {
        x: rect.left,
        y: rect.top,
        w,
        h,
        maximized,
    })
}

/// Whether `hwnd` is one of our windows (the message loop gives it the
/// window-wide shortcuts).
pub fn is_ours(hwnd: HWND) -> bool {
    let mut buffer = [0u16; 64];
    // SAFETY: a plain query into a buffer of ours.
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length]) == CLASS
}

/// Where a window goes: its top-left corner and size, or the system's
/// default place.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// Has `window`, another than the one handling a message now, select `name`
/// once listed. Sent, not posted: it is there before the listing's answers.
pub fn select_name(window: HWND, name: String) {
    let boxed = Box::into_raw(Box::new(name));
    // SAFETY: our own window, on this thread; it takes the box.
    unsafe {
        SendMessageW(window, WM_SELECT_NAME, None, Some(LPARAM(boxed as isize)));
    }
}

/// Opens and shows a window holding `tabs`.
pub fn open(
    tabs: TabSet,
    bounds: Option<Bounds>,
    stats: Option<Stats>,
    loaded: Loaded,
    pane: Pane,
) -> Result<HWND> {
    let (position, size) = bounds.map_or(
        (
            (CW_USEDEFAULT, CW_USEDEFAULT),
            (CW_USEDEFAULT, CW_USEDEFAULT),
        ),
        |b| ((b.x, b.y), (b.w, b.h)),
    );
    show(tabs, position, size, SW_SHOW, stats, loaded, pane)
}

/// Opens a window of the last session where it was, maximized if it was. A
/// place that is on no monitor now (one unplugged) keeps its size and the
/// system places the window.
pub fn open_restored(
    tabs: TabSet,
    place: Option<Place>,
    stats: Option<Stats>,
    loaded: Loaded,
    pane: Pane,
) -> Result<HWND> {
    let Some(p) = place else {
        return open(tabs, None, stats, loaded, pane);
    };
    let rect = RECT {
        left: p.x,
        top: p.y,
        right: p.x + p.w,
        bottom: p.y + p.h,
    };
    // SAFETY: a plain query.
    let on_screen = !unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONULL) }.is_invalid();
    // Created right where it goes, so it has that monitor's DPI from the
    // start (moved there after, it would be scaled on the way).
    let position = if on_screen {
        (p.x, p.y)
    } else {
        (CW_USEDEFAULT, CW_USEDEFAULT)
    };
    let command = if p.maximized {
        SW_SHOWMAXIMIZED
    } else {
        SW_SHOW
    };
    show(tabs, position, (p.w, p.h), command, stats, loaded, pane)
}

fn show(
    tabs: TabSet,
    position: (i32, i32),
    size: (i32, i32),
    command: SHOW_WINDOW_CMD,
    stats: Option<Stats>,
    loaded: Loaded,
    pane: Pane,
) -> Result<HWND> {
    // The taskbar's name for the window; the tab shows the short one.
    let title = format!("{} — Y-Plore", tabs.active().title());
    let spec = WindowSpec::new(CLASS, &title)
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
        .with_icons(WindowIcons {
            large: Some(app_icon_or_stock(IconSize::Large)),
            small: Some(app_icon_or_stock(IconSize::Small)),
        })
        .with_bounds(position, size);
    let hwnd = window::create(&spec, Box::new(App::new(tabs, stats, loaded, pane)))?;
    y_core::window::show(hwnd, command);
    Ok(hwnd)
}

/// The size of `hwnd` when not maximized (a new window takes it).
pub fn restored_size(hwnd: HWND) -> (i32, i32) {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: our own window, a sized structure.
    let _ = unsafe { GetWindowPlacement(hwnd, &mut placement) };
    let r = placement.rcNormalPosition;
    ((r.right - r.left).max(400), (r.bottom - r.top).max(300))
}

/// A window beside `hwnd` (Ctrl+N, "Move to new window"): a little down and
/// right of it, its restored size.
pub fn beside(hwnd: HWND) -> Bounds {
    let mut rect = RECT::default();
    // SAFETY: our own window.
    let _ = unsafe { GetWindowRect(hwnd, &mut rect) };
    let offset = (32 * y_core::window::dpi(hwnd) / 96) as i32;
    let (w, h) = restored_size(hwnd);
    Bounds {
        x: rect.left + offset,
        y: rect.top + offset,
        w,
        h,
    }
}
