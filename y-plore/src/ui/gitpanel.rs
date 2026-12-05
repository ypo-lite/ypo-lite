//! The git panel's window (`docs/design/git-plan.md`, G16), docked at the
//! right of the list: a child window of ours that paints a header (the
//! branch, "read again", "close"), the edge its width is dragged by, and why
//! there is nothing; and holds a virtual list of the changes, which draws only
//! the lines shown. What the lines are is `y_plore::vcs::panel`.
//!
//! It tells its window what the user asked with [`WM_GIT_PANEL`], posted.
//!
//! Files: `state.rs` (painting, the rows, their marks), `list.rs` (the list
//! control's helpers), `handler.rs` (input and the window procedure).

use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontIndirectW, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DeleteObject, DrawTextW, EndPaint, GetObjectW, HFONT, InvalidateRect, LOGFONTW,
    PAINTSTRUCT, ScreenToClient, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPOSTPAINT, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NEWFONT,
    CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, HIMAGELIST, ILC_COLOR32, ImageList_Create,
    ImageList_Destroy, LIST_VIEW_ITEM_STATE_FLAGS, LVCF_WIDTH, LVCOLUMNW, LVIF_IMAGE, LVIF_INDENT,
    LVIF_STATE, LVIF_TEXT, LVIR_ICON, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_ENSUREVISIBLE,
    LVM_GETITEMRECT, LVM_GETNEXTITEM, LVM_INSERTCOLUMNW, LVM_SETBKCOLOR, LVM_SETCOLUMNWIDTH,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETIMAGELIST, LVM_SETITEMCOUNT, LVM_SETITEMSTATE,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVN_GETDISPINFOW, LVN_ITEMACTIVATE, LVN_KEYDOWN,
    LVN_ODFINDITEMW, LVNI_FOCUSED, LVNI_SELECTED, LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT,
    LVS_EX_LABELTIP, LVS_NOCOLUMNHEADER, LVS_OWNERDATA, LVS_REPORT, LVS_SHAREIMAGELISTS,
    LVS_SHOWSELALWAYS, LVS_SINGLESEL, LVSICF_NOSCROLL, LVSIL_SMALL, NM_CLICK, NM_CUSTOMDRAW, NMHDR,
    NMITEMACTIVATE, NMLVCUSTOMDRAW, NMLVDISPINFOW, NMLVKEYDOWN, SetWindowTheme, WC_LISTVIEW,
    WM_MOUSELEAVE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetCapture, GetFocus, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
    TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_ESCAPE, VK_F5, VK_LEFT, VK_RETURN, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetClientRect, IDC_SIZEWE, LoadCursorW, MoveWindow, SW_HIDE,
    SW_SHOWNA, SendMessageW, SetCursor, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_CAPTURECHANGED, WM_CONTEXTMENU, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_NOTIFY, WM_PAINT, WM_SETCURSOR, WM_SETFOCUS, WM_SETFONT, WM_THEMECHANGED, WS_CHILD,
    WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_TABSTOP,
};
use windows::core::{PCWSTR, PWSTR, Result};
use y_core::window::{self, WindowHandler, WindowSpec, client_size, lparam_point, post_box};
use y_plore::controls::dark::UxDark;
use y_plore::controls::message::send;
use y_plore::controls::text::{message_font, scale, wide};
use y_plore::vcs::panel::{Folds, Key, Line, Model, empty_text, full_path, title};
use y_plore::vcs::session::Seen;

pub use y_plore::msgs::WM_GIT_PANEL;

use crate::ui::frame::Palette;
use crate::ui::gitcolumn;
use y_plore::controls::paint::{Align, Font, Gdi, Rect, Rgba, colorref};

/// The widths it takes, in device-independent pixels: the least it is shown
/// at, and what it is never dragged beyond.
mod handler;
mod list;
mod state;

use handler::Handler;
use list::{fit_column, focused_row, place_list, relist, select_row, selected_row};

pub const MIN_WIDTH: u16 = 160;
pub const MAX_WIDTH: u16 = 700;

/// Device-independent pixels: the header's height, the draggable edge, a
/// header's button, the room before a line's text, a symbol's side.
const HEADER: i32 = 32;
const EDGE: i32 = 5;
const BUTTON: i32 = 28;
const SLOT: i32 = 18;
const ROW: i32 = 20;
const SYMBOL: i32 = 10;

const SELECTED_AND_FOCUSED: LIST_VIEW_ITEM_STATE_FLAGS =
    LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0);

const GLYPH_REFRESH: &str = "\u{E72C}";
const GLYPH_CLOSE: &str = "\u{E8BB}";

/// What the user asked of the panel.
pub enum Event {
    /// A file's line was activated: its root, and its path from it.
    Open {
        root: String,
        relative: String,
    },
    /// Its menu, at a point of the screen: its full path.
    Menu {
        path: String,
        at: POINT,
    },
    /// `Ctrl+C` on it.
    Copy {
        path: String,
    },
    /// "Read again" (the header's button, F5).
    Refresh,
    Close,
    /// Its edge is dragged: the width it is to take, in physical pixels.
    Resize(i32),
    /// The drag ended.
    Resized,
    /// Esc: the keyboard goes back to the file list.
    ToList,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Button {
    Refresh,
    Close,
}

/// What a click or a key does to the lines.
enum Act {
    Fold(usize, bool),
    Toggle(usize),
    Open(usize),
    Select(usize),
}

struct State {
    main: isize,
    list: HWND,
    dpi: u32,
    dark: bool,
    colors: Palette,
    font: HFONT,
    bold: HFONT,
    /// An empty image list: it makes room before the text, and gives the rows
    /// their height.
    room: HIMAGELIST,
    root: String,
    model: Option<Model>,
    lines: Vec<Line>,
    folds: Folds,
    title: String,
    /// Why there are no lines.
    empty: [String; 2],
    painter: Gdi,
    hover: Option<Button>,
    tracking: bool,
    dragging: bool,
    /// Text handed to the list; it must outlive the notification.
    text: Vec<u16>,
}

fn tell(main: isize, event: Event) {
    let _ = post_box(HWND(main as _), WM_GIT_PANEL, WPARAM(0), event);
}

/// The list's own colours: those of the file list beside it.
fn list_colors(dark: bool) -> (Rgba, Rgba) {
    if dark {
        (Rgba::rgb(0x20_2020), Rgba::rgb(0xF0_F0F0))
    } else {
        (Rgba::rgb(0xFF_FFFF), Rgba::rgb(0x00_0000))
    }
}

/// The message font and its bold.
fn fonts(dpi: u32) -> (HFONT, HFONT) {
    let font = message_font(dpi);
    let mut log = LOGFONTW::default();
    // SAFETY: our font, and a buffer of the size given.
    let bold = unsafe {
        GetObjectW(
            font.into(),
            size_of::<LOGFONTW>() as i32,
            Some((&raw mut log).cast::<c_void>()),
        );
        log.lfWeight = 600;
        CreateFontIndirectW(&log)
    };
    (font, bold)
}

fn room(dpi: u32) -> HIMAGELIST {
    // SAFETY: an image list of our own, destroyed when replaced or dropped.
    unsafe { ImageList_Create(scale(SLOT, dpi), scale(ROW, dpi), ILC_COLOR32, 0, 1) }
}

/// A window's git panel, made when first opened.
pub struct GitPanel {
    hwnd: HWND,
    state: Rc<RefCell<State>>,
}

impl GitPanel {
    /// A hidden panel in `main`, which gets its events.
    pub fn new(main: HWND, dpi: u32, colors: Palette) -> Result<Self> {
        let slot = Rc::new(RefCell::new(None));
        let spec = WindowSpec::new("YpoLite.YPlore.GitPanel", "")
            .with_style(
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS,
                WINDOW_EX_STYLE(0),
            )
            .with_owner(main);
        let hwnd = window::create(&spec, Box::new(Handler(slot.clone())))?;
        let style = LVS_REPORT
            | LVS_NOCOLUMNHEADER
            | LVS_OWNERDATA
            | LVS_SINGLESEL
            | LVS_SHOWSELALWAYS
            | LVS_SHAREIMAGELISTS;
        // SAFETY: plain child creation; the panel outlives its list.
        let list = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WC_LISTVIEW,
                PCWSTR::null(),
                // Shown once it has lines: until then it would cover why
                // there are none.
                WS_CHILD | WS_TABSTOP | WS_CLIPSIBLINGS | WINDOW_STYLE(style),
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                None,
                None,
            )
        }?;
        let extended = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        send(
            list,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            extended as usize,
            extended as isize,
        );
        let column = LVCOLUMNW {
            mask: LVCF_WIDTH,
            cx: scale(200, dpi),
            ..Default::default()
        };
        send(list, LVM_INSERTCOLUMNW, 0, &column as *const _ as isize);
        let room = room(dpi);
        send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, room.0);
        let (font, bold) = fonts(dpi);
        send(list, WM_SETFONT, font.0 as usize, 0);
        let state = Rc::new(RefCell::new(State {
            main: main.0 as isize,
            list,
            dpi,
            dark: colors.dark,
            colors,
            font,
            bold,
            room,
            root: String::new(),
            model: None,
            lines: Vec::new(),
            folds: Folds::default(),
            title: String::new(),
            empty: Default::default(),
            painter: Gdi::new(),
            hover: None,
            tracking: false,
            dragging: false,
            text: Vec::new(),
        }));
        *slot.borrow_mut() = Some(state.clone());
        Ok(Self { hwnd, state })
    }

    /// Shows what is seen of git. `looking`: a look is under way. The same
    /// status again leaves the list as it is.
    pub fn show(&self, seen: &Seen, looking: bool) {
        let empty = empty_text(seen, looking);
        let (same, list) = {
            let mut state = self.state.borrow_mut();
            state.title = title(seen);
            state.empty = empty.map_or_else(Default::default, |lines| lines.map(String::from));
            let same = match (seen, &state.model) {
                (Seen::Ready { root, status }, Some(model)) => {
                    *root == state.root && model.is_of(status)
                }
                (Seen::Ready { .. }, None) => false,
                (_, model) => model.is_none(),
            };
            (same, state.list)
        };
        if !same {
            relist(&self.state, |state| match seen {
                Seen::Ready { root, status } => {
                    state.root = root.clone();
                    state.model = Some(Model::new(status.clone()));
                }
                _ => {
                    state.root.clear();
                    state.model = None;
                }
            });
            fit_column(list);
        }
        self.repaint();
    }

    /// Puts the panel there, or hides it (`width` 0).
    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        let (list, dpi) = {
            let state = self.state.borrow();
            (state.list, state.dpi)
        };
        // SAFETY: our own windows.
        unsafe {
            if width <= 0 {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                return;
            }
            let _ = MoveWindow(self.hwnd, x, y, width, height, true);
            let _ = ShowWindow(self.hwnd, SW_SHOWNA);
        }
        place_list(self.hwnd, list, dpi);
        self.repaint();
    }

    pub fn repaint(&self) {
        let list = self.state.borrow().list;
        // SAFETY: repaint our own windows.
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
            let _ = InvalidateRect(Some(list), None, false);
        }
    }

    /// Whether the keyboard is in the panel.
    pub fn has_focus(&self) -> bool {
        // SAFETY: a plain query.
        let focus = unsafe { GetFocus() };
        focus == self.hwnd || focus == self.state.borrow().list
    }

    /// The keyboard to the panel's list; a first line is marked if none was.
    pub fn focus(&self) {
        let (list, empty) = {
            let state = self.state.borrow();
            (state.list, state.lines.is_empty())
        };
        // SAFETY: our own windows.
        let _ = unsafe { SetFocus(Some(if empty { self.hwnd } else { list })) };
        if !empty && focused_row(list).is_none() {
            select_row(list, 0);
        }
    }

    pub fn apply_theme(&self, ux: &UxDark, colors: Palette) {
        let list = {
            let mut state = self.state.borrow_mut();
            state.colors = colors;
            state.dark = colors.dark;
            state.list
        };
        ux.allow_for_window(list, colors.dark);
        let name = wide(if colors.dark {
            "DarkMode_Explorer"
        } else {
            "Explorer"
        });
        // SAFETY: our own control; a NUL-terminated name.
        unsafe {
            let _ = SetWindowTheme(list, PCWSTR(name.as_ptr()), PCWSTR::null());
            SendMessageW(list, WM_THEMECHANGED, None, None);
        }
        let (back, text) = list_colors(colors.dark);
        send(list, LVM_SETBKCOLOR, 0, colorref(back).0 as isize);
        send(list, LVM_SETTEXTBKCOLOR, 0, colorref(back).0 as isize);
        send(list, LVM_SETTEXTCOLOR, 0, colorref(text).0 as isize);
        self.repaint();
        // SAFETY: repaint our own child.
        let _ = unsafe { InvalidateRect(Some(list), None, true) };
    }

    pub fn set_dpi(&self, dpi: u32) {
        let (list, old_fonts, old_room, new_font, new_room) = {
            let mut state = self.state.borrow_mut();
            let old = (state.font, state.bold);
            let old_room = state.room;
            state.dpi = dpi;
            (state.font, state.bold) = fonts(dpi);
            state.room = room(dpi);
            (state.list, old, old_room, state.font, state.room)
        };
        send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, new_room.0);
        send(list, WM_SETFONT, new_font.0 as usize, 1);
        // SAFETY: ours, which the list no longer has.
        unsafe {
            let _ = ImageList_Destroy(Some(old_room));
            let _ = DeleteObject(old_fonts.0.into());
            let _ = DeleteObject(old_fonts.1.into());
        }
    }
}

impl Drop for GitPanel {
    fn drop(&mut self) {
        // SAFETY: our own window, if its parent has not taken it already.
        let _ = unsafe { DestroyWindow(self.hwnd) };
        let state = self.state.borrow();
        // SAFETY: ours, which no window uses any more.
        unsafe {
            let _ = ImageList_Destroy(Some(state.room));
            let _ = DeleteObject(state.font.into());
            let _ = DeleteObject(state.bold.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::handler::header_above;
    use super::*;
    use crate::ui::frame::palette;
    use windows::core::w;
    use y_plore::vcs::panel::Section;

    /// The real window, **never shown**, painted in every state: a panel that
    /// crashed as it was painted passed every test of what it says.
    #[test]
    fn the_panel_paints_every_state_off_screen() {
        use std::sync::Arc;
        use windows::Win32::UI::WindowsAndMessaging::{PRF_CLIENT, WM_PRINTCLIENT, WS_POPUP};
        use y_core::gdi::MemoryDc;
        use y_plore::vcs::status::RepoStatus;

        // SAFETY: a plain window of a system class, without `WS_VISIBLE`.
        let parent = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                None,
                WS_POPUP,
                0,
                0,
                600,
                400,
                None,
                None,
                None,
                None,
            )
        }
        .expect("a hidden window");
        let panel = GitPanel::new(parent, 96, palette(false)).expect("the panel");
        panel.place(0, 0, 300, 300);
        let root = || r"C:\r".to_string();
        let ready = |output: &[u8]| Seen::Ready {
            root: root(),
            status: Arc::new(RepoStatus::parse(output)),
        };
        let states = [
            (Seen::Outside, true),
            (Seen::Outside, false),
            (Seen::Untrusted { root: root() }, false),
            (Seen::Blocked { root: root() }, false),
            (Seen::Hidden { root: root() }, false),
            (Seen::Reading { root: root() }, false),
            (
                Seen::Failed {
                    root: root(),
                    message: String::new(),
                },
                false,
            ),
            (ready(b"# branch.head main\x00"), false),
            (ready(b"1 MM N... 1 1 1 a b both\x00? new\x00"), false),
        ];
        for (seen, looking) in states {
            panel.show(&seen, looking);
            send(panel.hwnd, WM_PAINT, 0, 0);
            let list = panel.state.borrow().list;
            // A memory DC of ours, for the list to paint in.
            let dc = MemoryDc::new(None).expect("a memory DC");
            send(
                list,
                WM_PRINTCLIENT,
                dc.handle().0 as usize,
                PRF_CLIENT as isize,
            );
        }
        // Staged, Changes and Untracked: a header and a file each.
        let texts: Vec<String> = {
            let state = panel.state.borrow();
            let model = state.model.as_ref().expect("the changes");
            state.lines.iter().map(|&line| model.text(line)).collect()
        };
        assert_eq!(
            texts,
            [
                "Staged (1)",
                "both",
                "Changes (1)",
                "both",
                "Untracked (1)",
                "new",
            ]
        );
        drop(panel);
        // SAFETY: ours.
        let _ = unsafe { DestroyWindow(parent) };
    }

    #[test]
    fn a_file_s_header_is_the_one_above_it() {
        let header = |section| Line::Header {
            section,
            count: 1,
            folded: false,
        };
        let file = |section| Line::File { section, index: 0 };
        let lines = [
            header(Section::Staged),
            file(Section::Staged),
            header(Section::Untracked),
            file(Section::Untracked),
        ];
        assert_eq!(header_above(&lines, 1), Some(0));
        assert_eq!(header_above(&lines, 3), Some(2));
        assert_eq!(header_above(&lines, 9), None);
    }
}
