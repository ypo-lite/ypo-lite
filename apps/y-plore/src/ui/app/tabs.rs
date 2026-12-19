//! The window's tabs: the strip's events, opening, closing and moving tabs
//! between windows, the menu of a tab, and the list of tabs (with the previous
//! sessions and the windows closed lately).

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, WM_CLOSE};
use y_core::window;
use y_plore::model::Tab;
use y_plore::model::history::{Closed, Entry, TabSet, display_titles};
use y_plore::model::is_start;
use y_plore::msgs::{WM_TAB_COMMAND, WM_TAB_PICKED};
use y_plore::settings::{Loaded, NewTab};
use y_plore::state::{WindowState, history};

use crate::ui::frame::{SecondHalf, StripEvent, TabLabel};
use crate::ui::frameid::icon_key;
use crate::ui::instance::{self, Where};
use crate::ui::sidebar::{self, Sidebar};
use crate::ui::tabmenu::{self, Picked, TabCommand};
use crate::ui::toplevel::{self, Bounds};

use super::pane::Side;
use super::{App, local_minutes_now, session_when};

impl App {
    /// The strip and the window's title follow the tabs.
    pub(super) fn sync_strip(&mut self, hwnd: HWND) {
        self.sync_strip_labels(hwnd);
        let title = if is_start(self.tabs.active().location()) {
            toplevel::start_title()
        } else {
            self.tabs.active().title()
        };
        y_core::window::set_text(hwnd, &format!("{title} — Y-Plore"));
        // Every change of the tabs, and every navigation, comes through here.
        self.session_changed(hwnd);
    }

    /// The strip shows the tabs as they are (and which pane has the focus:
    /// the front icon of a pair).
    pub(super) fn sync_strip_labels(&mut self, hwnd: HWND) {
        let active = self.tabs.active_index();
        let places: Vec<String> = self
            .tabs
            .entries()
            .iter()
            .map(|entry| entry.tab.location().to_string())
            .collect();
        let labels: Vec<TabLabel> = display_titles(&places)
            .into_iter()
            .zip(places)
            .zip(self.tabs.entries())
            .enumerate()
            .map(|(index, ((title, path), entry))| TabLabel {
                // The start page's tab: `<start-page title>`.
                title: if is_start(&path) {
                    toplevel::start_title()
                } else {
                    title
                },
                icon_key: icon_key(&path),
                path,
                pinned: entry.pinned,
                full: false,
                modified: false,
                second: self.tabs.partner(index).map(|partner| {
                    let path = partner.tab.location().to_string();
                    SecondHalf {
                        title: if is_start(&path) {
                            toplevel::start_title()
                        } else {
                            partner.tab.title()
                        },
                        icon_key: icon_key(&path),
                        path,
                    }
                }),
                second_front: index == active && self.focus_side() == Side::Second,
                paired: self.tabs.partner_index(active) == Some(index)
                    || self.tabs.owner_of(active) == Some(index),
            })
            .collect();
        self.frame.set_tabs(hwnd, labels, active);
    }

    /// Writes down what the list shows into the active tab, before another
    /// tab takes the list over (or the active one closes).
    pub(super) fn remember_active_view(&mut self) {
        // The second pane's list, into the partner tab.
        self.remember_second_view();
        // The start page has no list to remember.
        if self.on_start() {
            return;
        }
        if let Some(view) = &self.main.view {
            let memory = view.capture();
            let index = self.tabs.active_index();
            if let Some(slot) = self.tabs.memory_mut(index) {
                *slot = memory;
            }
        }
    }

    /// The active tab is another one now: read its folder, and put back what
    /// it had selected and where it was scrolled to.
    pub(super) fn show_active_tab(&mut self, hwnd: HWND) {
        let memory = self
            .tabs
            .entries()
            .get(self.tabs.active_index())
            .map(|e| e.memory.clone())
            .unwrap_or_default();
        if let Some(view) = &mut self.main.view {
            view.restore(&memory, true);
        }
        self.settled = None;
        self.notice = None;
        // The keyboard goes to the main pane's list: so does the focus pane.
        self.focus = super::pane::Side::Main;
        self.show(hwnd);
        // Its partner, if it has one, beside it; else the second pane goes.
        self.show_second(hwnd, true);
    }

    pub(super) fn switch_to_tab(&mut self, hwnd: HWND, index: usize) {
        if index == self.tabs.active_index() || index >= self.tabs.len() {
            return;
        }
        self.remember_active_view();
        self.tabs.activate(index);
        self.show_active_tab(hwnd);
    }

    /// A new tab on `location`, shown as the settings say (`<list layout
    /// spacing>`): not opened from the list, so it takes nothing of the tab
    /// shown.
    pub(super) fn fresh_tab(&self, location: &str) -> Tab {
        Tab::new(location)
            .with_display(self.settings.new_tab_display)
            .with_folders_first(self.settings.folders_first)
    }

    /// Where a new tab opens, as the settings say.
    fn new_tab_location(&self) -> String {
        match &self.settings.new_tab {
            NewTab::SameFolder => self.tabs.active().location().to_string(),
            NewTab::Home => std::env::var("USERPROFILE")
                .unwrap_or_else(|_| self.tabs.active().location().to_string()),
            NewTab::Path(path) => path.clone(),
            NewTab::Start => y_plore::model::START.to_string(),
        }
    }

    /// Ctrl+T or the `+`: a new tab, after all the others, which becomes the
    /// one shown.
    pub(super) fn new_tab(&mut self, hwnd: HWND) {
        let location = self.new_tab_location();
        self.remember_active_view();
        self.tabs.open_last(self.fresh_tab(&location));
        self.show_active_tab(hwnd);
    }

    pub(super) fn close_tab(&mut self, hwnd: HWND, index: usize) {
        let was_active = index == self.tabs.active_index();
        if was_active {
            self.remember_active_view();
        }
        match self.tabs.close(index) {
            Closed::Window => {
                // The last tab: the window goes with it.
                y_core::window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            Closed::Tab(_) if was_active => self.show_active_tab(hwnd),
            Closed::Tab(_) => self.sync_strip(hwnd),
            // A pinned tab stays until it is unpinned.
            Closed::Pinned => {}
        }
    }

    pub(super) fn reopen_tab(&mut self, hwnd: HWND) {
        if self.tabs.can_reopen() {
            self.remember_active_view();
            self.tabs.reopen();
            self.show_active_tab(hwnd);
        }
    }

    /// A new tab on `path`; in front if `activate`.
    pub(super) fn open_in_tab(&mut self, hwnd: HWND, path: &str, activate: bool) {
        if activate {
            self.remember_active_view();
        }
        self.tabs.open(self.fresh_tab(path), activate);
        if activate {
            self.show_active_tab(hwnd);
        } else {
            self.sync_strip(hwnd);
        }
    }

    /// Several folders each in a new tab, in their order, after the active
    /// one; the first in front if `foreground`.
    pub(super) fn open_folders_in_tabs(
        &mut self,
        hwnd: HWND,
        folders: &[String],
        foreground: bool,
    ) {
        if folders.is_empty() {
            return;
        }
        let first = self.tabs.active_index() + 1;
        // Opened from the list: shown as it is.
        let display = self.tabs.active().display();
        let folders_first = self.tabs.active().folders_first();
        for folder in folders.iter().rev() {
            self.tabs.open(
                Tab::new(folder)
                    .with_display(display)
                    .with_folders_first(folders_first),
                false,
            );
        }
        if foreground {
            self.switch_to_tab(hwnd, first);
        } else {
            self.sync_strip(hwnd);
        }
    }

    /// A right-click on a tab: its menu (modal, so after this handler, and
    /// what was chosen comes back with `WM_TAB_COMMAND`).
    fn tab_menu(&mut self, hwnd: HWND, index: usize, x: i32, y: i32) {
        let at = window::to_screen(hwnd, POINT { x, y });
        let pinned = self.tabs.entries().get(index).is_some_and(|e| e.pinned);
        let mut enabled = tabmenu::enabled(index, self.tabs.len(), pinned, self.tabs.can_reopen());
        enabled.favourite = self
            .tabs
            .entries()
            .get(index)
            .is_some_and(|entry| self.is_favourite(entry.tab.location()));
        enabled.shelved = self
            .tabs
            .entries()
            .get(index)
            .is_some_and(|entry| toplevel::is_shelved(entry.tab.location()));
        enabled.pair = self.pair_menu(index);
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let chosen = tabmenu::context(hwnd, at, &enabled);
            y_core::window::post(
                hwnd,
                WM_TAB_COMMAND,
                WPARAM(chosen.map_or(0, |c| c.id())),
                LPARAM(index as isize),
            );
        });
    }

    pub(super) fn on_tab_command(&mut self, hwnd: HWND, command: TabCommand, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        match command {
            TabCommand::Close => self.close_tab(hwnd, index),
            TabCommand::CloseOthers | TabCommand::CloseRight => {
                self.remember_active_view();
                let before = self.tabs.active_id();
                if command == TabCommand::CloseOthers {
                    self.tabs.close_others(index);
                } else {
                    self.tabs.close_right(index);
                }
                if self.tabs.active_id() == before {
                    self.sync_strip(hwnd);
                } else {
                    self.show_active_tab(hwnd);
                }
            }
            TabCommand::Duplicate => {
                self.remember_active_view();
                if self.tabs.duplicate(index).is_some() {
                    self.show_active_tab(hwnd);
                }
            }
            TabCommand::TogglePin => {
                // The list is not touched: the tab only changes place.
                let pinned = self.tabs.entries()[index].pinned;
                if pinned {
                    self.tabs.unpin(index);
                } else {
                    self.tabs.pin(index);
                }
                self.sync_strip(hwnd);
            }
            TabCommand::Reopen => self.reopen_tab(hwnd),
            TabCommand::DisplayAsSecond
            | TabCommand::MoveIntoSecond
            | TabCommand::OpenSecondHere
            | TabCommand::ShowSecondTab
            | TabCommand::HideSecondTab
            | TabCommand::SplitPair
            | TabCommand::CloseSecond => self.on_pair_command(hwnd, command, index),
            TabCommand::Favourite => {
                let folder = self.tabs.entries()[index].tab.location().to_string();
                self.toggle_favourite(hwnd, &folder);
            }
            TabCommand::Shelf => {
                let folder = self.tabs.entries()[index].tab.location().to_string();
                self.toggle_shelf(hwnd, &folder);
            }
            TabCommand::Look => {
                let folder = self.tabs.entries()[index].tab.location().to_string();
                let anchor = self.frame.tab_anchor(hwnd, index);
                self.open_look_picker(hwnd, &folder, anchor);
            }
            TabCommand::NewWindow => {
                if index == self.tabs.active_index() {
                    self.remember_active_view();
                }
                let entry = self.tabs.entries()[index].clone();
                if self.remove_tab(hwnd, index) {
                    self.open_window(
                        hwnd,
                        TabSet::from_entry(entry),
                        Some(toplevel::beside(hwnd)),
                    );
                }
            }
        }
    }

    /// A window of its own for `tabs`, placed by `bounds` (or by the system).
    /// It has this window's settings and `--stats`; what was wrong in the
    /// configuration file was said once, here.
    pub(super) fn open_window(
        &mut self,
        hwnd: HWND,
        tabs: TabSet,
        bounds: Option<Bounds>,
    ) -> Option<HWND> {
        let loaded = Loaded {
            settings: self.settings.clone(),
            warnings: Vec::new(),
            malformed: false,
            kept: Default::default(),
        };
        // It opens with this window's sidebar.
        let pane = self.sidebar.as_ref().map_or(self.pane, Sidebar::pane);
        match toplevel::open(tabs, bounds, self.stats, loaded, pane) {
            Ok(opened) => Some(opened),
            Err(error) => {
                self.notice = Some(format!("Could not open a window: {error}"));
                self.update_status(hwnd);
                None
            }
        }
    }

    /// A second start handed over `folder` (or none): a new tab here or a
    /// new window beside this one (`<instance open>`), which comes to the
    /// front. This is the most recently active window.
    pub(super) fn on_instance_open(&mut self, hwnd: HWND, folder: Option<String>) {
        // A window waiting to close gets this only when no other is shown.
        // With no folder asked for, showing it again answers the request.
        if self.closing {
            self.keep_open(hwnd);
            if folder.is_none() {
                y_core::window::set_foreground(hwnd);
                return;
            }
        }
        let (folder, select) = match folder {
            Some(handed) => match handed.split_once('|') {
                Some((folder, name)) => (Some(folder.to_string()), Some(name.to_string())),
                None => (Some(handed), None),
            },
            None => (None, None),
        };
        let place = instance::where_to(
            self.settings.instance_open,
            toplevel::count(),
            folder.is_some(),
        );
        let front = match (place, folder) {
            (Where::NewTab, Some(folder)) => {
                self.open_in_tab(hwnd, &folder, true);
                Some(hwnd)
            }
            (_, folder) => {
                let location = folder.unwrap_or_else(|| self.new_tab_location());
                self.open_window(
                    hwnd,
                    TabSet::new(self.fresh_tab(&location)),
                    Some(toplevel::beside(hwnd)),
                )
            }
        };
        if let Some(front) = front {
            match select {
                // This window is at hand; another is sent it, before any of
                // its listing is read.
                Some(name) if front == hwnd => self.select_name(&name),
                Some(name) => toplevel::select_name(front, name),
                None => {}
            }
            // SAFETY: our own window; the second start allowed us the front.
            unsafe {
                if IsIconic(front).as_bool() {
                    y_core::window::show(front, SW_RESTORE);
                }
                y_core::window::set_foreground(front);
            }
        }
    }

    /// Ctrl+N: a new window beside this one, on the folder a new tab would
    /// show (`<tabs new-tab>`).
    pub(super) fn new_window(&mut self, hwnd: HWND) {
        let location = self.new_tab_location();
        self.open_window(
            hwnd,
            TabSet::new(self.fresh_tab(&location)),
            Some(toplevel::beside(hwnd)),
        );
    }

    /// Takes tab `index` out of this window (it went to another one): not
    /// remembered as closed. `false` for the only tab, which stays.
    pub(super) fn remove_tab(&mut self, hwnd: HWND, index: usize) -> bool {
        let was_active = index == self.tabs.active_index();
        if self.tabs.take(index).is_none() {
            return false;
        }
        if was_active {
            self.show_active_tab(hwnd);
        } else {
            self.sync_strip(hwnd);
        }
        true
    }

    /// A click on the strip.
    fn on_strip_event(&mut self, hwnd: HWND, event: StripEvent) {
        match event {
            StripEvent::Activate(index) => self.switch_to_tab(hwnd, index),
            StripEvent::Close(index) => self.close_tab(hwnd, index),
            StripEvent::NewTab => self.new_tab(hwnd),
            // y-plore's strip has no app button.
            StripEvent::Menu(..) => {}
            StripEvent::ListTabs(x, y) => self.list_tabs(hwnd, x, y),
            StripEvent::QuickJump => self.open_quick_jump(hwnd),
            StripEvent::TabMenu(index, x, y) => self.tab_menu(hwnd, index, x, y),
            StripEvent::Moved(from, to) => {
                // The strip has moved it already (and slides the others).
                self.tabs.move_tab(from, to);
            }
            StripEvent::CopyLeft(source, origin) => {
                self.tabs.insert_copy(source, origin);
                self.sync_strip(hwnd);
            }
            StripEvent::DropOut {
                index,
                target,
                at,
                grab_dx,
                copy,
            } => self.drop_out(hwnd, index, target, at, grab_dx, copy),
        }
    }

    /// The chevron: a menu of every tab, what was closed and the previous
    /// sessions, to pick one. A modal menu, so
    /// it starts once this handler has returned, and tells us what was
    /// picked with a posted message.
    fn list_tabs(&mut self, hwnd: HWND, x: i32, y: i32) {
        let at = window::to_screen(hwnd, POINT { x, y });
        let titled = |e: &Entry| (e.tab.title(), e.tab.location().to_string());
        let (closed_windows, sessions) = toplevel::history();
        let now = local_minutes_now();
        // The second panes hidden from the strip (moved in), under their owner.
        let seconds = (0..self.tabs.len())
            .filter(|&i| self.tabs.partner_index(i).is_none())
            .filter_map(|i| {
                let partner = self.tabs.partner(i)?;
                Some((
                    i,
                    self.tabs.entries()[i].tab.title(),
                    partner.tab.title(),
                    partner.tab.location().to_string(),
                ))
            })
            .collect();
        let list = tabmenu::ListMenu {
            tabs: self.tabs.entries().iter().map(titled).collect(),
            seconds,
            active: self.tabs.active_index(),
            closed_tabs: self.tabs.closed_tabs().map(titled).collect(),
            closed_windows: closed_windows
                .iter()
                .map(|w| {
                    let title = w
                        .tabs
                        .get(w.active)
                        .map_or_else(String::new, |e| e.tab.title());
                    (title, history::window_summary(w))
                })
                .collect(),
            sessions: sessions
                .iter()
                .map(|s| (session_when(s.ended, now), history::summary(s)))
                .collect(),
        };
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let picked = tabmenu::pick(hwnd, at, &list);
            y_core::window::post(
                hwnd,
                WM_TAB_PICKED,
                WPARAM(picked.map_or(0, Picked::id)),
                LPARAM(0),
            );
        });
    }

    /// Something of the tab-list menu was picked: a tab, a closed tab, a
    /// closed window, a previous session.
    pub(super) fn on_list_pick(&mut self, hwnd: HWND, picked: Picked) {
        match picked {
            Picked::Tab(index) => self.switch_to_tab(hwnd, index),
            Picked::Second(index) => self.show_tab_pane(hwnd, index, true),
            Picked::ClosedTab(nth) => {
                self.remember_active_view();
                if self.tabs.reopen_closed(nth).is_some() {
                    self.show_active_tab(hwnd);
                }
            }
            Picked::ClosedWindow(nth) => {
                if let Some(window) = toplevel::take_closed(nth) {
                    self.reopen_window(hwnd, window);
                }
            }
            Picked::Session(nth) => {
                // Its windows join this session, where they were, and its
                // shelf joins this one.
                let session = toplevel::take_previous(nth).unwrap_or_default();
                if !session.shelf.is_empty() {
                    sidebar::shelf_changed(hwnd);
                }
                for window in session.windows {
                    self.reopen_window(hwnd, window);
                }
            }
        }
    }

    /// A window of an earlier time (closed, or of a previous session) opens
    /// again where it was, with its tabs.
    fn reopen_window(&mut self, hwnd: HWND, window: WindowState) {
        let Some(tabs) = TabSet::restored(window.tabs, window.active) else {
            return;
        };
        let loaded = Loaded {
            settings: self.settings.clone(),
            warnings: Vec::new(),
            malformed: false,
            kept: Default::default(),
        };
        if let Err(error) =
            toplevel::open_restored(tabs, window.place, self.stats, loaded, window.pane)
        {
            self.notice = Some(format!("Could not open a window: {error}"));
            self.update_status(hwnd);
        }
    }

    pub(super) fn take_strip_event(&mut self, hwnd: HWND) {
        if let Some(event) = self.frame.take_event() {
            self.on_strip_event(hwnd, event);
        }
    }
}
