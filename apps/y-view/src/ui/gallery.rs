//! The thumbnails: the strip under the picture, and the grid that takes the
//! window when browsing the folder.

use windows::Win32::Foundation::{HWND, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use y_core::scrollbar::TrackHit;
use y_core::{font, window};
use y_view::decode::{Reply, Setting, Worker};
use y_view::thumbs::Thumbs;
use y_view::tiles::Tiles;

use super::paint::{self, Bar, Cell, Shelf};
use super::window::{App, WM_THUMB};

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
    /// The grid has the window.
    pub browsing: bool,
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

impl App {
    /// The file of the thumbnail at a point of what is under the title bar.
    pub(super) fn tile_file(&self, hwnd: HWND, (x, y): (i32, i32)) -> Option<std::path::PathBuf> {
        let tiles = self.tiles(hwnd)?;
        self.walk.file(tiles.hit(x, y, self.scroll(tiles))?)
    }

    /// The height of the strip, 0 when there is none.
    pub(super) fn strip_height(&self, hwnd: HWND) -> i32 {
        let shown = self.config.strip
            && !self.gallery.browsing
            && self.full.is_none()
            && self.walk.dir().is_some();
        if shown {
            font::scale(STRIP, window::dpi(hwnd))
        } else {
            0
        }
    }

    /// Where the thumbnails are now, if they are shown.
    fn tiles(&self, hwnd: HWND) -> Option<Tiles> {
        let (width, height) = window::client_size(hwnd);
        let bottom = height - self.top() - paint::status_height(hwnd, self.bar());
        let count = self.walk.len();
        if self.gallery.browsing {
            return Some(self.grid(hwnd).0);
        }
        let strip = self.strip_height(hwnd);
        (strip > 0).then_some(Tiles {
            cell: strip,
            area: (0, bottom - strip, width, strip),
            count,
            strip: true,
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
            count: self.walk.len(),
            strip: false,
        };
        tiles.beside_bar(font::scale(BAR, dpi))
    }

    fn scroll(&self, tiles: Tiles) -> i32 {
        tiles.clamp(if tiles.strip {
            self.gallery.strip_scroll
        } else {
            self.gallery.grid_scroll
        })
    }

    fn set_scroll(&mut self, tiles: Tiles, scroll: i32) {
        if tiles.strip {
            self.gallery.strip_scroll = tiles.clamp(scroll);
        } else {
            self.gallery.grid_scroll = tiles.clamp(scroll);
        }
    }

    /// Brings the current file's thumbnail into view.
    pub(super) fn follow(&mut self, hwnd: HWND) {
        // The sidebar takes its width first: it decides the columns.
        self.sync_side(hwnd);
        let (Some(tiles), Some(index)) = (self.tiles(hwnd), self.walk.index()) else {
            return;
        };
        let scroll = if tiles.strip {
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
                .filter_map(|index| self.walk.file(index))
                .collect();
            cell = tiles.cell;
        }
        let side = (cell - 2 * font::scale(PAD, window::dpi(hwnd))).max(1) as u32;
        let setting = Setting {
            room: (side, side),
            ..self.setting(hwnd)
        };
        let missing = self.gallery.thumbs.want(files, setting);
        if self.gallery.worker.is_none() {
            if missing.is_empty() {
                return;
            }
            let window = hwnd.0 as isize;
            self.gallery.worker = Worker::start(move |reply: Reply| {
                // Undelivered, it is dropped: the window is gone.
                let _ = window::post_box(HWND(window as _), WM_THUMB, WPARAM(0), reply);
            })
            .ok();
        }
        if let Some(worker) = &self.gallery.worker {
            worker.ask(missing);
        }
    }

    pub(super) fn thumb_read(&mut self, hwnd: HWND, reply: Reply) {
        if self.gallery.thumbs.receive(reply) {
            window::invalidate(hwnd, None);
        }
    }

    pub(super) fn forget_thumb(&mut self, file: &std::path::Path) {
        self.gallery.thumbs.forget(file);
    }

    /// What to draw of the thumbnails.
    pub(super) fn shelf(&self, hwnd: HWND) -> Option<Shelf<'_>> {
        let tiles = self.tiles(hwnd)?;
        let scroll = self.scroll(tiles);
        let pad = font::scale(PAD, window::dpi(hwnd));
        let cells = tiles
            .visible(scroll)
            .map(|index| {
                let (x, y) = tiles.at(index, scroll);
                let file = self.walk.file(index);
                Cell {
                    x,
                    y,
                    side: tiles.cell,
                    pad,
                    picture: file.and_then(|file| self.gallery.thumbs.get(&file)),
                    current: self.walk.index() == Some(index),
                }
            })
            .collect();
        let bar = self
            .gallery
            .browsing
            .then(|| self.grid(hwnd).1)
            .flatten()
            .and_then(|area| {
                let min = font::scale(THUMB, window::dpi(hwnd)) as f32;
                let thumb = tiles.bar(scroll).thumb(area.3 as f32, min)?;
                Some(Bar {
                    area,
                    thumb: (thumb.start as i32, thumb.length as i32),
                    lit: self.gallery.lit || self.gallery.held.is_some(),
                })
            });
        Some(Shelf {
            bar,
            area: tiles.area,
            grid: !tiles.strip,
            cells,
        })
    }

    /// Goes between the picture and the grid.
    pub(super) fn toggle_browse(&mut self, hwnd: HWND) {
        if self.walk.dir().is_none() || (self.gallery.browsing && self.walk.current().is_none()) {
            return;
        }
        self.gallery.browsing = !self.gallery.browsing;
        self.look_afresh();
        self.follow(hwnd);
        self.request(hwnd);
    }

    /// Moves the selection by cells, across and down.
    pub(super) fn select(&mut self, hwnd: HWND, (dx, dy): (i32, i32)) {
        let Some(tiles) = self.tiles(hwnd) else {
            return;
        };
        let Some(index) = self.walk.index() else {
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

    fn select_at(&mut self, hwnd: HWND, index: usize) {
        if self.walk.go_to(index) {
            self.warnings.clear();
            self.look_afresh();
            self.arrive(hwnd);
        }
    }

    /// A click at a point: true if it was on the thumbnails or the grid.
    pub(super) fn click_tiles(&mut self, hwnd: HWND, (x, y): (i32, i32), double: bool) -> bool {
        // The first click may have moved what is under the pointer: the
        // second opens what the first chose.
        if self.gallery.browsing && double {
            self.toggle_browse(hwnd);
            return true;
        }
        let Some(tiles) = self.tiles(hwnd) else {
            return false;
        };
        match tiles.hit(x, y, self.scroll(tiles)) {
            Some(index) => {
                self.select_at(hwnd, index);
                true
            }
            None => self.gallery.browsing,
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
                self.gallery.held = Some(offset);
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
        self.gallery.browsing
            && self.grid(hwnd).1.is_some_and(|(left, top, width, height)| {
                (left..left + width).contains(&x) && (top..top + height).contains(&y)
            })
    }

    /// The pointer moved: the thumb follows while held, and the bar is lit
    /// under the pointer. True while the thumb is held.
    pub(super) fn move_bar(&mut self, hwnd: HWND, at: (i32, i32)) -> bool {
        if let Some(offset) = self.gallery.held {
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
        if lit != self.gallery.lit {
            self.gallery.lit = lit;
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

    pub(super) fn leave_bar(&mut self, hwnd: HWND) {
        if std::mem::take(&mut self.gallery.lit) {
            window::invalidate(hwnd, None);
        }
    }

    /// The thumb is let go; true if it was held.
    pub(super) fn release_bar(&mut self, hwnd: HWND) -> bool {
        let held = self.gallery.held.take().is_some();
        if held {
            window::invalidate(hwnd, None);
        }
        held
    }

    fn scroll_grid(&mut self, hwnd: HWND, to: i32) {
        let tiles = self.grid(hwnd).0;
        self.set_scroll(tiles, to);
        self.request_thumbs(hwnd);
        window::invalidate(hwnd, None);
    }

    /// The wheel over the thumbnails; false elsewhere.
    pub(super) fn scroll_tiles(&mut self, hwnd: HWND, y: i32, notches: f64) -> bool {
        let Some(tiles) = self.tiles(hwnd) else {
            return false;
        };
        if y < tiles.area.1 || y >= tiles.area.1 + tiles.area.3 {
            return false;
        }
        // The strip goes faster: its cells are small and in one row.
        let step = if tiles.strip { 2 } else { 1 } * tiles.cell;
        let scroll = self.scroll(tiles) - (notches * f64::from(step)).round() as i32;
        self.set_scroll(tiles, scroll);
        self.request_thumbs(hwnd);
        window::invalidate(hwnd, None);
        true
    }
}
