//! The panes of the list (dual pane, `docs/design/dual-pane.md`): what each
//! list of the window owns, and which messages say which pane they are for.
//!
//! The **main** pane always exists; the **second** one shows the partner tab
//! of a pair, made the first time a pair is shown (dual-pane plan, step 3).
//! A list, its lister, its watcher and its drop target cannot say which pane
//! they belong to, so the second pane's post the main pane's messages under
//! other numbers (`msgs.rs`, "The second pane"); `WM_NOTIFY`, `WM_CONTEXTMENU`
//! and `WM_LIST_MIDDLE` carry the list's window instead.

use std::time::Instant;
use y_plore::settings::Narrow;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Ole::IDropTarget;
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
use windows::core::Result;
use y_core::window;
use y_plore::msgs::{
    WM_CHANGED, WM_CHANGED_SECOND, WM_LIST_DRAG, WM_LIST_DRAG_SECOND, WM_LISTED, WM_LISTED_SECOND,
};

use super::{App, WATCH_TIMER, WATCH_TIMER_SECOND};
use y_plore::shell::dragdrop::{self, RoutedTarget};
use y_plore::shell::watch::Watcher;

use crate::ui::startpage::StartPage;
use crate::ui::view::View;

/// Which of the two panes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Main,
    Second,
}

impl Side {
    /// The other pane.
    pub(super) fn other(self) -> Side {
        match self {
            Side::Main => Side::Second,
            Side::Second => Side::Main,
        }
    }

    /// What its lister posts.
    fn listed(self) -> u32 {
        match self {
            Side::Main => WM_LISTED,
            Side::Second => WM_LISTED_SECOND,
        }
    }

    /// What its list's drop target sends.
    fn drag(self) -> u32 {
        match self {
            Side::Main => WM_LIST_DRAG,
            Side::Second => WM_LIST_DRAG_SECOND,
        }
    }

    /// What its folder watcher posts.
    fn changed(self) -> u32 {
        match self {
            Side::Main => WM_CHANGED,
            Side::Second => WM_CHANGED_SECOND,
        }
    }

    /// The timer that waits for its folder's changes to stop coming.
    pub(super) fn watch_timer(self) -> usize {
        match self {
            Side::Main => WATCH_TIMER,
            Side::Second => WATCH_TIMER_SECOND,
        }
    }

    /// The pane a message of the list's is for: [`WM_LIST_DRAG`] and the
    /// like. (`WM_LISTED` has an arm per pane: the main pane's listing feeds
    /// the window's tree and status.)
    pub(super) fn of_drag(msg: u32) -> Option<Side> {
        [Side::Main, Side::Second]
            .into_iter()
            .find(|side| side.drag() == msg)
    }

    pub(super) fn of_changed(msg: u32) -> Option<Side> {
        [Side::Main, Side::Second]
            .into_iter()
            .find(|side| side.changed() == msg)
    }

    pub(super) fn of_watch_timer(id: usize) -> Option<Side> {
        [Side::Main, Side::Second]
            .into_iter()
            .find(|side| side.watch_timer() == id)
    }
}

/// What one list of the window owns.
#[derive(Default)]
pub(super) struct ListPane {
    /// Made in `WM_CREATE` for the main pane.
    pub view: Option<View>,
    /// Tells the window when the folder shown changes on disk.
    pub watcher: Option<Watcher>,
    /// The folder the watcher is set on.
    pub watched: String,
    /// When the last change was reported, until it has been read.
    pub dirty: Option<Instant>,
    /// The list's drop target (see `on_list_drag`), held while it is
    /// registered.
    _drop_target: Option<IDropTarget>,
    /// The start page, made the first time the pane's tab shows it; shown in
    /// the list's place while that tab is on `start:`.
    pub start: Option<StartPage>,
}

/// The width of the divider between the two panes, at 100 %.
pub(super) const DIVIDER: f32 = 6.0;
/// The focus pane's border, at 100 %: both panes keep room for it.
pub(super) const BORDER: f32 = 2.0;
/// The narrowest a pane gets while there is room for both, at 100 %.
pub(super) const MIN_PANE: f32 = 240.0;

/// How `total` pixels are shared between the main pane, the divider and the
/// second pane: the widths of the main and of the second pane. `share` is
/// the main pane's part of what the panes get, in thousandths; each keeps
/// What gives way in a window `room` wide (the git panel left out) for a
/// sidebar `side` wide and two panes that need `need` (both at their least
/// and the divider), under `rule`: (the sidebar hides, the second pane
/// hides). Nothing while there is room, or no second pane is wanted.
pub(super) fn narrow(rule: Narrow, pair: bool, room: i32, side: i32, need: i32) -> (bool, bool) {
    if !pair || room - side >= need {
        return (false, false);
    }
    match rule {
        Narrow::Sidebar => (side > 0, room < need),
        Narrow::Second => (false, true),
        Narrow::Nothing => (false, false),
    }
}

/// `min` while there is room for both, else they share what there is in that
/// proportion. (What hides when even that is too narrow is step 10's.)
pub(super) fn split_widths(total: i32, share: u16, divider: i32, min: i32) -> (i32, i32) {
    let room = (total - divider).max(0);
    let wanted = (i64::from(room) * i64::from(share.min(1000)) / 1000) as i32;
    let main = if room >= 2 * min {
        wanted.clamp(min, room - min)
    } else {
        wanted
    };
    (main, room - main)
}

/// The share (thousandths) that puts the divider's middle at `x`, for a list
/// area from `left`, `total` wide.
pub(super) fn share_at(x: i32, left: i32, total: i32, divider: i32) -> u16 {
    let room = (total - divider).max(1);
    let main = (x - left - divider / 2).clamp(0, room);
    (i64::from(main) * 1000 / i64::from(room)) as u16
}

impl ListPane {
    /// Makes the list of pane `side`, its watcher and its drop target.
    pub fn create(window: HWND, dpi: u32, side: Side) -> Result<Self> {
        let view = View::new(
            window,
            dpi,
            true,
            side.listed(),
            crate::ui::toplevel::looks_in,
        )?;
        if side == Side::Second {
            // Shown once its tab is placed.
            window::show(view.hwnd(), SW_HIDE);
        }
        let target = RoutedTarget::create(window, side.drag());
        dragdrop::register(view.hwnd(), &target);
        Ok(Self {
            view: Some(view),
            watcher: Some(Watcher::new(window, side.changed())),
            watched: String::new(),
            dirty: None,
            _drop_target: Some(target),
            start: None,
        })
    }

    /// Puts the list and the start page there.
    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        if let Some(view) = &self.view {
            view.place(x, y, width, height);
        }
        if let Some(start) = &self.start {
            start.place(x, y, width, height);
        }
    }

    /// The start page while it is shown.
    pub fn shown_start(&self) -> Option<&StartPage> {
        self.start.as_ref().filter(|start| start.is_shown())
    }

    /// Whether `hwnd` is this pane's list.
    pub fn is_list(&self, hwnd: HWND) -> bool {
        self.view.as_ref().is_some_and(|view| view.hwnd() == hwnd)
    }

    /// Sets the watcher on `folder`, unless it is on it already.
    pub fn watch(&mut self, folder: &str) {
        if self.watched != folder
            && let Some(watcher) = &mut self.watcher
        {
            watcher.watch(folder);
            self.watched = folder.to_string();
        }
    }
}

impl App {
    pub(super) fn pane(&self, side: Side) -> Option<&ListPane> {
        match side {
            Side::Main => Some(&self.main),
            Side::Second => self.second.as_ref(),
        }
    }

    pub(super) fn pane_mut(&mut self, side: Side) -> Option<&mut ListPane> {
        match side {
            Side::Main => Some(&mut self.main),
            Side::Second => self.second.as_mut(),
        }
    }

    /// The pane whose list is `hwnd`.
    pub(super) fn side_of_list(&self, hwnd: HWND) -> Option<Side> {
        [Side::Main, Side::Second]
            .into_iter()
            .find(|&side| self.pane(side).is_some_and(|pane| pane.is_list(hwnd)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_panes_share_the_width_and_keep_their_minimum_while_they_can() {
        assert_eq!(split_widths(1006, 500, 6, 240), (500, 500));
        assert_eq!(
            split_widths(1006, 900, 6, 240),
            (760, 240),
            "the second keeps its minimum"
        );
        assert_eq!(split_widths(1006, 0, 6, 240), (240, 760));
        assert_eq!(
            split_widths(406, 750, 6, 240),
            (300, 100),
            "too narrow: in proportion"
        );
        assert_eq!(split_widths(0, 500, 6, 240), (0, 0));
    }

    #[test]
    fn a_narrow_window_hides_what_the_setting_says_first() {
        // 1000 wide, a sidebar of 200, two panes need 500.
        assert_eq!(
            narrow(Narrow::Sidebar, true, 1000, 200, 500),
            (false, false)
        );
        assert_eq!(
            narrow(Narrow::Sidebar, false, 600, 200, 500),
            (false, false),
            "one pane"
        );
        assert_eq!(narrow(Narrow::Sidebar, true, 600, 200, 500), (true, false));
        assert_eq!(
            narrow(Narrow::Sidebar, true, 400, 200, 500),
            (true, true),
            "then the pane"
        );
        assert_eq!(
            narrow(Narrow::Sidebar, true, 400, 0, 500),
            (false, true),
            "no sidebar shown"
        );
        assert_eq!(narrow(Narrow::Second, true, 600, 200, 500), (false, true));
        assert_eq!(narrow(Narrow::Nothing, true, 400, 200, 500), (false, false));
    }

    #[test]
    fn the_divider_dragged_gives_the_share_back() {
        let (main, _) = split_widths(1006, 640, 6, 240);
        // The divider's middle is `main + 3` from the area's left.
        assert_eq!(share_at(100 + main + 3, 100, 1006, 6), 640);
        assert_eq!(share_at(0, 100, 1006, 6), 0);
        assert_eq!(share_at(5000, 100, 1006, 6), 1000);
    }
}
