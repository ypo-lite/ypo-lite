//! The suggestion list under the go-to box (ported from spike S8): a popup
//! that never takes the focus (typing stays in the box), drawn with the GDI
//! painter. The window that owns it fills its [`Rows`]; a click posts
//! [`WM_NAV_PICK`] to the owner.

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, HWND_TOP, MA_NOACTIVATE, PostMessageW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_MOUSEACTIVATE,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WS_BORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::Result;
use y_core::window::{self, WindowHandler, WindowSpec, hiword, lparam_point};

use y_plore::look::{ListIcons, Look};

use crate::ui::looks;
use crate::ui::{sidebar, toplevel};
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba, glyph};

pub use y_plore::msgs::WM_NAV_PICK;
/// Rows shown at once; more scroll.
pub const VISIBLE: usize = 12;

/// One suggestion. The go-to box fills `name` and `hidden`; quick jump also
/// gives a glyph, the folder's look, a dimmed detail (the path), a tag at the right
/// and which letters of the name matched.
#[derive(Default)]
pub struct Row {
    pub name: String,
    pub hidden: bool,
    /// The glyph before the name: empty is the folder's.
    pub glyph: String,
    /// The folder's own look, if the caller has it; it comes before the
    /// glyph.
    pub look: Option<Look>,
    /// The folder the row is, if it is one: drawn as a folder is (its own
    /// look, or its Windows icon).
    pub folder: Option<String>,
    pub detail: String,
    pub tag: String,
    /// Characters of `name` to emphasize, ascending.
    pub marks: Vec<usize>,
}

#[derive(Clone, Copy)]
pub struct Colors {
    pub background: Rgba,
    pub text: Rgba,
    pub dim: Rgba,
    pub selected: Rgba,
    pub hover: Rgba,
    /// The matched letters of a quick-jump row.
    pub accent: Rgba,
}

impl Default for Colors {
    fn default() -> Self {
        Self {
            background: Rgba::rgb(0xFFFFFF),
            text: Rgba::rgb(0x1A1A1A),
            dim: Rgba(0, 0, 0, 120),
            selected: Rgba::rgb(0xCCE4F7),
            hover: Rgba(0, 0, 0, 14),
            accent: Rgba::rgb(0x0067C0),
        }
    }
}

#[derive(Default)]
pub struct Rows {
    pub rows: Vec<Row>,
    pub selected: Option<usize>,
    /// First row shown.
    pub top: usize,
    /// One line above the rows: where we are, counts, listing time.
    pub header: String,
    hover: Option<usize>,
    pub dpi: u32,
    pub colors: Colors,
    /// The theme is dark: which shade a look's colour has.
    pub dark: bool,
    /// How the rows that are folders are drawn.
    pub style: ListIcons,
}

impl Rows {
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
    pub rows: Rc<RefCell<Rows>>,
}

struct Handler {
    rows: Rc<RefCell<Rows>>,
    owner: HWND,
    painter: Gdi,
    tracking: bool,
}

impl Popup {
    pub fn create(owner: HWND) -> Result<Popup> {
        let rows = Rc::new(RefCell::new(Rows::default()));
        let handler = Handler {
            rows: rows.clone(),
            owner,
            painter: Gdi::new(),
            tracking: false,
        };
        let spec = WindowSpec::new("YpoLite.YPlore.Suggestions", "")
            .with_style(
                WS_POPUP | WS_BORDER,
                WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
            )
            .with_owner(owner);
        let hwnd = window::create(&spec, Box::new(handler))?;
        Ok(Popup { hwnd, rows })
    }

    /// Shows the popup at screen `(x, y)`, `width` wide, sized to its rows.
    pub fn show(&self, x: i32, y: i32, width: i32) {
        let height = self.rows.borrow().height() + 2;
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

    pub fn repaint(&self) {
        // SAFETY: our own popup.
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }
}

impl Handler {
    fn row_at(&self, y: f32) -> Option<usize> {
        let rows = self.rows.borrow();
        let y = y - rows.header_h();
        if y < 0.0 {
            return None;
        }
        let row = rows.top + (y / rows.row_h()) as usize;
        (row < rows.rows.len() && row < rows.top + VISIBLE).then_some(row)
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let mut client = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut client) };
        let (w, h) = (client.right, client.bottom);
        let rows = self.rows.borrow();
        let colors = rows.colors;
        let p = &mut self.painter;
        p.begin(w, h, colors.background);
        p.clear(colors.background);
        let pad = rows.s(10.0);
        let ui = rows.s(12.0);
        p.text(
            Rect::new(pad, 0.0, w as f32 - 2.0 * pad, rows.header_h()),
            &rows.header,
            Font::Ui,
            rows.s(11.0),
            colors.dim,
            Align::Left,
        );
        let end = rows.rows.len().min(rows.top + VISIBLE);
        for (slot, index) in (rows.top..end).enumerate() {
            let row = &rows.rows[index];
            let y = rows.header_h() + slot as f32 * rows.row_h();
            let rect = Rect::new(rows.s(3.0), y, w as f32 - rows.s(6.0), rows.row_h());
            if rows.selected == Some(index) {
                p.fill(rect, rows.s(4.0), colors.selected);
            } else if rows.hover == Some(index) {
                p.fill(rect, rows.s(4.0), colors.hover);
            }
            let color = if row.hidden { colors.dim } else { colors.text };
            let own = if row.glyph.is_empty() {
                glyph::FOLDER
            } else {
                &row.glyph
            };
            let image_size = rows.s(16.0).round() as i32;
            // Asked here, for the rows shown only.
            let drawn = match &row.folder {
                Some(folder) => {
                    let look = row
                        .look
                        .clone()
                        .unwrap_or_else(|| toplevel::look_for(folder));
                    sidebar::folder_icon(folder, own, &look, rows.style, rows.dark, image_size)
                }
                None => looks::drawn(&Look::default(), own, rows.dark, image_size),
            };
            drawn.paint(
                p,
                Rect::new(rect.x + pad, y, rows.s(16.0), rows.row_h()),
                rows.s(13.0),
                image_size,
                drawn.color.unwrap_or(color),
            );
            let name_x = rect.x + pad + rows.s(24.0);
            let right = rect.x + rect.w - rows.s(10.0);
            if row.tag.is_empty() && row.detail.is_empty() && row.marks.is_empty() {
                // The go-to box's row: a name.
                p.text(
                    Rect::new(name_x, y, rect.w - pad - rows.s(30.0), rows.row_h()),
                    &row.name,
                    Font::Ui,
                    ui,
                    color,
                    Align::Left,
                );
                continue;
            }
            // A quick-jump row: the name with its matched letters emphasized,
            // the path dimmed after it, the tag at the right.
            let small = rows.s(11.0);
            let tag_w = if row.tag.is_empty() {
                0.0
            } else {
                p.text_width(&row.tag, Font::Ui, small) + rows.s(8.0)
            };
            if tag_w > 0.0 {
                p.text(
                    Rect::new(right - tag_w, y, tag_w, rows.row_h()),
                    &row.tag,
                    Font::Ui,
                    small,
                    colors.dim,
                    Align::Left,
                );
            }
            let name_room = (right - tag_w - name_x - rows.s(8.0)).max(0.0);
            let name_w = p.text_width(&row.name, Font::Ui, ui).min(name_room);
            let mut x = name_x;
            for (marked, run) in runs(&row.name, &row.marks) {
                let w = p.text_width(&run, Font::Ui, ui).min(name_x + name_w - x);
                if w <= 0.0 {
                    break;
                }
                let tone = if marked { colors.accent } else { color };
                p.text(
                    Rect::new(x, y, w + 1.0, rows.row_h()),
                    &run,
                    Font::Ui,
                    ui,
                    tone,
                    Align::Left,
                );
                x += w;
            }
            let detail_x = name_x + name_w + rows.s(10.0);
            let detail_w = right - tag_w - detail_x - rows.s(8.0);
            if !row.detail.is_empty() && detail_w > rows.s(40.0) {
                p.text(
                    Rect::new(detail_x, y, detail_w, rows.row_h()),
                    &row.detail,
                    Font::Ui,
                    small,
                    colors.dim,
                    Align::Left,
                );
            }
        }
        // A thin scroll indicator when there is more than fits.
        if rows.rows.len() > VISIBLE {
            let area = h as f32 - rows.header_h() - rows.s(4.0);
            let thumb = (area * VISIBLE as f32 / rows.rows.len() as f32).max(rows.s(16.0));
            let top = rows.header_h()
                + (area - thumb) * rows.top as f32 / (rows.rows.len() - VISIBLE) as f32;
            p.fill(
                Rect::new(w as f32 - rows.s(5.0), top, rows.s(3.0), thumb),
                rows.s(1.5),
                colors.dim,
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
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let y = lparam_point(lparam).1 as f32;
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
                if self.rows.borrow().hover != row {
                    self.rows.borrow_mut().hover = row;
                    // SAFETY: our own window.
                    let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.rows.borrow_mut().hover = None;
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
            // Windows sends the wheel to the window under the pointer: this
            // popup is top-level, so DefWindowProc would not pass it on to
            // the box; it scrolls the rows itself.
            WM_MOUSEWHEEL => {
                let delta = hiword(wparam.0) as i16;
                let mut point = POINT {
                    x: lparam_point(lparam).0,
                    y: lparam_point(lparam).1,
                };
                // SAFETY: our own window; the wheel's point is on the screen.
                let _ = unsafe { ScreenToClient(hwnd, &mut point) };
                self.rows
                    .borrow_mut()
                    .scroll(if delta > 0 { -3 } else { 3 });
                let row = self.row_at(point.y as f32);
                self.rows.borrow_mut().hover = row;
                // SAFETY: our own window.
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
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

/// `name` cut into runs of characters that matched (`marks`, ascending
/// character indices) and ones that did not, in order.
fn runs(name: &str, marks: &[usize]) -> Vec<(bool, String)> {
    let mut out: Vec<(bool, String)> = Vec::new();
    for (index, c) in name.chars().enumerate() {
        let marked = marks.binary_search(&index).is_ok();
        match out.last_mut() {
            Some((last, text)) if *last == marked => text.push(c),
            _ => out.push((marked, c.to_string())),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runs_of(parts: &[(bool, &str)]) -> Vec<(bool, String)> {
        parts.iter().map(|(m, t)| (*m, t.to_string())).collect()
    }

    #[test]
    fn a_name_is_cut_where_the_matched_letters_start_and_stop() {
        assert_eq!(runs("ypo-lite", &[]), runs_of(&[(false, "ypo-lite")]));
        assert_eq!(
            runs("ypo-lite", &[0, 1, 4]),
            runs_of(&[(true, "yp"), (false, "o-"), (true, "l"), (false, "ite")])
        );
        assert_eq!(
            runs("é", &[0]),
            runs_of(&[(true, "é")]),
            "by character, not by byte"
        );
        assert!(runs("", &[0]).is_empty());
    }
}
