//! Spike S3: how far the standard controls go in dark mode. See
//! `docs/spikes.md`.
//!
//! ```text
//! s3-dark [folder]
//! ```
//!
//! One window with every control a file explorer would use: an edit (the
//! address bar; Enter goes there), a combo box (the view: details, list,
//! small icons), push buttons, check boxes, a tree (the sidebar), the
//! virtual list of spike S1 on a real folder, a status bar, and a
//! right-click menu with a submenu and a check mark.
//!
//! The buttons switch live:
//!
//! * **Mode**: follow the system, force dark, force light;
//! * **List theme**: the visual-styles class name given to the list view
//!   (`Explorer`, `DarkMode_Explorer`, `ItemsView`, `DarkMode_ItemsView`,
//!   or "auto" = the usual pick for the mode);
//! * **Own row colours**: the list's rows drawn with our own selection colour
//!   through `NM_CUSTOMDRAW` (the fallback if a theme's dark list is wrong);
//! * **Header text fix**: the column headers' text colour set by us (their
//!   dark theme is known to keep black text).

#![windows_subsystem = "windows"]

use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    COLOR_WINDOW, COLOR_WINDOWTEXT, CreateSolidBrush, DeleteObject, FillRect, GetSysColor, HBRUSH,
    HDC, HFONT, RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow, SetBkColor,
    SetTextColor,
};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDIS_SELECTED, CDRF_DODEFAULT, CDRF_NEWFONT,
    CDRF_NOTIFYITEMDRAW, HTREEITEM, LV_VIEW_DETAILS, LV_VIEW_LIST, LV_VIEW_SMALLICON,
    LVM_GETHEADER, LVM_GETTOOLTIPS, LVM_SETBKCOLOR, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR,
    LVM_SETVIEW, NM_CUSTOMDRAW, NMCUSTOMDRAW, NMHDR, NMLVCUSTOMDRAW, NMTREEVIEWW, SB_SETTEXTW,
    SBARS_SIZEGRIP, STATUSCLASSNAMEW, SetWindowTheme, TVE_EXPAND, TVI_LAST, TVI_ROOT, TVIF_PARAM,
    TVIF_TEXT, TVINSERTSTRUCTW, TVM_EXPAND, TVM_INSERTITEMW, TVM_SETBKCOLOR, TVM_SETEXTENDEDSTYLE,
    TVM_SETTEXTCOLOR, TVN_SELCHANGEDW, TVS_EX_DOUBLEBUFFER, TVS_FULLROWSELECT, TVS_HASBUTTONS,
    TVS_SHOWSELALWAYS, WC_BUTTONW, WC_COMBOBOXW, WC_EDITW, WC_TREEVIEWW,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_PUSHBUTTON, CB_ADDSTRING,
    CB_GETCURSEL, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST, CW_USEDEFAULT, CreateWindowExW,
    ES_AUTOHSCROLL, GetClientRect, GetCursorPos, GetWindowRect, GetWindowTextW, HMENU, KillTimer,
    MoveWindow, PostMessageW, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetTimer,
    SetWindowPos, SetWindowTextW, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CHAR,
    WM_COMMAND, WM_CONTEXTMENU, WM_CREATE, WM_CTLCOLORBTN, WM_CTLCOLOREDIT, WM_CTLCOLORLISTBOX,
    WM_CTLCOLORSTATIC, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_NOTIFY, WM_SETFOCUS,
    WM_SETFONT, WM_SETTINGCHANGE, WM_SIZE, WM_THEMECHANGED, WM_TIMER, WS_CHILD, WS_CLIPCHILDREN,
    WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
};
use windows::core::{PCWSTR, PWSTR, Result};
use y_core::menu::PopupMenu;
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::browser::{Browser, WM_LISTED};
use y_plore::listing::Method;
use y_plore::ui::{message_font, scale, wide};

use y_plore::dark::{AppMode, UxDark};

const LIST_ID: i32 = 100;
const EDIT_ID: i32 = 200;
const COMBO_ID: i32 = 201;
const MODE_ID: i32 = 202;
const THEME_ID: i32 = 203;
const ROWS_ID: i32 = 204;
const HEADER_ID: i32 = 205;
const TREE_ID: i32 = 206;
const TIMER: usize = 1;
/// Posted by the address edit's subclass when Enter is pressed.
const WM_GO: u32 = WM_APP + 2;

/// The header text colour the list's subclass applies (COLORREF), or
/// `u32::MAX` to leave the header alone. A static because the subclass
/// procedure has no other easy way to reach the window's state.
static HEADER_TEXT: AtomicU32 = AtomicU32::new(u32::MAX);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    System,
    Dark,
    Light,
}

const LIST_THEMES: [Option<&str>; 5] = [
    None,
    Some("Explorer"),
    Some("DarkMode_Explorer"),
    Some("ItemsView"),
    Some("DarkMode_ItemsView"),
];

struct Colors {
    window: COLORREF,
    field: COLORREF,
    text: COLORREF,
    selection: COLORREF,
}

fn rgb(value: u32) -> COLORREF {
    COLORREF((value >> 16) & 0xFF | (value & 0xFF00) | (value & 0xFF) << 16)
}

fn colors(dark: bool) -> Colors {
    if dark {
        Colors {
            window: rgb(0x202020),
            field: rgb(0x2B2B2B),
            text: rgb(0xF0F0F0),
            selection: rgb(0x0F4A85),
        }
    } else {
        // SAFETY: plain system colour queries.
        unsafe {
            Colors {
                window: COLORREF(GetSysColor(COLOR_WINDOW)),
                field: COLORREF(GetSysColor(COLOR_WINDOW)),
                text: COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
                selection: rgb(0xCCE8FF),
            }
        }
    }
}

struct App {
    start: String,
    ux: UxDark,
    mode: Mode,
    dark: bool,
    list_theme: usize,
    own_rows: bool,
    header_fix: bool,
    browser: Option<Browser>,
    edit: HWND,
    combo: HWND,
    mode_button: HWND,
    theme_button: HWND,
    rows_check: HWND,
    header_check: HWND,
    tree: HWND,
    status: HWND,
    font: HFONT,
    window_brush: HBRUSH,
    field_brush: HBRUSH,
    tree_paths: Vec<String>,
    dpi: u32,
}

fn child(
    parent: HWND,
    class: PCWSTR,
    text: &str,
    style: WINDOW_STYLE,
    ex: WINDOW_EX_STYLE,
    id: i32,
) -> HWND {
    let text = wide(text);
    // SAFETY: plain child creation; the parent outlives it.
    unsafe {
        CreateWindowExW(
            ex,
            class,
            PCWSTR(text.as_ptr()),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(id as _)),
            None,
            None,
        )
    }
    .unwrap_or_default()
}

fn send(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own controls.
    unsafe { SendMessageW(hwnd, msg, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

fn set_text(hwnd: HWND, text: &str) {
    let text = wide(text);
    // SAFETY: a NUL-terminated string for our own control.
    let _ = unsafe { SetWindowTextW(hwnd, PCWSTR(text.as_ptr())) };
}

fn theme(hwnd: HWND, name: Option<&str>) {
    let name = name.map(wide);
    let pointer = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    // SAFETY: our own control; a NUL-terminated name or null for the default.
    let _ = unsafe { SetWindowTheme(hwnd, pointer, PCWSTR::null()) };
    send(hwnd, WM_THEMECHANGED, 0, 0);
}

/// The list's subclass: colours the header text (the header notifies its
/// parent, the list, not our window).
unsafe extern "system" fn list_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NOTIFY {
        // SAFETY: WM_NOTIFY carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        let color = HEADER_TEXT.load(Ordering::Relaxed);
        if header.code == NM_CUSTOMDRAW && color != u32::MAX {
            // SAFETY: NM_CUSTOMDRAW carries an NMCUSTOMDRAW.
            let draw = unsafe { &*(lparam.0 as *const NMCUSTOMDRAW) };
            if draw.dwDrawStage == CDDS_PREPAINT {
                return LRESULT(CDRF_NOTIFYITEMDRAW as isize);
            }
            if draw.dwDrawStage == CDDS_ITEMPREPAINT {
                // SAFETY: the DC the header paints with.
                unsafe { SetTextColor(draw.hdc, COLORREF(color)) };
                return LRESULT(CDRF_DODEFAULT as isize);
            }
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

/// The address edit's subclass: Enter posts WM_GO instead of beeping.
unsafe extern "system" fn edit_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    parent: usize,
) -> LRESULT {
    if msg == WM_CHAR && wparam.0 == '\r' as usize {
        // SAFETY: posting to our own top-level window.
        let _ = unsafe { PostMessageW(Some(HWND(parent as _)), WM_GO, WPARAM(0), LPARAM(0)) };
        return LRESULT(0);
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

impl App {
    fn checked(hwnd: HWND) -> bool {
        send(hwnd, BM_GETCHECK, 0, 0) == 1
    }

    fn apply_theme(&mut self, hwnd: HWND) {
        self.dark = match self.mode {
            Mode::System => y_core::theme::is_dark(),
            Mode::Dark => true,
            Mode::Light => false,
        };
        let dark = self.dark;
        self.ux.set_app_mode(match self.mode {
            Mode::System => AppMode::AllowDark,
            Mode::Dark => AppMode::ForceDark,
            Mode::Light => AppMode::ForceLight,
        });
        let flag = i32::from(dark);
        // SAFETY: an attribute of our own window, with its documented size.
        let _ = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &flag as *const _ as _,
                4,
            )
        };
        self.ux.allow_for_window(hwnd, dark);

        let c = colors(dark);
        // SAFETY: brushes we own; the old ones are no longer selected anywhere.
        unsafe {
            if !self.window_brush.is_invalid() {
                let _ = DeleteObject(self.window_brush.into());
                let _ = DeleteObject(self.field_brush.into());
            }
            self.window_brush = CreateSolidBrush(c.window);
            self.field_brush = CreateSolidBrush(c.field);
        }

        let explorer = if dark {
            Some("DarkMode_Explorer")
        } else {
            Some("Explorer")
        };
        let cfd = if dark { Some("DarkMode_CFD") } else { None };
        for control in [
            self.mode_button,
            self.theme_button,
            self.rows_check,
            self.header_check,
            self.status,
        ] {
            self.ux.allow_for_window(control, dark);
            theme(control, explorer);
        }
        for control in [self.edit, self.combo] {
            self.ux.allow_for_window(control, dark);
            theme(control, cfd);
        }
        self.ux.allow_for_window(self.tree, dark);
        theme(self.tree, explorer);
        let (tree_bg, tree_text) = if dark {
            (c.window.0 as isize, c.text.0 as isize)
        } else {
            (-1, -1)
        };
        send(self.tree, TVM_SETBKCOLOR, 0, tree_bg);
        send(self.tree, TVM_SETTEXTCOLOR, 0, tree_text);

        if let Some(browser) = &self.browser {
            let list = browser.list.hwnd;
            self.ux.allow_for_window(list, dark);
            let name = LIST_THEMES[self.list_theme].unwrap_or(if dark {
                "DarkMode_Explorer"
            } else {
                "Explorer"
            });
            theme(list, Some(name));
            let header = HWND(send(list, LVM_GETHEADER, 0, 0) as _);
            self.ux.allow_for_window(header, dark);
            theme(
                header,
                Some(if dark {
                    "DarkMode_ItemsView"
                } else {
                    "ItemsView"
                }),
            );
            let tooltips = HWND(send(list, LVM_GETTOOLTIPS, 0, 0) as _);
            if !tooltips.is_invalid() {
                self.ux.allow_for_window(tooltips, dark);
                theme(tooltips, explorer);
            }
            send(list, LVM_SETBKCOLOR, 0, c.window.0 as isize);
            send(list, LVM_SETTEXTBKCOLOR, 0, c.window.0 as isize);
            send(list, LVM_SETTEXTCOLOR, 0, c.text.0 as isize);
        }
        HEADER_TEXT.store(
            if self.header_fix { c.text.0 } else { u32::MAX },
            Ordering::Relaxed,
        );

        set_text(
            self.mode_button,
            match self.mode {
                Mode::System => "Mode: system",
                Mode::Dark => "Mode: dark",
                Mode::Light => "Mode: light",
            },
        );
        set_text(
            self.theme_button,
            &format!(
                "List theme: {}",
                LIST_THEMES[self.list_theme].unwrap_or("auto")
            ),
        );
        // SAFETY: repaint our window and every child, frames included.
        let _ = unsafe {
            RedrawWindow(
                Some(hwnd),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN,
            )
        };
        self.set_status();
    }

    fn set_status(&self) {
        let Some(browser) = &self.browser else { return };
        let text = format!(
            "{} · uxtheme dark ordinals: {} · own rows {} · header fix {} · {}",
            if self.dark { "dark" } else { "light" },
            if self.ux.available() {
                "found"
            } else {
                "MISSING"
            },
            if self.own_rows { "on" } else { "off" },
            if self.header_fix { "on" } else { "off" },
            browser.status()
        );
        let text = wide(&text);
        send(self.status, SB_SETTEXTW, 0, text.as_ptr() as isize);
    }

    fn layout(&self, hwnd: HWND) {
        let Some(browser) = &self.browser else { return };
        let s = |v: i32| scale(v, self.dpi);
        let mut client = RECT::default();
        let mut bar = RECT::default();
        // SAFETY: our own windows.
        unsafe {
            let _ = GetClientRect(hwnd, &mut client);
            send(self.status, WM_SIZE, 0, 0);
            let _ = GetWindowRect(self.status, &mut bar);
            let w = client.right;
            let row = s(28);
            let gap = s(6);
            let combo_w = s(130);
            let _ = MoveWindow(self.edit, gap, gap, w - combo_w - 3 * gap, row, true);
            let _ = MoveWindow(self.combo, w - combo_w - gap, gap, combo_w, s(200), true);
            let y = gap * 2 + row;
            let mut x = gap;
            for (control, width) in [
                (self.mode_button, 130),
                (self.theme_button, 220),
                (self.rows_check, 140),
                (self.header_check, 140),
            ] {
                let _ = MoveWindow(control, x, y, s(width), row, true);
                x += s(width) + gap;
            }
            let top = y + row + gap;
            let bottom = client.bottom - (bar.bottom - bar.top);
            let tree_w = s(200);
            let _ = MoveWindow(self.tree, 0, top, tree_w, bottom - top, true);
            let _ = MoveWindow(
                browser.list.hwnd,
                tree_w,
                top,
                w - tree_w,
                bottom - top,
                true,
            );
        }
    }

    fn set_fonts(&mut self) {
        let old = self.font;
        self.font = message_font(self.dpi);
        for control in [
            self.edit,
            self.combo,
            self.mode_button,
            self.theme_button,
            self.rows_check,
            self.header_check,
            self.tree,
            self.status,
        ] {
            send(control, WM_SETFONT, self.font.0 as usize, 1);
        }
        if let Some(browser) = &self.browser {
            browser.list.set_font(self.font);
            browser.list.set_dpi(self.dpi);
        }
        if !old.is_invalid() {
            // SAFETY: no longer selected in any control.
            let _ = unsafe { DeleteObject(old.into()) };
        }
    }

    fn fill_tree(&mut self) {
        let profile = std::env::var("USERPROFILE").unwrap_or_default();
        let insert = |tree: HWND, parent: HTREEITEM, text: &str, param: isize| -> HTREEITEM {
            let mut text = wide(text);
            let mut item = TVINSERTSTRUCTW {
                hParent: parent,
                hInsertAfter: TVI_LAST,
                ..Default::default()
            };
            item.Anonymous.item.mask = TVIF_TEXT | TVIF_PARAM;
            item.Anonymous.item.pszText = PWSTR(text.as_mut_ptr());
            item.Anonymous.item.lParam = LPARAM(param);
            HTREEITEM(send(tree, TVM_INSERTITEMW, 0, &item as *const _ as isize) as _)
        };
        let favourites = insert(self.tree, TVI_ROOT, "Favourites", -1);
        for name in ["Desktop", "Documents", "Downloads", "Pictures"] {
            self.tree_paths.push(format!("{profile}\\{name}"));
            insert(
                self.tree,
                favourites,
                name,
                self.tree_paths.len() as isize - 1,
            );
        }
        let drives = insert(self.tree, TVI_ROOT, "Drives", -1);
        // SAFETY: a bit mask, no disk access.
        let mask = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
        for letter in 0..26u8 {
            if mask & (1 << letter) != 0 {
                let path = format!("{}:\\", (b'A' + letter) as char);
                self.tree_paths.push(path.clone());
                insert(self.tree, drives, &path, self.tree_paths.len() as isize - 1);
            }
        }
        send(self.tree, TVM_EXPAND, TVE_EXPAND.0 as usize, favourites.0);
        send(self.tree, TVM_EXPAND, TVE_EXPAND.0 as usize, drives.0);
    }

    fn navigate(&mut self, path: &str) {
        if let Some(browser) = &mut self.browser {
            browser.navigate(path);
            set_text(self.edit, &browser.dir);
        }
    }

    fn context_menu(&self, hwnd: HWND, lparam: LPARAM) {
        let mut position = POINT {
            x: (lparam.0 & 0xFFFF) as i16 as i32,
            y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
        };
        if lparam.0 == -1 {
            // SAFETY: plain cursor query (keyboard-invoked menu).
            let _ = unsafe { GetCursorPos(&mut position) };
        }
        let Ok(mut menu) = PopupMenu::new() else {
            return;
        };
        let _ = menu.add_item(1, "Open");
        let _ = menu.add_item(2, "Open in new tab");
        let _ = menu.add_separator();
        let _ = menu.add_item(3, "Copy path");
        if let Ok(view) = PopupMenu::new() {
            let _ = view.add_check_item(10, "Details", true);
            let _ = view.add_check_item(11, "List", false);
            let _ = menu.add_submenu("View", view);
        }
        let _ = menu.add_disabled_item("Disabled item");
        let _ = menu.add_separator();
        let _ = menu.add_item(4, "Properties");
        let _ = menu.track(hwnd, position);
    }

    fn on_list_custom_draw(&self, lparam: LPARAM) -> Option<LRESULT> {
        if !self.own_rows {
            return None;
        }
        // SAFETY: the list's NM_CUSTOMDRAW carries an NMLVCUSTOMDRAW.
        let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
        if draw.nmcd.dwDrawStage == CDDS_PREPAINT {
            return Some(LRESULT(CDRF_NOTIFYITEMDRAW as isize));
        }
        if draw.nmcd.dwDrawStage == CDDS_ITEMPREPAINT {
            let c = colors(self.dark);
            draw.clrText = c.text;
            if draw.nmcd.uItemState.0 & CDIS_SELECTED.0 != 0 {
                // Clearing the flag stops the theme painting its own
                // selection; ours is the background colour.
                draw.nmcd.uItemState.0 &= !CDIS_SELECTED.0;
                draw.clrTextBk = c.selection;
            } else {
                draw.clrTextBk = c.window;
            }
            return Some(LRESULT(CDRF_NEWFONT as isize));
        }
        None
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
        match msg {
            WM_CREATE => {
                // SAFETY: our own window.
                self.dpi = unsafe { GetDpiForWindow(hwnd) };
                let none = WINDOW_EX_STYLE(0);
                self.edit = child(
                    hwnd,
                    WC_EDITW,
                    "",
                    WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                    WS_EX_CLIENTEDGE,
                    EDIT_ID,
                );
                self.combo = child(
                    hwnd,
                    WC_COMBOBOXW,
                    "",
                    WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
                    none,
                    COMBO_ID,
                );
                for view in ["Details", "List", "Small icons"] {
                    let view = wide(view);
                    send(self.combo, CB_ADDSTRING, 0, view.as_ptr() as isize);
                }
                send(self.combo, CB_SETCURSEL, 0, 0);
                self.mode_button = child(
                    hwnd,
                    WC_BUTTONW,
                    "Mode",
                    WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                    none,
                    MODE_ID,
                );
                self.theme_button = child(
                    hwnd,
                    WC_BUTTONW,
                    "List theme",
                    WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                    none,
                    THEME_ID,
                );
                self.rows_check = child(
                    hwnd,
                    WC_BUTTONW,
                    "Own row colours",
                    WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
                    none,
                    ROWS_ID,
                );
                self.header_check = child(
                    hwnd,
                    WC_BUTTONW,
                    "Header text fix",
                    WS_TABSTOP | WINDOW_STYLE(BS_AUTOCHECKBOX as u32),
                    none,
                    HEADER_ID,
                );
                // On from the start: without it the header text stays black on
                // a dark header (found in the first run). Still switchable, to
                // compare.
                send(self.header_check, BM_SETCHECK, 1, 0);
                self.tree = child(
                    hwnd,
                    WC_TREEVIEWW,
                    "",
                    WS_TABSTOP
                        | WINDOW_STYLE(TVS_HASBUTTONS | TVS_SHOWSELALWAYS | TVS_FULLROWSELECT),
                    none,
                    TREE_ID,
                );
                send(
                    self.tree,
                    TVM_SETEXTENDEDSTYLE,
                    TVS_EX_DOUBLEBUFFER as usize,
                    TVS_EX_DOUBLEBUFFER as isize,
                );
                self.status = child(
                    hwnd,
                    STATUSCLASSNAMEW,
                    "",
                    WINDOW_STYLE(SBARS_SIZEGRIP),
                    none,
                    0,
                );
                self.browser =
                    Browser::new(hwnd, LIST_ID, self.dpi, false, Method::HandleInfo).ok();
                if let Some(browser) = &self.browser {
                    // SAFETY: subclassing our own children; they live as long as the window.
                    unsafe {
                        let _ = SetWindowSubclass(browser.list.hwnd, Some(list_subclass), 1, 0);
                        let _ =
                            SetWindowSubclass(self.edit, Some(edit_subclass), 2, hwnd.0 as usize);
                    }
                }
                self.fill_tree();
                self.set_fonts();
                self.apply_theme(hwnd);
                let start = self.start.clone();
                self.navigate(&start);
                // SAFETY: our own window.
                unsafe { SetTimer(Some(hwnd), TIMER, 1000, None) };
                Some(LRESULT(0))
            }
            WM_SIZE => {
                self.layout(hwnd);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                if let Some(browser) = &self.browser {
                    // SAFETY: our own child.
                    let _ = unsafe { SetFocus(Some(browser.list.hwnd)) };
                }
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => {
                let mut rect = RECT::default();
                // SAFETY: the DC Windows gives us to erase with.
                unsafe {
                    let _ = GetClientRect(hwnd, &mut rect);
                    FillRect(HDC(wparam.0 as _), &rect, self.window_brush);
                }
                Some(LRESULT(1))
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX | WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                if !self.dark {
                    return None;
                }
                let c = colors(true);
                let hdc = HDC(wparam.0 as _);
                let field = msg == WM_CTLCOLOREDIT || msg == WM_CTLCOLORLISTBOX;
                // SAFETY: the DC the control paints with.
                unsafe {
                    SetTextColor(hdc, c.text);
                    SetBkColor(hdc, if field { c.field } else { c.window });
                }
                Some(LRESULT(
                    (if field {
                        self.field_brush
                    } else {
                        self.window_brush
                    })
                    .0 as isize,
                ))
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xFFFF) as i32;
                let code = (wparam.0 >> 16) as u32;
                match (id, code) {
                    (MODE_ID, BN_CLICKED) => {
                        self.mode = match self.mode {
                            Mode::System => Mode::Dark,
                            Mode::Dark => Mode::Light,
                            Mode::Light => Mode::System,
                        };
                        self.apply_theme(hwnd);
                    }
                    (THEME_ID, BN_CLICKED) => {
                        self.list_theme = (self.list_theme + 1) % LIST_THEMES.len();
                        self.apply_theme(hwnd);
                    }
                    (ROWS_ID, BN_CLICKED) => {
                        self.own_rows = Self::checked(self.rows_check);
                        self.apply_theme(hwnd);
                    }
                    (HEADER_ID, BN_CLICKED) => {
                        self.header_fix = Self::checked(self.header_check);
                        self.apply_theme(hwnd);
                    }
                    (COMBO_ID, CBN_SELCHANGE) => {
                        let view = match send(self.combo, CB_GETCURSEL, 0, 0) {
                            1 => LV_VIEW_LIST,
                            2 => LV_VIEW_SMALLICON,
                            _ => LV_VIEW_DETAILS,
                        };
                        if let Some(browser) = &self.browser {
                            send(browser.list.hwnd, LVM_SETVIEW, view as usize, 0);
                        }
                    }
                    _ => return None,
                }
                Some(LRESULT(0))
            }
            WM_GO => {
                let mut buffer = [0u16; 1024];
                // SAFETY: our own edit, a buffer of the given size.
                let len = unsafe { GetWindowTextW(self.edit, &mut buffer) };
                let path = String::from_utf16_lossy(&buffer[..len.max(0) as usize]);
                self.navigate(path.trim());
                Some(LRESULT(0))
            }
            WM_NOTIFY => {
                // SAFETY: WM_NOTIFY carries an NMHDR.
                let header = unsafe { &*(lparam.0 as *const NMHDR) };
                if header.hwndFrom == self.tree && header.code == TVN_SELCHANGEDW {
                    // SAFETY: the structure that goes with this code.
                    let item = unsafe { &*(lparam.0 as *const NMTREEVIEWW) };
                    if let Some(path) = self.tree_paths.get(item.itemNew.lParam.0 as usize).cloned()
                    {
                        self.navigate(&path);
                    }
                    return Some(LRESULT(0));
                }
                let list = self.browser.as_ref()?.list.hwnd;
                if header.hwndFrom == list && header.code == NM_CUSTOMDRAW {
                    return self.on_list_custom_draw(lparam);
                }
                let result = self.browser.as_mut()?.on_notify(lparam);
                if result.is_some() {
                    if let Some(browser) = &self.browser {
                        set_text(self.edit, &browser.dir);
                    }
                    self.set_status();
                }
                result
            }
            WM_CONTEXTMENU => {
                self.context_menu(hwnd, lparam);
                Some(LRESULT(0))
            }
            WM_LISTED => {
                if let Some(browser) = &mut self.browser {
                    browser.on_listed(wparam, lparam);
                }
                self.set_status();
                Some(LRESULT(0))
            }
            WM_SETTINGCHANGE => {
                if self.mode == Mode::System {
                    self.apply_theme(hwnd);
                }
                None
            }
            WM_TIMER => {
                self.set_status();
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                self.dpi = (wparam.0 & 0xFFFF) as u32;
                // SAFETY: the suggested rectangle Windows sends with this message.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
                self.set_fonts();
                // SAFETY: our own window.
                let _ = unsafe {
                    SetWindowPos(
                        hwnd,
                        None,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                };
                Some(LRESULT(0))
            }
            WM_DESTROY => {
                // SAFETY: our own window and timer.
                let _ = unsafe { KillTimer(Some(hwnd), TIMER) };
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

fn main() -> Result<()> {
    let start = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("USERPROFILE").ok())
        .unwrap_or_else(|| "C:\\".into());
    let start = std::path::absolute(&start).map_or(start, |p| p.display().to_string());
    let ux = UxDark::load();
    // Before any window exists, as the samples do: menus and the first
    // paint then already know the mode.
    ux.set_app_mode(AppMode::AllowDark);
    let app = App {
        start,
        ux,
        mode: Mode::System,
        dark: false,
        list_theme: 0,
        own_rows: false,
        header_fix: true,
        browser: None,
        edit: HWND::default(),
        combo: HWND::default(),
        mode_button: HWND::default(),
        theme_button: HWND::default(),
        rows_check: HWND::default(),
        header_check: HWND::default(),
        tree: HWND::default(),
        status: HWND::default(),
        font: HFONT::default(),
        window_brush: HBRUSH::default(),
        field_brush: HBRUSH::default(),
        tree_paths: Vec::new(),
        dpi: 96,
    };
    let spec = WindowSpec::new("YpoLite.YPlore.S3", "s3-dark")
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
        .with_bounds(
            (CW_USEDEFAULT, CW_USEDEFAULT),
            (CW_USEDEFAULT, CW_USEDEFAULT),
        );
    let hwnd = window::create(&spec, Box::new(app))?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    window::run_message_loop()
}
