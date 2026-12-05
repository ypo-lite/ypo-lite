//! The second pane on screen (dual pane, `docs/design/dual-pane-plan.md`,
//! step 3): the partner tab of the tab shown, in a list (or a start page) of
//! its own beside the main one, the divider between them, and the commands
//! that make and end pairs.
//!
//! The second pane is the partner tab shown in another place: it shows what
//! that tab shows, a folder or the start page, and what its list showed is
//! kept in that tab when another tab is shown, as the main pane's is.
//! What acts on which pane (its own keys and menu, the focus pane) comes with
//! steps 4 and 5.

use y_plore::quickjump::{Item as JumpItem, Source as JumpSource, Target as JumpTarget};
use y_plore::settings::favourites;

use crate::ui::toplevel;
use std::time::Instant;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{InvalidateRect, ScreenToClient};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, ReleaseCapture, SetCapture, SetFocus,
};
use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNA, ShowWindow};
use y_plore::model::tabs::{DEFAULT_SPLIT, Entry, Second, ViewMemory};
use y_plore::model::{Tab, is_start};

use y_plore::shell::fileops::Job;

use crate::ui::sidebar;
use crate::ui::startpage::StartPage;
use crate::ui::tabmenu::{PairMenu, TabCommand};
use crate::ui::view::View;

use y_core::window::client_size;

use super::App;
use super::pane::{self, ListPane, Side, share_at};

/// Where the divider is, as the last layout put it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Divider {
    pub rect: RECT,
    /// The list area it divides: its left edge and its width.
    pub left: i32,
    pub total: i32,
    /// Each pane's room, its border included.
    pub main: RECT,
    pub second: RECT,
}

fn contains(rect: &RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

/// What a pair command says with two panes switched off.
const PAIRS_OFF: &str = "Two panes are off: <second-pane enabled> in y-plore.xml";

impl App {
    /// Whether the tab shown has a second pane.
    pub(super) fn paired(&self) -> bool {
        self.tabs.partner(self.tabs.active_index()).is_some()
    }

    /// What the menu of tab `index` offers of the second pane (DP3).
    pub(super) fn pair_menu(&self, index: usize) -> PairMenu {
        let active = self.tabs.active_index();
        if !self.settings.second_pane_enabled {
            PairMenu::None
        } else if index != active {
            if self.tabs.can_pair(active, index) {
                PairMenu::Candidate
            } else {
                PairMenu::None
            }
        } else if self.tabs.partner(active).is_some() {
            PairMenu::Owner {
                inside: self.tabs.partner_index(active).is_none(),
            }
        } else if self.tabs.owner_of(active).is_none() {
            PairMenu::CanOpen
        } else {
            PairMenu::None
        }
    }

    /// A second pane's entry of a tab's menu, on tab `index`.
    pub(super) fn on_pair_command(&mut self, hwnd: HWND, command: TabCommand, index: usize) {
        self.remember_active_view();
        let active = self.tabs.active_index();
        let done = match command {
            TabCommand::DisplayAsSecond => self.tabs.pair(active, index, false),
            TabCommand::MoveIntoSecond => self.tabs.pair(active, index, true),
            TabCommand::OpenSecondHere => self.tabs.open_second_here(index),
            TabCommand::ShowSecondTab => self.tabs.show_partner_tab(index),
            TabCommand::HideSecondTab => self.tabs.hide_partner_tab(index),
            TabCommand::SplitPair => self.tabs.split_pair(index),
            TabCommand::CloseSecond => self.tabs.close_second(index),
            _ => false,
        };
        if done {
            // A new pair shows both panes.
            if matches!(
                command,
                TabCommand::DisplayAsSecond
                    | TabCommand::MoveIntoSecond
                    | TabCommand::OpenSecondHere
            ) {
                self.tabs.set_second_off(active, false);
            }
            // A new pair starts on the main pane.
            self.focus = Side::Main;
            self.sync_strip(hwnd);
            self.show_second(hwnd, true);
        }
    }

    /// A pair command by its key (`<keys>`), on the tab shown: what its
    /// menu entry does, or, where the menu would not offer it, why not.
    pub(super) fn pair_shortcut(&mut self, hwnd: HWND, command: TabCommand) {
        let active = self.tabs.active_index();
        let refused = if !self.settings.second_pane_enabled {
            Some(PAIRS_OFF)
        } else if self.tabs.owner_of(active).is_some() {
            Some("This tab is shown in another tab's second pane")
        } else {
            match (command, self.paired()) {
                (TabCommand::OpenSecondHere, true) => Some("This tab has a second pane already"),
                (TabCommand::SplitPair | TabCommand::CloseSecond, false) => {
                    Some("This tab has no second pane")
                }
                _ => None,
            }
        };
        if let Some(why) = refused {
            self.notice = Some(why.to_string());
            self.update_status(hwnd);
            return;
        }
        self.on_pair_command(hwnd, command, active);
        self.session_changed(hwnd);
    }

    /// `Ctrl+Alt+P` (`into_other` false: a tab picked goes into this tab's
    /// second pane) and `Ctrl+Alt+O` (true: this tab goes into the second
    /// pane of a tab picked): quick jump's box, over the tabs of this window
    /// that can pair so (keys plan, step 6). Enter displays, Alt+Enter moves
    /// in.
    pub(super) fn pick_tab_to_pair(&mut self, hwnd: HWND, into_other: bool) {
        let refused = |app: &mut App, why: &str| {
            app.notice = Some(why.to_string());
            app.update_status(hwnd);
        };
        if !self.settings.second_pane_enabled {
            return refused(self, PAIRS_OFF);
        }
        let me = self.tabs.active_index();
        let items: Vec<JumpItem> = (0..self.tabs.len())
            .filter(|&other| {
                if into_other {
                    self.tabs.can_pair(other, me)
                } else {
                    self.tabs.can_pair(me, other)
                }
            })
            .map(|index| {
                let path = self.tabs.entries()[index].tab.location();
                let name = if y_plore::model::is_start(path) {
                    toplevel::start_title()
                } else {
                    favourites::default_name(path)
                };
                JumpItem {
                    source: JumpSource::Tab,
                    name,
                    folder: path.to_string(),
                    target: JumpTarget::Tab {
                        window: hwnd.0 as isize,
                        index,
                    },
                }
            })
            .collect();
        if items.is_empty() {
            return refused(
                self,
                if self.tabs.owner_of(me).is_some() {
                    "This tab is shown in another tab's second pane"
                } else {
                    "No other tab can pair with this one"
                },
            );
        }
        let words = if into_other {
            (
                "Show this tab in the second pane of…",
                "This tab into the second pane of   ·   Enter: display   ·   Alt+Enter: move in",
            )
        } else {
            (
                "Show in this tab's second pane…",
                "Into this tab's second pane   ·   Enter: display   ·   Alt+Enter: move in",
            )
        };
        self.pair_picker = Some(into_other);
        let settings = self.settings.quick_jump;
        if let Some(navbar) = &mut self.navbar {
            navbar.open_jump(items, settings, Some(words));
        }
    }

    /// The pair picker chose tab `index`: it becomes the second pane of the
    /// tab shown, or the tab shown its (`into_other`); moved in with Alt.
    /// The pair is shown, on its main pane.
    pub(super) fn on_pair_picked(&mut self, hwnd: HWND, index: usize, into_other: bool, alt: bool) {
        self.remember_active_view();
        let me = self.tabs.active_index();
        let (owner, partner) = if into_other { (index, me) } else { (me, index) };
        let Some(owner_id) = self.tabs.entries().get(owner).map(|entry| entry.id) else {
            return;
        };
        if !self.tabs.pair(owner, partner, alt) {
            self.notice = Some("These two tabs cannot pair any more".to_string());
            self.update_status(hwnd);
            return;
        }
        let Some(owner) = self
            .tabs
            .entries()
            .iter()
            .position(|entry| entry.id == owner_id)
        else {
            return;
        };
        self.tabs.set_second_off(owner, false);
        self.tabs.activate(owner);
        self.show_active_tab(hwnd);
        self.session_changed(hwnd);
    }

    /// *Open in second pane* on a folder of the list: the second pane goes
    /// there, made (moved in) if there was none.
    pub(super) fn open_in_second(&mut self, hwnd: HWND, folder: &str) {
        self.remember_active_view();
        let active = self.tabs.active_index();
        let made = self.tabs.partner(active).is_none() && self.tabs.open_second_here(active);
        let Some(partner) = self.tabs.partner_mut(active) else {
            // The tab shown is another tab's second pane: it has none (DP1).
            self.notice = Some("This tab is shown in another tab's second pane".to_string());
            self.update_status(hwnd);
            return;
        };
        if partner.tab.go_to(folder) || made {
            partner.memory = ViewMemory::default();
        }
        // Asked for: a second pane hidden by hand shows again.
        self.tabs.set_second_off(active, false);
        self.sync_strip(hwnd);
        self.show_second(hwnd, false);
    }

    /// The second pane's tab goes to `path` (a folder opened in it, its
    /// start page's tile).
    pub(super) fn navigate_second(&mut self, hwnd: HWND, path: &str) {
        self.second_moves(hwnd, |tab| tab.go_to(path));
    }

    /// The second pane's tab moves as `how` says (`Tab::up`, `Tab::go_back`,
    /// ...); if it did, the pane shows where it went.
    pub(super) fn second_moves(&mut self, hwnd: HWND, how: impl FnOnce(&mut Tab) -> bool) {
        let active = self.tabs.active_index();
        let Some(partner) = self.tabs.partner_mut(active) else {
            return;
        };
        if how(&mut partner.tab) {
            self.sync_strip(hwnd);
            self.show_second(hwnd, false);
        }
    }

    // --- Each pane's tab and list -------------------------------------------

    /// The tab pane `side` shows: the tab shown, or its partner.
    pub(super) fn tab_of(&self, side: Side) -> Option<&Tab> {
        match side {
            Side::Main => Some(self.tabs.active()),
            Side::Second => self
                .tabs
                .partner(self.tabs.active_index())
                .map(|entry| &entry.tab),
        }
    }

    pub(super) fn tab_of_mut(&mut self, side: Side) -> Option<&mut Tab> {
        match side {
            Side::Main => Some(self.tabs.active_mut()),
            Side::Second => {
                let active = self.tabs.active_index();
                self.tabs.partner_mut(active).map(|entry| &mut entry.tab)
            }
        }
    }

    /// Pane `side`'s list.
    pub(super) fn view_of(&self, side: Side) -> Option<&View> {
        self.pane(side)?.view.as_ref()
    }

    pub(super) fn view_of_mut(&mut self, side: Side) -> Option<&mut View> {
        self.pane_mut(side)?.view.as_mut()
    }

    /// Both lists painted again (the marks of a cut or a copy changed).
    pub(super) fn repaint_views(&self) {
        for side in [Side::Main, Side::Second] {
            if let Some(view) = self.view_of(side) {
                view.repaint();
            }
        }
    }

    /// The second pane shows the partner of the tab shown, or goes away if
    /// it has none. `restore`: what its list showed comes back (another tab
    /// is shown, a pair was just made), else it is read as it is.
    pub(super) fn show_second(&mut self, hwnd: HWND, restore: bool) {
        let active = self.tabs.active_index();
        let paired = self.tabs.partner(active).is_some();
        if let Some(navbar) = &mut self.navbar {
            navbar.set_pair(paired);
        }
        // Hidden by hand, or for lack of room: one pane.
        self.narrow_second = self.narrow_now(hwnd).1;
        let shown = self.second_wanted() && !self.narrow_second;
        let Some(partner) = self.tabs.partner(active).filter(|_| shown) else {
            // What its list showed is kept, to come back with it.
            self.remember_second_view();
            self.hide_second();
            // Its repository, if no other pane shows it, stops being watched.
            self.git_rows(hwnd);
            self.layout(hwnd);
            self.update_status(hwnd);
            self.repaint_lists(hwnd);
            return;
        };
        let location = partner.tab.location().to_string();
        let (sort, display) = (partner.tab.sort(), partner.tab.display());
        let memory = partner.memory.clone();
        if self.second.is_none() && !self.make_second(hwnd) {
            return;
        }
        let (scale, colors) = (self.frame.scale(), self.frame.palette());
        let Some(pane) = self.second.as_mut() else {
            return;
        };
        self.second_visible = true;
        if is_start(&location) {
            if pane.start.is_none() {
                match StartPage::create(hwnd, scale, colors, true) {
                    Ok(start) => pane.start = Some(start),
                    Err(error) => {
                        self.notice = Some(format!("The start page failed: {}", error.message()));
                        self.update_status(hwnd);
                        return;
                    }
                }
            }
            if let Some(start) = &pane.start {
                if !start.is_shown() {
                    start.reset();
                }
                start.set_groups(sidebar::start_page());
                start.show(true);
            }
            if let Some(view) = &pane.view {
                // SAFETY: our own child.
                let _ = unsafe { ShowWindow(view.hwnd(), SW_HIDE) };
            }
        } else {
            if let Some(start) = pane.shown_start() {
                start.show(false);
            }
            if let Some(view) = &mut pane.view {
                view.set_display(display);
                if restore {
                    view.restore(&memory, false);
                }
                view.show(&location, sort);
                // SAFETY: our own child.
                let _ = unsafe { ShowWindow(view.hwnd(), SW_SHOWNA) };
            }
            pane.watch(&location);
        }
        self.layout(hwnd);
        self.sync_focus_look();
        self.git_look(hwnd, Side::Second);
        self.sync_display(hwnd);
        self.update_status(hwnd);
        self.repaint_lists(hwnd);
    }

    // --- The focus pane -----------------------------------------------------

    /// The pane that selection commands, the filter box and the View button
    /// act on: the main one while there is one pane.
    pub(super) fn focus_side(&self) -> Side {
        if self.divider.is_some() {
            self.focus
        } else {
            Side::Main
        }
    }

    /// The pane at the client point, while there are two.
    pub(super) fn pane_at(&self, x: i32, y: i32) -> Option<Side> {
        let divider = self.divider?;
        if contains(&divider.main, x, y) {
            Some(Side::Main)
        } else if contains(&divider.second, x, y) {
            Some(Side::Second)
        } else {
            None
        }
    }

    /// Whether pane `side` shows a folder (two panes, and not its start page).
    pub(super) fn shows_folder(&self, side: Side) -> bool {
        self.divider.is_some()
            && self
                .pane(side)
                .is_some_and(|pane| pane.view.is_some() && pane.shown_start().is_none())
    }

    /// `F7` / `F8`, *Copy to other pane* / *Move to other pane*: pane
    /// `side`'s selection goes into the other pane's folder (`move_`: moved).
    /// The other pane selects what arrived; the focus pane stays. With one
    /// pane, nothing.
    pub(super) fn send_to_other_pane(&mut self, hwnd: HWND, side: Side, move_: bool) {
        let other = side.other();
        if !self.shows_folder(side) || !self.shows_folder(other) {
            return;
        }
        let (Some(from), Some(to)) = (self.view_of(side), self.view_of(other)) else {
            return;
        };
        let items = from.selected_paths();
        let deleted = from.only_deleted_selected();
        let (here, dest) = (from.dir().to_string(), to.dir().to_string());
        self.notice = if items.is_empty() {
            Some(if deleted {
                "Deleted: it is not on disk".to_string()
            } else {
                "Nothing is selected".to_string()
            })
        } else if here.eq_ignore_ascii_case(&dest) {
            Some("Both panes show this folder".to_string())
        } else {
            None
        };
        if self.notice.is_some() {
            self.update_status(hwnd);
            return;
        }
        if move_ {
            self.submit(hwnd, Job::Move { items, dest });
        } else {
            self.submit(hwnd, Job::Copy { items, dest });
        }
    }

    /// The pane under the mouse pointer, while there are two.
    pub(super) fn pane_under_pointer(&self, hwnd: HWND) -> Option<Side> {
        let mut at = y_core::monitor::cursor_position().ok()?;
        // SAFETY: converts for our own window.
        let _ = unsafe { ScreenToClient(hwnd, &mut at) };
        self.pane_at(at.x, at.y)
    }

    /// `side` becomes the focus pane (a click in it, `Tab`, `F6`): its
    /// border, the look of both selections and the filter box follow.
    pub(super) fn set_focus_pane(&mut self, hwnd: HWND, side: Side) {
        if self.focus == side {
            return;
        }
        self.focus = side;
        self.sync_focus_look();
        self.sync_filter_box();
        // The View button shows the focus pane's display; Esc in the bar
        // gives the keyboard back to its list.
        self.sync_display(hwnd);
        // The notice and the bright text go with the focus pane; its icon
        // comes in front on the tab.
        self.update_status(hwnd);
        self.sync_strip_labels(hwnd);
        let list = self.view_of(side).map(View::hwnd);
        if let (Some(navbar), Some(list)) = (&mut self.navbar, list) {
            navbar.set_refocus(list);
        }
        self.repaint_lists(hwnd);
    }

    /// Each list paints its selection as the focus pane's or not, while there
    /// are two; as the keyboard says, while there is one.
    fn sync_focus_look(&mut self) {
        let two = self.divider.is_some();
        let focus = self.focus;
        for (side, pane) in [
            (Side::Main, Some(&mut self.main)),
            (Side::Second, self.second.as_mut()),
        ] {
            if let Some(view) = pane.and_then(|p| p.view.as_mut()) {
                view.set_emphasis(two.then_some(side == focus));
            }
        }
    }

    /// The window in pane `side`'s place: its start page while it is shown,
    /// else its list.
    pub(super) fn pane_window(&self, side: Side) -> Option<HWND> {
        let pane = self.pane(side)?;
        match pane.shown_start() {
            Some(start) => Some(start.hwnd()),
            None => pane.view.as_ref().map(|view| view.hwnd()),
        }
    }

    /// `Tab` in a list: the keyboard and the focus pane go to the other one,
    /// while there are two.
    pub(super) fn other_pane(&mut self, hwnd: HWND) {
        if self.divider.is_none() {
            return;
        }
        self.focus_pane_keyboard(hwnd, self.focus.other());
    }

    /// Pane `side` gets the keyboard and becomes the focus pane.
    pub(super) fn focus_pane_keyboard(&mut self, hwnd: HWND, side: Side) {
        self.set_focus_pane(hwnd, side);
        if let Some(window) = self.pane_window(side) {
            // SAFETY: our own child.
            let _ = unsafe { SetFocus(Some(window)) };
        }
    }

    /// Whether the tab shown wants its second pane: it has one, not hidden
    /// by hand.
    pub(super) fn second_wanted(&self) -> bool {
        let active = self.tabs.active_index();
        self.tabs.partner(active).is_some() && !self.tabs.entries()[active].second_off
    }

    /// What the window, as wide as it is, gives way now (`<second-pane
    /// narrow>`): (the sidebar hides, the second pane hides).
    pub(super) fn narrow_now(&self, hwnd: HWND) -> (bool, bool) {
        let (width, _) = client_size(hwnd);
        let scale = self.frame.scale();
        let side = self
            .sidebar
            .as_ref()
            .map_or(0, |sidebar| sidebar.wanted_width(width, scale));
        let panel = self.git_panel_width(hwnd);
        let divider = (pane::DIVIDER * scale).round() as i32;
        let min = (pane::MIN_PANE * scale).round() as i32;
        pane::narrow(
            self.settings.second_pane_narrow,
            self.second_wanted(),
            width - panel,
            side,
            2 * min + divider,
        )
    }

    /// The navbar's *Second pane* button (or its shortcut): the tab's second
    /// pane hidden or shown by hand; the pair stays, and so does the choice,
    /// in the session.
    pub(super) fn toggle_second(&mut self, hwnd: HWND) {
        if !self.paired() {
            return;
        }
        let active = self.tabs.active_index();
        let off = !self.tabs.entries()[active].second_off;
        if !self.tabs.set_second_off(active, off) {
            return;
        }
        self.show_second(hwnd, true);
        if !off && self.narrow_second {
            self.notice = Some("No room for the second pane: widen the window".to_string());
            self.update_status(hwnd);
        }
        self.session_changed(hwnd);
    }

    /// The second pane leaves the screen (its list keeps its folder until it
    /// is shown again: a pair shown again reads it anew). The keyboard, if it
    /// was there, goes to the main pane.
    fn hide_second(&mut self) {
        self.second_visible = false;
        let Some(pane) = &self.second else { return };
        let windows = [
            pane.view.as_ref().map(View::hwnd),
            pane.start.as_ref().map(StartPage::hwnd),
        ];
        // SAFETY: a plain query.
        let keyboard = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetFocus() };
        let had_keyboard = windows.contains(&Some(keyboard));
        if let Some(view) = &pane.view {
            // SAFETY: our own child.
            let _ = unsafe { ShowWindow(view.hwnd(), SW_HIDE) };
        }
        if let Some(start) = pane.shown_start() {
            start.show(false);
        }
        self.focus = Side::Main;
        if had_keyboard {
            self.focus_list();
        }
    }

    /// Makes the second pane's list, the first time a pair is shown, with
    /// what the main one was given.
    fn make_second(&mut self, hwnd: HWND) -> bool {
        match ListPane::create(hwnd, self.frame.dpi(), Side::Second) {
            Ok(mut pane) => {
                if let Some(view) = &mut pane.view {
                    view.apply_theme(&self.ux, self.frame.is_dark());
                }
                self.second = Some(pane);
                self.apply_hidden_columns();
                true
            }
            Err(error) => {
                self.notice = Some(format!("The second pane failed: {}", error.message()));
                self.update_status(hwnd);
                false
            }
        }
    }

    /// The list area (and the divider) is painted again.
    fn repaint_lists(&self, hwnd: HWND) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }

    /// What the second pane's list shows, if it shows the partner of the tab
    /// shown (not its start page, nor another folder while it reads).
    fn second_memory(&self) -> Option<ViewMemory> {
        let partner = self.tabs.partner(self.tabs.active_index())?;
        let view = self.second.as_ref()?.view.as_ref()?;
        let location = partner.tab.location();
        (!is_start(location) && view.dir().eq_ignore_ascii_case(location)).then(|| view.memory())
    }

    /// Writes into the partner what the second pane's list shows, before
    /// another tab is shown or the pair changes.
    pub(super) fn remember_second_view(&mut self) {
        let active = self.tabs.active_index();
        if let Some(memory) = self.second_memory()
            && let Some(partner) = self.tabs.partner_mut(active)
        {
            partner.memory = memory;
        }
    }

    /// The same, into `tabs`, a copy of the window's tabs for the session.
    pub(super) fn second_into(&self, tabs: &mut [Entry]) {
        let Some(memory) = self.second_memory() else {
            return;
        };
        let active = self.tabs.active_index();
        let shown = match tabs.get_mut(active).and_then(|e| e.second.as_mut()) {
            Some(Second::Inside(partner)) => {
                partner.memory = memory;
                return;
            }
            Some(Second::Shown(id)) => *id,
            None => return,
        };
        if let Some(partner) = tabs.iter_mut().find(|e| e.id == shown) {
            partner.memory = memory;
        }
    }

    // --- The divider --------------------------------------------------------

    /// Whether the client point is on the divider.
    pub(super) fn on_divider(&self, x: i32, y: i32) -> bool {
        self.divider.is_some_and(|d| {
            x >= d.rect.left && x < d.rect.right && y >= d.rect.top && y < d.rect.bottom
        })
    }

    /// A press on the divider: a drag starts, or a double click puts it back
    /// in the middle. Whether it was on it.
    pub(super) fn divider_down(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        if !self.on_divider(x, y) {
            return false;
        }
        // SAFETY: a plain query.
        let double = u128::from(unsafe { GetDoubleClickTime() });
        let now = Instant::now();
        if self
            .divider_click
            .is_some_and(|at| now.duration_since(at).as_millis() <= double)
        {
            self.divider_click = None;
            self.tabs.set_split(self.tabs.active_index(), DEFAULT_SPLIT);
            self.layout(hwnd);
            self.update_status(hwnd);
            self.repaint_lists(hwnd);
            self.session_changed(hwnd);
            return true;
        }
        self.divider_click = Some(now);
        self.dividing = true;
        // SAFETY: our own window.
        unsafe { SetCapture(hwnd) };
        true
    }

    /// The divider follows the pointer while it is dragged. Whether it is.
    pub(super) fn divider_move(&mut self, hwnd: HWND, x: i32) -> bool {
        if !self.dividing {
            return false;
        }
        if let Some(d) = self.divider {
            let width = d.rect.right - d.rect.left;
            let share = share_at(x, d.left, d.total, width);
            self.tabs.set_split(self.tabs.active_index(), share);
            self.layout(hwnd);
            self.update_status(hwnd);
            self.repaint_lists(hwnd);
        }
        true
    }

    /// The drag ends. Whether there was one.
    pub(super) fn divider_up(&mut self, hwnd: HWND) -> bool {
        if !self.dividing {
            return false;
        }
        self.dividing = false;
        // SAFETY: lets go of our own capture.
        let _ = unsafe { ReleaseCapture() };
        self.session_changed(hwnd);
        true
    }
}
