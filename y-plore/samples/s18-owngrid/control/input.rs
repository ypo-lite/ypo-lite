//! The list's messages: keyboard, mouse, wheel, scroll bar, rubber band,
//! type-ahead.
//!
//! Spike limits: no drag of files, no context menu, nothing opens; the rubber
//! band starts only on empty space; details does not scroll sideways.

use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::{SetWindowTheme, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VK_CONTROL, VK_DOWN, VK_END, VK_F2, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR,
    VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DLGC_WANTARROWS, DLGC_WANTCHARS, GetScrollInfo, KillTimer, PostMessageW, SB_HORZ, SB_LINEDOWN,
    SB_LINEUP, SB_PAGEDOWN, SB_PAGEUP, SB_THUMBPOSITION, SB_THUMBTRACK, SB_VERT,
    SCROLLBAR_CONSTANTS, SCROLLINFO, SIF_TRACKPOS, SPI_GETWHEELSCROLLLINES,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetTimer, SystemParametersInfoW, WM_CHAR, WM_CTLCOLOREDIT,
    WM_ERASEBKGND, WM_GETDLGCODE, WM_HSCROLL, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NOTIFY, WM_PAINT,
    WM_PRINTCLIENT, WM_SETFOCUS, WM_SIZE, WM_TIMER, WM_VSCROLL,
};
use windows::Win32::UI::WindowsAndMessaging::{EN_CHANGE, WM_COMMAND};
use windows::core::PCWSTR;
use y_core::window::{hiword, loword, lparam_point};
use y_plore::ui::wide;

use crate::lines::Line;
use crate::place::{Area, Arrow};
use crate::select::{Keys, Selection};
use crate::settings::Layout;
use crate::state_send::send;

use super::{
    List, WM_COMMAND_KEY, fold, header, paint, refresh, rename, resized, show_line, update_scroll,
    with,
};

const MK_SHIFT: usize = 0x4;
const MK_CONTROL: usize = 0x8;
/// Scrolls while the rubber band is held past an edge.
const BAND_TIMER: usize = 1;
/// How long what was typed is remembered.
const TYPE_AHEAD: Duration = Duration::from_millis(1000);

/// A rubber band: where it started, in the content, and the pointer now, in
/// the window.
pub struct Band {
    from: (i32, i32),
    to: (i32, i32),
    before: Selection,
    keep: bool,
}

impl Band {
    /// The band in the window.
    pub fn rect(&self, list: &List) -> RECT {
        let start = list.to_window(Area {
            x: self.from.0,
            y: self.from.1,
            ..Area::default()
        });
        let from = (start.left, start.top);
        RECT {
            left: from.0.min(self.to.0),
            top: from.1.min(self.to.1),
            right: from.0.max(self.to.0),
            bottom: from.1.max(self.to.1),
        }
    }
}

pub fn theme(control: HWND, name: &str) {
    let name = wide(name);
    // SAFETY: our own control; a NUL-terminated name.
    let _ = unsafe { SetWindowTheme(control, PCWSTR(name.as_ptr()), PCWSTR::null()) };
    send(
        control,
        windows::Win32::UI::WindowsAndMessaging::WM_THEMECHANGED,
        0,
        0,
    );
}

fn held(key: u16) -> bool {
    // SAFETY: only reads the keyboard's state.
    unsafe { GetKeyState(i32::from(key)) < 0 }
}

impl List {
    /// The line a click at this point takes: not the empty space beside it.
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if y < self.top_edge() {
            return None;
        }
        let (cx, cy) = self.to_content(x, y);
        let line = self.plan.hit(cx, cy)?;
        let area = self.highlight_of(self.lines.get(line)?, self.plan.area(line)?);
        (cx >= area.x && cx < area.x + area.width).then_some(line)
    }

    /// Whether a point is on the chevron of the heading on `line`.
    fn on_chevron(&self, line: usize, x: i32, y: i32) -> bool {
        let left = self.plan.area(line).map_or(0, |a| a.x);
        self.folds() && self.to_content(x, y).0 < left + self.metrics().title
    }

    /// What the band covers, and the selection from it.
    fn follow_band(&mut self) {
        let Some(band) = &self.band else { return };
        let window = band.rect(self);
        let (x, y) = self.to_content(window.left, window.top);
        let area = Area {
            x,
            y,
            width: (window.right - window.left).max(1),
            height: (window.bottom - window.top).max(1),
        };
        let mut covered = Vec::new();
        self.plan.covered(area, |line, cell| {
            let Some(what) = self.lines.get(line) else {
                return;
            };
            let lit = self.highlight_of(what, cell);
            if lit.x < area.x + area.width && lit.x + lit.width > area.x {
                covered.push(line);
            }
        });
        let (before, keep) = (band.before.clone(), band.keep);
        self.selection.band(&self.lines, &before, covered, keep);
    }
}

fn press(hwnd: HWND, x: i32, y: i32, flags: usize) {
    rename::end();
    // SAFETY: our own window.
    let _ = unsafe { SetFocus(Some(hwnd)) };
    let keys = Keys {
        shift: flags & MK_SHIFT != 0,
        control: flags & MK_CONTROL != 0,
    };
    enum Done {
        Fold(usize, bool),
        Show(usize),
        Band,
    }
    let done = with(|l| match l.hit(x, y) {
        Some(line) => match l.lines.get(line) {
            // The chevron folds and leaves the selection be.
            Some(Line::Heading(section)) if l.on_chevron(line, x, y) => {
                Done::Fold(section, !l.lines.is_folded(section))
            }
            _ => {
                l.selection.click(&l.lines, line, keys);
                l.column = l.plan.slot_of(line).unwrap_or(l.column);
                Done::Show(line)
            }
        },
        None => {
            let before = l.selection.clone();
            if !keys.control {
                l.selection.clear();
            }
            l.band = Some(Band {
                from: l.to_content(x, y),
                to: (x, y),
                before,
                keep: keys.control,
            });
            Done::Band
        }
    });
    match done {
        Some(Done::Fold(section, folded)) => fold(section, folded),
        Some(Done::Show(line)) => {
            show_line(line);
            refresh();
        }
        Some(Done::Band) => {
            // SAFETY: our own window.
            unsafe {
                SetCapture(hwnd);
                SetTimer(Some(hwnd), BAND_TIMER, 40, None);
            }
            refresh();
        }
        None => {}
    }
}

/// The second click of two comes as this, in place of a press.
fn double_click(hwnd: HWND, x: i32, y: i32, flags: usize) {
    let heading = with(|l| {
        let line = l.hit(x, y)?;
        match l.lines.get(line)? {
            // On the chevron it is one more click.
            Line::Heading(section) if !l.on_chevron(line, x, y) => {
                Some((section, !l.lines.is_folded(section)))
            }
            _ => None,
        }
    })
    .flatten();
    match heading {
        Some((section, folded)) => fold(section, folded),
        None => press(hwnd, x, y, flags),
    }
}

fn release() {
    if with(|l| l.band.take().is_some()) == Some(true) {
        // SAFETY: our own capture and timer.
        unsafe {
            let _ = ReleaseCapture();
        }
        refresh();
    }
}

fn moved(hwnd: HWND, x: i32, y: i32) {
    let repaint = with(|l| {
        if let Some(band) = &mut l.band {
            band.to = (x, y);
            l.follow_band();
            return true;
        }
        let hover = l.hit(x, y);
        let changed = hover != l.hover;
        l.hover = hover;
        changed
    });
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    // SAFETY: a structure of the size given, for our own window.
    let _ = unsafe { TrackMouseEvent(&mut track) };
    if repaint == Some(true) {
        refresh();
    }
}

/// While the band is held past an edge the lines flow to, they scroll.
fn band_tick() {
    let scrolled = with(|l| {
        let pointer = l.band.as_ref()?.to;
        let (to, top, bottom) = if l.across() {
            (pointer.0, 0, l.client().0)
        } else {
            (pointer.1, l.top_edge(), l.client().1)
        };
        let by = if to < top {
            to - top
        } else if to > bottom {
            to - bottom
        } else {
            return None;
        };
        l.scroll += by.clamp(-60, 60);
        Some(())
    })
    .flatten();
    if scrolled.is_some() {
        update_scroll();
        with(List::follow_band);
        refresh();
    }
}

fn scroll_to(wanted: impl FnOnce(&List) -> i32) {
    rename::end();
    with(|l| {
        l.scroll = wanted(l);
        l.hover = None;
    });
    update_scroll();
    refresh();
}

fn wheel(delta: i32) {
    let mut lines: u32 = 3;
    // SAFETY: the setting is one `u32`.
    let _ = unsafe {
        SystemParametersInfoW(
            SPI_GETWHEELSCROLLLINES,
            0,
            Some((&raw mut lines).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    scroll_to(|l| {
        // A column going across; going down, rows (or parts of tall ones).
        let step = if l.across() {
            l.plan.spec.cell.0
        } else {
            l.plan.spec.cell.1.min(40) * lines.min(20) as i32
        };
        l.scroll - delta * step / 120
    });
}

fn scroll_bar(hwnd: HWND, bar: SCROLLBAR_CONSTANTS, code: u16) {
    let mut info = SCROLLINFO {
        cbSize: size_of::<SCROLLINFO>() as u32,
        fMask: SIF_TRACKPOS,
        ..Default::default()
    };
    // SAFETY: our own window's scroll bar, a structure of the size given.
    let _ = unsafe { GetScrollInfo(hwnd, bar, &mut info) };
    scroll_to(|l| {
        let line = if l.across() {
            l.plan.spec.cell.0
        } else {
            l.plan.spec.cell.1
        };
        let page = l.view_length();
        match i32::from(code) {
            c if c == SB_LINEUP.0 => l.scroll - line,
            c if c == SB_LINEDOWN.0 => l.scroll + line,
            c if c == SB_PAGEUP.0 => l.scroll - page,
            c if c == SB_PAGEDOWN.0 => l.scroll + page,
            c if c == SB_THUMBTRACK.0 || c == SB_THUMBPOSITION.0 => info.nTrackPos,
            _ => l.scroll,
        }
    });
}

/// A key that moves the focus or folds.
pub fn key(code: u16, keys: Keys) -> bool {
    enum Done {
        Show(usize),
        Fold(usize, bool),
        Nothing,
    }
    let done = with(|l| {
        let count = l.lines.len();
        if count == 0 {
            return Done::Nothing;
        }
        let now = l.focus_line();
        let arrow = match code {
            c if c == VK_UP.0 => Some(Arrow::Up),
            c if c == VK_DOWN.0 => Some(Arrow::Down),
            c if c == VK_LEFT.0 => Some(Arrow::Left),
            c if c == VK_RIGHT.0 => Some(Arrow::Right),
            _ => None,
        };
        let sideways = matches!(arrow, Some(Arrow::Left | Arrow::Right));
        let wanted = match code {
            // On a heading that folds, left and right fold and unfold.
            _ if sideways && l.folds() => match l.selection.focus {
                Some(Line::Heading(section)) => {
                    return Done::Fold(section, arrow == Some(Arrow::Left));
                }
                // Rows have nothing beside them.
                _ if l.settings.layout != Layout::Grid => return Done::Nothing,
                _ => match now
                    .zip(arrow)
                    .and_then(|(at, a)| l.plan.step(at, a, l.column))
                {
                    Some(to) => to,
                    None => return Done::Nothing,
                },
            },
            _ if arrow.is_some() => match now.zip(arrow) {
                // At an edge the focus stays.
                Some((at, arrow)) => l.plan.step(at, arrow, l.column).unwrap_or(at),
                None => 0,
            },
            c if c == VK_HOME.0 => 0,
            c if c == VK_END.0 => count - 1,
            c if c == VK_PRIOR.0 || c == VK_NEXT.0 => {
                l.plan
                    .page(now.unwrap_or(0), l.view_length(), c == VK_NEXT.0, l.column)
            }
            c if c == VK_SPACE.0 && keys.control => {
                let Some(at) = now else { return Done::Nothing };
                l.selection.toggle(&l.lines, at);
                return Done::Show(at);
            }
            _ => return Done::Nothing,
        };
        l.selection.go(&l.lines, wanted, keys);
        // Up and down keep the column, to come back to it past a heading.
        if sideways || code == VK_HOME.0 || code == VK_END.0 {
            l.column = l.plan.slot_of(wanted).unwrap_or(l.column);
        }
        Done::Show(wanted)
    });
    match done {
        Some(Done::Show(line)) => {
            show_line(line);
            refresh();
            true
        }
        Some(Done::Fold(section, folded)) => {
            fold(section, folded);
            true
        }
        _ => false,
    }
}

/// A character typed: the next item whose name starts with what was typed.
pub fn typed(character: char) {
    if character.is_control() {
        return;
    }
    let found = with(|l| {
        if l.typed.1.elapsed() > TYPE_AHEAD {
            l.typed.0.clear();
        }
        // A space alone starts nothing.
        if l.typed.0.is_empty() && character == ' ' {
            return None;
        }
        l.typed.0.extend(character.to_lowercase());
        l.typed.1 = Instant::now();
        let count = l.lines.len();
        // A first letter looks further on; more letters may stay.
        let start = l
            .focus_line()
            .map_or(0, |at| at + usize::from(l.typed.0.chars().count() == 1));
        let found =
            (0..count)
                .map(|step| (start + step) % count)
                .find(|&at| match l.lines.get(at) {
                    Some(Line::Item(row)) => l.sort_rows[row].name.starts_with(&l.typed.0),
                    _ => false,
                })?;
        l.selection.go(&l.lines, found, Keys::default());
        Some(found)
    })
    .flatten();
    if let Some(line) = found {
        show_line(line);
        refresh();
    }
}

pub fn handle(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let (x, y) = lparam_point(lparam);
    // SAFETY: only asks which window has the keyboard.
    let active = || unsafe { GetFocus() } == hwnd;
    match msg {
        WM_PAINT => {
            paint::on_paint(hwnd, active());
            Some(LRESULT(0))
        }
        // For the checks: paints on the DC given, whole, as if active.
        WM_PRINTCLIENT => {
            with(|l| paint::draw(l, windows::Win32::Graphics::Gdi::HDC(wparam.0 as _), true));
            Some(LRESULT(0))
        }
        WM_ERASEBKGND => Some(LRESULT(1)),
        WM_SIZE => {
            if with(|_| ()).is_some() {
                rename::end();
                header::apply();
                resized();
                // SAFETY: our own window.
                let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            }
            Some(LRESULT(0))
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            // SAFETY: our own window.
            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            Some(LRESULT(0))
        }
        WM_GETDLGCODE => Some(LRESULT((DLGC_WANTARROWS | DLGC_WANTCHARS) as isize)),
        WM_LBUTTONDOWN => {
            press(hwnd, x, y, wparam.0);
            Some(LRESULT(0))
        }
        WM_LBUTTONDBLCLK => {
            double_click(hwnd, x, y, wparam.0);
            Some(LRESULT(0))
        }
        WM_LBUTTONUP => {
            release();
            Some(LRESULT(0))
        }
        WM_MOUSEMOVE => {
            moved(hwnd, x, y);
            Some(LRESULT(0))
        }
        WM_MOUSELEAVE => {
            if with(|l| l.hover.take().is_some()) == Some(true) {
                refresh();
            }
            Some(LRESULT(0))
        }
        WM_TIMER if wparam.0 == BAND_TIMER => {
            if with(|l| l.band.is_some()) == Some(true) {
                band_tick();
            } else {
                // SAFETY: our own timer.
                let _ = unsafe { KillTimer(Some(hwnd), BAND_TIMER) };
            }
            Some(LRESULT(0))
        }
        WM_MOUSEWHEEL => {
            wheel(i32::from(hiword(wparam.0) as i16));
            Some(LRESULT(0))
        }
        // A touchpad's sideways scrolling: right is positive.
        WM_MOUSEHWHEEL => {
            if with(|l| l.across()) == Some(true) {
                wheel(-i32::from(hiword(wparam.0) as i16));
            }
            Some(LRESULT(0))
        }
        WM_HSCROLL => {
            scroll_bar(hwnd, SB_HORZ, loword(wparam.0));
            Some(LRESULT(0))
        }
        WM_VSCROLL => {
            scroll_bar(hwnd, SB_VERT, loword(wparam.0));
            Some(LRESULT(0))
        }
        WM_KEYDOWN => {
            let code = wparam.0 as u16;
            let keys = Keys {
                shift: held(VK_SHIFT.0),
                control: held(VK_CONTROL.0),
            };
            if code == VK_F2.0 {
                rename::start();
            } else if !key(code, keys)
                && keys.control
                && code != VK_SPACE.0
                && let Some(parent) = with(|l| l.parent)
            {
                // SAFETY: a message with no pointer.
                let _ = unsafe { PostMessageW(Some(parent), WM_COMMAND_KEY, wparam, LPARAM(0)) };
            }
            Some(LRESULT(0))
        }
        WM_CHAR => {
            if let Some(character) = char::from_u32(wparam.0 as u32) {
                typed(character);
            }
            Some(LRESULT(0))
        }
        WM_NOTIFY => header::on_notify(lparam),
        WM_CTLCOLOREDIT => rename::colors(wparam, with(|l| l.settings.dark)?),
        // The rename box grows as one types.
        WM_COMMAND if u32::from(hiword(wparam.0)) == EN_CHANGE => {
            rename::fit();
            Some(LRESULT(0))
        }
        _ => None,
    }
}
