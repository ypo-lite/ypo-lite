//! The commands, their keys and the context menu.

use std::rc::Rc;

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_MENU, VK_SHIFT};
use y_core::keyboard;
use y_core::keys::{KeyTable, Keys};
use y_core::menu::PopupMenu;
use y_view::command::{self, Command};
use y_view::config::{ReadAhead, Underlay};
use y_view::decode::Depth;
use y_view::folder::{Sort, SortKey};
use y_view::orientation::Orientation;
use y_view::view::Mode;
use y_view::walk::Step;

/// The commands of the menu, their ids being their places here.
const IN_MENU: [Command; 41] = [
    Command::Open,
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
    pub strip: bool,
    pub browsing: bool,
    pub own_grid: bool,
    pub open_in_tab: bool,
}

/// An entry: the command, its text, and whether it is ticked.
type Entry = (Command, &'static str, bool);

fn fill(menu: &PopupMenu, c: &Checked, entries: &[Entry]) -> Option<()> {
    for &(command, text, ticked) in entries {
        let id = id(command);
        if ticked {
            menu.add_check_item(id, text, true).ok()?;
        } else {
            let keys = c.keys.keys_of(command).next().map(|keys| keys.label());
            menu.add_item_with_shortcut(id, text, keys.as_deref())
                .ok()?;
        }
    }
    Some(())
}

fn submenu(c: &Checked, groups: &[&[Entry]]) -> Option<PopupMenu> {
    let menu = PopupMenu::new().ok()?;
    for (at, group) in groups.iter().enumerate() {
        if at > 0 {
            menu.add_separator().ok()?;
        }
        fill(&menu, c, group)?;
    }
    Some(menu)
}

fn zoom_menu(c: &Checked) -> Option<PopupMenu> {
    let look = |mode: Mode, text| (Command::Look(mode), text, c.mode == mode);
    submenu(
        c,
        &[
            &[
                (Command::ZoomIn, "Zoom &in", false),
                (Command::ZoomOut, "Zoom &out", false),
            ],
            &[
                look(Mode::Fit, "&Fit the window"),
                look(Mode::Zoom(1.0), "&Actual size (100 %)"),
                look(Mode::Width, "Fit &width"),
                look(Mode::Fill, "Fill &the window"),
            ],
            &[
                (Command::KeepZoom, "&Keep for the next picture", c.keep_zoom),
                (Command::Smooth, "&Smooth when enlarged", c.smooth),
            ],
        ],
    )
}

fn turn_menu(c: &Checked) -> Option<PopupMenu> {
    let turn = |by, text| (Command::Turn(by), text, false);
    submenu(
        c,
        &[&[
            turn(Orientation::RIGHT, "Turn &right"),
            turn(Orientation::LEFT, "Turn &left"),
            turn(Orientation::MIRROR, "Flip &horizontally"),
            turn(Orientation::FLIP, "Flip &vertically"),
        ]],
    )
}

fn sort_menu(c: &Checked) -> Option<PopupMenu> {
    let by = |key, text| (Command::SortBy(key), text, c.sort.key == key);
    submenu(
        c,
        &[
            &[
                by(SortKey::Name, "&Name"),
                by(SortKey::Date, "&Date"),
                by(SortKey::Size, "&Size"),
                by(SortKey::Type, "&Type"),
            ],
            &[(Command::Descending, "D&escending", c.sort.descending)],
        ],
    )
}

fn memory_menu(c: &Checked) -> Option<PopupMenu> {
    let ahead = |ahead, text| (Command::ReadAhead(ahead), text, c.ahead == ahead);
    let depth = |depth, text| (Command::Depth(depth), text, c.depth == depth);
    let under = |under, text| (Command::Underlay(under), text, c.underlay == under);
    submenu(
        c,
        &[
            &[
                ahead(ReadAhead::None, "Read &nothing ahead (least memory)"),
                ahead(ReadAhead::Next, "Read the ne&xt picture ahead"),
                ahead(ReadAhead::Both, "Read next and &previous ahead"),
            ],
            &[
                depth(Depth::Bits24, "&24 bits a pixel (less memory)"),
                depth(Depth::Bits32, "&32 bits a pixel"),
            ],
            &[
                under(Underlay::None, "Dragging: &blank edges (least memory)"),
                under(Underlay::Soft, "Dragging: s&oft edges"),
                under(Underlay::Full, "Dragging: &full edges"),
            ],
        ],
    )
}

fn tab_menu(c: &Checked) -> Option<PopupMenu> {
    submenu(
        c,
        &[
            &[
                (Command::NewTab, "&New tab", false),
                (Command::CloseTab, "&Close the tab", false),
            ],
            &[
                (Command::OwnGrid, "Each tab keeps its own &grid", c.own_grid),
                (
                    Command::OpenInTab,
                    "&Open files from Explorer in a tab",
                    c.open_in_tab,
                ),
            ],
        ],
    )
}

fn build(c: &Checked) -> Option<PopupMenu> {
    let mut menu = submenu(
        c,
        &[
            &[(Command::Open, "&Open\u{2026}", false)],
            &[
                (Command::Go(Step::Previous), "&Previous", false),
                (Command::Go(Step::Next), "&Next", false),
                (Command::Go(Step::First), "&First", false),
                (Command::Go(Step::Last), "&Last", false),
            ],
        ],
    )?;
    menu.add_submenu("Ta&bs", tab_menu(c)?).ok()?;
    menu.add_separator().ok()?;
    menu.add_submenu("&Zoom", zoom_menu(c)?).ok()?;
    menu.add_submenu("&Turn", turn_menu(c)?).ok()?;
    fill(
        &menu,
        c,
        &[
            (Command::Browse, "Bro&wse the folder", c.browsing),
            (Command::Strip, "Thumbnail stri&p", c.strip),
            (Command::Sidebar, "Side&bar beside the grid", c.sidebar),
            (Command::FullScreen, "F&ull screen", c.full),
        ],
    )?;
    menu.add_separator().ok()?;
    menu.add_submenu("Sort &by", sort_menu(c)?).ok()?;
    menu.add_submenu("&Memory", memory_menu(c)?).ok()?;
    fill(
        &menu,
        c,
        &[
            (Command::StatusBar, "Status &bar", c.status_bar),
            (Command::Settings, "Setti&ngs file", false),
        ],
    )?;
    menu.add_separator().ok()?;
    fill(&menu, c, &[(Command::Close, "&Close the window", false)])?;
    Some(menu)
}

/// Shows the menu at `at` on the screen until something is chosen or it is
/// dismissed. A modal loop: not to be called from inside a message.
pub(super) fn track(owner: HWND, at: POINT, checked: Checked) -> Option<Command> {
    of_id(build(&checked)?.track_below(owner, at)?)
}
