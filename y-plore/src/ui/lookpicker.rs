//! The picker of a folder's look (phase 4, D11): a small popup under the
//! pointer with a grid of the catalog's icons (scrolled with the wheel when
//! long), its colours and a *Default* button. Each click is applied at once
//! (the owner is told with [`WM_LOOK_CHOSEN`]) and the popup stays open, so
//! an icon and a colour take two clicks; Esc, Enter or a click elsewhere
//! closes it. Drawn with the GDI painter like the other popups; nothing here
//! touches the disk (a file's icon is read by `looks`, on a thread).

use std::cell::Cell as Flag;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetClientRect, HWND_TOP, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos,
    WA_INACTIVE, WINDOW_EX_STYLE, WM_ACTIVATE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WS_BORDER, WS_EX_TOOLWINDOW, WS_POPUP,
};
use y_core::monitor::Monitor;
use y_core::window::{self, WindowHandler, WindowSpec, hiword, loword, lparam_point, post_box};
use y_plore::look::{Catalog, Look, Source};

use crate::ui::frame::Palette;
use crate::ui::looks;
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba};

pub use y_plore::msgs::WM_LOOK_CHOSEN;

/// What can be clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    /// An icon of the catalog (its index).
    Icon(usize),
    /// A colour of the catalog, or none (the text's own).
    Color(Option<usize>),
    Default,
}

// --- Geometry, in device-independent pixels (pure, tested) ------------------------

const PAD: f32 = 12.0;
const TITLE_H: f32 = 30.0;
const CELL: f32 = 34.0;
const COLS: usize = 6;
/// Rows of icons shown at once; more scroll.
const ICON_ROWS: usize = 6;
const GAP: f32 = 12.0;
const SWATCH: f32 = 18.0;
const SWATCH_GAP: f32 = 4.0;
const COLOR_ROW_H: f32 = 22.0;
const BUTTON_H: f32 = 28.0;
const WIDTH: f32 = 2.0 * PAD + COLS as f32 * CELL;
/// Swatches in a row: as many as the grid is wide.
const SWATCHES: usize = ((WIDTH - 2.0 * PAD + SWATCH_GAP) / (SWATCH + SWATCH_GAP)) as usize;

/// The popup's layout, for a catalog of so many icons and colours, scrolled
/// to the row of icons `top`.
#[derive(Clone, Copy, Debug)]
struct Grid {
    icons: usize,
    colors: usize,
    top: usize,
}

impl Grid {
    fn icon_rows(&self) -> usize {
        self.icons.div_ceil(COLS)
    }

    fn shown_rows(&self) -> usize {
        self.icon_rows().min(ICON_ROWS)
    }

    fn max_top(&self) -> usize {
        self.icon_rows() - self.shown_rows()
    }

    /// The swatches, the one for no colour included, in rows.
    fn color_rows(&self) -> usize {
        (self.colors + 1).div_ceil(SWATCHES)
    }

    fn icons_bottom(&self) -> f32 {
        TITLE_H + self.shown_rows() as f32 * CELL
    }

    fn button_top(&self) -> f32 {
        self.icons_bottom() + GAP + self.color_rows() as f32 * COLOR_ROW_H + GAP
    }

    /// The popup's size.
    fn size(&self) -> (f32, f32) {
        (WIDTH, self.button_top() + BUTTON_H + PAD)
    }

    /// The icons whose row is shown.
    fn shown_icons(&self) -> std::ops::Range<usize> {
        let first = self.top * COLS;
        first..self.icons.min(first + self.shown_rows() * COLS)
    }

    /// Every cell shown.
    fn cells(&self) -> impl Iterator<Item = Cell> {
        let colors = std::iter::once(None).chain((0..self.colors).map(Some));
        self.shown_icons()
            .map(Cell::Icon)
            .chain(colors.map(Cell::Color))
            .chain([Cell::Default])
    }

    /// Where a cell shown is: (x, y, w, h).
    fn rect(&self, cell: Cell) -> (f32, f32, f32, f32) {
        match cell {
            Cell::Icon(index) => {
                let row = (index / COLS).saturating_sub(self.top);
                (
                    PAD + (index % COLS) as f32 * CELL,
                    TITLE_H + row as f32 * CELL,
                    CELL,
                    CELL,
                )
            }
            Cell::Color(color) => {
                let slot = color.map_or(0, |c| c + 1);
                let top = self.icons_bottom() + GAP + (slot / SWATCHES) as f32 * COLOR_ROW_H;
                (
                    PAD + (slot % SWATCHES) as f32 * (SWATCH + SWATCH_GAP),
                    top + (COLOR_ROW_H - SWATCH) / 2.0,
                    SWATCH,
                    SWATCH,
                )
            }
            Cell::Default => (PAD, self.button_top(), WIDTH - 2.0 * PAD, BUTTON_H),
        }
    }

    /// The cell under (`x`, `y`).
    fn cell_at(&self, x: f32, y: f32) -> Option<Cell> {
        self.cells().find(|&cell| {
            // The swatches are small: their gaps count as theirs, so none
            // is missed.
            let slack = match cell {
                Cell::Color(_) => SWATCH_GAP / 2.0,
                _ => 0.0,
            };
            let (cx, cy, w, h) = self.rect(cell);
            x >= cx - slack && x < cx + w + slack && y >= cy - slack && y < cy + h + slack
        })
    }
}

// --- The window --------------------------------------------------------------------

thread_local! {
    /// The picker that is open, if one is: one at a time.
    static OPEN: Flag<isize> = const { Flag::new(0) };
}

struct Picker {
    owner: HWND,
    folder: String,
    look: Look,
    colors: Palette,
    /// As it was when the popup opened.
    catalog: Rc<Catalog>,
    grid: Grid,
    painter: Gdi,
    hover: Option<Cell>,
    scale: f32,
    tracking: bool,
}

/// Shows the picker for `folder` at the screen point `at`, starting from
/// `look`. A click makes the owner get [`WM_LOOK_CHOSEN`].
pub fn show(owner: HWND, at: POINT, folder: &str, look: Look, colors: Palette) {
    let open = OPEN.get();
    if open != 0 {
        // SAFETY: a window of ours, or one already gone (then this fails).
        let _ = unsafe { DestroyWindow(HWND(open as _)) };
        OPEN.set(0);
    }
    // SAFETY: a plain query on a window of ours.
    let dpi = unsafe { GetDpiForWindow(owner) }.max(96);
    let scale = dpi as f32 / 96.0;
    let catalog = looks::catalog();
    let mut grid = Grid {
        icons: catalog.icons.len(),
        colors: catalog.colors.len(),
        top: 0,
    };
    // The folder's icon is in view.
    if let Some(own) = look.icon_text()
        && let Some(at) = catalog
            .icons
            .iter()
            .position(|i| i.name.eq_ignore_ascii_case(own))
    {
        grid.top = (at / COLS).min(grid.max_top());
    }
    let (w, h) = grid.size();
    let picker = Picker {
        owner,
        folder: folder.to_string(),
        look,
        colors,
        catalog,
        grid,
        painter: Gdi::new(),
        hover: None,
        scale,
        tracking: false,
    };
    let spec = WindowSpec::new("YpoLite.YPlore.LookPicker", "")
        .with_style(WS_POPUP | WS_BORDER, WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0))
        .with_owner(owner);
    let Ok(hwnd) = window::create(&spec, Box::new(picker)) else {
        return;
    };
    let (w, h) = (
        (w * scale).round() as i32 + 2,
        (h * scale).round() as i32 + 2,
    );
    let spot = Monitor::from_point(at).keep_inside(at, (w, h));
    OPEN.set(hwnd.0 as isize);
    // SAFETY: our own new window.
    unsafe {
        let _ = SetWindowPos(hwnd, Some(HWND_TOP), spot.x, spot.y, w, h, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(hwnd);
    }
}

/// A file's icon has arrived: the picker, if one is open, draws it.
pub fn repaint() {
    let open = OPEN.get();
    if open != 0 {
        // SAFETY: a window of ours, or one already gone (then this fails).
        let _ = unsafe { InvalidateRect(Some(HWND(open as _)), None, false) };
    }
}

impl Picker {
    fn cell_at(&self, x: i32, y: i32) -> Option<Cell> {
        self.grid
            .cell_at(x as f32 / self.scale, y as f32 / self.scale)
    }

    /// The wheel: the icons move by a row per notch (`delta` is 120 each).
    fn wheel(&mut self, hwnd: HWND, delta: i16) {
        let rows = if delta > 0 { -1 } else { 1 };
        let top = self
            .grid
            .top
            .saturating_add_signed(rows)
            .min(self.grid.max_top());
        if top != self.grid.top {
            self.grid.top = top;
            // What was under the pointer has moved.
            self.hover = None;
            // SAFETY: our own window.
            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
        }
    }

    /// A click: the look changes (an icon clicked again goes back to the
    /// folder's), and the owner is told.
    fn choose(&mut self, hwnd: HWND, cell: Cell) {
        match cell {
            Cell::Icon(index) => {
                let chosen = is_current(&self.catalog, &self.look, cell);
                self.look.icon = if chosen {
                    None
                } else {
                    self.catalog.icons.get(index).map(|i| i.name.clone())
                };
            }
            Cell::Color(color) => {
                self.look.color = color
                    .and_then(|c| self.catalog.colors.get(c))
                    .map(|c| c.name.clone());
            }
            Cell::Default => self.look = Look::default(),
        }
        let chosen = (self.folder.clone(), self.look.clone());
        let _ = post_box(self.owner, WM_LOOK_CHOSEN, WPARAM(0), chosen);
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }

    fn close(&self, hwnd: HWND) {
        let window = hwnd.0 as isize;
        // Not inside the handler: the window's handler is dropped with it.
        window::defer(move || {
            // SAFETY: our own window (if it is gone already, this fails).
            let _ = unsafe { DestroyWindow(HWND(window as _)) };
        });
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
        let to_px = |(x, y, w, h): (f32, f32, f32, f32)| {
            Rect::new(x * scale, y * scale, w * scale, h * scale)
        };
        let hover = self.hover;
        let grid = self.grid;
        let catalog = self.catalog.clone();
        let own = self.look.clone();
        let current = |cell: Cell| is_current(&catalog, &own, cell);
        let rgb = |color: usize| {
            catalog
                .colors
                .get(color)
                .map(|c| Rgba::rgb(c.rgb(colors.dark)))
        };
        let glyph_color = own
            .color_text()
            .and_then(|name| catalog.color(name))
            .map(|c| Rgba::rgb(c.rgb(colors.dark)));
        let s = |v: f32| v * scale;
        let image_size = s(20.0).round() as i32;
        let title = format!("Look of {}", folder_name(&self.folder));
        let p = &mut self.painter;
        p.begin(w, h, colors.body);
        p.clear(colors.body);
        p.text(
            Rect::new(s(PAD), 0.0, w as f32 - s(2.0 * PAD), s(TITLE_H)),
            &title,
            Font::Ui,
            s(11.0),
            colors.dim,
            Align::Left,
        );
        for index in grid.shown_icons() {
            let cell = Cell::Icon(index);
            let area = to_px(grid.rect(cell));
            let inner = Rect::new(
                area.x + s(1.0),
                area.y + s(1.0),
                area.w - s(2.0),
                area.h - s(2.0),
            );
            if current(cell) {
                p.fill(inner, s(6.0), colors.selection);
            } else if hover == Some(cell) {
                p.fill(inner, s(6.0), colors.hover);
            }
            let color = if current(cell) {
                glyph_color.unwrap_or(colors.text)
            } else {
                colors.text
            };
            match &catalog.icons[index].source {
                Source::Glyph(glyph) => p.text(
                    area,
                    &glyph.to_string(),
                    Font::Icon,
                    s(15.0),
                    color,
                    Align::Center,
                ),
                // Nothing until it is read; a dim mark if it cannot be.
                Source::File { path, index } => match looks::image(path, *index, image_size) {
                    Some(icon) => p.icon(area, icon.handle(), image_size),
                    None => p.text(area, "…", Font::Ui, s(13.0), colors.dim, Align::Center),
                },
            }
        }
        // A thin bar at the right when there are more icons than fit.
        if grid.max_top() > 0 {
            let track = grid.shown_rows() as f32 * CELL;
            let rows = grid.icon_rows() as f32;
            p.fill(
                to_px((
                    WIDTH - PAD / 2.0 - 1.5,
                    TITLE_H + track * grid.top as f32 / rows,
                    3.0,
                    track * grid.shown_rows() as f32 / rows,
                )),
                s(1.5),
                colors.border,
            );
        }
        let swatches = std::iter::once(None).chain((0..grid.colors).map(Some));
        for swatch in swatches {
            let cell = Cell::Color(swatch);
            let area = to_px(grid.rect(cell));
            let ring = s(3.0);
            if current(cell) {
                // A ring of the accent colour around the chosen one.
                let outer = Rect::new(
                    area.x - ring,
                    area.y - ring,
                    area.w + 2.0 * ring,
                    area.h + 2.0 * ring,
                );
                p.fill(outer, outer.w / 2.0, colors.accent);
                let gap = Rect::new(
                    area.x - ring / 2.0,
                    area.y - ring / 2.0,
                    area.w + ring,
                    area.h + ring,
                );
                p.fill(gap, gap.w / 2.0, colors.body);
            } else if hover == Some(cell) {
                let outer = Rect::new(
                    area.x - ring,
                    area.y - ring,
                    area.w + 2.0 * ring,
                    area.h + 2.0 * ring,
                );
                p.fill(outer, outer.w / 2.0, colors.hover);
            }
            match swatch.and_then(rgb) {
                Some(color) => p.fill(area, area.w / 2.0, color),
                None => {
                    // No colour: a hollow circle, in the text's colour.
                    p.fill(area, area.w / 2.0, colors.dim);
                    let hole = Rect::new(
                        area.x + s(2.0),
                        area.y + s(2.0),
                        area.w - s(4.0),
                        area.h - s(4.0),
                    );
                    p.fill(hole, hole.w / 2.0, colors.body);
                }
            }
        }
        let button = to_px(grid.rect(Cell::Default));
        let face = Rect::new(
            button.x + 1.0,
            button.y + 1.0,
            button.w - 2.0,
            button.h - 2.0,
        );
        p.fill(button, s(6.0), colors.border);
        p.fill(face, s(5.0), colors.body);
        if hover == Some(Cell::Default) {
            p.fill(face, s(5.0), colors.hover);
        }
        let label = if current(Cell::Default) {
            "Default look (as now)"
        } else {
            "Default look"
        };
        p.text(button, label, Font::Ui, s(12.0), colors.text, Align::Center);
        p.end(hdc);
        // SAFETY: paired with BeginPaint.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }
}

/// Whether `cell` is what `look` has now.
fn is_current(catalog: &Catalog, look: &Look, cell: Cell) -> bool {
    // A name the catalog does not have is no cell's: neither is "none".
    let is = |own: Option<&str>, name: &str| own.is_some_and(|own| own.eq_ignore_ascii_case(name));
    match cell {
        Cell::Icon(index) => catalog
            .icons
            .get(index)
            .is_some_and(|i| is(look.icon_text(), &i.name)),
        Cell::Color(Some(color)) => catalog
            .colors
            .get(color)
            .is_some_and(|c| is(look.color_text(), &c.name)),
        Cell::Color(None) => look.color.is_none(),
        Cell::Default => look.is_default(),
    }
}

/// The folder's last part, or the drive: what the title names.
fn folder_name(path: &str) -> String {
    y_plore::settings::favourites::default_name(path)
}

impl WindowHandler for Picker {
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
                let over = self.cell_at(x, y);
                if over != self.hover {
                    self.hover = over;
                    // SAFETY: our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                if self.hover.take().is_some() {
                    // SAFETY: our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                self.wheel(hwnd, hiword(wparam.0) as i16);
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                if let Some(cell) = self.cell_at(x, y) {
                    self.choose(hwnd, cell);
                }
                Some(LRESULT(0))
            }
            WM_KEYDOWN
                if wparam.0 == usize::from(VK_ESCAPE.0) || wparam.0 == usize::from(VK_RETURN.0) =>
            {
                self.close(hwnd);
                Some(LRESULT(0))
            }
            // Another window came to the front: the picker has done its job.
            WM_ACTIVATE if u32::from(loword(wparam.0)) == WA_INACTIVE => {
                self.close(hwnd);
                None
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            windows::Win32::UI::WindowsAndMessaging::WM_NCDESTROY => {
                OPEN.with(|open| {
                    if open.get() == hwnd.0 as isize {
                        open.set(0);
                    }
                });
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(icons: usize, colors: usize, top: usize) -> Grid {
        Grid { icons, colors, top }
    }

    fn centre(grid: Grid, cell: Cell) -> (f32, f32) {
        let (x, y, w, h) = grid.rect(cell);
        (x + w / 2.0, y + h / 2.0)
    }

    #[test]
    fn every_cell_shown_is_found_at_its_centre_inside_the_popup_and_apart() {
        for grid in [
            grid(24, 8, 0),
            grid(100, 30, 5),
            grid(3, 0, 0),
            grid(0, 8, 0),
        ] {
            let (width, height) = grid.size();
            let cells: Vec<Cell> = grid.cells().collect();
            for (i, &cell) in cells.iter().enumerate() {
                let (x, y) = centre(grid, cell);
                assert_eq!(grid.cell_at(x, y), Some(cell), "{grid:?} {cell:?}");
                let (ax, ay, aw, ah) = grid.rect(cell);
                assert!(
                    ax >= 0.0 && ay >= 0.0 && ax + aw <= width && ay + ah <= height,
                    "{grid:?} {cell:?} inside"
                );
                for &other in &cells[i + 1..] {
                    let (bx, by, bw, bh) = grid.rect(other);
                    let apart = ax + aw <= bx || bx + bw <= ax || ay + ah <= by || by + bh <= ay;
                    assert!(apart, "{cell:?} and {other:?}");
                }
            }
        }
    }

    #[test]
    fn a_long_list_of_icons_shows_six_rows_and_scrolls_to_the_last() {
        let long = grid(100, 8, 0);
        assert_eq!((long.shown_rows(), long.max_top()), (6, 11));
        assert_eq!(long.shown_icons(), 0..36);
        assert_eq!(grid(100, 8, 11).shown_icons(), 66..100);
        assert_eq!(long.size(), grid(36, 8, 0).size(), "no taller");
        assert_eq!(grid(24, 8, 0).max_top(), 0);
    }

    #[test]
    fn the_colours_wrap_after_the_grids_width() {
        assert_eq!(SWATCHES, 9);
        assert_eq!(grid(24, 8, 0).color_rows(), 1);
        assert_eq!(grid(24, 9, 0).color_rows(), 2);
        assert!(grid(24, 9, 0).size().1 > grid(24, 8, 0).size().1);
    }

    #[test]
    fn the_title_and_the_margins_are_nothing() {
        let grid = grid(24, 8, 0);
        assert_eq!(grid.cell_at(5.0, 5.0), None);
        assert_eq!(grid.cell_at(grid.size().0 - 2.0, grid.size().1 - 2.0), None);
        let (x, y, w, _) = grid.rect(Cell::Icon(0));
        assert_eq!(
            grid.cell_at(x + w / 2.0, y - 4.0),
            None,
            "between the title and the grid"
        );
    }
}
