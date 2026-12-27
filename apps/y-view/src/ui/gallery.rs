//! The thumbnails: the strip under the picture, and the grid that takes the
//! window when browsing the folder.

use std::time::Instant;

use windows::Win32::Foundation::{HWND, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MAPVK_VK_TO_CHAR, MapVirtualKeyW, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL,
    VK_MENU,
};
use y_core::scrollbar::TrackHit;
use y_core::{font, keyboard, window};
use y_explorer::sidebar::places::find_prefix;
use y_view::config::StripSide;
use y_view::decode::{Reply, Setting, Worker};
use y_view::folder::Kind;
use y_view::thumbs::Thumbs;
use y_view::tiles::Tiles;
use y_view::walk::Step;

use super::messages::WM_THUMB;
use super::paint::{self, Bar, Cell, Label, Shelf};
use super::window::App;

/// Sides at 96 DPI: a cell of the strip, of the grid, and the space kept
/// around the picture in it.
const STRIP: i32 = 96;
const GRID: i32 = 168;
const PAD: i32 = 6;
/// The grid's scroll bar: its width and the shortest thumb.
const BAR: i32 = 12;
const THUMB: i32 = 28;

impl Gallery {
    /// The thumbnails are of another tab: from their start.
    pub fn rewind(&mut self) {
        self.strip_scroll = 0;
        self.grid_scroll = 0;
    }
}

#[derive(Default)]
pub(super) struct Gallery {
    strip_scroll: i32,
    grid_scroll: i32,
    /// While the thumb is dragged: how far from its start it is held.
    held: Option<f32>,
    /// The pointer is on the scroll bar.
    lit: bool,
    thumbs: Thumbs,
    /// Its own thread, so that the picture never waits for a thumbnail.
    worker: Option<Worker>,
}

impl Gallery {
    pub(super) fn leave_bar(&mut self, hwnd: HWND) {
        if std::mem::take(&mut self.lit) {
            window::invalidate(hwnd, None);
        }
    }

    /// The thumb is let go; true if it was held.
    pub(super) fn release_bar(&mut self, hwnd: HWND) -> bool {
        let held = self.held.take().is_some();
        if held {
            window::invalidate(hwnd, None);
        }
        held
    }
}

impl App {
    /// The file of the thumbnail at a point of what is under the title bar.
    pub(super) fn tile_file(&self, hwnd: HWND, (x, y): (i32, i32)) -> Option<std::path::PathBuf> {
        let tiles = self.tiles(hwnd)?;
        let cell = tiles.hit(x, y, self.scroll(tiles))?;
        self.tab.walk.file(self.entry_of(cell)?)
    }

    /// The entry a cell stands for: the strip has the pictures only.
    fn entry_of(&self, cell: usize) -> Option<usize> {
        if !self.tab.browsing {
            self.tab.walk.pictures().get(cell).copied()
        } else {
            Some(cell)
        }
    }

    /// What the strip takes of the window at the picture's left, right and
    /// bottom: nothing when there is none.
    pub(super) fn strip_insets(&self, hwnd: HWND) -> (i32, i32, i32) {
        let size = self.strip_size(hwnd);
        match self.config.strip_side {
            StripSide::Left => (size, 0, 0),
            StripSide::Right => (0, size, 0),
            StripSide::Bottom => (0, 0, size),
        }
    }

    /// The side of a cell of the strip, 0 when there is none.
    fn strip_size(&self, hwnd: HWND) -> i32 {
        let shown = self.config.strip
            && !self.tab.browsing
            && self.full.is_none()
            && self.tab.walk.dir().is_some();
        if shown {
            font::scale(STRIP, window::dpi(hwnd))
        } else {
            0
        }
    }

    /// The grid's cell of the current entry: left, top, right and bottom of
    /// what is inside its margin, from the grid's own top left.
    pub(super) fn current_cell(&self, hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
        if !self.tab.browsing {
            return None;
        }
        let tiles = self.grid(hwnd).0;
        let (x, y) = tiles.at(self.tab.walk.index()?, self.scroll(tiles));
        let pad = font::scale(PAD, window::dpi(hwnd));
        Some((x + pad, y + pad, x + tiles.cell - pad, y + tiles.cell - pad))
    }

    /// Where the thumbnails are now, if they are shown.
    fn tiles(&self, hwnd: HWND) -> Option<Tiles> {
        let (width, height) = window::client_size(hwnd);
        let bottom = height - self.top() - paint::status_height(hwnd, self.bar());
        if self.tab.browsing {
            return Some(self.grid(hwnd).0);
        }
        let cell = self.strip_size(hwnd);
        // At a side it is a grid of one column.
        let (area, row) = match self.config.strip_side {
            StripSide::Left => ((0, 0, cell, bottom), false),
            StripSide::Right => ((width - cell, 0, cell, bottom), false),
            StripSide::Bottom => ((0, bottom - cell, width, cell), true),
        };
        (cell > 0).then(|| Tiles {
            cell,
            area,
            count: self.tab.walk.pictures().len(),
            strip: row,
        })
    }

    /// The grid, and the lane of its scroll bar if it has one.
    fn grid(&self, hwnd: HWND) -> (Tiles, Option<(i32, i32, i32, i32)>) {
        let (width, height) = window::client_size(hwnd);
        let dpi = window::dpi(hwnd);
        let bottom = height - self.top() - paint::status_height(hwnd, self.bar());
        let tiles = Tiles {
            cell: font::scale(GRID, dpi),
            area: (0, 0, width - self.side_width(hwnd), bottom),
            count: self.tab.walk.len(),
            strip: false,
        };
        tiles.beside_bar(font::scale(BAR, dpi))
    }

    fn scroll(&self, tiles: Tiles) -> i32 {
        tiles.clamp(if !self.tab.browsing {
            self.browser.gallery.strip_scroll
        } else {
            self.browser.gallery.grid_scroll
        })
    }

    fn set_scroll(&mut self, tiles: Tiles, scroll: i32) {
        if !self.tab.browsing {
            self.browser.gallery.strip_scroll = tiles.clamp(scroll);
        } else {
            self.browser.gallery.grid_scroll = tiles.clamp(scroll);
        }
    }

    /// Brings the current file's thumbnail into view.
    pub(super) fn follow(&mut self, hwnd: HWND) {
        // The sidebar takes its width first: it decides the columns.
        self.sync_panes(hwnd);
        let (Some(tiles), Some(index)) = (self.tiles(hwnd), self.tab.walk.index()) else {
            return;
        };
        // The strip counts the pictures only.
        let strip = !self.tab.browsing;
        let index = if strip {
            match self.tab.walk.pictures().binary_search(&index) {
                Ok(cell) => cell,
                Err(_) => return,
            }
        } else {
            index
        };
        let scroll = if strip {
            tiles.centre(index)
        } else {
            tiles.reveal(index, self.scroll(tiles))
        };
        self.set_scroll(tiles, scroll);
    }

    /// Asks for the thumbnails seen, and half as many on each side.
    pub(super) fn request_thumbs(&mut self, hwnd: HWND) {
        let mut files = Vec::new();
        let mut cell = 0;
        if let Some(tiles) = self.tiles(hwnd) {
            let seen = tiles.visible(self.scroll(tiles));
            let more = seen.len() / 2;
            let after = seen.end..(seen.end + more).min(tiles.count);
            let before = seen.start.saturating_sub(more)..seen.start;
            files = seen
                .chain(after)
                .chain(before)
                .filter_map(|cell| self.entry_of(cell))
                .filter(|&at| {
                    let entry = self.tab.walk.entry(at);
                    entry.is_some_and(|e| e.kind == Kind::Picture)
                })
                .filter_map(|at| self.tab.walk.file(at))
                .collect();
            cell = tiles.cell;
        }
        let side = (cell - 2 * font::scale(PAD, window::dpi(hwnd))).max(1) as u32;
        // A name takes a line under the grid's pictures.
        let named = self.tab.browsing && self.names_shown();
        let under = if named {
            paint::caption_height(window::dpi(hwnd)) as u32
        } else {
            0
        };
        let setting = Setting {
            room: (side, side.saturating_sub(under).max(1)),
            ..self.setting(hwnd)
        };
        let missing = self.browser.gallery.thumbs.want(files, setting);
        if self.browser.gallery.worker.is_none() {
            if missing.is_empty() {
                return;
            }
            let window = hwnd.0 as isize;
            self.browser.gallery.worker = Worker::start(move |reply: Reply| {
                // Undelivered, it is dropped: the window is gone.
                let _ = window::post_box(HWND(window as _), WM_THUMB, WPARAM(0), reply);
            })
            .ok();
        }
        if let Some(worker) = &self.browser.gallery.worker {
            worker.ask(missing);
        }
    }

    pub(super) fn thumb_read(&mut self, hwnd: HWND, reply: Reply) {
        if self.browser.gallery.thumbs.receive(reply) {
            window::invalidate(hwnd, None);
        }
    }

    pub(super) fn forget_thumb(&mut self, file: &std::path::Path) {
        self.browser.gallery.thumbs.forget(file);
    }

    /// What to draw of the thumbnails.
    pub(super) fn shelf(&self, hwnd: HWND) -> Option<Shelf<'_>> {
        let tiles = self.tiles(hwnd)?;
        let scroll = self.scroll(tiles);
        let pad = font::scale(PAD, window::dpi(hwnd));
        let named = self.tab.browsing && self.names_shown();
        let cells = tiles
            .visible(scroll)
            .filter_map(|cell| Some((cell, self.entry_of(cell)?)))
            .map(|(cell, index)| {
                let (x, y) = tiles.at(cell, scroll);
                let file = self.tab.walk.file(index);
                let label = self.tab.walk.entry(index).and_then(|entry| {
                    let glyph = match entry.kind {
                        Kind::Folder => '\u{E8B7}',
                        Kind::Other => '\u{E7C3}',
                        Kind::Picture => return None,
                    };
                    Some(Label {
                        glyph,
                        name: entry.name.to_string_lossy().into_owned(),
                        dim: entry.hidden,
                    })
                });
                let caption = self
                    .tab
                    .walk
                    .entry(index)
                    .filter(|entry| named && entry.kind == Kind::Picture)
                    .map(|entry| Label {
                        glyph: ' ',
                        name: entry.name.to_string_lossy().into_owned(),
                        dim: entry.hidden,
                    });
                Cell {
                    x,
                    caption,
                    y,
                    side: tiles.cell,
                    pad,
                    label,
                    picture: file.and_then(|file| self.browser.gallery.thumbs.get(&file)),
                    current: self.tab.walk.index() == Some(index),
                }
            })
            .collect();
        let bar = self
            .tab
            .browsing
            .then(|| self.grid(hwnd).1)
            .flatten()
            .and_then(|area| {
                let min = font::scale(THUMB, window::dpi(hwnd)) as f32;
                let thumb = tiles.bar(scroll).thumb(area.3 as f32, min)?;
                Some(Bar {
                    area,
                    thumb: (thumb.start as i32, thumb.length as i32),
                    lit: self.browser.gallery.lit || self.browser.gallery.held.is_some(),
                })
            });
        Some(Shelf {
            bar,
            area: tiles.area,
            grid: self.tab.browsing,
            cells,
        })
    }

    /// Goes between the picture and the grid.
    pub(super) fn toggle_browse(&mut self, hwnd: HWND) {
        // An unsaved picture has no folder to browse.
        if self.tab.walk.unsaved().is_some() {
            return;
        }
        if self.one_browser() {
            self.swap_browser(hwnd);
            return;
        }
        if self.tab.walk.dir().is_none() {
            return;
        }
        // A folder or another file is opened instead of being looked at.
        if self.tab.browsing && (self.open_entry(hwnd) || self.tab.walk.current().is_none()) {
            return;
        }
        self.tab.browsing = !self.tab.browsing;
        self.look_afresh();
        self.arrive(hwnd);
    }

    /// Moves the selection by cells, across and down.
    pub(super) fn select(&mut self, hwnd: HWND, (dx, dy): (i32, i32)) {
        let Some(tiles) = self.tiles(hwnd) else {
            return;
        };
        let Some(index) = self.tab.walk.index() else {
            return;
        };
        let by = dx as isize + dy as isize * tiles.columns() as isize;
        let last = tiles.count.saturating_sub(1);
        self.select_at(hwnd, index.saturating_add_signed(by).min(last));
    }

    /// A screen of the grid up or down.
    pub(super) fn select_page(&mut self, hwnd: HWND, by: i32) {
        let rows = self
            .tiles(hwnd)
            .map_or(1, |tiles| (tiles.area.3 / tiles.cell.max(1)).max(1));
        self.select(hwnd, (0, by * rows));
    }

    /// Whether `key`, just pressed, types a letter of a name: on the grid,
    /// without Ctrl or Alt, instead of the command it has elsewhere.
    pub(super) fn is_typing(&self, key: u16) -> bool {
        if !self.tab.browsing || keyboard::is_down(VK_CONTROL) || keyboard::is_down(VK_MENU) {
            return false;
        }
        // SAFETY: a plain query of the keyboard layout.
        let character = unsafe { MapVirtualKeyW(u32::from(key), MAPVK_VK_TO_CHAR) };
        match char::from_u32(character) {
            Some(' ') => self.browser.typed.is_typing(Instant::now()),
            Some(character) => character != '\0' && !character.is_control(),
            None => false,
        }
    }

    /// A character typed: in the sidebar if it has the keys, else the next
    /// entry of the grid whose name starts with what was typed.
    pub(super) fn type_ahead(&mut self, hwnd: HWND, code: usize) {
        let Some(character) = char::from_u32(code as u32).filter(|c| !c.is_control()) else {
            return;
        };
        if let Some(side) = self.browser.side.as_mut().filter(|side| side.is_active()) {
            side.char(character);
            window::invalidate(hwnd, None);
            return;
        }
        if !self.tab.browsing || !self.browser.typed.add(character, Instant::now()) {
            return;
        }
        let names: Vec<String> = (0..self.tab.walk.len())
            .filter_map(|at| self.tab.walk.entry(at))
            .map(|entry| entry.name.to_string_lossy().into_owned())
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        // A first letter goes on from the next one; more stay if they match.
        let from = self
            .tab
            .walk
            .index()
            .map_or(0, |at| at + usize::from(self.browser.typed.is_first()));
        let prefix = String::from_utf16_lossy(self.browser.typed.text());
        if let Some(found) = find_prefix(&names, from, &prefix) {
            self.select_at(hwnd, found);
        }
    }

    /// The keys of the pictures, on the grid: by entry, folders included.
    pub(super) fn select_step(&mut self, hwnd: HWND, step: Step) {
        let last = self.tab.walk.len().saturating_sub(1);
        let at = self.tab.walk.index().unwrap_or_default();
        let to = match step {
            Step::Previous => at.saturating_sub(1),
            Step::Next => (at + 1).min(last),
            Step::First => 0,
            Step::Last => last,
        };
        self.select_at(hwnd, to);
    }

    fn select_at(&mut self, hwnd: HWND, index: usize) {
        if self.tab.walk.go_to(index) {
            self.warnings.clear();
            self.look_afresh();
            self.arrive(hwnd);
        }
    }

    /// A click at a point: true if it was on the thumbnails or the grid.
    pub(super) fn click_tiles(&mut self, hwnd: HWND, (x, y): (i32, i32), double: bool) -> bool {
        // The first click may have moved what is under the pointer: the
        // second opens what the first chose.
        if self.tab.browsing && double {
            self.open_selected(hwnd, self.config.double_click_new_tab);
            return true;
        }
        let Some(tiles) = self.tiles(hwnd) else {
            return false;
        };
        match tiles.hit(x, y, self.scroll(tiles)) {
            Some(cell) => {
                if let Some(index) = self.entry_of(cell) {
                    self.select_at(hwnd, index);
                }
                true
            }
            None => self.tab.browsing,
        }
    }

    /// A press on the scroll bar: the thumb is taken, or the track pages.
    /// False elsewhere.
    pub(super) fn press_bar(&mut self, hwnd: HWND, (x, y): (i32, i32)) -> bool {
        if !self.on_bar(hwnd, (x, y)) {
            return false;
        }
        let (tiles, Some(area)) = self.grid(hwnd) else {
            return false;
        };
        let scroll = self.scroll(tiles);
        let min = font::scale(THUMB, window::dpi(hwnd)) as f32;
        let page = (tiles.area.3 - tiles.cell).max(tiles.cell);
        match tiles
            .bar(scroll)
            .hit((y - area.1) as f32, area.3 as f32, min)
        {
            Some(TrackHit::Thumb(offset)) => {
                self.browser.gallery.held = Some(offset);
                window::capture_mouse(hwnd);
                window::invalidate(hwnd, None);
            }
            Some(TrackHit::Before) => self.scroll_grid(hwnd, scroll - page),
            Some(TrackHit::After) => self.scroll_grid(hwnd, scroll + page),
            None => {}
        }
        true
    }

    fn on_bar(&self, hwnd: HWND, (x, y): (i32, i32)) -> bool {
        self.tab.browsing
            && self.grid(hwnd).1.is_some_and(|(left, top, width, height)| {
                (left..left + width).contains(&x) && (top..top + height).contains(&y)
            })
    }

    /// The pointer moved: the thumb follows while held, and the bar is lit
    /// under the pointer. True while the thumb is held.
    pub(super) fn move_bar(&mut self, hwnd: HWND, at: (i32, i32)) -> bool {
        if let Some(offset) = self.browser.gallery.held {
            if let (tiles, Some(area)) = self.grid(hwnd) {
                let min = font::scale(THUMB, window::dpi(hwnd)) as f32;
                let start = (at.1 - area.1) as f32 - offset;
                let to = tiles
                    .bar(self.scroll(tiles))
                    .first_at(start, area.3 as f32, min);
                self.scroll_grid(hwnd, to as i32);
            }
            return true;
        }
        let lit = self.on_bar(hwnd, at);
        if lit != self.browser.gallery.lit {
            self.browser.gallery.lit = lit;
            window::invalidate(hwnd, None);
        }
        if lit {
            // So that it goes out when the pointer leaves the window.
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            // SAFETY: a structure of the size it states, on our own window.
            let _ = unsafe { TrackMouseEvent(&mut track) };
        }
        false
    }

    fn scroll_grid(&mut self, hwnd: HWND, to: i32) {
        let tiles = self.grid(hwnd).0;
        self.set_scroll(tiles, to);
        self.request_thumbs(hwnd);
        window::invalidate(hwnd, None);
    }

    /// The wheel over the thumbnails; false elsewhere.
    pub(super) fn scroll_tiles(&mut self, hwnd: HWND, (x, y): (i32, i32), notches: f64) -> bool {
        let Some(tiles) = self.tiles(hwnd) else {
            return false;
        };
        let (left, top, width, height) = tiles.area;
        // The grid's bar is beside it, and scrolls it too.
        let beside = !self.tab.browsing && (x < left || x >= left + width);
        if beside || y < top || y >= top + height {
            return false;
        }
        // The strip goes faster: its cells are small and in one row.
        let step = if self.tab.browsing { 1 } else { 2 } * tiles.cell;
        let scroll = self.scroll(tiles) - (notches * f64::from(step)).round() as i32;
        self.set_scroll(tiles, scroll);
        self.request_thumbs(hwnd);
        window::invalidate(hwnd, None);
        true
    }
}
