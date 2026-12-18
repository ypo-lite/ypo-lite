//! The commands, their keys and the context menu.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_ADD, VK_BACK, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_F11, VK_HOME, VK_LEFT,
    VK_NEXT, VK_OEM_MINUS, VK_OEM_PLUS, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE,
    VK_SUBTRACT, VK_TAB, VK_UP,
};
use y_core::keyboard;
use y_core::menu::PopupMenu;
use y_view::config::{ReadAhead, Underlay};
use y_view::decode::Depth;
use y_view::folder::{Sort, SortKey};
use y_view::orientation::Orientation;
use y_view::view::Mode;
use y_view::walk::Step;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Command {
    Open,
    Go(Step),
    /// An arrow key: across and down.
    Arrow(i32, i32),
    ZoomIn,
    ZoomOut,
    Look(Mode),
    KeepZoom,
    Smooth,
    Turn(Orientation),
    FullScreen,
    /// A screen back or forth: a picture when viewing.
    Page(i32),
    /// Between the picture and the grid.
    Browse,
    Strip,
    SortBy(SortKey),
    Descending,
    ReadAhead(ReadAhead),
    Depth(Depth),
    Underlay(Underlay),
    StatusBar,
    Settings,
    NewTab,
    CloseTab,
    /// The tab after, or before.
    NextTab(i32),
    /// Whether each tab keeps the grid to itself.
    OwnGrid,
    /// Whether a file opened from outside goes to a tab here.
    OpenInTab,
    /// Leaves the full screen first.
    Escape,
    Close,
}

/// The commands of the menu, their ids being their places here.
const IN_MENU: [Command; 40] = [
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

impl Command {
    /// Its menu id; 0 is Windows' "nothing chosen".
    pub(super) fn id(self) -> u32 {
        let at = IN_MENU.iter().position(|&command| command == self);
        at.map_or(0, |at| at as u32 + 1)
    }

    pub(super) fn of_id(id: u32) -> Option<Command> {
        IN_MENU.get((id as usize).checked_sub(1)?).copied()
    }

    /// The command of `key` pressed, with what is held down.
    pub(super) fn of_key(key: u16) -> Option<Command> {
        if keyboard::is_down(VK_CONTROL) {
            match VIRTUAL_KEY(key) {
                VK_TAB if keyboard::is_down(VK_SHIFT) => return Some(Command::NextTab(-1)),
                VK_TAB | VK_NEXT => return Some(Command::NextTab(1)),
                VK_PRIOR => return Some(Command::NextTab(-1)),
                _ => {}
            }
            return match u8::try_from(key).ok()? {
                b'T' => Some(Command::NewTab),
                b'W' => Some(Command::CloseTab),
                b'O' => Some(Command::Open),
                b'B' => Some(Command::StatusBar),
                _ => None,
            };
        }
        let command = match VIRTUAL_KEY(key) {
            VK_ESCAPE => Command::Escape,
            VK_PRIOR => Command::Page(-1),
            VK_NEXT => Command::Page(1),
            VK_BACK => Command::Go(Step::Previous),
            VK_SPACE => Command::Go(Step::Next),
            VK_TAB | VK_RETURN => Command::Browse,
            VK_HOME => Command::Go(Step::First),
            VK_END => Command::Go(Step::Last),
            VK_LEFT => Command::Arrow(-1, 0),
            VK_RIGHT => Command::Arrow(1, 0),
            VK_UP => Command::Arrow(0, -1),
            VK_DOWN => Command::Arrow(0, 1),
            VK_ADD | VK_OEM_PLUS => Command::ZoomIn,
            VK_SUBTRACT | VK_OEM_MINUS => Command::ZoomOut,
            VK_F11 => Command::FullScreen,
            // The digits, of the row or of the pad, then the letters.
            _ => match key {
                0x30 | 0x60 => Command::Look(Mode::Fit),
                0x31 | 0x61 => Command::Look(Mode::Zoom(1.0)),
                0x32 | 0x62 => Command::Look(Mode::Width),
                0x33 | 0x63 => Command::Look(Mode::Fill),
                0x54 /* T */ => Command::Strip,
                0x52 /* R */ => Command::Turn(Orientation::RIGHT),
                0x4C /* L */ => Command::Turn(Orientation::LEFT),
                0x48 /* H */ => Command::Turn(Orientation::MIRROR),
                0x56 /* V */ => Command::Turn(Orientation::FLIP),
                _ => return None,
            },
        };
        Some(command)
    }
}

/// What the menu shows as chosen.
#[derive(Clone, Copy)]
pub(super) struct Checked {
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

/// An entry: the command, its text, its key, and whether it is ticked.
type Entry = (Command, &'static str, &'static str, bool);

fn fill(menu: &PopupMenu, entries: &[Entry]) -> Option<()> {
    for &(command, text, keys, ticked) in entries {
        let id = command.id();
        if ticked {
            menu.add_check_item(id, text, true).ok()?;
        } else {
            let keys = (!keys.is_empty()).then_some(keys);
            menu.add_item_with_shortcut(id, text, keys).ok()?;
        }
    }
    Some(())
}

fn submenu(groups: &[&[Entry]]) -> Option<PopupMenu> {
    let menu = PopupMenu::new().ok()?;
    for (at, group) in groups.iter().enumerate() {
        if at > 0 {
            menu.add_separator().ok()?;
        }
        fill(&menu, group)?;
    }
    Some(menu)
}

fn zoom_menu(c: Checked) -> Option<PopupMenu> {
    let look = |mode: Mode, text, keys| (Command::Look(mode), text, keys, c.mode == mode);
    submenu(&[
        &[
            (Command::ZoomIn, "Zoom &in", "+", false),
            (Command::ZoomOut, "Zoom &out", "-", false),
        ],
        &[
            look(Mode::Fit, "&Fit the window", "0"),
            look(Mode::Zoom(1.0), "&Actual size (100 %)", "1"),
            look(Mode::Width, "Fit &width", "2"),
            look(Mode::Fill, "Fill &the window", "3"),
        ],
        &[
            (
                Command::KeepZoom,
                "&Keep for the next picture",
                "",
                c.keep_zoom,
            ),
            (Command::Smooth, "&Smooth when enlarged", "", c.smooth),
        ],
    ])
}

fn turn_menu() -> Option<PopupMenu> {
    let turn = |by, text, keys| (Command::Turn(by), text, keys, false);
    submenu(&[&[
        turn(Orientation::RIGHT, "Turn &right", "R"),
        turn(Orientation::LEFT, "Turn &left", "L"),
        turn(Orientation::MIRROR, "Flip &horizontally", "H"),
        turn(Orientation::FLIP, "Flip &vertically", "V"),
    ]])
}

fn sort_menu(c: Checked) -> Option<PopupMenu> {
    let by = |key, text| (Command::SortBy(key), text, "", c.sort.key == key);
    submenu(&[
        &[
            by(SortKey::Name, "&Name"),
            by(SortKey::Date, "&Date"),
            by(SortKey::Size, "&Size"),
            by(SortKey::Type, "&Type"),
        ],
        &[(Command::Descending, "D&escending", "", c.sort.descending)],
    ])
}

fn memory_menu(c: Checked) -> Option<PopupMenu> {
    let ahead = |ahead, text| (Command::ReadAhead(ahead), text, "", c.ahead == ahead);
    let depth = |depth, text| (Command::Depth(depth), text, "", c.depth == depth);
    let under = |under, text| (Command::Underlay(under), text, "", c.underlay == under);
    submenu(&[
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
    ])
}

fn tab_menu(c: Checked) -> Option<PopupMenu> {
    submenu(&[
        &[
            (Command::NewTab, "&New tab", "Ctrl+T", false),
            (Command::CloseTab, "&Close the tab", "Ctrl+W", false),
        ],
        &[
            (
                Command::OwnGrid,
                "Each tab keeps its own &grid",
                "",
                c.own_grid,
            ),
            (
                Command::OpenInTab,
                "&Open files from Explorer in a tab",
                "",
                c.open_in_tab,
            ),
        ],
    ])
}

fn build(c: Checked) -> Option<PopupMenu> {
    let mut menu = submenu(&[
        &[(Command::Open, "&Open\u{2026}", "Ctrl+O", false)],
        &[
            (Command::Go(Step::Previous), "&Previous", "PgUp", false),
            (Command::Go(Step::Next), "&Next", "PgDn", false),
            (Command::Go(Step::First), "&First", "Home", false),
            (Command::Go(Step::Last), "&Last", "End", false),
        ],
    ])?;
    menu.add_submenu("Ta&bs", tab_menu(c)?).ok()?;
    menu.add_separator().ok()?;
    menu.add_submenu("&Zoom", zoom_menu(c)?).ok()?;
    menu.add_submenu("&Turn", turn_menu()?).ok()?;
    fill(
        &menu,
        &[
            (Command::Browse, "Bro&wse the folder", "Tab", c.browsing),
            (Command::Strip, "Thumbnail stri&p", "T", c.strip),
            (Command::FullScreen, "F&ull screen", "F11", c.full),
        ],
    )?;
    menu.add_separator().ok()?;
    menu.add_submenu("Sort &by", sort_menu(c)?).ok()?;
    menu.add_submenu("&Memory", memory_menu(c)?).ok()?;
    fill(
        &menu,
        &[
            (Command::StatusBar, "Status &bar", "Ctrl+B", c.status_bar),
            (Command::Settings, "Setti&ngs file", "", false),
        ],
    )?;
    menu.add_separator().ok()?;
    fill(
        &menu,
        &[(Command::Close, "&Close the window", "Esc", false)],
    )?;
    Some(menu)
}

/// Shows the menu at `at` on the screen until something is chosen or it is
/// dismissed. A modal loop: not to be called from inside a message.
pub(super) fn track(owner: HWND, at: POINT, checked: Checked) -> Option<Command> {
    Command::of_id(build(checked)?.track_below(owner, at)?)
}
