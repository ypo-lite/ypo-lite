//! The commands, their keys and the context menu.

use std::rc::Rc;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_MENU, VK_SHIFT};
use y_core::keyboard;
use y_core::keys::{KeyTable, Keys};
use y_core::popmenu::{self, Close, Controller, Entry, Item, Submenu};
use y_view::command::{self, Command};
use y_view::config::{ReadAhead, Underlay};
use y_view::decode::Depth;
use y_view::folder::{Kinds, Show, Sort, SortKey};
use y_view::orientation::Orientation;
use y_view::view::Mode;
use y_view::walk::Step;

/// The commands of the menu, their ids being their places here.
const IN_MENU: &[Command] = &[
    Command::Go(Step::Previous),
    Command::Go(Step::Next),
    Command::Go(Step::First),
    Command::Go(Step::Last),
    Command::ZoomIn,
    Command::ZoomOut,
    Command::Look(Mode::Fit),
    Command::Look(Mode::Zoom(1.0)),
    Command::Look(Mode::Width),
    Command::Look(Mode::Fill),
    Command::KeepZoom,
    Command::Smooth,
    Command::Turn(Orientation::RIGHT),
    Command::Turn(Orientation::LEFT),
    Command::Turn(Orientation::MIRROR),
    Command::Turn(Orientation::FLIP),
    Command::FullScreen,
    Command::Show(Kinds::Pictures),
    Command::Show(Kinds::Folders),
    Command::Show(Kinds::All),
    Command::HiddenFiles,
    Command::Browse,
    Command::Strip,
    Command::Sidebar,
    Command::SortBy(SortKey::Name),
    Command::SortBy(SortKey::Date),
    Command::SortBy(SortKey::Size),
    Command::SortBy(SortKey::Type),
    Command::Descending,
    Command::ReadAhead(ReadAhead::None),
    Command::ReadAhead(ReadAhead::Next),
    Command::ReadAhead(ReadAhead::Both),
    Command::Depth(Depth::Bits24),
    Command::Depth(Depth::Bits32),
    Command::Underlay(Underlay::None),
    Command::Underlay(Underlay::Soft),
    Command::Underlay(Underlay::Full),
    Command::StatusBar,
    Command::Settings,
    Command::NewTab,
    Command::CloseTab,
    Command::OwnGrid,
    Command::OpenInTab,
    Command::Close,
    Command::Names,
    Command::Copy,
    Command::CopyPicture,
    Command::CopyPath,
    Command::Rename,
    Command::Delete,
    Command::ShowInExplorer,
    Command::ShowInPlore,
    Command::OpenWith,
];

/// Its menu id; 0 is Windows' "nothing chosen".
pub(super) fn id(command: Command) -> u32 {
    let at = IN_MENU.iter().position(|&other| other == command);
    at.map_or(0, |at| at as u32 + 1)
}

pub(super) fn of_id(id: u32) -> Option<Command> {
    IN_MENU.get((id as usize).checked_sub(1)?).copied()
}

/// The command of `key` pressed, with what is held down.
pub(super) fn of_key(table: &KeyTable<Command>, key: u16) -> Option<Command> {
    let keys = Keys {
        ctrl: keyboard::is_down(VK_CONTROL),
        alt: keyboard::is_down(VK_MENU),
        shift: keyboard::is_down(VK_SHIFT),
        key,
    };
    command::command_of(table, keys)
}

/// What the menu shows as chosen.
#[derive(Clone)]
pub(super) struct Checked {
    /// The keys in use, shown beside the entries.
    pub keys: Rc<KeyTable<Command>>,
    pub dark: bool,
    pub show: Show,
    pub sidebar: bool,
    pub sort: Sort,
    pub ahead: ReadAhead,
    pub depth: Depth,
    pub underlay: Underlay,
    pub mode: Mode,
    pub keep_zoom: bool,
    pub smooth: bool,
    pub full: bool,
    pub status_bar: bool,
    pub names: bool,
    /// Y-Plore is there to show a file in.
    pub plore: bool,
    pub strip: bool,
    pub browsing: bool,
    pub own_grid: bool,
    pub open_in_tab: bool,
}

/// A command's row: its text, and whether it is ticked.
type Row = (Command, &'static str, bool);

/// A row of one of the window's menus, ticked or not.
pub(super) fn item(id: u32, label: &str, hint: String, ticked: bool) -> Item {
    Item::Entry(Entry {
        id,
        label: label.to_string(),
        hint,
        glyph: ticked.then_some('\u{E73E}'),
        enabled: true,
        chevron: false,
    })
}

fn rows(c: &Checked, rows: &[Row]) -> Vec<Item> {
    rows.iter()
        .map(|&(command, text, ticked)| {
            let keys = c.keys.keys_of(command).next().map(|keys| keys.label());
            item(id(command), text, keys.unwrap_or_default(), ticked)
        })
        .collect()
}

fn grouped(c: &Checked, groups: &[&[Row]]) -> Vec<Item> {
    let mut items = Vec::new();
    for group in groups {
        if !items.is_empty() {
            items.push(Item::Separator);
        }
        items.extend(rows(c, group));
    }
    items
}

fn submenu(label: &str, items: Vec<Item>) -> Item {
    Item::Submenu(Submenu {
        label: label.to_string(),
        glyph: None,
        items,
    })
}

fn zoom_menu(c: &Checked) -> Vec<Item> {
    let look = |mode: Mode, text| (Command::Look(mode), text, c.mode == mode);
    grouped(
        c,
        &[
            &[
                (Command::ZoomIn, "Zoom in", false),
                (Command::ZoomOut, "Zoom out", false),
            ],
            &[
                look(Mode::Fit, "Fit the window"),
                look(Mode::Zoom(1.0), "Actual size (100 %)"),
                look(Mode::Width, "Fit width"),
                look(Mode::Fill, "Fill the window"),
            ],
            &[
                (Command::KeepZoom, "Keep for the next picture", c.keep_zoom),
                (Command::Smooth, "Smooth when enlarged", c.smooth),
            ],
        ],
    )
}

fn turn_menu(c: &Checked) -> Vec<Item> {
    let turn = |by, text| (Command::Turn(by), text, false);
    grouped(
        c,
        &[&[
            turn(Orientation::RIGHT, "Turn right"),
            turn(Orientation::LEFT, "Turn left"),
            turn(Orientation::MIRROR, "Flip horizontally"),
            turn(Orientation::FLIP, "Flip vertically"),
        ]],
    )
}

fn sort_menu(c: &Checked) -> Vec<Item> {
    let by = |key, text| (Command::SortBy(key), text, c.sort.key == key);
    grouped(
        c,
        &[
            &[
                by(SortKey::Name, "Name"),
                by(SortKey::Date, "Date"),
                by(SortKey::Size, "Size"),
                by(SortKey::Type, "Type"),
            ],
            &[(Command::Descending, "Descending", c.sort.descending)],
        ],
    )
}

fn show_menu(c: &Checked) -> Vec<Item> {
    let show = |kinds, text| (Command::Show(kinds), text, c.show.kinds == kinds);
    grouped(
        c,
        &[
            &[
                show(Kinds::Pictures, "Pictures only"),
                show(Kinds::Folders, "Pictures and folders"),
                show(Kinds::All, "All files and folders"),
            ],
            &[
                (Command::HiddenFiles, "Show hidden files", c.show.hidden),
                (Command::Names, "File names", c.names),
            ],
        ],
    )
}

fn memory_menu(c: &Checked) -> Vec<Item> {
    let ahead = |ahead, text| (Command::ReadAhead(ahead), text, c.ahead == ahead);
    let depth = |depth, text| (Command::Depth(depth), text, c.depth == depth);
    let under = |under, text| (Command::Underlay(under), text, c.underlay == under);
    grouped(
        c,
        &[
            &[
                ahead(ReadAhead::None, "Read nothing ahead (lightest)"),
                ahead(ReadAhead::Next, "Read the next picture ahead"),
                ahead(ReadAhead::Both, "Read next and previous ahead"),
            ],
            &[
                depth(Depth::Bits24, "24 bits a pixel (less memory)"),
                depth(Depth::Bits32, "32 bits a pixel"),
            ],
            &[
                under(Underlay::None, "Dragging: blank edges"),
                under(Underlay::Soft, "Dragging: soft edges"),
                under(Underlay::Full, "Dragging: full edges"),
            ],
        ],
    )
}

fn tab_menu(c: &Checked) -> Vec<Item> {
    grouped(
        c,
        &[
            &[
                (Command::NewTab, "New tab", false),
                (Command::CloseTab, "Close the tab", false),
            ],
            &[
                (Command::OwnGrid, "Each tab keeps its own grid", c.own_grid),
                (
                    Command::OpenInTab,
                    "Explorer files open in a tab",
                    c.open_in_tab,
                ),
            ],
        ],
    )
}

fn build(c: &Checked) -> Vec<Item> {
    let mut items = grouped(
        c,
        &[&[
            (Command::Go(Step::Previous), "Previous", false),
            (Command::Go(Step::Next), "Next", false),
            (Command::Go(Step::First), "First", false),
            (Command::Go(Step::Last), "Last", false),
        ]],
    );
    items.push(Item::Separator);
    items.extend(rows(
        c,
        &[
            (Command::Copy, "Copy", false),
            (Command::CopyPicture, "Copy the picture", false),
            (Command::CopyPath, "Copy the path", false),
            (Command::Rename, "Rename\u{2026}", false),
            (Command::Delete, "Delete", false),
        ],
    ));
    items.push(Item::Separator);
    let mut elsewhere = vec![
        (Command::OpenWith, "Open with\u{2026}", false),
        (Command::ShowInExplorer, "Show in Explorer", false),
    ];
    if c.plore {
        elsewhere.push((Command::ShowInPlore, "Show in Y-Plore", false));
    }
    items.extend(rows(c, &elsewhere));
    items.extend([
        Item::Separator,
        submenu("Tabs", tab_menu(c)),
        submenu("Zoom", zoom_menu(c)),
        submenu("Turn", turn_menu(c)),
    ]);
    items.extend(rows(
        c,
        &[
            (Command::Browse, "Browse the folder", c.browsing),
            (Command::Strip, "Thumbnail strip", c.strip),
            (Command::Sidebar, "Sidebar beside the grid", c.sidebar),
            (Command::FullScreen, "Full screen", c.full),
        ],
    ));
    items.extend([
        Item::Separator,
        submenu("Show", show_menu(c)),
        submenu("Sort by", sort_menu(c)),
        submenu("Memory", memory_menu(c)),
    ]);
    items.extend(rows(
        c,
        &[
            (Command::StatusBar, "Status bar", c.status_bar),
            (Command::Settings, "Settings file", false),
        ],
    ));
    items.push(Item::Separator);
    items.extend(rows(c, &[(Command::Close, "Close the window", false)]));
    items
}

/// The menu needs nothing of the window while it is open.
struct Plain;

impl Controller for Plain {}

/// Shows `items` at `at` on the screen until something is chosen or they are
/// dismissed. A modal loop: not to be called from inside a message.
pub(super) fn choose_from(owner: HWND, items: &[Item], at: POINT, dark: bool) -> Option<u32> {
    match popmenu::track(owner, items, at, dark, &mut Plain)
        .ok()?
        .close
    {
        Close::Chose(id) => Some(id),
        Close::Dismissed(_) => None,
    }
}

/// The window's menu at `at`; as [`choose_from`].
pub(super) fn track(owner: HWND, at: POINT, checked: Checked) -> Option<Command> {
    of_id(choose_from(owner, &build(&checked), at, checked.dark)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The entries that no choice would come back from.
    fn dead(items: &[Item]) -> Vec<String> {
        let mut found = Vec::new();
        for item in items {
            match item {
                Item::Entry(entry) if of_id(entry.id).is_none() => found.push(entry.label.clone()),
                Item::Submenu(menu) => found.extend(dead(&menu.items)),
                _ => {}
            }
        }
        found
    }

    #[test]
    fn every_entry_of_the_menu_does_something() {
        let checked = Checked {
            keys: Rc::new(command::key_table(&[]).0),
            dark: false,
            show: Show::default(),
            sidebar: true,
            sort: Sort::default(),
            ahead: ReadAhead::None,
            depth: Depth::Bits24,
            mode: Mode::Fit,
            keep_zoom: false,
            smooth: true,
            underlay: Underlay::None,
            full: false,
            status_bar: true,
            names: false,
            plore: true,
            strip: false,
            browsing: false,
            own_grid: false,
            open_in_tab: false,
        };
        assert_eq!(dead(&build(&checked)), Vec::<String>::new());
    }
}
