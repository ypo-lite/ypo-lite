//! The window: the shared frame (title bar and tabs), the documents the tabs
//! stand for, the text of the active one, and a status bar.

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_NEXT, VK_PRIOR, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW, WM_CAPTURECHANGED, WM_CHAR,
    WM_CLOSE, WM_CREATE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SYSCOMMAND, WM_TIMER,
};
use windows::core::HSTRING;
use y_core::frame::{Frame, StripEvent, TabLabel};
use y_dit::lexer::Kind;
use y_core::paint::{Align, Font, Gdi, Rect, Rgba, fill_dc};
use y_core::window::{self, WindowHandler, client_size, hiword, lparam_point};

use crate::identity::{ANIM_TIMER, SC_EXIT};
use crate::view::TextView;

/// The timer that refreshes the status bar while lines are being counted, and
/// the one that looks for the end of a save.
const INDEX_TIMER: usize = 2;
const INDEX_MS: u32 = 250;
const SAVE_TIMER: usize = 3;
const SAVE_MS: u32 = 150;
/// The status bar's height, the scrollbar's width, the text's size and its
/// left margin, in device-independent pixels.
const STATUS_H: f32 = 24.0;
const SCROLL_W: f32 = 14.0;
const TEXT_SIZE: f32 = 14.0;
const MARGIN: f32 = 8.0;
/// Lines a notch of the wheel scrolls.
const WHEEL_LINES: i64 = 3;

/// The colour of a run of code, for a dark or a light body.
fn kind_color(kind: Kind, dark: bool) -> Rgba {
    let (r, g, b) = match (kind, dark) {
        (Kind::Comment, true) => (106, 153, 85),
        (Kind::Str, true) => (206, 145, 120),
        (Kind::Number, true) => (181, 206, 168),
        (Kind::Keyword, true) => (86, 156, 214),
        (Kind::Comment, false) => (0, 128, 0),
        (Kind::Str, false) => (163, 21, 21),
        (Kind::Number, false) => (9, 134, 88),
        (Kind::Keyword, false) => (0, 0, 255),
    };
    Rgba(r, g, b, 255)
}

/// A document as its tab knows it.
struct Document {
    title: String,
    /// What the tab's tooltip says: the file's path.
    path: String,
    view: TextView,
}

/// Where things are in the client area, in pixels.
struct Areas {
    /// The text: from `top` to `bottom`, `left` to `bar_left`.
    top: i32,
    bottom: i32,
    bar_left: i32,
    right: i32,
    line_h: i32,
}

impl Areas {
    fn rows(&self) -> usize {
        (((self.bottom - self.top) / self.line_h.max(1)).max(1)) as usize
    }
}

pub struct App {
    frame: Frame,
    documents: Vec<Document>,
    active: usize,
    /// The number the next new document is given ("Untitled 2").
    next_number: usize,
    /// One line high: the text is painted a line at a time.
    lines: Gdi,
    status: Gdi,
    /// The width of a character of the text, as last measured (pixels).
    char_w: f32,
    /// The scrollbar's thumb is held.
    holding_thumb: bool,
    /// What the last command has to say, until the next key.
    notice: Option<String>,
    /// The first half of a character that came as two UTF-16 units.
    high_surrogate: Option<u16>,
}

fn ctrl_down() -> bool {
    // SAFETY: a plain key-state query.
    unsafe { GetKeyState(i32::from(VK_CONTROL.0)) < 0 }
}

impl App {
    pub fn new() -> Self {
        let mut app = Self {
            frame: Frame::new(),
            documents: Vec::new(),
            active: 0,
            next_number: 1,
            lines: Gdi::new(),
            status: Gdi::new(),
            char_w: 8.0,
            holding_thumb: false,
            notice: None,
            high_surrogate: None,
        };
        match std::env::args_os().nth(1) {
            Some(path) => app.open(Path::new(&path)),
            None => app.add_document(),
        }
        app
    }

    fn add_document(&mut self) {
        let title = format!("Untitled {}", self.next_number);
        self.next_number += 1;
        self.documents.push(Document {
            path: title.clone(),
            title,
            view: TextView::empty(),
        });
        self.active = self.documents.len() - 1;
    }

    /// Opens `path` in a tab of its own; if it cannot be read, says so and
    /// leaves an empty document.
    fn open(&mut self, path: &Path) {
        match TextView::open(path) {
            Ok(view) => {
                let title = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into(),
                );
                self.documents.push(Document {
                    title,
                    path: path.display().to_string(),
                    view,
                });
                self.active = self.documents.len() - 1;
            }
            Err(error) => {
                self.notice = Some(format!("Cannot open {}: {error}", path.display()));
                self.add_document();
            }
        }
    }

    /// What the strip shows of the documents: a dot after a title that was
    /// changed.
    fn sync_strip(&mut self, hwnd: HWND) {
        let labels = self
            .documents
            .iter()
            .map(|document| TabLabel {
                title: if document.view.is_modified() {
                    format!("{} •", document.title)
                } else {
                    document.title.clone()
                },
                path: document.path.clone(),
                pinned: false,
                icon_key: u64::from(document.view.is_modified()),
                second: None,
                second_front: false,
                paired: false,
            })
            .collect();
        self.frame.set_tabs(hwnd, labels, self.active);
    }

    /// Asks before changes are lost; `true` to go on.
    fn confirm_discard(hwnd: HWND, what: &str) -> bool {
        // SAFETY: a modal box over our own window.
        let answer = unsafe {
            MessageBoxW(
                Some(hwnd),
                &HSTRING::from(format!("{what} not saved. Close anyway?")),
                &HSTRING::from("y-dit"),
                MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
            )
        };
        answer == IDYES
    }

    fn on_strip_event(&mut self, hwnd: HWND, event: StripEvent) {
        match event {
            StripEvent::Activate(index) => self.active = index.min(self.documents.len() - 1),
            StripEvent::NewTab => self.add_document(),
            StripEvent::Close(index) => {
                let Some(document) = self.documents.get(index) else {
                    return;
                };
                if document.view.is_modified()
                    && !Self::confirm_discard(
                        hwnd,
                        &format!("{} has changes that are", document.title),
                    )
                {
                    self.sync_strip(hwnd);
                    return;
                }
                self.documents.remove(index);
                if self.documents.is_empty() {
                    window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    return;
                }
                if index < self.active || self.active >= self.documents.len() {
                    self.active = self.active.saturating_sub(1);
                }
            }
            // The strip has moved the tab already (and slides the others).
            StripEvent::Moved(from, to) => {
                let document = self.documents.remove(from);
                self.documents.insert(to, document);
                self.active = if self.active == from {
                    to
                } else if from < self.active && self.active <= to {
                    self.active - 1
                } else if to <= self.active && self.active < from {
                    self.active + 1
                } else {
                    self.active
                };
            }
            // Tab menus, the tab list, copies and carrying a tab to another
            // window come with the editor.
            _ => {}
        }
        self.sync_strip(hwnd);
        self.start_counting_timer(hwnd);
        window::invalidate(hwnd, None);
    }

    fn take_strip_event(&mut self, hwnd: HWND) {
        if let Some(event) = self.frame.take_event() {
            self.on_strip_event(hwnd, event);
        }
    }

    /// The status text refreshes while the active file's lines are counted.
    fn start_counting_timer(&self, hwnd: HWND) {
        if self.view_indexing() {
            window::set_timer(hwnd, INDEX_TIMER, INDEX_MS);
        }
    }

    fn view_indexing(&self) -> bool {
        self.documents
            .get(self.active)
            .is_some_and(|d| d.view.indexing())
    }

    fn areas(&self, hwnd: HWND) -> Areas {
        let (width, height) = client_size(hwnd);
        let scale = self.frame.scale();
        let status = (STATUS_H * scale).round() as i32;
        let top = self.frame.strip_height();
        Areas {
            top,
            bottom: (height - status).max(top),
            bar_left: width - (SCROLL_W * scale).round() as i32,
            right: width,
            line_h: (TEXT_SIZE * scale * 1.4).round() as i32,
        }
    }

    fn view(&mut self) -> Option<&mut TextView> {
        self.documents.get_mut(self.active).map(|d| &mut d.view)
    }

    /// The thumb's top and height inside the track (pixels from the track's
    /// top), for the active view.
    fn thumb(&self, areas: &Areas, scale: f32) -> Option<(i32, i32)> {
        let view = &self.documents.get(self.active)?.view;
        let track = (areas.bottom - areas.top).max(1);
        let length = ((track as f64 * view.shown_fraction()) as i32)
            .max((24.0 * scale) as i32)
            .min(track);
        Some((((track - length) as f64 * view.fraction()) as i32, length))
    }

    fn scroll_to_pointer(&mut self, hwnd: HWND, y: i32) {
        let areas = self.areas(hwnd);
        let scale = self.frame.scale();
        let Some((_, length)) = self.thumb(&areas, scale) else {
            return;
        };
        let room = ((areas.bottom - areas.top) - length).max(1);
        let f = f64::from(y - areas.top - length / 2) / f64::from(room);
        if let Some(view) = self.view() {
            view.scroll_to_fraction(f);
        }
        window::invalidate(hwnd, None);
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint below.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let (width, height) = client_size(hwnd);
        let colors = self.frame.palette();
        let scale = self.frame.scale();
        let strip_rows = self.frame.paint_strip(hwnd, hdc, width);
        let areas = self.areas(hwnd);
        let rows = areas.rows();
        let text_w = areas.bar_left;
        let size = TEXT_SIZE * scale;
        self.char_w = self.lines.text_width("0", Font::Mono, size).max(1.0);
        // The text, a line at a time through a buffer one line high.
        let (lines, caret) = match self.documents.get_mut(self.active) {
            Some(document) => (document.view.rows(rows), document.view.caret_cell()),
            None => (Vec::new(), None),
        };
        let dark = colors.dark;
        for (i, row) in lines.iter().enumerate() {
            self.lines.begin(text_w, areas.line_h, colors.body);
            // `begin` keeps the buffer when its size is the same: clear it, or
            // the lines pile up over each other.
            self.lines.clear(colors.body);
            // Plain runs and coloured ones, each at its column (the font is
            // monospaced).
            let text = row.text.as_str();
            let mut at = 0;
            let runs = row.spans.iter().map(|s| (s.start, s.end, Some(s.kind)));
            for (start, end, kind) in runs.chain([(text.len(), text.len(), None)]) {
                for (from, to, kind) in [(at, start, None), (start, end, kind)] {
                    if to <= from || text[from..to].trim().is_empty() {
                        continue;
                    }
                    let col = text[..from].chars().count() as f32;
                    let x = MARGIN * scale + col * self.char_w;
                    let color = kind.map_or(colors.text, |k| kind_color(k, dark));
                    self.lines.text(
                        Rect::new(x, 0.0, text_w as f32, areas.line_h as f32),
                        &text[from..to],
                        Font::Mono,
                        size,
                        color,
                        Align::Left,
                    );
                }
                at = at.max(end);
            }
            let y = areas.top + i as i32 * areas.line_h;
            self.lines.end_at(hdc, 0, y);
            if let Some((row, col)) = caret
                && row == i
            {
                let x = (MARGIN * scale + col as f32 * self.char_w) as i32;
                let thick = (scale * 1.5).round().max(1.0) as i32;
                fill_dc(
                    hdc,
                    x,
                    y,
                    (x + thick).min(text_w),
                    y + areas.line_h,
                    colors.text,
                );
            }
        }
        let below = areas.top + lines.len() as i32 * areas.line_h;
        fill_dc(
            hdc,
            0,
            below.max(strip_rows),
            text_w,
            areas.bottom,
            colors.body,
        );
        // The scrollbar: a track and a thumb by bytes.
        fill_dc(
            hdc,
            areas.bar_left,
            areas.top,
            areas.right,
            areas.bottom,
            colors.strip,
        );
        if let Some((at, length)) = self.thumb(&areas, scale) {
            let inset = (3.0 * scale) as i32;
            fill_dc(
                hdc,
                areas.bar_left + inset,
                areas.top + at,
                areas.right - inset,
                areas.top + at + length,
                colors.border,
            );
        }
        // The status bar.
        let status_h = height - areas.bottom;
        let notice = self.notice.clone();
        let mut text = self.view().map(|v| v.status()).unwrap_or_default();
        if let Some(notice) = notice {
            text = format!("{text}    {notice}");
        }
        self.status.begin(width, status_h, colors.strip);
        self.status.clear(colors.strip);
        self.status.text(
            Rect::new(12.0 * scale, 0.0, width as f32, status_h as f32),
            &text,
            Font::Ui,
            12.0 * scale,
            Rgba(colors.text.0, colors.text.1, colors.text.2, 255),
            Align::Left,
        );
        self.status.end_at(hdc, 0, areas.bottom);
        // SAFETY: paired with BeginPaint above.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }

    /// Something changed in the active document: repaint, and show whether
    /// its tab says it was changed.
    fn changed(&mut self, hwnd: HWND) {
        self.sync_strip(hwnd);
        window::invalidate(hwnd, None);
    }

    fn save(&mut self, hwnd: HWND) {
        let Some(view) = self.view() else { return };
        match view.begin_save() {
            Ok(()) => {
                window::set_timer(hwnd, SAVE_TIMER, SAVE_MS);
            }
            Err(message) => self.notice = Some(message),
        }
    }

    /// The end of the saves in progress.
    fn poll_saves(&mut self, hwnd: HWND) {
        for document in &mut self.documents {
            match document.view.poll_save() {
                Some(Ok(())) => self.notice = Some(format!("Saved {}", document.title)),
                Some(Err(message)) => self.notice = Some(format!("Not saved: {message}")),
                None => {}
            }
        }
        if !self.documents.iter().any(|d| d.view.is_saving()) {
            window::kill_timer(hwnd, SAVE_TIMER);
        }
        self.start_counting_timer(hwnd);
        self.changed(hwnd);
    }

    fn on_key(&mut self, hwnd: HWND, key: u16) -> bool {
        let ctrl = ctrl_down();
        self.notice = None;
        if ctrl && key == u16::from(b'S') {
            self.save(hwnd);
            window::invalidate(hwnd, None);
            return true;
        }
        let Some(view) = self.view() else {
            return false;
        };
        match key {
            k if k == VK_LEFT.0 => view.move_left(),
            k if k == VK_RIGHT.0 => view.move_right(),
            k if k == VK_UP.0 => view.move_up(),
            k if k == VK_DOWN.0 => view.move_down(),
            k if k == VK_PRIOR.0 => view.move_page(true),
            k if k == VK_NEXT.0 => view.move_page(false),
            k if k == VK_HOME.0 && ctrl => view.move_doc_start(),
            k if k == VK_END.0 && ctrl => view.move_doc_end(),
            k if k == VK_HOME.0 => view.move_line_start(),
            k if k == VK_END.0 => view.move_line_end(),
            k if k == VK_BACK.0 => view.backspace(),
            k if k == VK_DELETE.0 => view.delete_forward(),
            k if ctrl && k == u16::from(b'Z') => view.undo(),
            k if ctrl && k == u16::from(b'Y') => view.redo(),
            _ => return false,
        }
        self.changed(hwnd);
        true
    }

    /// A character typed: Enter and Tab are text, other control codes (what
    /// Ctrl+letter makes) are not.
    fn on_char(&mut self, hwnd: HWND, unit: u16) {
        if ctrl_down() {
            return;
        }
        let character = match unit {
            13 => Some('\n'),
            9 => Some('\t'),
            0..=31 | 127 => None,
            0xD800..=0xDBFF => {
                self.high_surrogate = Some(unit);
                None
            }
            0xDC00..=0xDFFF => self
                .high_surrogate
                .take()
                .and_then(|high| char::decode_utf16([high, unit]).next().and_then(Result::ok)),
            _ => char::from_u32(u32::from(unit)),
        };
        let Some(character) = character else { return };
        self.notice = None;
        if let Some(view) = self.view() {
            view.type_text(character.encode_utf8(&mut [0; 4]));
        }
        self.changed(hwnd);
    }

    /// A click in the text: the caret goes there.
    fn on_text_click(&mut self, hwnd: HWND, x: i32, y: i32) {
        let areas = self.areas(hwnd);
        if x >= areas.bar_left || y < areas.top || y >= areas.bottom {
            return;
        }
        let row = ((y - areas.top) / areas.line_h.max(1)) as usize;
        let scale = self.frame.scale();
        let col = ((x as f32 - MARGIN * scale) / self.char_w).round().max(0.0) as usize;
        if let Some(view) = self.view() {
            view.place_caret(row, col);
        }
        window::invalidate(hwnd, None);
    }
}

impl WindowHandler for App {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        if let Some(result) = self.frame.handle(hwnd, msg, wparam, lparam) {
            return Some(result);
        }
        match msg {
            WM_CREATE => {
                self.frame.attach(hwnd);
                self.sync_strip(hwnd);
                self.start_counting_timer(hwnd);
                Some(LRESULT(0))
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_CLOSE => {
                let unsaved = self
                    .documents
                    .iter()
                    .filter(|d| d.view.is_modified())
                    .count();
                let what = match unsaved {
                    0 => return None,
                    1 => "A document has changes that are".to_string(),
                    n => format!("{n} documents have changes that are"),
                };
                // A "no" leaves the window as it is.
                if Self::confirm_discard(hwnd, &what) {
                    None
                } else {
                    Some(LRESULT(0))
                }
            }
            WM_SYSCOMMAND if (wparam.0 & 0xFFF0) as u32 == SC_EXIT => {
                window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_point(lparam);
                if self.holding_thumb {
                    self.scroll_to_pointer(hwnd, y);
                } else {
                    self.frame.mouse_move(hwnd, x, y);
                    self.take_strip_event(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.frame.mouse_leave(hwnd);
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_point(lparam);
                let taken = self.frame.button_down(hwnd, x, y);
                self.take_strip_event(hwnd);
                if !taken {
                    let areas = self.areas(hwnd);
                    if x >= areas.bar_left && y >= areas.top && y < areas.bottom {
                        self.holding_thumb = true;
                        window::capture_mouse(hwnd);
                        self.scroll_to_pointer(hwnd, y);
                    } else {
                        self.on_text_click(hwnd, x, y);
                    }
                }
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                let (x, y) = lparam_point(lparam);
                if self.holding_thumb {
                    self.holding_thumb = false;
                    window::release_capture();
                } else {
                    self.frame.button_up(hwnd, x, y);
                    self.take_strip_event(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MBUTTONUP => {
                let (x, y) = lparam_point(lparam);
                self.frame.middle_up(hwnd, x, y);
                self.take_strip_event(hwnd);
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                let (x, y) = lparam_point(lparam);
                self.frame.right_up(hwnd, x, y);
                self.take_strip_event(hwnd);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                // The wheel's point is on the screen.
                let (x, y) = lparam_point(lparam);
                let at = window::to_client(hwnd, POINT { x, y });
                let delta = hiword(wparam.0) as i16;
                if self.frame.wheel(hwnd, delta, at.x, at.y) {
                    return Some(LRESULT(0));
                }
                let notches = i64::from(delta) / 120;
                if let Some(view) = self.view() {
                    view.scroll_lines(-notches * WHEEL_LINES);
                    window::invalidate(hwnd, None);
                }
                Some(LRESULT(0))
            }
            WM_KEYDOWN if wparam.0 == usize::from(VK_ESCAPE.0) => {
                self.frame.cancel_drag(hwnd);
                Some(LRESULT(0))
            }
            WM_KEYDOWN => self.on_key(hwnd, wparam.0 as u16).then_some(LRESULT(0)),
            WM_CHAR => {
                self.on_char(hwnd, wparam.0 as u16);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == ANIM_TIMER => {
                self.frame.animation_step(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == INDEX_TIMER => {
                // The last refresh is the one that shows the count done.
                if !self.view_indexing() {
                    window::kill_timer(hwnd, INDEX_TIMER);
                }
                window::invalidate(hwnd, None);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == SAVE_TIMER => {
                self.poll_saves(hwnd);
                Some(LRESULT(0))
            }
            WM_CAPTURECHANGED => {
                self.holding_thumb = false;
                self.frame.capture_lost(hwnd, lparam.0);
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}
