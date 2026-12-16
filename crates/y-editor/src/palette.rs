//! The command palette's card, at the top centre of the window: a box to type
//! in and the commands that match. It is made when the palette opens and
//! destroyed when it closes. It only shows and chooses: what was chosen is
//! posted to the window ([`WM_PALETTE_DONE`]), which runs it
//! (`app/palette_window.rs`). `list` holds what is listed.

mod bar;
mod list;

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, HBRUSH, HDC, HFONT, SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::EM_SETCUEBANNER;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_MENU, VK_NEXT, VK_PRIOR,
    VK_RETURN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    EN_CHANGE, ES_AUTOHSCROLL, HWND_TOP, SW_SHOWNA, SWP_NOACTIVATE, SendMessageW, SetWindowPos,
    WINDOW_STYLE, WM_APP, WM_CAPTURECHANGED, WM_CHAR, WM_COMMAND, WM_CONTEXTMENU, WM_CTLCOLOREDIT,
    WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_PAINT,
    WM_RBUTTONUP, WM_SETCURSOR, WM_SETFONT, WM_SYSKEYDOWN, WS_CHILD, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY,
};
use windows::core::{PCWSTR, w};
use y_core::frame::Palette;
use y_core::keyboard;
use y_core::keys::Keys;
use y_core::paint::{Align, Font, Gdi, Rect, Rgba, colorref};
use y_core::window::{self, Control, WindowHandler, WindowSpec, hiword, lparam_point};

use bar::{Bar, STRIP};
use list::VISIBLE;
pub(crate) use list::{List, Row};

use crate::identity::WM_PALETTE_DONE;

/// A key of the box, sent to the card. Answered 1 if it was taken.
const WM_BOX_KEY: u32 = WM_APP + 1;
/// The box lost the keyboard.
const WM_BOX_LEFT: u32 = WM_APP + 2;
/// What the card lists from now on: `lparam` is a boxed [`Filling`].
const WM_FILL: u32 = WM_APP + 3;
/// Sizes in device-independent pixels.
const WIDTH: f32 = 520.0;
const PAD: f32 = 8.0;
const FIELD: f32 = 28.0;
const ROW: f32 = 28.0;
/// The gap over the card.
const MARGIN: f32 = 6.0;

/// Where the card goes, and how it looks.
pub(crate) struct Look {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub dpi: u32,
    pub colors: Palette,
    /// The keys that opened the palette close it.
    pub toggle: Vec<Keys>,
    /// What the empty box says, and the list when nothing matches.
    pub cue: PCWSTR,
    pub none: &'static str,
    /// Where what was typed is left, for a row that offers it.
    pub typed: Rc<RefCell<String>>,
}

/// Makes the card in `main`, lists `list` and gives the keyboard to its box.
///
/// # Errors
/// If a window cannot be made.
pub(crate) fn open(main: HWND, list: List, look: Look) -> windows::core::Result<HWND> {
    let scale = look.dpi as f32 / 96.0;
    let class = crate::identity::names::get().class("Palette");
    let spec = WindowSpec::new(&class, "")
        .with_style(
            WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
            WS_EX_NOPARENTNOTIFY,
        )
        .with_owner(main);
    // SAFETY: a plain colour.
    let brush = unsafe { CreateSolidBrush(colorref(look.colors.field)) };
    let card = Card {
        main,
        list,
        scale,
        look,
        gdi: Gdi::new(),
        brush,
        font: HFONT::default(),
        edit: HWND::default(),
        held: None,
        over_bar: false,
    };
    let (dpi, cue) = (card.look.dpi, card.look.cue);
    let hwnd = window::create(&spec, Box::new(card))?;
    let edit = Control::child(w!("EDIT"), hwnd)
        .ex_style(WS_EX_NOPARENTNOTIFY)
        .style(WINDOW_STYLE(ES_AUTOHSCROLL as u32))
        .create()?;
    let font = y_core::font::message_font(dpi);
    // SAFETY: our own child, a procedure that outlives it, a static text, and
    // a font the card deletes only once the box is gone.
    unsafe {
        // It fails only for another thread's window; this one was just made here.
        let _ = SetWindowSubclass(edit, Some(box_keys), 1, hwnd.0 as usize);
        let words = cue;
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            Some(WPARAM(1)),
            Some(LPARAM(words.0 as isize)),
        );
        SendMessageW(
            edit,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)),
        );
    }
    // SAFETY: a message to our own card, which keeps both.
    unsafe {
        SendMessageW(
            hwnd,
            WM_APP,
            Some(WPARAM(edit.0 as usize)),
            Some(LPARAM(font.0 as isize)),
        );
    }
    window::show(edit, SW_SHOWNA);
    window::show(hwnd, SW_SHOWNA);
    let edit = edit.0 as isize;
    window::defer(move || window::focus(HWND(edit as _)));
    Ok(hwnd)
}

struct Filling {
    list: List,
    none: &'static str,
}

/// Replaces what `card`, one [`open`] made, lists; what is typed still counts.
pub(crate) fn fill(card: HWND, list: List, none: &'static str) {
    let filling = Box::into_raw(Box::new(Filling { list, none }));
    // SAFETY: our own card, on this thread: it takes the box back before the
    // call returns.
    let taken = unsafe { SendMessageW(card, WM_FILL, None, Some(LPARAM(filling as isize))) };
    if taken.0 == 0 {
        // Not taken: the card is gone.
        // SAFETY: made above, and nobody else has it.
        drop(unsafe { Box::from_raw(filling) });
    }
}

/// The box's keys go to the card first; what it takes is not typed.
unsafe extern "system" fn box_keys(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    card: usize,
) -> LRESULT {
    let card = HWND(card as _);
    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        // SAFETY: sent to our card, on this thread, from outside its handler.
        let taken = unsafe { SendMessageW(card, WM_BOX_KEY, Some(wparam), None) };
        if taken.0 != 0 {
            return LRESULT(0);
        }
    }
    if msg == WM_KILLFOCUS {
        window::post(card, WM_BOX_LEFT, WPARAM(0), LPARAM(0));
    }
    if msg == WM_CHAR {
        // Enter, Tab, Escape, and what Ctrl+letter makes (but the box's own:
        // Ctrl+A, C, V, X, Z), which it would beep at.
        let code = wparam.0;
        let ctrl = keyboard::is_down(VK_CONTROL) && !keyboard::is_down(VK_MENU);
        let shortcut =
            ctrl && (code == 127 || (code < 32 && !matches!(code, 1 | 3 | 22 | 24 | 26)));
        if shortcut || matches!(code, 9 | 10 | 13 | 27) {
            return LRESULT(0);
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

struct Card {
    main: HWND,
    list: List,
    look: Look,
    scale: f32,
    gdi: Gdi,
    /// The box's background.
    brush: HBRUSH,
    font: HFONT,
    edit: HWND,
    /// The scroll bar's thumb is held, this far from its start.
    held: Option<f32>,
    /// The pointer is on the scroll bar.
    over_bar: bool,
}

impl Drop for Card {
    fn drop(&mut self) {
        // SAFETY: our own objects, the card and its box being destroyed.
        unsafe {
            let _ = DeleteObject(self.brush.into());
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
        }
    }
}

impl Card {
    fn px(&self, value: f32) -> i32 {
        (value * self.scale).round() as i32
    }

    /// Where the list starts.
    fn list_top(&self) -> i32 {
        self.px(2.0 * PAD + FIELD)
    }

    /// Sizes the card to what it lists and puts the box in it.
    fn place(&self, hwnd: HWND) {
        let rows = self.list.shown.len().clamp(1, VISIBLE) as f32;
        let height = self.list_top() + self.px(rows * ROW + PAD / 2.0);
        let room = self.look.right - self.look.left;
        let width = self.px(WIDTH).min(room - self.px(16.0));
        let x = self.look.left + (room - width) / 2;
        let y = self.look.top + self.px(MARGIN);
        let inset = self.px(7.0);
        let high = self.px(18.0);
        // SAFETY: our own child windows.
        // Placing them: there is nothing to do if it is refused.
        unsafe {
            let _ = SetWindowPos(hwnd, Some(HWND_TOP), x, y, width, height, SWP_NOACTIVATE);
            let _ = SetWindowPos(
                self.edit,
                None,
                self.px(PAD) + inset,
                self.px(PAD) + (self.px(FIELD) - high) / 2,
                width - 2 * (self.px(PAD) + inset),
                high,
                SWP_NOACTIVATE,
            );
        }
        window::invalidate(hwnd, None);
    }

    /// The row of the list at height `y`.
    fn row_at(&self, y: i32) -> Option<usize> {
        let below = y - self.list_top();
        if below < 0 {
            return None;
        }
        let row = self.list.top + (below / self.px(ROW).max(1)) as usize;
        (row < self.list.shown.len()).then_some(row)
    }

    /// Where the scroll bar is, in a card `width` wide.
    fn bar(&self, width: i32) -> Bar {
        Bar {
            left: width as f32 - STRIP * self.scale,
            top: self.list_top() as f32,
            length: VISIBLE as f32 * self.px(ROW) as f32,
            scale: self.scale,
        }
    }

    fn pointer_moved(&mut self, hwnd: HWND, (x, y): (i32, i32)) {
        let bar = self.bar(window::client_size(hwnd).0);
        if let Some(held) = self.held {
            bar.drag(&mut self.list, y, held);
        } else {
            let over = bar.holds(&self.list, x, y);
            let row = self.row_at(y).filter(|_| !over);
            let new_row = row.is_some_and(|row| self.list.selected != Some(row));
            if over == self.over_bar && !new_row {
                return;
            }
            self.over_bar = over;
            if let Some(row) = row {
                self.list.select(row);
            }
        }
        window::invalidate(hwnd, None);
    }

    fn pressed(&mut self, hwnd: HWND, (x, y): (i32, i32)) {
        let bar = self.bar(window::client_size(hwnd).0);
        if bar.holds(&self.list, x, y) {
            self.held = bar.press(&mut self.list, y);
            if self.held.is_some() {
                // SAFETY: our own window; it lets go at the button's release.
                unsafe { SetCapture(hwnd) };
            }
            window::invalidate(hwnd, None);
        }
    }

    fn released(&mut self, hwnd: HWND, (x, y): (i32, i32)) {
        if self.held.take().is_some() {
            // SAFETY: no pointer; it only lets go of what this thread holds.
            // It fails only if nothing is held.
            let _ = unsafe { ReleaseCapture() };
            window::invalidate(hwnd, None);
        } else if !self
            .bar(window::client_size(hwnd).0)
            .holds(&self.list, x, y)
            && let Some(row) = self.row_at(y)
        {
            self.list.select(row);
            if self.list.selected == Some(row) {
                self.done(true);
            }
        }
    }

    /// Tells the window the palette is over, with the command chosen if any.
    fn done(&self, chosen: bool) {
        *self.look.typed.borrow_mut() = window::text(self.edit).trim().to_string();
        let code = self
            .list
            .chosen()
            .filter(|_| chosen)
            .map_or(0, |command| command.code());
        window::post(self.main, WM_PALETTE_DONE, WPARAM(code), LPARAM(0));
    }

    /// A key of the box. `false` if it is the box's own.
    fn key(&mut self, hwnd: HWND, key: u16) -> bool {
        let pressed = Keys {
            ctrl: keyboard::is_down(VK_CONTROL),
            alt: keyboard::is_down(VK_MENU),
            shift: keyboard::is_down(VK_SHIFT),
            key,
        };
        let page = VISIBLE as isize - 1;
        match key {
            _ if self.look.toggle.contains(&pressed) => self.done(false),
            k if k == VK_ESCAPE.0 => self.done(false),
            k if k == VK_RETURN.0 => {
                if self.list.chosen().is_some() {
                    self.done(true);
                }
            }
            k if k == VK_DOWN.0 => self.list.step(1),
            k if k == VK_UP.0 => self.list.step(-1),
            k if k == VK_NEXT.0 => self.list.step(page),
            k if k == VK_PRIOR.0 => self.list.step(-page),
            k if k == VK_TAB.0 => self.list.step(if pressed.shift { -1 } else { 1 }),
            _ => return false,
        }
        window::invalidate(hwnd, None);
        true
    }

    fn paint(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, height) = window::client_size(hwnd);
        let colors = self.look.colors;
        let edge = self.scale.round().max(1.0);
        let pad = self.px(PAD) as f32;
        let size = 12.0 * self.scale;
        let text = Rgba(colors.text.0, colors.text.1, colors.text.2, 255);
        let list_top = self.list_top() as f32;
        let row_height = self.px(ROW) as f32;
        let gdi = &mut self.gdi;
        gdi.begin(width, height, colors.body);
        gdi.clear(colors.border);
        let inside = Rect::new(
            edge,
            edge,
            width as f32 - 2.0 * edge,
            height as f32 - 2.0 * edge,
        );
        gdi.fill(inside, 0.0, colors.body);
        let field = Rect::new(pad, pad, width as f32 - 2.0 * pad, FIELD * self.scale);
        gdi.fill(field, 4.0 * self.scale, colors.accent);
        let field = Rect::new(
            field.x + edge,
            field.y + edge,
            field.w - 2.0 * edge,
            field.h - 2.0 * edge,
        );
        gdi.fill(field, 4.0 * self.scale, colors.field);
        if self.list.shown.is_empty() {
            let area = Rect::new(pad * 2.0, list_top, width as f32 - 4.0 * pad, row_height);
            gdi.text(
                area,
                self.look.none,
                Font::Ui,
                size,
                colors.dim,
                Align::Left,
            );
        }
        // The rows stop before the scroll bar.
        let strip = if Bar::needed(&self.list) {
            STRIP * self.scale
        } else {
            0.0
        };
        let sight = self
            .list
            .shown
            .iter()
            .enumerate()
            .skip(self.list.top)
            .take(VISIBLE);
        for (n, (index, shown)) in sight.enumerate() {
            let row = self.list.row(shown);
            let y = list_top + n as f32 * row_height;
            let area = Rect::new(pad / 2.0, y, width as f32 - pad - strip, row_height);
            if self.list.selected == Some(index) {
                gdi.fill(area, 4.0 * self.scale, colors.selection);
            }
            let color = if row.enabled { text } else { colors.dim };
            let hint_width = gdi.text_width(&row.hint, Font::Ui, size);
            let end = area.x + area.w - pad;
            let hint = Rect::new(end - hint_width - edge, y, hint_width + edge, row_height);
            gdi.text(hint, &row.hint, Font::Ui, size, colors.dim, Align::Right);
            // The title in stretches, the letters that matched in the accent.
            let mut x = area.x + pad;
            let limit = hint.x - pad;
            let letters: Vec<(usize, char)> = row.title.chars().enumerate().collect();
            let hit = |i: usize| row.enabled && shown.matched.binary_search(&i).is_ok();
            for stretch in letters.chunk_by(|a, b| hit(a.0) == hit(b.0)) {
                let words: String = stretch.iter().map(|&(_, c)| c).collect();
                let wide = gdi.text_width(&words, Font::Ui, size);
                let slot = Rect::new(x, y, (limit - x).max(0.0).min(wide + edge), row_height);
                let ink = if hit(stretch[0].0) {
                    colors.accent
                } else {
                    color
                };
                gdi.text(slot, &words, Font::Ui, size, ink, Align::Left);
                x += wide;
            }
        }
        let bar = self.bar(width);
        if let Some(thumb) = bar.thumb(&self.list) {
            // Wider under the pointer: it can be taken.
            let active = self.over_bar || self.held.is_some();
            let wide = if active { 8.0 } else { 4.0 } * self.scale;
            let left = width as f32 - edge - 2.0 * self.scale - wide;
            let ink = if active { colors.accent } else { colors.dim };
            self.gdi.fill(
                Rect::new(left, bar.top + thumb.start, wide, thumb.length),
                wide / 2.0,
                ink,
            );
        }
        self.gdi.end_at(hdc, 0, 0);
    }
}

impl WindowHandler for Card {
    fn handle_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            // The box and its font, once they are made.
            WM_APP => {
                self.edit = HWND(wparam.0 as _);
                self.font = HFONT(lparam.0 as _);
                self.place(hwnd);
                Some(LRESULT(0))
            }
            WM_FILL => {
                // SAFETY: sent by `fill` alone, which gives the box away.
                let filling = unsafe { Box::from_raw(lparam.0 as *mut Filling) };
                (self.list, self.look.none) = (filling.list, filling.none);
                self.list.filter(&window::text(self.edit));
                self.place(hwnd);
                Some(LRESULT(1))
            }
            WM_BOX_KEY => Some(LRESULT(isize::from(self.key(hwnd, wparam.0 as u16)))),
            WM_BOX_LEFT => {
                self.done(false);
                Some(LRESULT(0))
            }
            WM_COMMAND if u32::from(hiword(wparam.0)) == EN_CHANGE => {
                self.list.filter(&window::text(self.edit));
                self.place(hwnd);
                Some(LRESULT(0))
            }
            WM_PAINT => {
                window::paint(hwnd, |hdc| self.paint(hwnd, hdc));
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                self.pointer_moved(hwnd, lparam_point(lparam));
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                self.pressed(hwnd, lparam_point(lparam));
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                self.released(hwnd, lparam_point(lparam));
                Some(LRESULT(0))
            }
            // Taken away: the drag is over.
            WM_CAPTURECHANGED => {
                self.held = None;
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL => {
                let notches = isize::from(hiword(wparam.0) as i16) / 120;
                self.list.scroll(-3 * notches);
                window::invalidate(hwnd, None);
                Some(LRESULT(0))
            }
            WM_CTLCOLOREDIT => {
                let dc = HDC(wparam.0 as _);
                // SAFETY: the DC the box is painting with.
                unsafe {
                    SetTextColor(dc, colorref(self.look.colors.text));
                    SetBkColor(dc, colorref(self.look.colors.field));
                }
                Some(LRESULT(self.brush.0 as isize))
            }
            // Not the editor's menu under the card.
            WM_RBUTTONUP | WM_CONTEXTMENU => Some(LRESULT(0)),
            WM_SETCURSOR if wparam.0 == hwnd.0 as usize => {
                window::set_arrow_cursor();
                Some(LRESULT(1))
            }
            WM_SETCURSOR => Some(LRESULT(0)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Command;
    use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

    struct Host;

    impl WindowHandler for Host {
        fn handle_message(&mut self, _: HWND, _: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
            None
        }
    }

    /// In a window that is never shown: the card takes the size of its list.
    #[test]
    fn the_card_is_as_high_as_what_it_lists() {
        let spec = WindowSpec::hidden("YpoLite.YDit.PaletteTest", "");
        let main = window::create(&spec, Box::new(Host)).unwrap();
        let row = |title: &str| Row {
            command: Command::Save,
            title: title.into(),
            hint: String::new(),
            enabled: true,
        };
        let look = Look {
            left: 0,
            right: 800,
            top: 40,
            dpi: 96,
            colors: y_core::frame::palette(false),
            toggle: Vec::new(),
            cue: w!("Type a command"),
            none: "No command matches",
            typed: Default::default(),
        };
        let card = open(
            main,
            List::new(vec![row("Save"), row("Open")], Vec::new()),
            look,
        )
        .unwrap();
        assert_eq!(window::client_size(card), (520, 44 + 2 * 28 + 4));
        // SAFETY: our own window.
        let _ = unsafe { DestroyWindow(main) };
    }
}
