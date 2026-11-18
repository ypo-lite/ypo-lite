//! The suggestion list under the go-to box: a popup that never takes the
//! focus (typing stays in the box), drawn with the S2 GDI painter. The main
//! window fills its [`View`]; a click posts [`WM_NAV_PICK`] to it.

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, HWND_TOP, MA_NOACTIVATE, PostMessageW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WM_APP, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WS_BORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::Result;
use y_core::window::{self, WindowHandler, WindowSpec};

use crate::gdi::Gdi;
use crate::painter::{Align, Font, Painter, Rect, Rgba, glyph};

/// Posted to the owner when a row is clicked: `wParam` = the row.
pub const WM_NAV_PICK: u32 = WM_APP + 12;
/// Rows shown at once; more scroll.
pub const VISIBLE: usize = 12;

pub struct Row {
    pub name: String,
    pub hidden: bool,
}

#[derive(Default)]
pub struct View {
    pub rows: Vec<Row>,
    pub selected: Option<usize>,
    /// First row shown.
    pub top: usize,
    /// One line above the rows: where we are, counts, listing time.
    pub header: String,
    hover: Option<usize>,
    pub dpi: u32,
}

impl View {
    fn s(&self, value: f32) -> f32 {
        value * self.dpi.max(96) as f32 / 96.0
    }

    pub fn row_h(&self) -> f32 {
        self.s(26.0)
    }

    pub fn header_h(&self) -> f32 {
        self.s(24.0)
    }

    /// Keeps the selected row in view.
    pub fn follow_selection(&mut self) {
        if let Some(selected) = self.selected {
            if selected < self.top {
                self.top = selected;
            } else if selected >= self.top + VISIBLE {
                self.top = selected + 1 - VISIBLE;
            }
        }
        self.top = self.top.min(self.rows.len().saturating_sub(VISIBLE));
    }

    pub fn scroll(&mut self, rows: isize) {
        let max = self.rows.len().saturating_sub(VISIBLE);
        self.top = (self.top as isize + rows).clamp(0, max as isize) as usize;
    }

    /// The popup's client height for the current rows.
    pub fn height(&self) -> i32 {
        let shown = self.rows.len().clamp(1, VISIBLE) as f32;
        (self.header_h() + shown * self.row_h() + self.s(4.0)) as i32
    }
}

pub struct Popup {
    pub hwnd: HWND,
    pub view: Rc<RefCell<View>>,
}

struct Handler {
    view: Rc<RefCell<View>>,
    owner: HWND,
    painter: Gdi,
    tracking: bool,
}

impl Popup {
    pub fn create(owner: HWND) -> Result<Popup> {
        let view = Rc::new(RefCell::new(View::default()));
        let handler = Handler {
            view: view.clone(),
            owner,
            painter: Gdi::new(),
            tracking: false,
        };
        let spec = WindowSpec::new("YpoLite.YPlore.S8.Popup", "")
            .with_style(
                WS_POPUP | WS_BORDER,
                WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
            )
            .with_owner(owner);
        let hwnd = window::create(&spec, Box::new(handler))?;
        Ok(Popup { hwnd, view })
    }

    /// Shows the popup at screen `(x, y)`, `width` wide, sized to its rows.
    pub fn show(&self, x: i32, y: i32, width: i32) {
        let height = self.view.borrow().height() + 2;
        // SAFETY: our own popup.
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOP),
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }

    pub fn hide(&self) {
        // SAFETY: our own popup.
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }
}

impl Handler {
    fn row_at(&self, y: f32) -> Option<usize> {
        let view = self.view.borrow();
        let y = y - view.header_h();
        if y < 0.0 {
            return None;
        }
        let row = view.top + (y / view.row_h()) as usize;
        (row < view.rows.len() && row < view.top + VISIBLE).then_some(row)
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let mut client = Default::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut client) };
        let (w, h) = (client.right, client.bottom);
        let view = self.view.borrow();
        let background = Rgba::rgb(0xFFFFFF);
        let text = Rgba::rgb(0x1A1A1A);
        let dim = Rgba(0, 0, 0, 120);
        let p = &mut self.painter;
        p.begin(hwnd, w, h, background);
        p.clear(background);
        let pad = view.s(10.0);
        let ui = view.s(12.0);
        p.text(
            Rect::new(pad, 0.0, w as f32 - 2.0 * pad, view.header_h()),
            &view.header,
            Font::Ui,
            view.s(11.0),
            dim,
            Align::Left,
        );
        let end = view.rows.len().min(view.top + VISIBLE);
        for (slot, index) in (view.top..end).enumerate() {
            let row = &view.rows[index];
            let y = view.header_h() + slot as f32 * view.row_h();
            let rect = Rect::new(view.s(3.0), y, w as f32 - view.s(6.0), view.row_h());
            if view.selected == Some(index) {
                p.fill(rect, view.s(4.0), Rgba::rgb(0xCCE4F7));
            } else if view.hover == Some(index) {
                p.fill(rect, view.s(4.0), Rgba(0, 0, 0, 14));
            }
            let color = if row.hidden { dim } else { text };
            p.text(
                Rect::new(rect.x + pad, y, view.s(16.0), view.row_h()),
                glyph::FOLDER,
                Font::Icon,
                view.s(13.0),
                color,
                Align::Center,
            );
            p.text(
                Rect::new(
                    rect.x + pad + view.s(24.0),
                    y,
                    rect.w - pad - view.s(30.0),
                    view.row_h(),
                ),
                &row.name,
                Font::Ui,
                ui,
                color,
                Align::Left,
            );
        }
        // A thin scroll indicator when there is more than fits.
        if view.rows.len() > VISIBLE {
            let area = h as f32 - view.header_h() - view.s(4.0);
            let thumb = (area * VISIBLE as f32 / view.rows.len() as f32).max(view.s(16.0));
            let top = view.header_h()
                + (area - thumb) * view.top as f32 / (view.rows.len() - VISIBLE) as f32;
            p.fill(
                Rect::new(w as f32 - view.s(5.0), top, view.s(3.0), thumb),
                view.s(1.5),
                Rgba(0, 0, 0, 90),
            );
        }
        p.end(hdc);
        // SAFETY: paired with BeginPaint.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }
}

impl WindowHandler for Handler {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        _wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        match msg {
            // Clicks must not take the focus from the box.
            WM_MOUSEACTIVATE => Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_MOUSEMOVE => {
                if !self.tracking {
                    let mut event = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: a valid structure for our own window.
                    let _ = unsafe { TrackMouseEvent(&mut event) };
                    self.tracking = true;
                }
                let row = self.row_at(y);
                if self.view.borrow().hover != row {
                    self.view.borrow_mut().hover = row;
                    // SAFETY: our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.view.borrow_mut().hover = None;
                // SAFETY: our own window.
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                if let Some(row) = self.row_at(y) {
                    // SAFETY: posted to the owner window.
                    let _ = unsafe {
                        PostMessageW(Some(self.owner), WM_NAV_PICK, WPARAM(row), LPARAM(0))
                    };
                }
                Some(LRESULT(0))
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            _ => None,
        }
    }
}
