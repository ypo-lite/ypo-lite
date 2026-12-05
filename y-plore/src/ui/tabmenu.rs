//! The menu of all the tabs (the chevron button of the strip): one entry per
//! tab, its folder's name and, right-aligned, its path; the active tab is
//! ticked. Below them, what can be brought back (phase 4, D10): *Recently
//! closed* (this window's closed tabs, then the windows closed in this
//! session) and *Previous sessions*, each a submenu. A native popup menu,
//! so it follows the system theme and scrolls by itself when there are many
//! tabs. Modal: start it through `y_core::window::defer`.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, HMENU, MF_CHECKED, MF_GRAYED, MF_POPUP,
    MF_SEPARATOR, MF_STRING, SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
};
use windows::core::PCWSTR;
use y_plore::controls::text::wide;

/// Doubles the `&` of a text: in a menu it would mark a mnemonic.
fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

/// The text of an entry: the title, a tab, the path (the menu aligns what
/// follows a tab to the right).
fn entry_text(title: &str, path: &str) -> String {
    format!("{}\t{}", escape(title), escape(path))
}

/// What the tab-list menu shows. Each entry is (text, text right-aligned).
#[derive(Default)]
pub struct ListMenu {
    /// The window's tabs: (title, path).
    pub tabs: Vec<(String, String)>,
    pub active: usize,
    /// This window's closed tabs, the latest first: (title, path).
    pub closed_tabs: Vec<(String, String)>,
    /// The windows closed in the session, the latest first: (its tab's
    /// title, "3 tabs").
    pub closed_windows: Vec<(String, String)>,
    /// The previous sessions, the latest first: ("Yesterday 18:40",
    /// "2 windows, 9 tabs").
    pub sessions: Vec<(String, String)>,
}

/// What was picked in the tab-list menu; each is an index in its list of
/// [`ListMenu`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    Tab(usize),
    ClosedTab(usize),
    ClosedWindow(usize),
    Session(usize),
}

/// The menu ids of each kind start here (0 is a dismissed menu).
const IDS: [usize; 4] = [1, 10_001, 20_001, 30_001];
const SPAN: usize = 10_000;

impl Picked {
    pub fn id(self) -> usize {
        match self {
            Picked::Tab(n) => IDS[0] + n,
            Picked::ClosedTab(n) => IDS[1] + n,
            Picked::ClosedWindow(n) => IDS[2] + n,
            Picked::Session(n) => IDS[3] + n,
        }
    }

    pub fn from_id(id: usize) -> Option<Self> {
        let kind = IDS.iter().rposition(|&start| id >= start)?;
        let n = id - IDS[kind];
        (n < SPAN - 1).then_some(match kind {
            0 => Picked::Tab(n),
            1 => Picked::ClosedTab(n),
            2 => Picked::ClosedWindow(n),
            _ => Picked::Session(n),
        })
    }
}

/// Appends `entries` to `menu`, as `kind(index)`.
///
/// # Safety
/// `menu` is a live menu of this thread.
unsafe fn append(menu: HMENU, entries: &[(String, String)], kind: fn(usize) -> Picked) {
    for (index, (text, right)) in entries.iter().enumerate().take(SPAN - 1) {
        let text = wide(&entry_text(text, right));
        // SAFETY: the caller's live menu.
        let _ = unsafe { AppendMenuW(menu, MF_STRING, kind(index).id(), PCWSTR(text.as_ptr())) };
    }
}

/// Appends a submenu called `title` holding `fill`'s entries, or a greyed
/// entry if there are none.
///
/// # Safety
/// `menu` is a live menu of this thread.
unsafe fn submenu(menu: HMENU, title: &str, empty: bool, fill: impl FnOnce(HMENU)) {
    let text = wide(title);
    // SAFETY: menus of this thread; the submenu is destroyed with `menu`.
    unsafe {
        if empty {
            let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(text.as_ptr()));
            return;
        }
        let Ok(sub) = CreatePopupMenu() else { return };
        fill(sub);
        let _ = AppendMenuW(
            menu,
            MF_STRING | MF_POPUP,
            sub.0 as usize,
            PCWSTR(text.as_ptr()),
        );
    }
}

/// Shows the menu at the screen point `at`; what was chosen, or `None` if
/// the menu was dismissed.
pub fn pick(owner: HWND, at: POINT, list: &ListMenu) -> Option<Picked> {
    // SAFETY: a menu created, filled, tracked and destroyed here, on this thread.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (index, (title, path)) in list.tabs.iter().enumerate().take(SPAN - 1) {
            let text = wide(&entry_text(title, path));
            let flags = if index == list.active {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let _ = AppendMenuW(menu, flags, Picked::Tab(index).id(), PCWSTR(text.as_ptr()));
        }
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let nothing_closed = list.closed_tabs.is_empty() && list.closed_windows.is_empty();
        submenu(menu, "Recently closed", nothing_closed, |sub| {
            append(sub, &list.closed_tabs, Picked::ClosedTab);
            if !list.closed_tabs.is_empty() && !list.closed_windows.is_empty() {
                let _ = AppendMenuW(sub, MF_SEPARATOR, 0, PCWSTR::null());
            }
            let windows: Vec<(String, String)> = list
                .closed_windows
                .iter()
                .map(|(title, tabs)| (format!("Window: {title}"), tabs.clone()))
                .collect();
            append(sub, &windows, Picked::ClosedWindow);
        });
        submenu(menu, "Previous sessions", list.sessions.is_empty(), |sub| {
            append(sub, &list.sessions, Picked::Session);
        });
        // The menu closes by a click elsewhere only if its window is the
        // foreground one.
        let _ = SetForegroundWindow(owner);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            None,
            owner,
            None,
        );
        let _ = DestroyMenu(menu);
        usize::try_from(command.0).ok().and_then(Picked::from_id)
    }
}

/// What the menu of a tab (right-click on it) offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabCommand {
    Close,
    CloseOthers,
    CloseRight,
    /// Pin the tab, or unpin it if it is pinned.
    TogglePin,
    Duplicate,
    Reopen,
    /// The tab goes to a window of its own, beside this one.
    NewWindow,
    /// The tab's folder added to the favourites, or removed.
    Favourite,
    /// The tab's folder put on the shelf, or taken off.
    Shelf,
    /// The picker of the folder's look.
    Look,
}

const COMMANDS: [TabCommand; 10] = [
    TabCommand::Close,
    TabCommand::CloseOthers,
    TabCommand::CloseRight,
    TabCommand::TogglePin,
    TabCommand::Duplicate,
    TabCommand::Reopen,
    TabCommand::NewWindow,
    TabCommand::Favourite,
    TabCommand::Shelf,
    TabCommand::Look,
];

impl TabCommand {
    pub fn id(self) -> usize {
        self as usize + 1
    }

    pub fn from_id(id: usize) -> Option<Self> {
        COMMANDS.into_iter().find(|c| c.id() == id)
    }
}

/// What the menu shows for tab `index` of `count`.
#[derive(Debug, PartialEq, Eq)]
pub struct Enabled {
    /// A pinned tab is not closed until it is unpinned.
    pub close: bool,
    pub others: bool,
    pub right: bool,
    pub reopen: bool,
    /// Not for the only tab: it has its window already.
    pub new_window: bool,
    /// The tab is pinned: the entry says "Unpin tab".
    pub pinned: bool,
    /// Its folder is a favourite: the entry says "Remove from favourites".
    pub favourite: bool,
    /// Its folder is on the shelf: the entry says "Take off shelf".
    pub shelved: bool,
}

pub fn enabled(index: usize, count: usize, pinned: bool, can_reopen: bool) -> Enabled {
    Enabled {
        close: !pinned,
        others: count > 1,
        right: index + 1 < count,
        reopen: can_reopen,
        new_window: count > 1,
        pinned,
        favourite: false,
        shelved: false,
    }
}

/// Shows the menu of a tab at the screen point `at`; what was chosen. Modal:
/// start it through `y_core::window::defer`.
pub fn context(owner: HWND, at: POINT, enabled: &Enabled) -> Option<TabCommand> {
    // SAFETY: a menu created, filled, tracked and destroyed here, on this thread.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let add = |command: TabCommand, text: &str, on: bool| {
            let text = wide(text);
            let flags = if on { MF_STRING } else { MF_STRING | MF_GRAYED };
            let _ = AppendMenuW(menu, flags, command.id(), PCWSTR(text.as_ptr()));
        };
        add(TabCommand::Close, "Close tab\tCtrl+W", enabled.close);
        add(TabCommand::CloseOthers, "Close other tabs", enabled.others);
        add(
            TabCommand::CloseRight,
            "Close tabs to the right",
            enabled.right,
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add(
            TabCommand::TogglePin,
            if enabled.pinned {
                "Unpin tab"
            } else {
                "Pin tab"
            },
            true,
        );
        add(TabCommand::Duplicate, "Duplicate tab", true);
        add(
            TabCommand::Favourite,
            if enabled.favourite {
                "Remove from favourites\tCtrl+D"
            } else {
                "Add to favourites\tCtrl+D"
            },
            true,
        );
        add(
            TabCommand::Shelf,
            if enabled.shelved {
                "Take off shelf\tCtrl+S"
            } else {
                "Put on shelf\tCtrl+S"
            },
            true,
        );
        add(TabCommand::Look, "Folder look…", true);
        add(
            TabCommand::Reopen,
            "Reopen closed tab\tCtrl+Shift+T",
            enabled.reopen,
        );
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        add(
            TabCommand::NewWindow,
            "Move to new window",
            enabled.new_window,
        );
        let _ = SetForegroundWindow(owner);
        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            at.x,
            at.y,
            None,
            owner,
            None,
        );
        let _ = DestroyMenu(menu);
        usize::try_from(command.0)
            .ok()
            .and_then(TabCommand::from_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ampersand_is_not_a_mnemonic() {
        assert_eq!(escape("R&D"), "R&&D");
        assert_eq!(entry_text("R&D", r"C:\R&D"), "R&&D\tC:\\R&&D");
    }

    #[test]
    fn the_path_follows_the_title_after_a_tab() {
        let text = entry_text("src", r"C:\Dev\src");
        let (title, path) = text.split_once('\t').unwrap();
        assert_eq!((title, path), ("src", r"C:\Dev\src"));
    }

    #[test]
    fn the_entries_that_would_do_nothing_are_greyed() {
        let lone = enabled(0, 1, false, false);
        assert_eq!(
            lone,
            Enabled {
                close: true,
                others: false,
                right: false,
                reopen: false,
                new_window: false,
                pinned: false,
                favourite: false,
                shelved: false,
            }
        );
        let middle = enabled(1, 3, false, true);
        assert!(middle.others && middle.right && middle.reopen);
        assert!(
            !enabled(2, 3, false, false).right,
            "none to the right of the last"
        );
    }

    #[test]
    fn a_pinned_tab_cannot_be_closed_from_its_menu() {
        let pinned = enabled(0, 3, true, false);
        assert!(!pinned.close && pinned.pinned);
    }

    #[test]
    fn a_command_survives_the_trip_through_a_menu_id() {
        for command in COMMANDS {
            assert_eq!(TabCommand::from_id(command.id()), Some(command));
        }
        assert_eq!(
            TabCommand::from_id(0),
            None,
            "0 is what a dismissed menu returns"
        );
    }

    #[test]
    fn a_pick_of_the_tab_list_survives_the_trip_through_a_menu_id() {
        for n in [0, 1, 42, SPAN - 2] {
            for picked in [
                Picked::Tab(n),
                Picked::ClosedTab(n),
                Picked::ClosedWindow(n),
                Picked::Session(n),
            ] {
                assert_eq!(Picked::from_id(picked.id()), Some(picked));
            }
        }
        assert_eq!(Picked::from_id(0), None, "a dismissed menu");
        assert_eq!(Picked::from_id(10_000), None, "between two kinds");
    }
}
