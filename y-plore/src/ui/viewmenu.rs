//! The view menu (`docs/design/display-plan.md`, step 1): the popup the
//! status bar's View button opens, over the button, where the tab's display
//! is chosen: its layout, the pictures' size, compact or normal spacing, the
//! sort, hidden files.
//!
//! Drawn with the GDI painter, as the look picker (`lookpicker.rs`), whose
//! pattern it follows: **each choice applies at once** (the owner gets
//! [`WM_VIEW_CHOSEN`] with what the tab should now show) and the menu stays
//! open, so choices can be tried; Enter chooses and closes; Esc, a click
//! elsewhere or the button again close it (the owner gets
//! [`WM_VIEW_MENU_CLOSED`]). Keys: arrows move between the choices (up and
//! down by rows), Tab too, Space or Enter chooses, `Ctrl+H` toggles hidden
//! files as in the list.
//!
//! The menu never offers what does nothing: a layout appears when it is built,
//! and with `--legacy-list` (a list with one look) layouts and spacing are
//! replaced by a word saying why.
//!
//! Not done yet: screen readers do not see the choices (the look picker does
//! not give them either); the plan's step 1 notes it.

use std::cell::Cell as Flag;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetClientRect, HWND_TOP, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos,
    WA_INACTIVE, WINDOW_EX_STYLE, WM_ACTIVATE, WM_ERASEBKGND, WM_GETDLGCODE, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WS_BORDER,
    WS_EX_TOOLWINDOW, WS_POPUP,
};
use y_core::monitor::Monitor;
use y_core::window::{self, WindowHandler, WindowSpec, hiword, loword, lparam_point, post_box};
use y_plore::listing::SortKey;
use y_plore::model::display::{Display, Layout, Spacing};

use crate::ui::frame::Palette;
use crate::ui::paint::{Align, Font, Gdi, Rect, Rgba, glyph};

pub use y_plore::msgs::{WM_VIEW_CHOSEN, WM_VIEW_MENU_CLOSED};

/// What the menu shows, and what it sends back when a choice is made (the
/// whole of it: the owner applies what differs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub display: Display,
    pub sort: (SortKey, bool),
    pub hidden_shown: bool,
    /// Whether git is shown in this repository (what `Ctrl+G` switches);
    /// `None` where it switches nothing (git is off, not a repository).
    pub git_shown: Option<bool>,
    /// The rows can be sorted by git state (there is a git column).
    pub git: bool,
    /// The list shows a tab's display (not `--legacy-list`'s).
    pub displays: bool,
}

/// One choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Layout(Layout),
    /// A size of the current layout, at 100 %.
    Size(i32),
    Spacing(Spacing),
    Sort(SortKey),
    /// The sort's direction, turned over.
    Direction,
    Hidden,
    /// Git shown in this repository: `Ctrl+G`.
    Git,
}

/// The sort keys the menu offers, git's only where there is a git column.
fn sort_keys(git: bool) -> impl Iterator<Item = SortKey> {
    [
        SortKey::Name,
        SortKey::Modified,
        SortKey::Size,
        SortKey::Git,
    ]
    .into_iter()
    .filter(move |&key| git || key != SortKey::Git)
}

fn sort_title(key: SortKey) -> &'static str {
    match key {
        SortKey::Name => "Name",
        SortKey::Modified => "Modified",
        SortKey::Size => "Size",
        SortKey::Git => "Git",
    }
}

/// The direction a sort key starts with, as a click on its column: names and
/// git states ascending, dates and sizes newest and largest first.
fn natural_descending(key: SortKey) -> bool {
    !matches!(key, SortKey::Name | SortKey::Git)
}

fn layout_picture(layout: Layout) -> &'static str {
    match layout {
        Layout::Details => glyph::VIEW_DETAILS,
        Layout::List => glyph::VIEW_LIST,
        Layout::Content => glyph::VIEW_CONTENT,
        Layout::Grid => glyph::VIEW_GRID,
    }
}

/// The View button's picture and word for `layout`.
pub fn button_face(layout: Layout) -> (&'static str, &'static str) {
    (layout_picture(layout), layout.title())
}

/// The View button's tip: the size and spacing, and the sort, which a layout
/// without a header shows nowhere else (display-modes, V5). Details have
/// their header: the sort is left out there.
pub fn button_tip(display: Display, sort: (SortKey, bool)) -> String {
    let mut tip = format!(
        "{} px, {}",
        display.size(),
        display.spacing.title().to_lowercase()
    );
    if !display.layout.has_columns() {
        let (key, descending) = sort;
        let order = match (key, descending) {
            (SortKey::Name, false) => "A to Z",
            (SortKey::Name, true) => "Z to A",
            (SortKey::Modified, true) => "newest first",
            (SortKey::Modified, false) => "oldest first",
            (SortKey::Size, true) => "largest first",
            (SortKey::Size, false) => "smallest first",
            (SortKey::Git, false) => "ascending",
            (SortKey::Git, true) => "descending",
        };
        tip += &format!("\nSorted by {}, {order}", sort_title(key).to_lowercase());
    }
    tip
}

// --- Geometry, in device-independent pixels (pure, tested) ------------------------

const PAD: f32 = 10.0;
const WIDTH: f32 = 330.0;
const TITLE_H: f32 = 22.0;
const LAYOUT_W: f32 = 72.0;
const LAYOUT_H: f32 = 54.0;
const ROW_H: f32 = 32.0;
const LABEL_W: f32 = 70.0;
const SEGMENT_H: f32 = 26.0;
const GAP: f32 = 9.0;
const DIRECTION_W: f32 = 30.0;

/// Where each choice is, and the popup's size: the same for a menu that
/// offers the same choices, whatever is chosen.
struct Grid {
    items: Vec<(Item, (f32, f32, f32, f32))>,
    /// The tops of the rows: the layouts, size, spacing, sort, hidden files.
    rows: [f32; 5],
    size: (f32, f32),
}

impl Grid {
    /// `sizes`: the current layout's; `git_row`: the git switch is offered.
    fn new(git: bool, displays: bool, sizes: &[i32], git_row: bool) -> Self {
        let mut items = Vec::new();
        let mut y = PAD;
        // The layouts, under a title.
        let layouts_top = y;
        y += TITLE_H;
        if displays {
            for (n, layout) in Layout::ALL.into_iter().enumerate() {
                let x = PAD + n as f32 * (LAYOUT_W + 4.0);
                items.push((Item::Layout(layout), (x, y, LAYOUT_W, LAYOUT_H)));
            }
            y += LAYOUT_H;
        } else {
            y += ROW_H;
        }
        y += GAP;
        // The sizes, then spacing: segments after their labels. A list with
        // one look has neither.
        let mut segments = |y: f32, items_of: Vec<Item>| {
            let w = (WIDTH - 2.0 * PAD - LABEL_W) / items_of.len().max(1) as f32;
            for (n, item) in items_of.into_iter().enumerate() {
                let x = PAD + LABEL_W + n as f32 * w;
                items.push((item, (x, y + (ROW_H - SEGMENT_H) / 2.0, w, SEGMENT_H)));
            }
        };
        let size_top = y;
        if displays {
            segments(y, sizes.iter().map(|&size| Item::Size(size)).collect());
            y += ROW_H;
        }
        let spacing_top = y;
        if displays {
            segments(y, Spacing::ALL.into_iter().map(Item::Spacing).collect());
            y += ROW_H;
        }
        // Sort: the keys, then the direction.
        let sort_top = y;
        let keys: Vec<SortKey> = sort_keys(git).collect();
        let w = (WIDTH - 2.0 * PAD - LABEL_W - DIRECTION_W - 6.0) / keys.len() as f32;
        for (n, key) in keys.into_iter().enumerate() {
            let x = PAD + LABEL_W + n as f32 * w;
            items.push((
                Item::Sort(key),
                (x, y + (ROW_H - SEGMENT_H) / 2.0, w, SEGMENT_H),
            ));
        }
        items.push((
            Item::Direction,
            (
                WIDTH - PAD - DIRECTION_W,
                y + (ROW_H - SEGMENT_H) / 2.0,
                DIRECTION_W,
                SEGMENT_H,
            ),
        ));
        y += ROW_H + GAP;
        let hidden_top = y;
        items.push((Item::Hidden, (PAD, y, WIDTH - 2.0 * PAD, ROW_H)));
        y += ROW_H;
        if git_row {
            items.push((Item::Git, (PAD, y, WIDTH - 2.0 * PAD, ROW_H)));
            y += ROW_H;
        }
        y += PAD;
        Self {
            items,
            rows: [layouts_top, size_top, spacing_top, sort_top, hidden_top],
            size: (WIDTH, y),
        }
    }

    #[cfg(test)]
    fn rect(&self, item: Item) -> Option<(f32, f32, f32, f32)> {
        self.items.iter().find(|(i, _)| *i == item).map(|(_, r)| *r)
    }

    fn item_at(&self, x: f32, y: f32) -> Option<Item> {
        self.items
            .iter()
            .find(|(_, (ix, iy, w, h))| x >= *ix && x < ix + w && y >= *iy && y < iy + h)
            .map(|(item, _)| *item)
    }

    fn index(&self, item: Item) -> usize {
        self.items.iter().position(|(i, _)| *i == item).unwrap_or(0)
    }

    /// Where the focus goes from `from` by an arrow: left and right to the
    /// item before or after on the same line, up and down to the nearest
    /// item of the line above or below.
    fn step(&self, from: Item, key: u16) -> Item {
        let at = self.index(from);
        let (_, (x, y, w, _)) = self.items[at];
        let center = x + w / 2.0;
        let same_line = |(_, (_, iy, _, _)): &&(Item, (f32, f32, f32, f32))| (iy - y).abs() < 1.0;
        match key {
            k if k == VK_LEFT.0 => {
                let before = at.checked_sub(1).map(|b| &self.items[b]);
                before.filter(same_line).map_or(from, |(i, _)| *i)
            }
            k if k == VK_RIGHT.0 => {
                let after = self.items.get(at + 1);
                after.filter(same_line).map_or(from, |(i, _)| *i)
            }
            k if k == VK_UP.0 || k == VK_DOWN.0 => {
                let down = k == VK_DOWN.0;
                // The next line's top, then its item nearest the column.
                let line = self
                    .items
                    .iter()
                    .map(|(_, (_, iy, _, _))| *iy)
                    .filter(|iy| if down { *iy > y + 1.0 } else { *iy < y - 1.0 })
                    .fold(None, |best: Option<f32>, iy| match best {
                        Some(b) if (down && b <= iy) || (!down && b >= iy) => Some(b),
                        _ => Some(iy),
                    });
                let Some(line) = line else { return from };
                self.items
                    .iter()
                    .filter(|(_, (_, iy, _, _))| (iy - line).abs() < 1.0)
                    .min_by(|(_, a), (_, b)| {
                        let da = (a.0 + a.2 / 2.0 - center).abs();
                        let db = (b.0 + b.2 / 2.0 - center).abs();
                        da.total_cmp(&db)
                    })
                    .map_or(from, |(i, _)| *i)
            }
            k if k == VK_HOME.0 => self.items[0].0,
            k if k == VK_END.0 => self.items[self.items.len() - 1].0,
            _ => from,
        }
    }

    /// Tab and Shift+Tab: the next or the previous item, round.
    fn cycle(&self, from: Item, back: bool) -> Item {
        let n = self.items.len();
        let at = self.index(from);
        self.items[if back { (at + n - 1) % n } else { (at + 1) % n }].0
    }
}

impl Shown {
    /// What choosing `item` changes.
    fn chosen(mut self, item: Item) -> Self {
        match item {
            Item::Layout(layout) => self.display.layout = layout,
            Item::Size(size) => self.display.set_size(size),
            Item::Spacing(spacing) => self.display.spacing = spacing,
            Item::Sort(key) if key != self.sort.0 => self.sort = (key, natural_descending(key)),
            Item::Sort(_) => {}
            Item::Direction => self.sort.1 = !self.sort.1,
            Item::Hidden => self.hidden_shown = !self.hidden_shown,
            Item::Git => self.git_shown = self.git_shown.map(|shown| !shown),
        }
        self
    }

    /// Whether `item` is what is chosen now (the direction and the check
    /// boxes are drawn by their own state).
    fn is_current(&self, item: Item) -> bool {
        match item {
            Item::Layout(layout) => self.display.layout == layout,
            Item::Size(size) => self.display.size() == size,
            Item::Spacing(spacing) => self.display.spacing == spacing,
            Item::Sort(key) => self.sort.0 == key,
            Item::Direction => false,
            Item::Hidden => self.hidden_shown,
            Item::Git => self.git_shown == Some(true),
        }
    }
}

/// A check box, drawn by its own mark rather than as chosen.
fn is_check(item: Item) -> bool {
    matches!(item, Item::Hidden | Item::Git)
}

// --- The window --------------------------------------------------------------------

thread_local! {
    /// The menu that is open, if one is: one at a time.
    static OPEN: Flag<isize> = const { Flag::new(0) };
    /// When a menu was last closed because another window came to the front,
    /// and whose button it was: a click on that button that closed it must
    /// not open it again at once.
    static CLOSED: Flag<Option<(isize, Instant)>> = const { Flag::new(None) };
}

/// Whether a click on `owner`'s View button now would only close the menu
/// (it was open when the click began).
pub fn just_closed(owner: HWND) -> bool {
    CLOSED.get().is_some_and(|(window, when)| {
        window == owner.0 as isize && when.elapsed() < Duration::from_millis(400)
    })
}

/// Closes the open menu, if any.
pub fn close() {
    let open = OPEN.get();
    if open != 0 {
        // SAFETY: a window of ours, or one already gone (then this fails).
        let _ = unsafe { DestroyWindow(HWND(open as _)) };
    }
}

struct Menu {
    owner: HWND,
    shown: Shown,
    grid: Grid,
    colors: Palette,
    painter: Gdi,
    hover: Option<Item>,
    /// Where the keys are; drawn only once a key was used.
    focus: Item,
    keyboard: bool,
    scale: f32,
    tracking: bool,
}

/// Shows the menu for `owner`, its bottom right corner at the screen point
/// `corner` (over the button), the focus on the current layout.
/// `keyboard`: opened by a key, so the focus shows.
pub fn show(owner: HWND, corner: POINT, shown: Shown, colors: Palette, keyboard: bool) {
    close();
    // SAFETY: a plain query on a window of ours.
    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let scale = dpi as f32 / 96.0;
    let grid = grid_for(&shown);
    let focus = if shown.displays {
        Item::Layout(shown.display.layout)
    } else {
        Item::Sort(shown.sort.0)
    };
    let (w, h) = grid.size;
    let menu = Menu {
        owner,
        shown,
        grid,
        colors,
        painter: Gdi::new(),
        hover: None,
        focus,
        keyboard,
        scale,
        tracking: false,
    };
    let spec = WindowSpec::new("YpoLite.YPlore.ViewMenu", "View")
        .with_style(WS_POPUP | WS_BORDER, WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0))
        .with_owner(owner);
    let Ok(hwnd) = window::create(&spec, Box::new(menu)) else {
        return;
    };
    let (w, h) = (
        (w * scale).round() as i32 + 2,
        (h * scale).round() as i32 + 2,
    );
    let wanted = POINT {
        x: corner.x - w,
        y: corner.y - h - (2.0 * scale) as i32,
    };
    let spot = Monitor::from_point(corner).keep_inside(wanted, (w, h));
    OPEN.set(hwnd.0 as isize);
    // SAFETY: our own new window.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), spot.x, spot.y, w, h, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// The menu's places for what it shows: the Size row has the current
/// layout's sizes.
fn grid_for(shown: &Shown) -> Grid {
    Grid::new(
        shown.git,
        shown.displays,
        shown.display.layout.sizes(),
        shown.git_shown.is_some(),
    )
}

fn key_down(key: u16) -> bool {
    // SAFETY: a plain key state query.
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

impl Menu {
    fn item_at(&self, x: i32, y: i32) -> Option<Item> {
        self.grid
            .item_at(x as f32 / self.scale, y as f32 / self.scale)
    }

    fn invalidate(hwnd: HWND) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }

    /// `item` chosen: the owner is told what the tab should show now.
    fn choose(&mut self, hwnd: HWND, item: Item) {
        let shown = self.shown.chosen(item);
        if shown != self.shown {
            // Another layout has other sizes: the Size row is made again (each
            // layout has as many, so the menu keeps its size).
            if shown.display.layout != self.shown.display.layout {
                self.grid = grid_for(&shown);
                self.hover = None;
            }
            self.shown = shown;
            let _ = post_box(self.owner, WM_VIEW_CHOSEN, WPARAM(0), shown);
        }
        Self::invalidate(hwnd);
    }

    fn close(&self, hwnd: HWND) {
        let window = hwnd.0 as isize;
        // Not inside the handler: the window's handler is dropped with it.
        window::defer(move || {
            // SAFETY: our own window (if it is gone already, this fails).
            let _ = unsafe { DestroyWindow(HWND(window as _)) };
        });
    }

    fn key(&mut self, hwnd: HWND, key: u16) -> bool {
        let ctrl = key_down(VK_CONTROL.0);
        self.keyboard = true;
        match key {
            k if k == VK_ESCAPE.0 => self.close(hwnd),
            k if k == VK_RETURN.0 => {
                self.choose(hwnd, self.focus);
                self.close(hwnd);
            }
            k if k == VK_SPACE.0 => self.choose(hwnd, self.focus),
            k if k == VK_TAB.0 => {
                self.focus = self.grid.cycle(self.focus, key_down(VK_SHIFT.0));
                Self::invalidate(hwnd);
            }
            k if ctrl && k == u16::from(b'H') => self.choose(hwnd, Item::Hidden),
            k if ctrl && k == u16::from(b'G') && self.shown.git_shown.is_some() => {
                self.choose(hwnd, Item::Git);
            }
            k if [
                VK_LEFT.0, VK_RIGHT.0, VK_UP.0, VK_DOWN.0, VK_HOME.0, VK_END.0,
            ]
            .contains(&k) =>
            {
                self.focus = self.grid.step(self.focus, k);
                Self::invalidate(hwnd);
            }
            _ => return false,
        }
        true
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let mut client = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut client) };
        let (w, h) = (client.right, client.bottom);
        let colors = self.colors;
        let scale = self.scale;
        let s = |v: f32| v * scale;
        let to_px = |(x, y, w, h): (f32, f32, f32, f32)| {
            Rect::new(x * scale, y * scale, w * scale, h * scale)
        };
        let shown = self.shown;
        let hover = self.hover;
        let focus = self.keyboard.then_some(self.focus);
        let rows = self.grid.rows;
        let items = self.grid.items.clone();
        let p = &mut self.painter;
        p.begin(w, h, colors.body);
        p.clear(colors.body);
        let label = |p: &mut Gdi, y: f32, text: &str| {
            p.text(
                Rect::new(s(PAD), s(y), s(LABEL_W), s(ROW_H)),
                text,
                Font::Ui,
                s(12.0),
                colors.dim,
                Align::Left,
            );
        };
        p.text(
            Rect::new(s(PAD), s(rows[0]), s(WIDTH - 2.0 * PAD), s(TITLE_H)),
            "Layout",
            Font::Ui,
            s(11.0),
            colors.dim,
            Align::Left,
        );
        if shown.displays {
            label(p, rows[1], "Size");
            label(p, rows[2], "Spacing");
        } else {
            p.text(
                Rect::new(s(PAD), s(rows[0] + TITLE_H), s(WIDTH - 2.0 * PAD), s(ROW_H)),
                "Details only, with --legacy-list",
                Font::Ui,
                s(12.0),
                colors.dim,
                Align::Left,
            );
        }
        label(p, rows[3], "Sort by");
        // A line between the display and the rest.
        let line_y = rows[3] - GAP / 2.0 - 2.0;
        p.fill(
            to_px((PAD, line_y, WIDTH - 2.0 * PAD, 1.0 / scale)),
            0.0,
            colors.border,
        );
        for (item, rect) in items {
            let area = to_px(rect);
            let current = shown.is_current(item);
            let face = Rect::new(
                area.x + s(1.0),
                area.y + s(1.0),
                area.w - s(2.0),
                area.h - s(2.0),
            );
            if current && !is_check(item) {
                p.fill(face, s(5.0), colors.selection);
            } else if hover == Some(item) {
                p.fill(face, s(5.0), colors.hover);
            }
            if focus == Some(item) {
                // The focus: a ring of the accent colour.
                p.fill(area, s(6.0), colors.accent);
                p.fill(face, s(5.0), colors.body);
                if current && !is_check(item) {
                    p.fill(face, s(5.0), colors.selection);
                } else if hover == Some(item) {
                    p.fill(face, s(5.0), colors.hover);
                }
            }
            let text = if current && !is_check(item) {
                Rgba::rgb(0xFFFFFF)
            } else {
                colors.text
            };
            match item {
                Item::Layout(layout) => {
                    let (picture, word) = button_face(layout);
                    p.text(
                        Rect::new(area.x, area.y + s(6.0), area.w, s(24.0)),
                        picture,
                        Font::Icon,
                        s(18.0),
                        text,
                        Align::Center,
                    );
                    p.text(
                        Rect::new(area.x, area.y + s(30.0), area.w, s(18.0)),
                        word,
                        Font::Ui,
                        s(12.0),
                        text,
                        Align::Center,
                    );
                }
                Item::Size(size) => p.text(
                    area,
                    &size.to_string(),
                    Font::Ui,
                    s(12.0),
                    text,
                    Align::Center,
                ),
                Item::Spacing(spacing) => p.text(
                    area,
                    spacing.title(),
                    Font::Ui,
                    s(12.0),
                    text,
                    Align::Center,
                ),
                Item::Sort(key) => p.text(
                    area,
                    sort_title(key),
                    Font::Ui,
                    s(12.0),
                    text,
                    Align::Center,
                ),
                Item::Direction => {
                    let arrow = if shown.sort.1 {
                        glyph::ARROW_DOWN
                    } else {
                        glyph::ARROW_UP
                    };
                    p.text(area, arrow, Font::Icon, s(12.0), text, Align::Center);
                }
                Item::Hidden | Item::Git => {
                    let (on, label, keys) = if item == Item::Git {
                        (shown.git_shown == Some(true), "Show git here", "Ctrl+G")
                    } else {
                        (shown.hidden_shown, "Show hidden files", "Ctrl+H")
                    };
                    let check = if on {
                        glyph::CHECKBOX_ON
                    } else {
                        glyph::CHECKBOX
                    };
                    let box_w = s(28.0);
                    p.text(
                        Rect::new(area.x + s(4.0), area.y, box_w, area.h),
                        check,
                        Font::Icon,
                        s(14.0),
                        colors.text,
                        Align::Center,
                    );
                    p.text(
                        Rect::new(area.x + s(4.0) + box_w + s(4.0), area.y, s(160.0), area.h),
                        label,
                        Font::Ui,
                        s(12.0),
                        colors.text,
                        Align::Left,
                    );
                    p.text(
                        Rect::new(area.x + area.w - s(60.0), area.y, s(52.0), area.h),
                        keys,
                        Font::Ui,
                        s(11.0),
                        colors.dim,
                        Align::Left,
                    );
                }
            }
        }
        p.end(hdc);
        // SAFETY: paired with BeginPaint.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }
}

impl WindowHandler for Menu {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let (x, y) = lparam_point(lparam);
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: our own window.
                    self.tracking = unsafe { TrackMouseEvent(&mut track) }.is_ok();
                }
                let over = self.item_at(x, y);
                if over != self.hover {
                    self.hover = over;
                    Self::invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                if self.hover.take().is_some() {
                    Self::invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            // `Ctrl` + wheel, as in the list: the size.
            WM_MOUSEWHEEL if wparam.0 & 0x8 != 0 && self.shown.displays => {
                let up = (hiword(wparam.0) as i16) > 0;
                let mut display = self.shown.display;
                display.step_size(up);
                self.choose(hwnd, Item::Size(display.size()));
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                if let Some(item) = self.item_at(x, y) {
                    self.focus = item;
                    self.choose(hwnd, item);
                }
                Some(LRESULT(0))
            }
            // Tab and the arrows are ours, not the dialog manager's.
            WM_GETDLGCODE => Some(LRESULT(0x0004 | 0x0001)),
            WM_KEYDOWN if self.key(hwnd, wparam.0 as u16) => Some(LRESULT(0)),
            // Another window came to the front: the menu has done its job.
            WM_ACTIVATE if u32::from(loword(wparam.0)) == WA_INACTIVE => {
                CLOSED.set(Some((self.owner.0 as isize, Instant::now())));
                self.close(hwnd);
                None
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_NCDESTROY => {
                if OPEN.get() == hwnd.0 as isize {
                    OPEN.set(0);
                }
                // SAFETY: posting to the owner, a window of ours.
                let _ = unsafe {
                    windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        Some(self.owner),
                        WM_VIEW_MENU_CLOSED,
                        WPARAM(0),
                        LPARAM(0),
                    )
                };
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(git: bool, displays: bool) -> Shown {
        Shown {
            display: Display::default(),
            sort: (SortKey::Name, false),
            hidden_shown: false,
            git_shown: None,
            git,
            displays,
        }
    }

    #[test]
    fn every_choice_is_inside_the_menu_and_none_overlap() {
        for (git, displays) in [(false, false), (false, true), (true, false), (true, true)] {
            let grid = Grid::new(git, displays, Layout::Details.sizes(), git);
            let (w, h) = grid.size;
            for (n, (item, (x, y, iw, ih))) in grid.items.iter().enumerate() {
                assert!(
                    *x >= 0.0 && *y >= 0.0 && x + iw <= w && y + ih <= h,
                    "{item:?}"
                );
                for (other, (ox, oy, ow, oh)) in &grid.items[n + 1..] {
                    let apart = x + iw <= *ox || ox + ow <= *x || y + ih <= *oy || oy + oh <= *y;
                    assert!(apart, "{item:?} and {other:?}");
                }
                let center = (x + iw / 2.0, y + ih / 2.0);
                assert_eq!(grid.item_at(center.0, center.1), Some(*item));
            }
        }
    }

    #[test]
    fn a_list_with_one_look_offers_no_layout_nor_spacing() {
        let grid = Grid::new(false, false, Layout::Details.sizes(), false);
        assert!(
            grid.items
                .iter()
                .all(|(i, _)| !matches!(i, Item::Layout(_) | Item::Spacing(_)))
        );
        assert!(
            grid.rect(Item::Sort(SortKey::Git)).is_none(),
            "no git column"
        );
        assert!(
            Grid::new(true, true, Layout::Details.sizes(), false)
                .rect(Item::Sort(SortKey::Git))
                .is_some()
        );
        assert!(grid.items.iter().all(|(i, _)| !matches!(i, Item::Size(_))));
    }

    #[test]
    fn another_layout_offers_its_own_sizes() {
        let details = shown(true, true);
        let sizes = |shown: &Shown| -> Vec<i32> {
            grid_for(shown)
                .items
                .iter()
                .filter_map(|(item, _)| match item {
                    Item::Size(size) => Some(*size),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(sizes(&details), Layout::Details.sizes());
        let grid = details.chosen(Item::Layout(Layout::Grid));
        assert_eq!(sizes(&grid), Layout::Grid.sizes());
        assert_eq!(
            grid_for(&grid).size,
            grid_for(&details).size,
            "the same size"
        );
    }

    #[test]
    fn the_buttons_tip_says_the_sort_where_there_is_no_header() {
        use y_plore::model::display::Display;
        let details = Display::default();
        assert_eq!(
            button_tip(details, (SortKey::Name, false)),
            "16 px, compact"
        );
        let grid = Display::default().with_layout(Layout::Grid);
        assert_eq!(
            button_tip(grid, (SortKey::Modified, true)),
            format!(
                "{} px, compact\nSorted by modified, newest first",
                grid.size()
            )
        );
    }

    #[test]
    fn the_arrows_move_by_lines_and_along_them() {
        let grid = Grid::new(true, true, Layout::Details.sizes(), false);
        let details = Item::Layout(Layout::Details);
        let down = grid.step(details, VK_DOWN.0);
        assert_eq!(down, Item::Size(16), "the nearest of the line below");
        assert!(
            matches!(grid.step(down, VK_UP.0), Item::Layout(_)),
            "the nearest above"
        );
        assert_eq!(grid.step(Item::Size(16), VK_RIGHT.0), Item::Size(20));
        assert!(matches!(
            grid.step(Item::Size(48), VK_DOWN.0),
            Item::Spacing(_)
        ));
        let compact = Item::Spacing(Spacing::Compact);
        assert_eq!(
            grid.step(compact, VK_RIGHT.0),
            Item::Spacing(Spacing::Normal)
        );
        assert_eq!(grid.step(compact, VK_LEFT.0), compact, "first on its line");
        let name = Item::Sort(SortKey::Name);
        assert_eq!(grid.step(name, VK_DOWN.0), Item::Hidden);
        assert_eq!(
            grid.step(Item::Hidden, VK_DOWN.0),
            Item::Hidden,
            "last line"
        );
        assert_eq!(
            grid.step(Item::Sort(SortKey::Git), VK_RIGHT.0),
            Item::Direction
        );
        assert_eq!(grid.cycle(Item::Hidden, false), details, "Tab goes round");
        assert_eq!(grid.cycle(details, true), Item::Hidden);
    }

    #[test]
    fn choosing_a_sort_key_starts_it_as_its_column_would() {
        let start = shown(true, true);
        let by_date = start.chosen(Item::Sort(SortKey::Modified));
        assert_eq!(by_date.sort, (SortKey::Modified, true), "newest first");
        assert_eq!(
            by_date.chosen(Item::Sort(SortKey::Modified)),
            by_date,
            "again: no change"
        );
        assert_eq!(
            by_date.chosen(Item::Direction).sort,
            (SortKey::Modified, false)
        );
        assert_eq!(start.chosen(Item::Size(32)).display.size(), 32);
        let normal = start.chosen(Item::Spacing(Spacing::Normal));
        assert_eq!(normal.display.spacing, Spacing::Normal);
        assert!(start.chosen(Item::Hidden).hidden_shown);
        let in_repository = Shown {
            git_shown: Some(false),
            ..start
        };
        assert_eq!(in_repository.chosen(Item::Git).git_shown, Some(true));
        assert_eq!(start.chosen(Item::Git).git_shown, None, "nothing to switch");
        assert!(grid_for(&start).rect(Item::Git).is_none());
        let with_git = grid_for(&in_repository);
        let (hidden, git) = (
            with_git.rect(Item::Hidden).unwrap(),
            with_git.rect(Item::Git).unwrap(),
        );
        assert!(git.1 > hidden.1, "under the hidden files");
        assert_eq!(with_git.step(Item::Hidden, VK_DOWN.0), Item::Git);
    }
}
