//! The card of *Find*, *Replace* and *Go to line*, at the bottom centre of
//! the editor: a child window that draws itself, with native edit boxes (the
//! input method and the clipboard come with them). It only shows and tells:
//! what is done is in `app/find_window.rs`, which it reaches by posting
//! [`WM_FIND_ACTION`] and, for the keys of its boxes, by sending
//! [`WM_FIND_KEY`].

mod layout;
pub(crate) mod search;
mod tips;

use std::cell::RefCell;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, HBRUSH, HDC, HFONT, SetBkColor, SetTextColor,
};
use windows::Win32::UI::Controls::{EM_SETCUEBANNER, EM_SETSEL, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_MENU};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL, SW_HIDE, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOZORDER,
    SendMessageW, SetWindowPos, WINDOW_STYLE, WM_CHAR, WM_COMMAND, WM_CONTEXTMENU, WM_CTLCOLOREDIT,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP, WM_SETCURSOR, WM_SETFONT,
    WM_SYSKEYDOWN, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_EX_NOPARENTNOTIFY,
};
use windows::core::{PCWSTR, w};
use y_core::frame::Palette;
use y_core::keyboard;
use y_core::paint::{Align, Font, Gdi, Rect, Rgba, colorref};
use y_core::window::{self, Control, WindowHandler, WindowSpec, hiword, loword, lparam_point};

use crate::identity::{WM_FIND_ACTION, WM_FIND_KEY};

pub(crate) use layout::Kind;
use layout::{Box, Part};
pub(crate) use tips::Hints;
use tips::Tips;

/// The boxes, by their control id.
pub(crate) const FIND_FIELD: usize = 1;
pub(crate) const WITH_FIELD: usize = 2;
/// The line of *Go to line*: its own box, so that the words looked for stay.
pub(crate) const LINE_FIELD: usize = 3;

/// What the user asked for on the card ([`WM_FIND_ACTION`]'s `wparam`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// What is looked for changed.
    Typed,
    /// Case, whole word, regular expression.
    Options,
    InSelection,
    Previous,
    Next,
    ReplaceOne,
    ReplaceAll,
    Expand,
    Close,
}

impl Action {
    const ALL: [Self; 9] = [
        Self::Typed,
        Self::Options,
        Self::InSelection,
        Self::Previous,
        Self::Next,
        Self::ReplaceOne,
        Self::ReplaceAll,
        Self::Expand,
        Self::Close,
    ];

    pub(crate) fn from_code(code: usize) -> Option<Self> {
        Self::ALL.get(code).copied()
    }
}

/// What the card shows, shared with the window that draws it.
struct State {
    kind: Kind,
    /// *Go to* asks for the offset of a byte, not a line.
    offsets: bool,
    replace: bool,
    match_case: bool,
    whole_word: bool,
    regex: bool,
    in_selection: bool,
    status: String,
    /// The button under the pointer.
    hover: Option<Part>,
    colors: Palette,
    scale: f32,
    /// A box is being filled: nothing was typed.
    quiet: bool,
}

/// What a card leaves for the next one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Kept {
    pub find: String,
    with: String,
    match_case: bool,
    whole_word: bool,
    regex: bool,
}

pub(crate) struct FindBar {
    hwnd: HWND,
    field: HWND,
    with: HWND,
    line: HWND,
    state: Rc<RefCell<State>>,
    /// Where the card was last put.
    placed: (i32, i32, i32, i32),
    font: HFONT,
    font_dpi: u32,
    tips: Option<Tips>,
    hints: Hints,
}

impl FindBar {
    /// Makes the card, hidden, in `main`.
    pub(crate) fn new(main: HWND, colors: Palette) -> windows::core::Result<Self> {
        let state = Rc::new(RefCell::new(State {
            kind: Kind::Find,
            offsets: false,
            replace: false,
            match_case: false,
            whole_word: false,
            regex: false,
            in_selection: false,
            status: String::new(),
            hover: None,
            colors,
            scale: 1.0,
            quiet: false,
        }));
        let class = crate::identity::names::get().class("Find");
        let spec = WindowSpec::new(&class, "")
            .with_style(
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                WS_EX_NOPARENTNOTIFY,
            )
            .with_owner(main);
        let card = Card {
            main,
            state: state.clone(),
            gdi: Gdi::new(),
            brush: HBRUSH::default(),
            brush_color: None,
        };
        let hwnd = window::create(&spec, std::boxed::Box::new(card))?;
        let field = edit(hwnd, main, FIND_FIELD)?;
        let with = edit(hwnd, main, WITH_FIELD)?;
        let line = edit(hwnd, main, LINE_FIELD)?;
        placeholder(field, w!("Find"));
        placeholder(with, w!("Replace with"));
        placeholder(line, w!("Line, or line:column"));
        Ok(Self {
            hwnd,
            field,
            with,
            line,
            state,
            placed: (0, 0, 0, 0),
            font: HFONT::default(),
            font_dpi: 0,
            tips: Tips::new(hwnd),
            hints: Hints::default(),
        })
    }

    /// What the next card is to start with.
    pub(crate) fn kept(&self) -> Kept {
        let state = self.state.borrow();
        Kept {
            find: self.text(FIND_FIELD),
            with: self.text(WITH_FIELD),
            match_case: state.match_case,
            whole_word: state.whole_word,
            regex: state.regex,
        }
    }

    /// Fills a new card with what the one before had, without searching.
    pub(crate) fn restore(&self, kept: &Kept) {
        {
            let mut state = self.state.borrow_mut();
            state.match_case = kept.match_case;
            state.whole_word = kept.whole_word;
            state.regex = kept.regex;
            state.quiet = true;
        }
        self.set_text(FIND_FIELD, &kept.find);
        self.set_text(WITH_FIELD, &kept.with);
        self.state.borrow_mut().quiet = false;
    }

    /// The keys the tooltips name: applied at the next [`FindBar::place`].
    pub(crate) fn set_hints(&mut self, hints: Hints) {
        if self.hints != hints {
            self.hints = hints;
            self.placed = (0, 0, 0, 0);
        }
    }

    pub(crate) fn kind(&self) -> Kind {
        self.state.borrow().kind
    }

    /// Whether *Go to* asks for the offset of a byte, not a line.
    pub(crate) fn set_offsets(&self, on: bool) {
        self.state.borrow_mut().offsets = on;
        placeholder(
            self.line,
            if on {
                w!("Hex, or #decimal")
            } else {
                w!("Line, or line:column")
            },
        );
        window::invalidate(self.hwnd, None);
    }

    pub(crate) fn offsets(&self) -> bool {
        self.state.borrow().offsets
    }

    pub(crate) fn replace_shown(&self) -> bool {
        let state = self.state.borrow();
        state.kind == Kind::Find && state.replace
    }

    /// Case, whole word, in selection.
    pub(crate) fn options(&self) -> (bool, bool, bool) {
        let state = self.state.borrow();
        (state.match_case, state.whole_word, state.in_selection)
    }

    /// Whether what is looked for is a regular expression.
    #[cfg(feature = "regex")]
    pub(crate) fn regex(&self) -> bool {
        self.state.borrow().regex
    }

    pub(crate) fn set_in_selection(&self, on: bool) {
        self.state.borrow_mut().in_selection = on;
        window::invalidate(self.hwnd, None);
    }

    pub(crate) fn set_status(&self, status: String) {
        if self.state.borrow().status != status {
            self.state.borrow_mut().status = status;
            window::invalidate(self.hwnd, None);
        }
    }

    /// What is in the box `field`.
    pub(crate) fn text(&self, field: usize) -> String {
        window::text(self.edit_of(field))
    }

    /// Puts `text` in the box `field` (the card says [`Action::Typed`] for
    /// the first one).
    pub(crate) fn set_text(&self, field: usize, text: &str) {
        window::set_text(self.edit_of(field), text);
    }

    fn edit_of(&self, field: usize) -> HWND {
        match field {
            WITH_FIELD => self.with,
            LINE_FIELD => self.line,
            _ => self.field,
        }
    }

    /// Gives the keyboard to the box `field`, its text selected, once the
    /// window's message is done.
    pub(crate) fn focus(&self, field: usize) {
        let edit = self.edit_of(field).0 as isize;
        window::defer(move || {
            let edit = HWND(edit as _);
            window::focus(edit);
            // SAFETY: a message with plain numbers to a box of ours.
            unsafe { SendMessageW(edit, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1))) };
        });
    }

    /// What the card is, and whether it has the row of *Replace*: applied at
    /// the next [`FindBar::place`].
    pub(crate) fn set_kind(&mut self, kind: Kind, replace: bool) {
        {
            let mut state = self.state.borrow_mut();
            if state.kind != kind {
                state.status.clear();
            }
            (state.kind, state.replace) = (kind, replace);
        }
        self.placed = (0, 0, 0, 0);
    }

    /// The card's height, with the gap under it: what it hides of the editor.
    pub(crate) fn covered(&self, scale: f32) -> i32 {
        let state = self.state.borrow();
        layout::height(state.kind, state.replace, scale) + (MARGIN * scale) as i32
    }

    /// Shows the card at the bottom centre of the area from `left` to `right`
    /// ending at `bottom`. Nothing moves if it is there already.
    pub(crate) fn place(
        &mut self,
        (left, right, bottom): (i32, i32, i32),
        colors: Palette,
        dpi: u32,
    ) {
        let scale = dpi as f32 / 96.0;
        let (kind, replace, dark) = {
            let state = self.state.borrow();
            (state.kind, state.replace, state.colors.dark)
        };
        let height = layout::height(kind, replace, scale);
        let width = ((layout::WIDTH * scale) as i32).min(right - left - (16.0 * scale) as i32);
        let x = left + (right - left - width) / 2;
        let y = bottom - height - (MARGIN * scale) as i32;
        let at = (x, y, width, height);
        {
            let mut state = self.state.borrow_mut();
            (state.colors, state.scale) = (colors, scale);
        }
        if at == self.placed && dpi == self.font_dpi && dark == colors.dark {
            return;
        }
        self.placed = at;
        self.set_font(dpi);
        // SAFETY: our own child window.
        // Placing our own child: there is nothing to do if it is refused.
        let _ = unsafe {
            SetWindowPos(
                self.hwnd,
                None,
                x,
                y,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        let parts = layout::parts(kind, replace, width, scale);
        let find = kind == Kind::Find;
        for (edit, wanted, shown) in [
            (self.field, Part::Field, find),
            (self.line, Part::Field, !find),
            (self.with, Part::With, find && replace),
        ] {
            let place = parts.iter().find(|(part, _)| *part == wanted && shown);
            match place {
                Some(&(_, b)) => {
                    place_edit(edit, b, scale);
                    window::show(edit, SW_SHOWNA);
                }
                None => window::show(edit, SW_HIDE),
            }
        }
        if let Some(tips) = &mut self.tips {
            tips.set_dark(colors.dark);
            tips.set(&parts, replace, &self.hints);
        }
        window::show(self.hwnd, SW_SHOWNA);
        window::invalidate(self.hwnd, None);
    }

    pub(crate) fn hide(&mut self) {
        self.placed = (0, 0, 0, 0);
        self.state.borrow_mut().hover = None;
        window::show(self.hwnd, SW_HIDE);
    }

    fn set_font(&mut self, dpi: u32) {
        if dpi == self.font_dpi {
            return;
        }
        let former = self.font;
        self.font = y_core::font::message_font(dpi);
        self.font_dpi = dpi;
        for edit in [self.field, self.with, self.line] {
            // SAFETY: our own boxes; the font outlives their use of it.
            unsafe {
                let font = Some(WPARAM(self.font.0 as usize));
                SendMessageW(edit, WM_SETFONT, font, Some(LPARAM(1)));
            }
        }
        if !former.is_invalid() {
            // SAFETY: a font of ours no box uses any more.
            let _ = unsafe { DeleteObject(former.into()) };
        }
    }
}

impl Drop for FindBar {
    fn drop(&mut self) {
        // SAFETY: our own window, its boxes and tooltip going with it, then
        // the font they used.
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
        }
    }
}

/// The gap under the card, in device-independent pixels.
const MARGIN: f32 = 10.0;

fn edit(card: HWND, main: HWND, id: usize) -> windows::core::Result<HWND> {
    let style = WINDOW_STYLE(ES_AUTOHSCROLL as u32);
    // Shown by `place` when the card has it.
    let edit = Control::child(w!("EDIT"), card)
        .ex_style(WS_EX_NOPARENTNOTIFY)
        .style(style)
        .id(id as isize)
        .create()?;
    // SAFETY: our own child and a procedure that outlives it.
    // It fails only for another thread's window; this one was just made here.
    let _ = unsafe { SetWindowSubclass(edit, Some(edit_keys), id, main.0 as usize) };
    Ok(edit)
}

/// The grey words of an empty box.
fn placeholder(edit: HWND, words: PCWSTR) {
    // SAFETY: our own box; a static text. With 1, the words stay while the
    // box has the keys.
    unsafe {
        SendMessageW(
            edit,
            EM_SETCUEBANNER,
            Some(WPARAM(1)),
            Some(LPARAM(words.0 as isize)),
        )
    };
}

/// Puts a box inside its field's frame.
fn place_edit(edit: HWND, field: Box, scale: f32) {
    let inset = (7.0 * scale) as i32;
    let h = (18.0 * scale) as i32;
    // SAFETY: our own child window.
    // Placing our own child: there is nothing to do if it is refused.
    let _ = unsafe {
        SetWindowPos(
            edit,
            None,
            field.x + inset,
            field.y + (field.h - h) / 2,
            field.w - 2 * inset,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

/// A box's keys go to the main window first; what it takes is not typed.
unsafe extern "system" fn edit_keys(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    main: usize,
) -> LRESULT {
    if msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN {
        // SAFETY: sent to our top-level window, on this thread, from outside
        // its handler.
        let taken = unsafe {
            SendMessageW(
                HWND(main as _),
                WM_FIND_KEY,
                Some(wparam),
                Some(LPARAM(id as isize)),
            )
        };
        if taken.0 != 0 {
            return LRESULT(0);
        }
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

/// The card's window.
struct Card {
    main: HWND,
    state: Rc<RefCell<State>>,
    gdi: Gdi,
    brush: HBRUSH,
    brush_color: Option<Rgba>,
}

impl Card {
    fn tell(&self, action: Action) {
        window::post(
            self.main,
            WM_FIND_ACTION,
            WPARAM(action as usize),
            LPARAM(0),
        );
    }

    /// The button at `(x, y)`.
    fn button_at(&self, hwnd: HWND, x: i32, y: i32) -> Option<Part> {
        let (width, _) = window::client_size(hwnd);
        let state = self.state.borrow();
        layout::parts(state.kind, state.replace, width, state.scale)
            .into_iter()
            .find(|(part, b)| part.is_button() && b.holds(x, y))
            .map(|(part, _)| part)
    }

    fn hover(&mut self, hwnd: HWND, part: Option<Part>) {
        if self.state.borrow().hover != part {
            self.state.borrow_mut().hover = part;
            window::invalidate(hwnd, None);
        }
    }

    fn click(&mut self, hwnd: HWND, x: i32, y: i32) {
        let part = self.button_at(hwnd, x, y);
        let action = match part {
            Some(Part::Case) => {
                let mut state = self.state.borrow_mut();
                state.match_case = !state.match_case;
                Action::Options
            }
            Some(Part::Word) => {
                let mut state = self.state.borrow_mut();
                state.whole_word = !state.whole_word;
                Action::Options
            }
            Some(Part::Regex) => {
                let mut state = self.state.borrow_mut();
                state.regex = !state.regex;
                Action::Options
            }
            Some(Part::InSelection) => Action::InSelection,
            Some(Part::Previous) => Action::Previous,
            Some(Part::Next) => Action::Next,
            Some(Part::ReplaceOne) => Action::ReplaceOne,
            Some(Part::ReplaceAll) => Action::ReplaceAll,
            Some(Part::Expand) => Action::Expand,
            Some(Part::Close) => Action::Close,
            _ => return,
        };
        window::invalidate(hwnd, None);
        self.tell(action);
    }

    fn paint(&mut self, hwnd: HWND, hdc: HDC) {
        let (width, height) = window::client_size(hwnd);
        let state = self.state.borrow();
        let (colors, scale) = (state.colors, state.scale);
        let edge = scale.round().max(1.0);
        let gdi = &mut self.gdi;
        gdi.begin(width, height, colors.body);
        gdi.clear(colors.border);
        let inner = Rect::new(
            edge,
            edge,
            width as f32 - 2.0 * edge,
            height as f32 - 2.0 * edge,
        );
        gdi.fill(inner, 0.0, colors.body);
        let text = Rgba(colors.text.0, colors.text.1, colors.text.2, 255);
        let size = 12.0 * scale;
        for (part, b) in layout::parts(state.kind, state.replace, width, scale) {
            let area = Rect::new(b.x as f32, b.y as f32, b.w as f32, b.h as f32);
            let inner = Rect::new(
                area.x + edge,
                area.y + edge,
                area.w - 2.0 * edge,
                area.h - 2.0 * edge,
            );
            let radius = 4.0 * scale;
            match part {
                Part::Field | Part::With => {
                    gdi.fill(area, radius, colors.border);
                    gdi.fill(inner, radius, colors.field);
                }
                Part::Label => {
                    let asked = if state.offsets {
                        "Go to offset"
                    } else {
                        "Go to line"
                    };
                    gdi.text(area, asked, Font::Ui, size, text, Align::Left);
                }
                Part::Status => gdi.text(
                    area,
                    &state.status,
                    Font::Ui,
                    size,
                    colors.dim,
                    Align::Center,
                ),
                _ => {}
            }
            let (label, font) = match part {
                Part::Expand if state.replace => ("\u{E70D}", Font::Icon),
                Part::Expand => ("\u{E76C}", Font::Icon),
                Part::Case => ("Aa", Font::Ui),
                Part::Word => ("Word", Font::Ui),
                Part::Regex => (".*", Font::Ui),
                Part::InSelection => ("In sel.", Font::Ui),
                Part::Previous => ("\u{E70E}", Font::Icon),
                Part::Next => ("\u{E70D}", Font::Icon),
                Part::Close => ("\u{E711}", Font::Icon),
                Part::ReplaceOne => ("Replace", Font::Ui),
                Part::ReplaceAll => ("Replace all", Font::Ui),
                Part::Field | Part::With | Part::Label | Part::Status => continue,
            };
            // A toggle that is on has the accent round it.
            let on = match part {
                Part::Case => state.match_case,
                Part::Word => state.whole_word,
                Part::Regex => state.regex,
                Part::InSelection => state.in_selection,
                _ => false,
            };
            gdi.fill(area, radius, if on { colors.accent } else { colors.border });
            gdi.fill(
                inner,
                radius,
                if on { colors.selection } else { colors.body },
            );
            if state.hover == Some(part) {
                gdi.fill(inner, radius, colors.hover);
            }
            gdi.text(area, label, font, size, text, Align::Center);
        }
        gdi.end_at(hdc, 0, 0);
    }

    /// The brush and colours of a box.
    fn box_colors(&mut self, hdc: HDC) -> LRESULT {
        let colors = self.state.borrow().colors;
        if self.brush_color != Some(colors.field) {
            if !self.brush.is_invalid() {
                // SAFETY: a brush of ours.
                let _ = unsafe { DeleteObject(self.brush.into()) };
            }
            // SAFETY: a plain colour.
            self.brush = unsafe { CreateSolidBrush(colorref(colors.field)) };
            self.brush_color = Some(colors.field);
        }
        // SAFETY: the DC the box is painting with.
        unsafe {
            SetTextColor(hdc, colorref(colors.text));
            SetBkColor(hdc, colorref(colors.field));
        }
        LRESULT(self.brush.0 as isize)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        if !self.brush.is_invalid() {
            // SAFETY: a brush of ours.
            let _ = unsafe { DeleteObject(self.brush.into()) };
        }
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
            WM_PAINT => {
                window::paint(hwnd, |hdc| self.paint(hwnd, hdc));
                Some(LRESULT(0))
            }
            WM_LBUTTONDOWN => {
                let (x, y) = lparam_point(lparam);
                self.click(hwnd, x, y);
                Some(LRESULT(0))
            }
            WM_MOUSEMOVE => {
                let (x, y) = lparam_point(lparam);
                let part = self.button_at(hwnd, x, y);
                self.hover(hwnd, part);
                window::track_mouse_leave(hwnd);
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.hover(hwnd, None);
                Some(LRESULT(0))
            }
            // Not the editor's menu under the card.
            WM_RBUTTONUP | WM_CONTEXTMENU => Some(LRESULT(0)),
            WM_COMMAND => {
                if u32::from(hiword(wparam.0)) == EN_CHANGE
                    && usize::from(loword(wparam.0)) == FIND_FIELD
                    && !self.state.borrow().quiet
                {
                    self.tell(Action::Typed);
                }
                Some(LRESULT(0))
            }
            WM_CTLCOLOREDIT => Some(self.box_colors(HDC(wparam.0 as _))),
            // The arrow on the card; a box sets its own. Neither is the main
            // window's to decide.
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

    use windows::Win32::UI::WindowsAndMessaging::IsWindow;

    struct Host;

    impl WindowHandler for Host {
        fn handle_message(&mut self, _: HWND, _: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
            None
        }
    }

    /// In a window that is never shown.
    #[test]
    fn the_card_is_made_and_each_box_keeps_its_own_text() {
        let spec = WindowSpec::hidden("YpoLite.YDit.FindTest", "");
        let main = window::create(&spec, std::boxed::Box::new(Host)).unwrap();
        let colors = y_core::frame::palette(false);
        let mut bar = FindBar::new(main, colors).unwrap();
        bar.set_text(FIND_FIELD, "needle");
        bar.set_hints(Hints {
            next: "F3".into(),
            ..Hints::default()
        });
        bar.set_kind(Kind::Line, false);
        bar.place((0, 800, 600), colors, 96);
        bar.set_text(LINE_FIELD, "12");
        bar.set_kind(Kind::Find, true);
        bar.place((0, 800, 600), colors, 96);
        assert_eq!(bar.text(FIND_FIELD), "needle");
        assert_eq!(bar.text(LINE_FIELD), "12");
        assert_eq!(window::client_size(bar.hwnd), (600, 76));
        // A card dropped takes its window along; the next starts from it.
        let (kept, former) = (bar.kept(), bar.hwnd);
        drop(bar);
        // SAFETY: only asks whether the handle is still a window.
        assert!(!unsafe { IsWindow(Some(former)) }.as_bool());
        let bar = FindBar::new(main, colors).unwrap();
        bar.restore(&kept);
        assert_eq!(bar.kept(), kept);
        assert_eq!(kept.find, "needle");
        // SAFETY: our own window.
        let _ = unsafe { DestroyWindow(main) };
    }
}
