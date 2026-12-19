//! The start page's window: a child shown where the files are while a tab is
//! on no folder. What it shows and where is the parent module; the places are
//! the sidebar's.
//!
//! Painted with the sidebar's painter, **one tile at a time** in a buffer the
//! size of a tile (never the whole page); the background is filled straight
//! on the window. A click or `Enter` posts [`WM_START_OPEN`] to the parent
//! with the folder (`wParam` 1: in a background tab, the middle button); a
//! right click, the menu key or `Shift+F10` posts [`WM_START_MENU`] (the app
//! makes the menu: a recent folder can be removed, all of them cleared, and
//! remembering them stopped).
//!
//! **No flash:** the hover and the mark repaint their tiles only, and the
//! background is filled around the tiles and headings, never under them.
//! Not in the first version: drops, type-ahead, a scroll bar.

use std::cell::RefCell;
use std::rc::Rc;

use super::{Group, Layout, Metrics, Move, Tile};
use crate::sidebar::places::used_fraction;
use windows::Win32::Foundation::POINT;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, EndPaint, ExcludeClipRect, HDC, InvalidateRect, PAINTSTRUCT,
    RestoreDC, SaveDC,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_APPS, VK_CONTROL, VK_DOWN, VK_END, VK_F10, VK_HOME, VK_LEFT, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DLGC_WANTARROWS, DLGC_WANTCHARS, DestroyWindow, GetClientRect, SW_HIDE, SW_SHOWNA,
    SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WINDOW_EX_STYLE, WM_CONTEXTMENU, WM_ERASEBKGND,
    WM_GETDLGCODE, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
    WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SETFOCUS, WM_SIZE,
    WM_SYSKEYDOWN, WS_CHILD, WS_CLIPSIBLINGS, WS_TABSTOP,
};
use windows::core::Result;
use y_core::frame::Palette;
use y_core::window::{self, WindowHandler, WindowSpec, lparam_point, post_box, track_mouse_leave};

use crate::win_msgs::{WM_START_MENU, WM_START_OPEN};

/// What [`WM_START_MENU`] carries: the tile's folder, whether it is a recent
/// one, and where the menu goes (screen).
pub struct TileMenu {
    pub path: String,
    pub recent: bool,
    pub at: (i32, i32),
}

use crate::controls::paint::{Align, Font, Gdi, Rect, Rgba, fill_dc};
use crate::sidebar;

const CLASS: &str = "YpoLite.StartPage";
/// A drive this full has a red bar (as the drive's overlay).
const FULL: f32 = 0.9;

/// What the page holds, shared by the window procedure and [`StartPage`].
struct Page {
    hwnd: HWND,
    parent: HWND,
    /// The page of the second pane (dual pane): its messages say so.
    second: bool,
    groups: Vec<Group>,
    layout: Layout,
    metrics: Metrics,
    scale: f32,
    colors: Palette,
    /// Pixels scrolled down.
    scroll: i32,
    hover: Option<usize>,
    /// The keyboard's mark, shown while the page has the focus.
    mark: Option<usize>,
    focused: bool,
    /// The tile a button went down on, and whether it was the middle one.
    pressed: Option<(usize, bool)>,
    tracking: bool,
    /// The parent has keys and a menu of its own (see
    /// [`StartPage::hand_back`]).
    hand_back: bool,
    painter: Gdi,
}

type Core = Rc<RefCell<Option<Page>>>;

/// What the start page shows now: the sections as the sidebar has them, with
/// the drives' space, then the recent folders. Nothing is read here.
pub fn current_groups(recent: &[String]) -> Vec<Group> {
    sidebar::with_places(|sections, drives| super::groups(sections, drives, recent))
}

/// The start page of one window.
pub struct StartPage {
    core: Core,
    hwnd: HWND,
}

impl StartPage {
    /// The page, hidden, as a child of `parent`; `second` for the second
    /// pane's (its messages say so).
    pub fn create(parent: HWND, scale: f32, colors: Palette, second: bool) -> Result<StartPage> {
        let core: Core = Rc::default();
        let spec = WindowSpec::new(CLASS, "Start")
            .with_style(WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS, WINDOW_EX_STYLE(0))
            .with_owner(parent);
        let hwnd = window::create(&spec, Box::new(Handler { core: core.clone() }))?;
        *core.borrow_mut() = Some(Page {
            hwnd,
            parent,
            second,
            groups: Vec::new(),
            layout: Layout::default(),
            metrics: Metrics::at(scale),
            scale,
            colors,
            scroll: 0,
            hover: None,
            mark: None,
            focused: false,
            pressed: None,
            tracking: false,
            hand_back: false,
            painter: Gdi::new(),
        });
        Ok(StartPage { core, hwnd })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// Gives the parent what the page does not use: the other keys and every
    /// key with Ctrl, and a right click beside the tiles (`WM_CONTEXTMENU`).
    pub fn hand_back(&self) {
        with(&self.core, |page| page.hand_back = true);
    }

    pub fn is_shown(&self) -> bool {
        // SAFETY: a plain query on our own window.
        unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(self.hwnd) }.as_bool()
    }

    pub fn show(&self, shown: bool) {
        y_core::window::show(self.hwnd, if shown { SW_SHOWNA } else { SW_HIDE });
    }

    pub fn place(&self, x: i32, y: i32, w: i32, h: i32) {
        // SAFETY: our own child.
        let _ = unsafe { SetWindowPos(self.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
    }

    /// What the page shows now (the places read again, the recent folders):
    /// the mark stays on the same folder if it is still there.
    pub fn set_groups(&self, groups: Vec<Group>) {
        with(&self.core, |page| {
            let marked = page.mark.and_then(|m| page.tile(m)).map(|t| t.path.clone());
            page.groups = groups;
            page.hover = None;
            page.pressed = None;
            page.mark = marked.and_then(|path| page.tiles().position(|t| t.path == path));
            page.relayout();
        });
        self.repaint();
    }

    pub fn set_colors(&self, colors: Palette) {
        with(&self.core, |page| page.colors = colors);
        self.repaint();
    }

    pub fn set_scale(&self, scale: f32) {
        with(&self.core, |page| {
            page.scale = scale;
            page.metrics = Metrics::at(scale);
            page.relayout();
        });
        self.repaint();
    }

    /// Back to the top, nothing marked: a page shown anew.
    pub fn reset(&self) {
        with(&self.core, |page| {
            page.scroll = 0;
            page.mark = None;
        });
    }

    pub fn repaint(&self) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    #[cfg(test)]
    fn tile_count(&self) -> usize {
        with(&self.core, |page| page.layout.tiles.len()).unwrap_or(0)
    }
}

impl Drop for StartPage {
    fn drop(&mut self) {
        // SAFETY: our own child, if it is still there.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Runs `f` on the page, if it is made (and not borrowed: never across a
/// call that sends a message back here).
fn with<R>(core: &Core, f: impl FnOnce(&mut Page) -> R) -> Option<R> {
    core.try_borrow_mut().ok()?.as_mut().map(f)
}

impl Page {
    fn tiles(&self) -> impl Iterator<Item = &Tile> {
        self.groups.iter().flat_map(|group| group.tiles.iter())
    }

    fn tile(&self, index: usize) -> Option<&Tile> {
        self.tiles().nth(index)
    }

    fn size(&self) -> (i32, i32) {
        window::client_size(self.hwnd)
    }

    fn relayout(&mut self) {
        let (width, height) = self.size();
        self.layout = Layout::new(&self.groups, width, self.metrics);
        self.scroll = self.layout.clamp(self.scroll, height);
    }

    /// The tile under a point of the window.
    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        self.layout.hit(x, y + self.scroll)
    }

    fn invalidate(&self) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    /// Where `tile` is in the window (scrolled).
    fn tile_rect(&self, tile: usize) -> Option<RECT> {
        let &(x, y) = self.layout.tiles.get(tile)?;
        let y = y - self.scroll;
        Some(RECT {
            left: x,
            top: y,
            right: x + self.layout.tile_w,
            bottom: y + self.layout.tile_h,
        })
    }

    /// Repaints `tile` alone (the hover, the mark): nothing else flashes.
    fn invalidate_tile(&self, tile: Option<usize>) {
        if let Some(rect) = tile.and_then(|t| self.tile_rect(t)) {
            // SAFETY: our own window; a rect of ours.
            let _ = unsafe { InvalidateRect(Some(self.hwnd), Some(&rect), false) };
        }
    }

    /// The hover is now on `hover`: the tile left and the one entered.
    fn set_hover(&mut self, hover: Option<usize>) {
        if hover != self.hover {
            let old = std::mem::replace(&mut self.hover, hover);
            self.invalidate_tile(old);
            self.invalidate_tile(hover);
        }
    }

    /// The menu of `tile` (the app makes it), at the screen point `at`.
    fn menu(&self, tile: usize, at: POINT) {
        if let Some(tile) = self.tile(tile) {
            let menu = TileMenu {
                path: tile.path.clone(),
                recent: tile.recent,
                at: (at.x, at.y),
            };
            let _ = post_box(
                self.parent,
                WM_START_MENU,
                WPARAM(usize::from(self.second)),
                menu,
            );
        }
    }

    /// Opens `tile`'s folder: the parent is told.
    fn open(&self, tile: usize, background: bool) {
        if let Some(path) = self.tile(tile).map(|t| t.path.clone()) {
            let _ = post_box(
                self.parent,
                WM_START_OPEN,
                WPARAM(usize::from(background) | usize::from(self.second) << 1),
                path,
            );
        }
    }

    /// The menu key or `Shift+F10`: the marked tile's menu, below it.
    fn menu_at_mark(&self, hwnd: HWND) {
        let Some((tile, rect)) = self.mark.and_then(|t| Some((t, self.tile_rect(t)?))) else {
            return;
        };
        let mut at = POINT {
            x: rect.left + self.metrics.gap,
            y: rect.bottom,
        };
        // SAFETY: converts for our own window.
        let _ = unsafe { ClientToScreen(hwnd, &mut at) };
        self.menu(tile, at);
    }

    fn scroll_by(&mut self, by: i32) {
        let (_, height) = self.size();
        let scroll = self.layout.clamp(self.scroll + by, height);
        if scroll != self.scroll {
            self.scroll = scroll;
            self.hover = None;
            self.invalidate();
        }
    }

    fn move_mark(&mut self, way: Move) {
        let Some(to) = self.layout.step(self.mark, way) else {
            return;
        };
        let old = self.mark.replace(to);
        let (_, height) = self.size();
        let scroll = self
            .layout
            .scroll_to_show(to, self.scroll, height, self.metrics.margin);
        if scroll != self.scroll {
            self.scroll = scroll;
            self.invalidate();
        } else {
            self.invalidate_tile(old);
            self.invalidate_tile(Some(to));
        }
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let mut client = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut client) };
        let colors = self.colors;
        let m = self.metrics;
        let (tw, th) = (self.layout.tile_w, self.layout.tile_h);
        let width = (client.right - 2 * m.margin).max(1);
        let dirty = ps.rcPaint;
        let meets = |r: &RECT| {
            r.left < dirty.right
                && r.right > dirty.left
                && r.top < dirty.bottom
                && r.bottom > dirty.top
        };
        self.fill_around(hdc, &client, width);
        // The headings.
        for (group, &top) in self.groups.iter().zip(&self.layout.headings) {
            let y = top - self.scroll;
            let area = RECT {
                left: m.margin,
                top: y,
                right: m.margin + width,
                bottom: y + m.heading,
            };
            if !meets(&area) {
                continue;
            }
            let p = &mut self.painter;
            paint_heading(p, group.title, (width, m.heading), self.scale, &colors);
            p.end_at(hdc, m.margin, y);
        }
        // The tiles, one buffer each.
        let tiles = self.groups.iter().flat_map(|group| group.tiles.iter());
        for (index, tile) in tiles.enumerate() {
            let (x, top) = self.layout.tiles[index];
            let y = top - self.scroll;
            let area = RECT {
                left: x,
                top: y,
                right: x + tw,
                bottom: y + th,
            };
            if !meets(&area) {
                continue;
            }
            let hovered = self.hover == Some(index);
            let marked = self.focused && self.mark == Some(index);
            let p = &mut self.painter;
            paint_tile(p, tile, (tw, th), self.scale, &colors, hovered, marked);
            p.end_at(hdc, x, y);
        }
        // SAFETY: paired with BeginPaint.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }

    /// The background around what is drawn over it: a tile's place is
    /// never filled first, so it cannot flash. `width`: the headings'.
    fn fill_around(&self, hdc: HDC, client: &RECT, width: i32) {
        let colors = self.colors;
        let m = self.metrics;
        let (tw, th) = (self.layout.tile_w, self.layout.tile_h);
        // SAFETY: our own paint DC; its state is saved and put back.
        unsafe {
            let saved = SaveDC(hdc);
            for &top in &self.layout.headings {
                let y = top - self.scroll;
                let _ = ExcludeClipRect(hdc, m.margin, y, m.margin + width, y + m.heading);
            }
            for &(x, top) in &self.layout.tiles {
                let y = top - self.scroll;
                let _ = ExcludeClipRect(hdc, x, y, x + tw, y + th);
            }
            fill_dc(hdc, 0, 0, client.right, client.bottom, colors.body);
            let _ = RestoreDC(hdc, saved);
        }
    }

    /// The button went down at client `at` (`middle`: the middle one): the
    /// tile under it is pressed; the left button marks it too.
    fn press(&mut self, at: (i32, i32), middle: bool) {
        self.pressed = self.hit(at.0, at.1).map(|tile| (tile, middle));
        if let Some((tile, false)) = self.pressed {
            let old = self.mark.replace(tile);
            self.invalidate_tile(old);
            self.invalidate_tile(Some(tile));
        }
    }

    /// The button came up at client `at`: a tile is opened where it went
    /// down and came up, by the same button.
    fn release(&mut self, at: (i32, i32), middle: bool) {
        let pressed = self.pressed.take();
        let here = self.hit(at.0, at.1);
        if let Some((tile, was_middle)) = pressed
            && here == Some(tile)
            && was_middle == middle
        {
            self.open(tile, was_middle);
        }
    }

    /// A right click at client `at` (`screen`): the tile's menu, the tile
    /// marked.
    fn right_click(&mut self, at: (i32, i32), screen: POINT) {
        if let Some(tile) = self.hit(at.0, at.1) {
            let old = self.mark.replace(tile);
            self.invalidate_tile(old);
            self.invalidate_tile(Some(tile));
            self.menu(tile, screen);
        }
    }

    /// A key: the arrows move the mark, Enter and Space open its tile, the
    /// menu key shows its menu, Page Up and Down scroll. `false` for another.
    fn key(&mut self, hwnd: HWND, key: u16) -> bool {
        let way = match key {
            k if k == VK_LEFT.0 => Some(Move::Left),
            k if k == VK_RIGHT.0 => Some(Move::Right),
            k if k == VK_UP.0 => Some(Move::Up),
            k if k == VK_DOWN.0 => Some(Move::Down),
            k if k == VK_HOME.0 => Some(Move::First),
            k if k == VK_END.0 => Some(Move::Last),
            _ => None,
        };
        if let Some(way) = way {
            self.move_mark(way);
            return true;
        }
        let (_, height) = self.size();
        match key {
            k if k == VK_RETURN.0 || k == VK_SPACE.0 => {
                if let Some(tile) = self.mark {
                    self.open(tile, false);
                } else {
                    self.move_mark(Move::First);
                }
                true
            }
            k if k == VK_APPS.0 => {
                self.menu_at_mark(hwnd);
                true
            }
            k if k == VK_NEXT.0 => {
                self.scroll_by(height * 9 / 10);
                true
            }
            k if k == VK_PRIOR.0 => {
                self.scroll_by(-height * 9 / 10);
                true
            }
            _ => false,
        }
    }
}

/// A group's heading, in a buffer of `size`.
fn paint_heading(p: &mut Gdi, title: &str, size: (i32, i32), scale: f32, colors: &Palette) {
    let s = |v: f32| (v * scale).round();
    let (width, height) = size;
    p.begin(width, height, colors.body);
    p.clear(colors.body);
    p.text(
        Rect::new(s(4.0), 0.0, width as f32 - s(4.0), height as f32 - s(6.0)),
        title,
        Font::Ui,
        s(14.0),
        colors.dim,
        Align::Left,
    );
}

/// A tile in a buffer of `size`: its background (lit when `hovered`, ringed
/// when `marked`), its icon, its name, and its detail or its drive's space.
fn paint_tile(
    p: &mut Gdi,
    tile: &Tile,
    size: (i32, i32),
    scale: f32,
    colors: &Palette,
    hovered: bool,
    marked: bool,
) {
    let s = |v: f32| (v * scale).round();
    let (tw, th) = size;
    p.begin(tw, th, colors.body);
    p.clear(colors.body);
    let whole = Rect::new(0.0, 0.0, tw as f32, th as f32);
    p.fill(whole, s(6.0), colors.field);
    if hovered {
        p.fill(whole, s(6.0), colors.hover);
    }
    if marked {
        // The keyboard's mark: an accent edge, as a focus ring.
        p.fill(whole, s(6.0), colors.accent);
        p.fill(
            Rect::new(s(2.0), s(2.0), tw as f32 - s(4.0), th as f32 - s(4.0)),
            s(4.0),
            colors.field,
        );
        if hovered {
            p.fill(
                Rect::new(s(2.0), s(2.0), tw as f32 - s(4.0), th as f32 - s(4.0)),
                s(4.0),
                colors.hover,
            );
        }
    }
    let text = if tile.greyed {
        colors.text.with_alpha(110)
    } else {
        colors.text
    };
    let dim = if tile.greyed {
        colors.dim.with_alpha(90)
    } else {
        colors.dim
    };
    // The icon: the folder's own look, the Windows icon, or the glyph.
    let image = s(32.0) as i32;
    let drawn = sidebar::place_icon(&tile.path, tile.kind, colors.dark, image);
    let glyph = match drawn.color {
        Some(tint) if tile.greyed => tint.with_alpha(110),
        Some(tint) => tint,
        None => text,
    };
    drawn.paint(
        p,
        Rect::new(s(12.0), 0.0, s(36.0), th as f32),
        s(24.0),
        image,
        glyph,
    );
    let from = s(58.0);
    let room = (tw as f32 - from - s(12.0)).max(0.0);
    p.text(
        Rect::new(from, s(10.0), room, s(22.0)),
        &tile.name,
        Font::Ui,
        s(13.0),
        text,
        Align::Left,
    );
    paint_detail(p, tile, (from, room), scale, colors, dim);
}

/// The tile's detail under its name at `from`, in `room`; a drive's space
/// as a bar above it.
fn paint_detail(
    p: &mut Gdi,
    tile: &Tile,
    (from, room): (f32, f32),
    scale: f32,
    colors: &Palette,
    dim: Rgba,
) {
    let s = |v: f32| (v * scale).round();
    if let Some((free, total)) = tile.space {
        let used = used_fraction(free, total);
        let bar_h = s(6.0);
        let track = Rect::new(from, s(34.0), room, bar_h);
        p.fill(track, bar_h / 2.0, colors.border);
        if used > 0.0 {
            let color = if used >= FULL {
                Rgba::rgb(0xC42B1C)
            } else {
                colors.accent
            };
            p.fill(
                Rect::new(from, s(34.0), (room * used).max(bar_h), bar_h),
                bar_h / 2.0,
                color,
            );
        }
        p.text(
            Rect::new(from, s(42.0), room, s(18.0)),
            &tile.detail,
            Font::Ui,
            s(11.0),
            dim,
            Align::Left,
        );
    } else {
        p.text(
            Rect::new(from, s(32.0), room, s(20.0)),
            &tile.detail,
            Font::Ui,
            s(11.0),
            dim,
            Align::Left,
        );
    }
}

struct Handler {
    core: Core,
}

impl WindowHandler for Handler {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let core = &self.core;
        match msg {
            WM_PAINT => {
                with(core, |page| page.paint(hwnd))?;
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_SIZE => {
                with(core, |page| {
                    page.relayout();
                    page.invalidate();
                });
                Some(LRESULT(0))
            }
            WM_GETDLGCODE => Some(LRESULT((DLGC_WANTARROWS | DLGC_WANTCHARS) as isize)),
            WM_SETFOCUS | WM_KILLFOCUS => {
                with(core, |page| {
                    page.focused = msg == WM_SETFOCUS;
                    page.invalidate_tile(page.mark);
                });
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                let at = lparam_point(lparam);
                let track = with(core, |page| {
                    let hover = page.hit(at.0, at.1);
                    page.set_hover(hover);
                    !std::mem::replace(&mut page.tracking, true)
                })?;
                if track {
                    track_mouse_leave(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                with(core, |page| {
                    page.tracking = false;
                    page.set_hover(None);
                });
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN | WM_MBUTTONDOWN => {
                let at = lparam_point(lparam);
                let middle = msg == WM_MBUTTONDOWN;
                if !middle {
                    y_core::window::focus(hwnd);
                }
                y_core::window::capture_mouse(hwnd);
                with(core, |page| page.press(at, middle));
                Some(LRESULT(0))
            }
            WM_LBUTTONUP | WM_MBUTTONUP => {
                let at = lparam_point(lparam);
                y_core::window::release_capture();
                with(core, |page| page.release(at, msg == WM_MBUTTONUP));
                Some(LRESULT(0))
            }
            WM_RBUTTONUP => {
                let at = lparam_point(lparam);
                let mut screen = POINT { x: at.0, y: at.1 };
                // SAFETY: converts for our own window.
                let _ = unsafe { ClientToScreen(hwnd, &mut screen) };
                let beside = with(core, |page| {
                    let beside = page.hand_back && page.hit(at.0, at.1).is_none();
                    page.right_click(at, screen);
                    beside.then_some(page.parent)
                })?;
                if let Some(parent) = beside {
                    let point = (screen.x & 0xFFFF) | (screen.y << 16);
                    let from = WPARAM(hwnd.0 as usize);
                    y_core::window::post(parent, WM_CONTEXTMENU, from, LPARAM(point as isize));
                }
                Some(LRESULT(0))
            }
            WM_SYSKEYDOWN if wparam.0 as u16 == VK_F10.0 => {
                // SAFETY: reads the keyboard state of this thread.
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                if !shift {
                    return None;
                }
                with(core, |page| page.menu_at_mark(hwnd));
                Some(LRESULT(0))
            }
            // A key with Alt may be a shortcut of the parent's.
            WM_SYSKEYDOWN => {
                let parent = with(core, |page| page.hand_back.then_some(page.parent))??;
                y_core::window::post(parent, msg, wparam, lparam);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let delta = i32::from((wparam.0 >> 16) as u16 as i16);
                with(core, |page| {
                    let step = page.metrics.tile_h + page.metrics.gap;
                    page.scroll_by(-delta * step / 120);
                });
                Some(LRESULT(0))
            }
            WM_KEYDOWN => {
                let (parent, hand_back) = with(core, |page| (page.parent, page.hand_back))?;
                let theirs = hand_back && y_core::keyboard::is_down(VK_CONTROL);
                if !theirs && with(core, |page| page.key(hwnd, wparam.0 as u16))? {
                    return Some(LRESULT(0));
                }
                if !hand_back {
                    return None;
                }
                y_core::window::post(parent, msg, wparam, lparam);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::places::Kind;

    #[test]
    fn the_page_lays_its_tiles_out_and_keeps_the_mark_on_its_folder() {
        // SAFETY: a plain window of a system class, never shown.
        let parent = unsafe {
            windows::Win32::UI::WindowsAndMessaging::CreateWindowExW(
                WINDOW_EX_STYLE(0),
                windows::core::w!("STATIC"),
                None,
                windows::Win32::UI::WindowsAndMessaging::WS_POPUP,
                0,
                0,
                800,
                400,
                None,
                None,
                None,
                None,
            )
        }
        .expect("a hidden window");
        let page =
            StartPage::create(parent, 1.0, y_core::frame::palette(false), false).expect("the page");
        page.place(0, 0, 800, 400);
        let tile = |path: &str| Tile {
            name: path.into(),
            path: path.into(),
            kind: Kind::Folder,
            detail: path.into(),
            space: None,
            greyed: false,
            recent: true,
        };
        let group = |paths: &[&str]| Group {
            title: "Recent",
            tiles: paths.iter().map(|p| tile(p)).collect(),
        };
        page.set_groups(vec![group(&[r"C:\a", r"C:\b", r"C:\c"])]);
        assert_eq!(page.tile_count(), 3);
        with(&page.core, |p| p.mark = Some(2));
        page.set_groups(vec![group(&[r"C:\c", r"C:\a"])]);
        assert_eq!(
            with(&page.core, |p| p.mark).flatten(),
            Some(0),
            "the same folder"
        );
        page.reset();
        assert_eq!(with(&page.core, |p| p.mark).flatten(), None);
    }
}
