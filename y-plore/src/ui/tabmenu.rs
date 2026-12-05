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

use crate::ui::navbar::{Shortcut, with_key};

/// Doubles the `&` of a text: in a menu it would mark a mnemonic.
fn escape(text: &str) -> String {
    text.replace('&', "&&")
}

/// The text of an entry: the title, a tab, the path (the menu aligns what
/// follows a tab to the right).
fn entry_text(title: &str, path: &str) -> String {
    format!("{}\t{}", escape(title), escape(path))
}

/// How a hidden second pane is named in the lists: indented, with the pair's
/// mark, and whose it is.
pub fn second_text(title: &str, owner: &str) -> String {
    format!("      ⧉ {title} — in second pane of {owner}")
}

/// What the tab-list menu shows. Each entry is (text, text right-aligned).
#[derive(Default)]
pub struct ListMenu {
    /// The window's tabs: (title, path).
    pub tabs: Vec<(String, String)>,
    /// The second panes hidden from the strip (moved in, dual pane): (the
    /// owner's index, its title, the second pane's title, its path). Each is
    /// listed right under its owner.
    pub seconds: Vec<(usize, String, String, String)>,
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
    /// The hidden second pane of tab `n`: that tab is shown, the focus on
    /// its second pane.
    Second(usize),
}

/// The menu ids of each kind start here (0 is a dismissed menu).
const IDS: [usize; 5] = [1, 10_001, 20_001, 30_001, 40_001];
const SPAN: usize = 10_000;

impl Picked {
    pub fn id(self) -> usize {
        match self {
            Picked::Tab(n) => IDS[0] + n,
            Picked::ClosedTab(n) => IDS[1] + n,
            Picked::ClosedWindow(n) => IDS[2] + n,
            Picked::Session(n) => IDS[3] + n,
            Picked::Second(n) => IDS[4] + n,
        }
    }

    pub fn from_id(id: usize) -> Option<Self> {
        let kind = IDS.iter().rposition(|&start| id >= start)?;
        let n = id - IDS[kind];
        (n < SPAN - 1).then_some(match kind {
            0 => Picked::Tab(n),
            1 => Picked::ClosedTab(n),
            2 => Picked::ClosedWindow(n),
            3 => Picked::Session(n),
            _ => Picked::Second(n),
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
            // Its hidden second pane, indented under it.
            for (_, owner, title, path) in list.seconds.iter().filter(|s| s.0 == index) {
                let text = wide(&entry_text(&second_text(title, owner), path));
                let _ = AppendMenuW(
                    menu,
                    MF_STRING,
                    Picked::Second(index).id(),
                    PCWSTR(text.as_ptr()),
                );
            }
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
    /// Dual pane (`docs/design/dual-pane.md`, DP3): the tab becomes the shown
    /// tab's second pane, keeping its own tab.
    DisplayAsSecond,
    /// The same, its tab hidden: it lives in the shown tab.
    MoveIntoSecond,
    /// The shown tab gets a second pane on its own folder.
    OpenSecondHere,
    /// The shown tab's partner, moved in, gets its tab back.
    ShowSecondTab,
    /// The shown tab's partner, displayed, moves in.
    HideSecondTab,
    /// The pair ends, both tabs of their own.
    SplitPair,
    /// The pair ends; a partner moved in is closed.
    CloseSecond,
}

const COMMANDS: [TabCommand; 17] = [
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
    TabCommand::DisplayAsSecond,
    TabCommand::MoveIntoSecond,
    TabCommand::OpenSecondHere,
    TabCommand::ShowSecondTab,
    TabCommand::HideSecondTab,
    TabCommand::SplitPair,
    TabCommand::CloseSecond,
];

/// What the menu of a tab offers of the second pane (DP3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PairMenu {
    /// Nothing.
    #[default]
    None,
    /// Another tab, which can become the shown tab's second pane.
    Candidate,
    /// The shown tab, which can open one.
    CanOpen,
    /// The shown tab, which has one; `inside`: its partner is moved in.
    Owner { inside: bool },
}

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
    /// The second pane's entries.
    pub pair: PairMenu,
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
        pair: PairMenu::None,
    }
}

/// Shows the menu of a tab at the screen point `at`; what was chosen. Modal:
/// start it through `y_core::window::defer`.
pub fn context(owner: HWND, at: POINT, enabled: &Enabled) -> Option<TabCommand> {
    // SAFETY: a menu created, filled, tracked and destroyed here, on this thread.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for entry in entries(enabled) {
            match entry {
                Some((command, text, on)) => {
                    let text = wide(&text);
                    let flags = if on { MF_STRING } else { MF_STRING | MF_GRAYED };
                    let _ = AppendMenuW(menu, flags, command.id(), PCWSTR(text.as_ptr()));
                }
                None => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
            }
        }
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

/// One line of the tab's menu: its command, its text, whether it is enabled;
/// `None` for a separator.
type MenuLine = Option<(TabCommand, String, bool)>;

/// The lines of the tab's menu, in order.
fn entries(enabled: &Enabled) -> Vec<MenuLine> {
    let line = |command: TabCommand, text: &str, on: bool| Some((command, text.to_string(), on));
    let pin = if enabled.pinned {
        "Unpin tab"
    } else {
        "Pin tab"
    };
    let favourite = if enabled.favourite {
        "Remove from favourites"
    } else {
        "Add to favourites"
    };
    let shelf = if enabled.shelved {
        "Take off shelf"
    } else {
        "Put on shelf"
    };
    let mut lines = vec![
        line(
            TabCommand::Close,
            &with_key("Close tab", Shortcut::CloseTab),
            enabled.close,
        ),
        line(TabCommand::CloseOthers, "Close other tabs", enabled.others),
        line(
            TabCommand::CloseRight,
            "Close tabs to the right",
            enabled.right,
        ),
        None,
        line(TabCommand::TogglePin, pin, true),
        line(TabCommand::Duplicate, "Duplicate tab", true),
        line(
            TabCommand::Favourite,
            &with_key(favourite, Shortcut::ToggleFavourite),
            true,
        ),
        line(
            TabCommand::Shelf,
            &with_key(shelf, Shortcut::ToggleShelf),
            true,
        ),
        line(TabCommand::Look, "Folder look…", true),
        line(
            TabCommand::Reopen,
            &with_key("Reopen closed tab", Shortcut::ReopenTab),
            enabled.reopen,
        ),
        None,
    ];
    lines.extend(pair_entries(enabled.pair));
    lines.push(line(
        TabCommand::NewWindow,
        "Move to new window",
        enabled.new_window,
    ));
    lines
}

/// The pair's lines of the tab's menu (dual pane), with their separator.
fn pair_entries(pair: PairMenu) -> Vec<MenuLine> {
    let line = |command: TabCommand, text: &str| Some((command, text.to_string(), true));
    let mut lines = match pair {
        PairMenu::None => return Vec::new(),
        PairMenu::Candidate => vec![
            line(TabCommand::DisplayAsSecond, "Display as second pane"),
            line(TabCommand::MoveIntoSecond, "Move into second pane"),
        ],
        PairMenu::CanOpen => vec![line(
            TabCommand::OpenSecondHere,
            &with_key("Open second pane here", Shortcut::SecondPaneHere),
        )],
        PairMenu::Owner { inside } => vec![
            if inside {
                line(TabCommand::ShowSecondTab, "Show second pane's tab")
            } else {
                line(TabCommand::HideSecondTab, "Hide second pane's tab")
            },
            line(
                TabCommand::SplitPair,
                &with_key("Split into two tabs", Shortcut::SplitPair),
            ),
            line(
                TabCommand::CloseSecond,
                &with_key("Close second pane", Shortcut::CloseSecond),
            ),
        ],
    };
    lines.push(None);
    lines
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
                pair: PairMenu::None,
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
                Picked::Second(n),
            ] {
                assert_eq!(Picked::from_id(picked.id()), Some(picked));
            }
        }
        assert_eq!(Picked::from_id(0), None, "a dismissed menu");
        assert_eq!(Picked::from_id(10_000), None, "between two kinds");
    }
}
