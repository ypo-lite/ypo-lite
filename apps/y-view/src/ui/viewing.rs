//! The status bar's button and its popup (y-explorer's, as y-plore's). Over
//! the grid it is View: what is listed, in which order, hidden files and the
//! names. Over a picture it is the zoom (`zooming`).

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::HDC;
use windows::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_MOUSEMOVE};
use y_core::window;
use y_explorer::controls::paint::{Gdi, Rgba, glyph};
use y_explorer::viewpop::{self, Button, Choices, Row, Segment, Tile};
use y_view::folder::{Kinds, Show, Sort, SortKey};

use super::messages::{WM_VIEW_CHOSEN, WM_VIEW_CLOSED};
use super::paint;
use super::window::App;

#[derive(Default)]
pub(super) struct ViewButton {
    hover: bool,
    open: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct ViewChoices {
    show: Show,
    sort: Sort,
    names: bool,
}

const KINDS: [(Kinds, &str, &str); 3] = [
    (Kinds::Pictures, "\u{EB9F}", "Pictures"),
    (Kinds::Folders, glyph::VIEW_GRID, "Folders"),
    (Kinds::All, glyph::VIEW_LIST, "All files"),
];
const KEYS: [(SortKey, &str); 4] = [
    (SortKey::Name, "Name"),
    (SortKey::Date, "Date"),
    (SortKey::Size, "Size"),
    (SortKey::Type, "Type"),
];

const KIND: u32 = 100;
const KEY: u32 = 200;
const DIRECTION: u32 = 1;
const HIDDEN: u32 = 2;
const NAMES: u32 = 3;

impl ViewChoices {
    fn chosen(mut self, id: u32) -> Self {
        match id {
            DIRECTION => self.sort.descending = !self.sort.descending,
            HIDDEN => self.show.hidden = !self.show.hidden,
            NAMES => self.names = !self.names,
            KIND..KEY => {
                if let Some(&(kinds, ..)) = KINDS.get((id - KIND) as usize) {
                    self.show.kinds = kinds;
                }
            }
            _ => {
                if let Some(&(key, _)) = KEYS.get(id.wrapping_sub(KEY) as usize) {
                    self.sort.key = key;
                }
            }
        }
        self
    }
}

impl Choices for ViewChoices {
    fn rows(&self) -> Vec<Row> {
        let tiles = KINDS
            .iter()
            .zip(KIND..)
            .map(|(&(kinds, picture, word), id)| Tile {
                id,
                picture,
                word,
                on: self.show.kinds == kinds,
            });
        let keys = KEYS.iter().zip(KEY..).map(|(&(key, word), id)| Segment {
            id,
            word: word.to_string(),
            on: self.sort.key == key,
        });
        let check = |id, label, keys: &str, on| Row::Check {
            id,
            label,
            keys: keys.to_string(),
            on,
        };
        vec![
            Row::Tiles("Show", tiles.collect()),
            Row::Gap,
            Row::Line,
            Row::Segments {
                label: "Sort by",
                segments: keys.collect(),
                arrow: Some((DIRECTION, self.sort.descending)),
            },
            Row::Gap,
            check(HIDDEN, "Show hidden files", "Ctrl+H", self.show.hidden),
            check(NAMES, "File names", "", self.names),
        ]
    }

    fn choose(&mut self, owner: HWND, id: u32) {
        let chosen = self.chosen(id);
        if chosen != *self {
            *self = chosen;
            // Undelivered, it is dropped: the window is gone.
            let _ = window::post_box(owner, WM_VIEW_CHOSEN, WPARAM(0), chosen);
        }
    }

    fn shortcut(&self, key: u16) -> Option<u32> {
        (key == u16::from(b'H')).then_some(HIDDEN)
    }
}

impl ViewButton {
    /// The pointer has left the window.
    pub(super) fn leave(&mut self, hwnd: HWND) {
        if std::mem::take(&mut self.hover) {
            window::invalidate(hwnd, None);
        }
    }
}

impl App {
    /// Whether the grid's cells are named: unless said otherwise, when more
    /// than pictures are listed.
    pub(super) fn names_shown(&self) -> bool {
        self.config
            .names
            .unwrap_or(self.config.show.kinds != Kinds::Pictures)
    }

    fn choices(&self) -> ViewChoices {
        ViewChoices {
            show: self.config.show,
            sort: self.tab.walk.sort(),
            names: self.names_shown(),
        }
    }

    fn button(&self, hwnd: HWND) -> Button {
        let (picture, word) = match self.zoom_shown(hwnd) {
            Some(percent) => ("\u{E71E}", format!("{percent} %").into()),
            None => self.view_face(),
        };
        Button {
            picture,
            word,
            hover: self.browser.view_button.hover,
            open: self.browser.view_button.open,
        }
    }

    /// The zoom of the picture shown, in percent; none over the grid.
    fn zoom_shown(&self, hwnd: HWND) -> Option<f64> {
        if self.tab.browsing {
            return None;
        }
        let natural = self.natural()?;
        let layout = self.tab.view.layout(natural, self.room(hwnd));
        Some((layout.scale * 100.0).round())
    }

    fn view_face(&self) -> (&'static str, std::borrow::Cow<'static, str>) {
        let kinds = self.config.show.kinds;
        let (_, picture, word) = KINDS
            .into_iter()
            .find(|&(k, ..)| k == kinds)
            .unwrap_or(KINDS[0]);
        (picture, word.into())
    }

    /// Where the button is in the window, if it is shown.
    pub(super) fn view_button_area(&self, hwnd: HWND) -> Option<RECT> {
        let shown =
            (self.tab.browsing || self.natural().is_some()) && self.bar() && !self.start_wanted();
        if !shown {
            return None;
        }
        let (right, bottom) = window::client_size(hwnd);
        let width = self
            .button(hwnd)
            .width(&mut Gdi::new(), self.frame.scale())
            .ceil() as i32;
        Some(RECT {
            left: right - width,
            top: bottom - paint::status_height(hwnd, true),
            right,
            bottom,
        })
    }

    pub(super) fn paint_view_button(&self, hwnd: HWND, hdc: HDC) {
        let Some(area) = self.view_button_area(hwnd) else {
            return;
        };
        let colors = self.frame.palette();
        let back = u32::from(paint::greys(self.dark).status) * 0x01_01_01;
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        // Made for this painting only: no buffer is kept.
        let mut p = Gdi::new();
        p.begin(width, height, Rgba::rgb(back));
        p.clear(Rgba::rgb(back));
        let scale = self.frame.scale();
        self.button(hwnd)
            .paint(&mut p, 0.0, height as f32, scale, &colors);
        p.end_at(hdc, area.left, area.top);
    }

    pub(super) fn open_view_popup(&mut self, hwnd: HWND, keyboard: bool) {
        let zoom = match self.tab.browsing {
            true => None,
            false => match self.zoom_choices(hwnd) {
                Some(choices) => Some(choices),
                None => return,
            },
        };
        let (right, bottom) = window::client_size(hwnd);
        let corner = POINT {
            x: right,
            y: bottom - paint::status_height(hwnd, self.bar()),
        };
        let corner = window::to_screen(hwnd, corner);
        let (choices, colors) = (self.choices(), self.frame.palette());
        self.browser.view_button.open = true;
        window::invalidate(hwnd, None);
        // Its window is made outside this message.
        window::defer(move || match zoom {
            Some(zoom) => viewpop::show(hwnd, corner, zoom, colors, keyboard, WM_VIEW_CLOSED),
            None => viewpop::show(hwnd, corner, choices, colors, keyboard, WM_VIEW_CLOSED),
        });
    }

    pub(super) fn view_popup_closed(&mut self, hwnd: HWND) {
        self.browser.view_button.open = false;
        window::invalidate(hwnd, None);
    }

    /// Applies what the popup now shows.
    pub(super) fn apply_view(&mut self, hwnd: HWND, chosen: ViewChoices) {
        let now = self.choices();
        if chosen.names != now.names {
            self.set_names(hwnd, chosen.names);
        }
        if chosen.show != now.show {
            self.set_show(hwnd, chosen.show);
        }
        if chosen.sort != now.sort {
            self.resort(hwnd, chosen.sort);
        }
    }

    pub(super) fn set_names(&mut self, hwnd: HWND, shown: bool) {
        self.keep(hwnd, |config| config.names = Some(shown));
        self.request_thumbs(hwnd);
        window::invalidate(hwnd, None);
    }

    /// The mouse on the button; `None` leaves the message to the window.
    pub(super) fn view_button_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        if !matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN) || y_core::frame::dragging() {
            return None;
        }
        let (x, y) = window::lparam_point(lparam);
        let area = self.view_button_area(hwnd);
        let on = area.is_some_and(|a| x >= a.left && x < a.right && y >= a.top && y < a.bottom);
        if on != self.browser.view_button.hover {
            self.browser.view_button.hover = on;
            window::invalidate(hwnd, area.as_ref());
        }
        if !on {
            return None;
        }
        if msg == WM_MOUSEMOVE {
            window::track_mouse_leave(hwnd);
        } else if !viewpop::just_closed(hwnd) {
            self.open_view_popup(hwnd, false);
        }
        Some(LRESULT(0))
    }
}
