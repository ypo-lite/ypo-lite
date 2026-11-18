//! Spike S8: getting to a folder fast. A breadcrumb, a go-to box with
//! terminal-like completion, and a folder tree that is either docked or a
//! flyout, around the S1 list. See "Getting to a folder fast" in
//! `docs/design/file-explorer.md` and `docs/spikes.md`.
//!
//! ```text
//! s8-nav [folder]
//! ```
//!
//! Go-to box (click the empty part of the bar, Ctrl+L, Alt+D or F4; or a
//! chevron, for that folder): type to filter the subfolders listed under it;
//! Tab completes as in a terminal (the only folder that starts with the text,
//! and goes into it; or what several share; when there is nothing more to
//! complete it selects the first match, then the next ones); ↓ / ↑ select the
//! next / previous suggestion, Shift+Tab goes back through them; `\` or `/`
//! confirm the selected one and go on in it (without a selection they are
//! typed); Space is always a space; Backspace on an empty fragment goes up;
//! Enter goes; Esc drops the selection, then closes the box. A click on a
//! suggestion confirms it.
//!
//! Elsewhere: Alt+← / Alt+→ / Alt+↑ back, forward, up; Ctrl+Shift+E docks or
//! hides the tree; Ctrl+E opens it as a flyout (Enter or a click goes, Esc
//! closes). In the list, the S1 keys (Backspace up, F5…).

#![windows_subsystem = "windows"]

#[allow(dead_code)]
#[path = "../s2-tabs/gdi.rs"]
mod gdi;
#[allow(dead_code)]
#[path = "../s2-tabs/painter.rs"]
mod painter;
mod popup;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CLEARTYPE_QUALITY, ClientToScreen, CreateCompatibleDC, CreateFontW, DeleteDC,
    EndPaint, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, GetTextExtentPoint32W, HDC,
    HFONT, InvalidateRect, PAINTSTRUCT, SelectObject,
};
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDRF_DODEFAULT, CDRF_NOTIFYITEMDRAW, EM_SETSEL, HTREEITEM,
    NM_CUSTOMDRAW, NM_KILLFOCUS, NM_RETURN, NMHDR, NMTREEVIEWW, NMTVCUSTOMDRAW, NMTVKEYDOWN,
    SB_SETTEXTW, SBARS_SIZEGRIP, STATUSCLASSNAMEW, SetWindowTheme, TVC_BYMOUSE, TVC_UNKNOWN,
    TVE_COLLAPSE, TVE_COLLAPSERESET, TVE_EXPAND, TVGN_CARET, TVGN_CHILD, TVGN_NEXT, TVGN_PARENT,
    TVI_FIRST, TVI_LAST, TVI_ROOT, TVIF_CHILDREN, TVIF_IMAGE, TVIF_PARAM, TVIF_SELECTEDIMAGE,
    TVIF_TEXT, TVINSERTSTRUCTW, TVINSERTSTRUCTW_0, TVITEMEXW_CHILDREN, TVITEMW, TVM_DELETEITEM,
    TVM_ENSUREVISIBLE, TVM_EXPAND, TVM_GETCOUNT, TVM_GETITEMW, TVM_GETNEXTITEM, TVM_INSERTITEMW,
    TVM_SELECTITEM, TVM_SETEXTENDEDSTYLE, TVM_SETIMAGELIST, TVM_SETITEMW, TVN_DELETEITEMW,
    TVN_ITEMEXPANDINGW, TVN_KEYDOWN, TVN_SELCHANGEDW, TVS_EX_DOUBLEBUFFER, TVS_FULLROWSELECT,
    TVS_HASBUTTONS, TVS_LINESATROOT, TVS_SHOWSELALWAYS, TVSIL_NORMAL, WC_TREEVIEWW, WM_MOUSELEAVE,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_BACK, VK_CONTROL,
    VK_DOWN, VK_ESCAPE, VK_F4, VK_LEFT, VK_MENU, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_SHIFT,
    VK_TAB, VK_UP,
};
use windows::Win32::UI::Shell::{
    DefSubclassProc, SHGSI_SMALLICON, SHGSI_SYSICONINDEX, SHGetStockIconInfo, SHSTOCKICONID,
    SHSTOCKICONINFO, SIID_DRIVECD, SIID_DRIVEFIXED, SIID_DRIVENET, SIID_DRIVEREMOVE, SIID_FOLDER,
    SIID_FOLDEROPEN, SIID_USERS, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, DispatchMessageW, EN_CHANGE, EN_KILLFOCUS, ES_AUTOHSCROLL,
    GA_ROOT, GWL_STYLE, GetAncestor, GetClientRect, GetMessageW, GetWindowLongPtrW, GetWindowRect,
    GetWindowTextLengthW, GetWindowTextW, HMENU, HWND_TOP, KillTimer, MSG, PostMessageW, SW_HIDE,
    SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SendMessageW, SetTimer,
    SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_APP, WM_CHAR, WM_COMMAND, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NOTIFY, WM_PAINT, WM_SETFONT,
    WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WS_BORDER, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{PCWSTR, Result};
use y_core::menu::PopupMenu;
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::browser::{Browser, WM_LISTED};
use y_plore::complete::{self, Folder, Split};
use y_plore::icons::system_image_list_small;
use y_plore::listing::{Method, natural_cmp};
use y_plore::metrics::memory;
use y_plore::ui::{message_font, wide};

use painter::{Align, Font, Painter, Rect, Rgba};
use popup::{Popup, Row, VISIBLE, WM_NAV_PICK};

const LIST_ID: i32 = 100;
const EDIT_ID: i32 = 200;
const TREE_ID: i32 = 300;
const STATUS_TIMER: usize = 1;
/// After a keyboard move in the docked tree, the list follows after a pause.
const TREE_TIMER: usize = 2;

/// A key the go-to box hands to the window: `wParam` = the key, `lParam` 0
/// for WM_KEYDOWN, 1 for WM_CHAR. Returns 1 when handled (the box then
/// ignores it).
const WM_NAV_KEY: u32 = WM_APP + 10;
/// The box's text changed (posted, read later).
const WM_NAV_CHANGED: u32 = WM_APP + 11;
/// A window-wide shortcut, from the message loop: `wParam` = [`Shortcut`].
const WM_NAV_SHORTCUT: u32 = WM_APP + 13;
/// Lists the folder of a ghost tree item (`lParam`), after the notification
/// that selected it: the ghost is deleted on the way.
const WM_TREE_SHOW_ALL: u32 = WM_APP + 14;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
enum Shortcut {
    GoBox = 1,
    Back,
    Forward,
    Up,
    TreeDock,
    TreeFlyout,
}

impl Shortcut {
    fn from(value: usize) -> Option<Shortcut> {
        [
            Shortcut::GoBox,
            Shortcut::Back,
            Shortcut::Forward,
            Shortcut::Up,
            Shortcut::TreeDock,
            Shortcut::TreeFlyout,
        ]
        .into_iter()
        .find(|s| *s as usize == value)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TreeMode {
    Hidden,
    Docked,
    Flyout,
}

/// What is under the pointer in the bar.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Hit {
    None,
    Back,
    Forward,
    Up,
    Tree,
    Overflow,
    Segment(usize),
    Chevron(usize),
    Empty,
}

/// A breadcrumb segment: its label and the folder it stands for.
struct Segment {
    label: String,
    path: String,
}

fn segments(dir: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let (root, rest) = if let Some(unc) = dir.strip_prefix("\\\\") {
        // \\server\share is one segment.
        let mut parts = unc.splitn(3, '\\');
        let server = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        (format!("\\\\{server}\\{share}"), parts.next().unwrap_or(""))
    } else {
        let cut = dir.find('\\').unwrap_or(dir.len());
        (dir[..cut].to_string(), dir.get(cut + 1..).unwrap_or(""))
    };
    let mut path = format!("{root}\\");
    out.push(Segment {
        label: root,
        path: path.clone(),
    });
    for part in rest.split('\\').filter(|p| !p.is_empty()) {
        path.push_str(part);
        out.push(Segment {
            label: part.to_string(),
            path: path.clone(),
        });
        path.push('\\');
    }
    out
}

/// The go-to box's state while it is open.
struct Go {
    split: Split,
    folders: Vec<Folder>,
    /// Indices into `folders`, best first.
    matches: Vec<usize>,
    /// Index into `matches`.
    selected: Option<usize>,
    /// The text we last put in the box: a change notification for it is
    /// ours, not typing.
    shown: String,
    listed: Duration,
    error: Option<String>,
    /// Folders listed during this box session.
    cache: HashMap<String, (Vec<Folder>, Duration, Option<String>)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NodeState {
    /// Never listed: expanding it lists it.
    Unloaded,
    /// Only the folder on the way to the current one is shown, plus a
    /// ghost entry ("… show all folders") that lists the rest on demand.
    Partial,
    /// All its subfolders are in the tree.
    Loaded,
}

struct TreeNode {
    path: String,
    state: NodeState,
    /// The "… show all folders" entry of a partly shown folder; `path` is
    /// that folder's.
    ghost: bool,
}

/// Stock icons, as indices in the system image list. No disk access: the
/// same icon for every folder (not the `desktop.ini` custom ones).
#[derive(Default)]
struct Icons {
    folder: i32,
    folder_open: i32,
    home: i32,
    fixed: i32,
    network: i32,
    removable: i32,
    cd: i32,
}

impl Icons {
    fn load() -> Icons {
        let index = |id: SHSTOCKICONID| {
            let mut info = SHSTOCKICONINFO {
                cbSize: size_of::<SHSTOCKICONINFO>() as u32,
                ..Default::default()
            };
            // SAFETY: a structure for the shell to fill.
            match unsafe { SHGetStockIconInfo(id, SHGSI_SYSICONINDEX | SHGSI_SMALLICON, &mut info) }
            {
                Ok(()) => info.iSysImageIndex,
                Err(_) => 0,
            }
        };
        Icons {
            folder: index(SIID_FOLDER),
            folder_open: index(SIID_FOLDEROPEN),
            home: index(SIID_USERS),
            fixed: index(SIID_DRIVEFIXED),
            network: index(SIID_DRIVENET),
            removable: index(SIID_DRIVEREMOVE),
            cd: index(SIID_DRIVECD),
        }
    }
}

struct App {
    dpi: u32,
    browser: Option<Browser>,
    edit: HWND,
    tree: HWND,
    status: HWND,
    popup: Option<Popup>,
    painter: gdi::Gdi,
    measure_dc: HDC,
    measure_font: HFONT,
    font: HFONT,
    /// The folder shown (as the list has it).
    current: String,
    back: Vec<String>,
    forward: Vec<String>,
    hover: Hit,
    tracking: bool,
    go: Option<Go>,
    tree_mode: TreeMode,
    nodes: Vec<TreeNode>,
    /// Slots of `nodes` whose item was deleted, reused first.
    free_nodes: Vec<usize>,
    /// The items the last automatic reveal went through, root first.
    revealed: Vec<(HTREEITEM, usize)>,
    /// The tree's last listing: folder, time, subfolders (status bar).
    tree_listed: Option<(String, Duration, usize)>,
    icons: Icons,
    start: String,
}

fn key_down(key: u16) -> bool {
    // SAFETY: a plain key state query.
    unsafe { GetKeyState(key as i32) < 0 }
}

impl App {
    fn s(&self, value: f32) -> f32 {
        value * self.dpi as f32 / 96.0
    }

    fn bar_h(&self) -> f32 {
        self.s(40.0)
    }

    fn client(hwnd: HWND) -> (i32, i32) {
        let mut rect = RECT::default();
        // SAFETY: our own window.
        let _ = unsafe { GetClientRect(hwnd, &mut rect) };
        (rect.right, rect.bottom)
    }

    fn invalidate(hwnd: HWND) {
        // SAFETY: our own window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }

    // --- Measuring and laying out the bar --------------------------------

    fn text_width(&mut self, text: &str) -> f32 {
        let size = self.s(12.0).round() as i32;
        if self.measure_dc.is_invalid() {
            let face = wide("Segoe UI");
            // SAFETY: a memory DC and a font kept for the window's life.
            unsafe {
                self.measure_dc = CreateCompatibleDC(None);
                self.measure_font = CreateFontW(
                    -size,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    FONT_CHARSET(1),
                    FONT_OUTPUT_PRECISION(0),
                    FONT_CLIP_PRECISION(0),
                    CLEARTYPE_QUALITY,
                    0,
                    PCWSTR(face.as_ptr()),
                );
                SelectObject(self.measure_dc, self.measure_font.into());
            }
        }
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut extent = SIZE::default();
        // SAFETY: our memory DC with its font selected.
        let _ = unsafe { GetTextExtentPoint32W(self.measure_dc, &text, &mut extent) };
        extent.cx as f32
    }

    /// The address box: everything right of the buttons.
    fn crumb_box(&self, width: f32) -> Rect {
        let x = self.s(6.0) + 4.0 * self.s(34.0) + self.s(6.0);
        Rect::new(
            x,
            self.s(5.0),
            (width - x - self.s(8.0)).max(0.0),
            self.bar_h() - self.s(10.0),
        )
    }

    fn buttons(&self) -> [(Hit, Rect); 4] {
        let size = self.s(32.0);
        let y = (self.bar_h() - size) / 2.0;
        let at = |i: f32| Rect::new(self.s(6.0) + i * self.s(34.0), y, size, size);
        [
            (Hit::Back, at(0.0)),
            (Hit::Forward, at(1.0)),
            (Hit::Up, at(2.0)),
            (Hit::Tree, at(3.0)),
        ]
    }

    /// The breadcrumb's parts, left to right; leading segments that do not
    /// fit fold into the overflow button.
    fn crumbs(&mut self, width: f32) -> Vec<(Hit, Rect)> {
        let segments = segments(&self.current);
        let boxed = self.crumb_box(width);
        let pad = self.s(7.0);
        let chevron = self.s(18.0);
        let widths: Vec<f32> = segments
            .iter()
            .map(|s| self.text_width(&s.label) + 2.0 * pad)
            .collect();
        // Room for the parts, keeping an empty end to click on.
        let room = boxed.w - self.s(12.0) - self.s(48.0);
        let mut first = 0;
        let total = |from: usize| widths[from..].iter().map(|w| w + chevron).sum::<f32>();
        if total(0) > room {
            first = 1;
            while first + 1 < segments.len() && total(first) + self.s(26.0) > room {
                first += 1;
            }
        }
        let mut parts = Vec::new();
        let mut x = boxed.x + self.s(4.0);
        let (y, h) = (boxed.y + self.s(3.0), boxed.h - self.s(6.0));
        if first > 0 {
            parts.push((Hit::Overflow, Rect::new(x, y, self.s(24.0), h)));
            x += self.s(26.0);
        }
        for (index, w) in widths.iter().enumerate().skip(first) {
            parts.push((Hit::Segment(index), Rect::new(x, y, *w, h)));
            x += w;
            parts.push((Hit::Chevron(index), Rect::new(x, y, chevron, h)));
            x += chevron;
        }
        parts
    }

    fn hit(&mut self, hwnd: HWND, x: f32, y: f32) -> Hit {
        if y >= self.bar_h() {
            return Hit::None;
        }
        if let Some((hit, _)) = self.buttons().into_iter().find(|(_, r)| r.contains(x, y)) {
            return hit;
        }
        let (width, _) = Self::client(hwnd);
        if self.go.is_some() {
            return Hit::None;
        }
        if let Some((hit, _)) = self
            .crumbs(width as f32)
            .into_iter()
            .find(|(_, r)| r.contains(x, y))
        {
            return hit;
        }
        if self.crumb_box(width as f32).contains(x, y) {
            return Hit::Empty;
        }
        Hit::None
    }

    fn paint(&mut self, hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let (width, _) = Self::client(hwnd);
        let bar_h = self.bar_h();
        let crumbs = self.crumbs(width as f32);
        let boxed = self.crumb_box(width as f32);
        let buttons = self.buttons();
        let labels: Vec<String> = segments(&self.current)
            .into_iter()
            .map(|s| s.label)
            .collect();
        let bar = Rgba::rgb(0xF3F3F3);
        let field = Rgba::rgb(0xFFFFFF);
        let border = Rgba::rgb(0xD5D5D5);
        let text = Rgba::rgb(0x1A1A1A);
        let disabled = Rgba(0, 0, 0, 90);
        let hover = Rgba(0, 0, 0, 16);
        let (s4, s5) = (self.s(4.0), self.s(5.0));
        let ui = self.s(12.0);
        let icon = self.s(11.0);
        let chevron_size = self.s(8.0);
        let enabled = |hit: Hit| match hit {
            Hit::Back => !self.back.is_empty(),
            Hit::Forward => !self.forward.is_empty(),
            Hit::Up => {
                complete::parent(&format!("{}\\", self.current.trim_end_matches('\\'))).is_some()
            }
            _ => true,
        };
        let states: Vec<bool> = buttons.iter().map(|(hit, _)| enabled(*hit)).collect();
        let tree_on = self.tree_mode == TreeMode::Docked;
        let hovered = self.hover;
        let editing = self.go.is_some();

        let p = &mut self.painter;
        p.begin(hwnd, width, bar_h as i32, bar);
        p.clear(bar);
        for ((hit, rect), on) in buttons.iter().zip(&states) {
            if *hit == hovered && *on {
                p.fill(*rect, s4, hover);
            }
            if *hit == Hit::Tree && tree_on {
                p.fill(*rect, s4, Rgba(0, 0, 0, 24));
            }
            let glyph = match hit {
                Hit::Back => "\u{E72B}",
                Hit::Forward => "\u{E72A}",
                Hit::Up => "\u{E74A}",
                _ => "\u{E8A0}",
            };
            p.text(
                *rect,
                glyph,
                Font::Icon,
                icon,
                if *on { text } else { disabled },
                Align::Center,
            );
        }
        p.fill(boxed, s5, border);
        p.fill(
            Rect::new(boxed.x + 1.0, boxed.y + 1.0, boxed.w - 2.0, boxed.h - 2.0),
            s5 - 1.0,
            field,
        );
        if !editing {
            for (hit, rect) in &crumbs {
                if *hit == hovered {
                    p.fill(*rect, s4, hover);
                }
                match hit {
                    Hit::Overflow => p.text(*rect, "\u{00AB}", Font::Ui, ui, text, Align::Center),
                    Hit::Segment(i) => {
                        p.text(*rect, &labels[*i], Font::Ui, ui, text, Align::Center)
                    }
                    Hit::Chevron(_) => p.text(
                        *rect,
                        "\u{E76C}",
                        Font::Icon,
                        chevron_size,
                        text,
                        Align::Center,
                    ),
                    _ => {}
                }
            }
        }
        p.end(hdc);
        // SAFETY: paired with BeginPaint.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }

    // --- Navigation ---------------------------------------------------------

    fn browser(&mut self) -> Option<&mut Browser> {
        self.browser.as_mut()
    }

    /// Goes to `path`, recording history.
    fn go_to(&mut self, hwnd: HWND, path: &str) {
        let Some(browser) = self.browser() else {
            return;
        };
        browser.navigate(path);
        self.after_navigation(hwnd, true);
    }

    /// The list may have changed folder (our call, or its own: Enter on a
    /// folder, Backspace): history, bar and tree follow.
    fn after_navigation(&mut self, hwnd: HWND, record: bool) {
        let Some(dir) = self.browser.as_ref().map(|b| b.dir.clone()) else {
            return;
        };
        if dir == self.current {
            return;
        }
        if record && !self.current.is_empty() {
            self.back.push(std::mem::replace(&mut self.current, dir));
            self.forward.clear();
        } else {
            self.current = dir;
        }
        if self.tree_mode != TreeMode::Hidden {
            self.reveal();
        }
        Self::invalidate(hwnd);
    }

    fn history(&mut self, hwnd: HWND, back: bool) {
        let (from, to) = if back {
            (&mut self.back, &mut self.forward)
        } else {
            (&mut self.forward, &mut self.back)
        };
        let Some(target) = from.pop() else { return };
        to.push(self.current.clone());
        if let Some(browser) = self.browser() {
            browser.navigate(&target);
        }
        self.after_navigation(hwnd, false);
    }

    fn up(&mut self, hwnd: HWND) {
        if let Some(parent) =
            complete::parent(&format!("{}\\", self.current.trim_end_matches('\\')))
        {
            self.go_to(hwnd, &parent);
        }
    }

    // --- Go-to box ------------------------------------------------------------

    fn layout_edit(&self, hwnd: HWND) {
        let (width, _) = Self::client(hwnd);
        let boxed = self.crumb_box(width as f32);
        let h = self.s(20.0);
        // SAFETY: our own child.
        let _ = unsafe {
            SetWindowPos(
                self.edit,
                None,
                (boxed.x + self.s(8.0)) as i32,
                (boxed.y + (boxed.h - h) / 2.0) as i32,
                (boxed.w - self.s(16.0)) as i32,
                h as i32,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }

    /// Opens the box on `text` (a folder ending with `\`).
    fn open_box(&mut self, hwnd: HWND, text: &str) {
        self.go = Some(Go {
            split: Split {
                base: String::new(),
                fragment: String::new(),
            },
            folders: Vec::new(),
            matches: Vec::new(),
            selected: None,
            shown: String::new(),
            listed: Duration::ZERO,
            error: None,
            cache: HashMap::new(),
        });
        self.layout_edit(hwnd);
        // SAFETY: our own child.
        unsafe {
            let _ = ShowWindow(self.edit, SW_SHOW);
            let _ = SetFocus(Some(self.edit));
        }
        self.set_box_text(text);
        self.refresh_box(hwnd, text);
        Self::invalidate(hwnd);
    }

    /// Closes the box; `refocus` gives the focus back to the list (not when
    /// the focus already went somewhere else).
    fn close_box(&mut self, hwnd: HWND, refocus: bool) {
        if self.go.take().is_none() {
            return;
        }
        if let Some(popup) = &self.popup {
            popup.hide();
        }
        // SAFETY: our own children.
        unsafe {
            let _ = ShowWindow(self.edit, SW_HIDE);
            if refocus && let Some(browser) = &self.browser {
                let _ = SetFocus(Some(browser.list.hwnd));
            }
        }
        Self::invalidate(hwnd);
    }

    fn set_box_text(&mut self, text: &str) {
        if let Some(go) = &mut self.go {
            go.shown = text.to_string();
        }
        let wide_text = wide(text);
        // SAFETY: our own child; a NUL-terminated text.
        unsafe {
            let _ = SetWindowTextW(self.edit, PCWSTR(wide_text.as_ptr()));
            SendMessageW(
                self.edit,
                EM_SETSEL,
                Some(WPARAM(usize::MAX >> 1)),
                Some(LPARAM(-1)),
            );
            let length = GetWindowTextLengthW(self.edit) as usize;
            SendMessageW(
                self.edit,
                EM_SETSEL,
                Some(WPARAM(length)),
                Some(LPARAM(length as isize)),
            );
        }
    }

    fn box_text(&self) -> String {
        // SAFETY: our own child.
        let length = unsafe { GetWindowTextLengthW(self.edit) } as usize;
        let mut buffer = vec![0u16; length + 1];
        // SAFETY: a buffer of the right size.
        let copied = unsafe { GetWindowTextW(self.edit, &mut buffer) } as usize;
        String::from_utf16_lossy(&buffer[..copied])
    }

    /// The text changed (typed, or put by us): new split, folders listed
    /// when the base changed, suggestions ranked.
    fn refresh_box(&mut self, hwnd: HWND, text: &str) {
        let current = self.current.clone();
        let Some(go) = &mut self.go else { return };
        let split = complete::split(text, &current);
        if !split.base.eq_ignore_ascii_case(&go.split.base) {
            let key = split.base.to_lowercase();
            let (folders, listed, error) = go
                .cache
                .entry(key)
                .or_insert_with(|| {
                    let started = Instant::now();
                    match complete::subfolders(&split.base) {
                        Ok(folders) => (folders, started.elapsed(), None),
                        Err(error) => (Vec::new(), started.elapsed(), Some(error.message())),
                    }
                })
                .clone();
            go.folders = folders;
            go.listed = listed;
            go.error = error;
        }
        go.matches = complete::rank(&go.folders, &split.fragment);
        go.split = split;
        go.selected = None;
        self.update_popup(hwnd, true);
    }

    fn update_popup(&mut self, hwnd: HWND, reset_scroll: bool) {
        let dpi = self.dpi;
        let (width, _) = Self::client(hwnd);
        let boxed = self.crumb_box(width as f32);
        let Some(go) = &self.go else { return };
        let Some(popup) = &self.popup else { return };
        {
            let mut view = popup.view.borrow_mut();
            view.dpi = dpi;
            view.rows = go
                .matches
                .iter()
                .map(|&i| Row {
                    name: go.folders[i].name.clone(),
                    hidden: go.folders[i].hidden,
                })
                .collect();
            view.selected = go.selected;
            if reset_scroll {
                view.top = 0;
            }
            view.follow_selection();
            view.header = match &go.error {
                Some(error) => format!("{} · {error}", go.split.base),
                None if go.matches.is_empty() && !go.folders.is_empty() => {
                    format!(
                        "no subfolder matches “{}” · {} in {}",
                        go.split.fragment,
                        go.folders.len(),
                        go.split.base
                    )
                }
                None if go.folders.is_empty() => format!("no subfolder in {}", go.split.base),
                None => format!(
                    "{} of {} folders · listed in {:.1} ms · Tab completes, ↑↓ choose, Enter goes",
                    go.matches.len(),
                    go.folders.len(),
                    go.listed.as_secs_f64() * 1000.0
                ),
            };
        }
        let mut origin = POINT {
            x: boxed.x as i32,
            y: (boxed.y + boxed.h) as i32 + 2,
        };
        // SAFETY: our own window.
        let _ = unsafe { ClientToScreen(hwnd, &mut origin) };
        popup.show(
            origin.x,
            origin.y,
            (boxed.w as i32).min(self.s(520.0) as i32),
        );
    }

    fn select(&mut self, hwnd: HWND, step: isize) {
        let Some(go) = &mut self.go else { return };
        let n = go.matches.len();
        if n == 0 {
            return;
        }
        let next = match go.selected {
            None if step >= 0 => 0,
            None => n - 1,
            Some(i) => (i as isize + step).rem_euclid(n as isize) as usize,
        };
        go.selected = Some(next);
        let text = format!("{}{}", go.split.base, go.folders[go.matches[next]].name);
        self.set_box_text(&text);
        self.update_popup(hwnd, false);
    }

    /// Tab, as in a terminal. While cycling through the matches (one is
    /// selected) it goes on to the next. Otherwise: one folder starts with
    /// what is typed, complete it and go into it; several, complete what they
    /// share; nothing more to complete, start cycling. Shift+Tab goes back
    /// through the matches.
    fn tab(&mut self, hwnd: HWND, back: bool) {
        let Some(go) = &self.go else { return };
        if go.selected.is_some() || back {
            self.select(hwnd, if back { -1 } else { 1 });
            return;
        }
        let typed = go.split.fragment.clone();
        let wanted = typed.to_lowercase();
        let base = go.split.base.clone();
        // Only the folders that begin with the text can be completed to; the
        // ones that merely contain it are for cycling.
        let names: Vec<String> = go
            .matches
            .iter()
            .map(|&i| go.folders[i].name.clone())
            .filter(|name| name.to_lowercase().starts_with(&wanted))
            .collect();
        match names.as_slice() {
            [] => self.select(hwnd, 1),
            [only] => {
                let text = format!("{base}{only}\\");
                self.set_box_text(&text);
                self.refresh_box(hwnd, &text);
            }
            several => {
                let shared = complete::common_prefix(
                    &several.iter().map(String::as_str).collect::<Vec<_>>(),
                );
                if shared.chars().count() > typed.chars().count() {
                    let text = format!("{base}{shared}");
                    self.set_box_text(&text);
                    self.refresh_box(hwnd, &text);
                } else {
                    self.select(hwnd, 1);
                }
            }
        }
    }

    /// The selected suggestion becomes part of the path; its subfolders
    /// are listed. Whether there was one.
    fn accept(&mut self, hwnd: HWND, row: Option<usize>) -> bool {
        let Some(go) = &self.go else { return false };
        let Some(selected) = row.or(go.selected) else {
            return false;
        };
        let Some(&folder) = go.matches.get(selected) else {
            return false;
        };
        let text = format!("{}{}\\", go.split.base, go.folders[folder].name);
        self.set_box_text(&text);
        self.refresh_box(hwnd, &text);
        true
    }

    /// Enter: go to the folder in the box.
    fn confirm(&mut self, hwnd: HWND) {
        let Some(go) = &self.go else { return };
        let mut target = complete::expand(&self.box_text());
        if go.selected.is_none() && go.matches.len() == 1 && !go.split.fragment.is_empty() {
            target = format!("{}{}", go.split.base, go.folders[go.matches[0]].name);
        }
        if !target.contains(':') && !target.starts_with("\\\\") {
            target = format!("{}\\{target}", self.current.trim_end_matches('\\'));
        }
        if std::path::Path::new(&target).is_dir() {
            self.close_box(hwnd, true);
            self.go_to(hwnd, &target);
        } else if let Some(go) = &mut self.go {
            // Said in the suggestions' header line rather than by a beep.
            go.error = Some(format!("not a folder: {target}"));
            self.update_popup(hwnd, false);
        }
    }

    /// A key from the box; whether it was handled here.
    fn on_box_key(&mut self, hwnd: HWND, key: usize, is_char: bool) -> bool {
        let Some(go) = &self.go else { return false };
        let selected = go.selected.is_some();
        if is_char {
            // Space is never a command: folder names contain spaces.
            return match char::from_u32(key as u32) {
                Some('\t' | '\r' | '\u{1b}') => true,
                Some('\\' | '/') if selected => self.accept(hwnd, None),
                _ => false,
            };
        }
        let shift = key_down(VK_SHIFT.0);
        match key as u16 {
            k if k == VK_TAB.0 => self.tab(hwnd, shift),
            k if k == VK_DOWN.0 => self.select(hwnd, 1),
            k if k == VK_UP.0 => self.select(hwnd, -1),
            k if k == VK_NEXT.0 => self.select(hwnd, VISIBLE as isize),
            k if k == VK_PRIOR.0 => self.select(hwnd, -(VISIBLE as isize)),
            k if k == VK_RIGHT.0 && selected => {
                self.accept(hwnd, None);
            }
            k if k == VK_RETURN.0 => self.confirm(hwnd),
            k if k == VK_ESCAPE.0 => {
                if selected {
                    self.drop_selection(hwnd);
                } else {
                    self.close_box(hwnd, true);
                }
            }
            k if k == VK_BACK.0 => {
                if selected {
                    self.drop_selection(hwnd);
                } else if go.split.fragment.is_empty() && self.box_text().ends_with('\\') {
                    // At a root there is nowhere to go: nothing happens.
                    if let Some(parent) = complete::parent(&go.split.base) {
                        self.set_box_text(&parent);
                        self.refresh_box(hwnd, &parent);
                    }
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        true
    }

    /// Back to what was typed.
    fn drop_selection(&mut self, hwnd: HWND) {
        let Some(go) = &mut self.go else { return };
        go.selected = None;
        let text = format!("{}{}", go.split.base, go.split.fragment);
        self.set_box_text(&text);
        self.update_popup(hwnd, false);
    }

    // --- Tree -------------------------------------------------------------------

    /// Adds an item under `parent`, after `after`. Node slots of deleted
    /// items are reused (see `TVN_DELETEITEMW`).
    fn insert_node(
        &mut self,
        parent: HTREEITEM,
        after: HTREEITEM,
        label: &str,
        node: TreeNode,
        image: i32,
    ) -> HTREEITEM {
        let ghost = node.ghost;
        let selected_image = if image == self.icons.folder {
            self.icons.folder_open
        } else {
            image
        };
        let index = match self.free_nodes.pop() {
            Some(index) => {
                self.nodes[index] = node;
                index
            }
            None => {
                self.nodes.push(node);
                self.nodes.len() - 1
            }
        };
        let mut text = wide(label);
        let insert = TVINSERTSTRUCTW {
            hParent: parent,
            hInsertAfter: after,
            Anonymous: TVINSERTSTRUCTW_0 {
                item: TVITEMW {
                    mask: TVIF_TEXT | TVIF_PARAM | TVIF_CHILDREN | TVIF_IMAGE | TVIF_SELECTEDIMAGE,
                    pszText: windows::core::PWSTR(text.as_mut_ptr()),
                    // Every folder gets a button without checking whether
                    // it has subfolders; it goes if expanding finds none.
                    cChildren: TVITEMEXW_CHILDREN(i32::from(!ghost)),
                    iImage: image,
                    iSelectedImage: selected_image,
                    lParam: LPARAM(index as isize),
                    ..Default::default()
                },
            },
        };
        // SAFETY: the structure outlives the call; the control copies the text.
        let item = unsafe {
            SendMessageW(
                self.tree,
                TVM_INSERTITEMW,
                Some(WPARAM(0)),
                Some(LPARAM(&insert as *const _ as isize)),
            )
        };
        HTREEITEM(item.0)
    }

    fn insert_folder(&mut self, parent: HTREEITEM, after: HTREEITEM, path: String) -> HTREEITEM {
        let label = path
            .trim_end_matches('\\')
            .rsplit('\\')
            .next()
            .unwrap_or("")
            .to_string();
        let node = TreeNode {
            path,
            state: NodeState::Unloaded,
            ghost: false,
        };
        let folder = self.icons.folder;
        self.insert_node(parent, after, &label, node, folder)
    }

    /// The grey "show all" entry of a partly shown folder.
    fn insert_ghost(&mut self, parent: HTREEITEM, path: String) -> HTREEITEM {
        let node = TreeNode {
            path,
            state: NodeState::Loaded,
            ghost: true,
        };
        self.insert_node(parent, TVI_LAST, "… show all folders", node, -1)
    }

    fn node_of(&self, item: HTREEITEM) -> Option<usize> {
        let mut data = TVITEMW {
            mask: TVIF_PARAM,
            hItem: item,
            ..Default::default()
        };
        // SAFETY: a structure for the control to fill.
        let ok = unsafe {
            SendMessageW(
                self.tree,
                TVM_GETITEMW,
                Some(WPARAM(0)),
                Some(LPARAM(&mut data as *mut _ as isize)),
            )
        };
        (ok.0 != 0).then_some(data.lParam.0 as usize)
    }

    fn fill_roots(&mut self) {
        if let Ok(home) = std::env::var("USERPROFILE") {
            let node = TreeNode {
                path: home,
                state: NodeState::Unloaded,
                ghost: false,
            };
            let image = self.icons.home;
            self.insert_node(TVI_ROOT, TVI_LAST, "Home", node, image);
        }
        // SAFETY: a plain query.
        let drives = unsafe { GetLogicalDrives() };
        for letter in 0..26u32 {
            if drives & (1 << letter) == 0 {
                continue;
            }
            let name = format!("{}:", char::from(b'A' + letter as u8));
            let root = wide(&format!("{name}\\"));
            // The drive type is known without touching the drive.
            // SAFETY: a NUL-terminated root path.
            let image = match unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) } {
                2 => self.icons.removable,
                4 => self.icons.network,
                5 => self.icons.cd,
                _ => self.icons.fixed,
            };
            let node = TreeNode {
                path: format!("{name}\\"),
                state: NodeState::Unloaded,
                ghost: false,
            };
            self.insert_node(TVI_ROOT, TVI_LAST, &name, node, image);
        }
    }

    fn set_has_children(&self, item: HTREEITEM, has: bool) {
        let data = TVITEMW {
            mask: TVIF_CHILDREN,
            hItem: item,
            cChildren: TVITEMEXW_CHILDREN(i32::from(has)),
            ..Default::default()
        };
        // SAFETY: a structure the control reads.
        unsafe {
            SendMessageW(
                self.tree,
                TVM_SETITEMW,
                Some(WPARAM(0)),
                Some(LPARAM(&data as *const _ as isize)),
            )
        };
    }

    /// The children of `item` that are folders (not the ghost), with their
    /// names, in tree order.
    fn folder_children(&self, item: HTREEITEM) -> (Vec<(HTREEITEM, String)>, Option<HTREEITEM>) {
        let mut folders = Vec::new();
        let mut ghost = None;
        let mut child = self.next_item(item, TVGN_CHILD);
        while child.0 != 0 {
            if let Some(index) = self.node_of(child) {
                let node = &self.nodes[index];
                if node.ghost {
                    ghost = Some(child);
                } else {
                    let name = node
                        .path
                        .trim_end_matches('\\')
                        .rsplit('\\')
                        .next()
                        .unwrap_or("");
                    folders.push((child, name.to_string()));
                }
            }
            child = self.next_item(child, TVGN_NEXT);
        }
        (folders, ghost)
    }

    /// Lists the folder of `item` and adds the subfolders it does not show
    /// yet, in natural order around the ones it has (a merge: the existing
    /// ones keep their expanded state). The ghost goes.
    fn load_children(&mut self, item: HTREEITEM, index: usize) {
        let Some(node) = self.nodes.get_mut(index) else {
            return;
        };
        if node.state == NodeState::Loaded || node.ghost {
            return;
        }
        node.state = NodeState::Loaded;
        let path = node.path.clone();
        let started = Instant::now();
        let listed = complete::subfolders(&path).unwrap_or_default();
        self.tree_listed = Some((path.clone(), started.elapsed(), listed.len()));
        let base = format!("{}\\", path.trim_end_matches('\\'));
        let (existing, ghost) = self.folder_children(item);
        let wide_name = |name: &str| name.encode_utf16().collect::<Vec<u16>>();
        let mut existing = existing.into_iter().peekable();
        let mut previous = TVI_FIRST;
        for folder in listed.iter().filter(|f| !f.hidden) {
            let name = wide_name(&folder.name);
            // Existing items that sort before this one stay where they are.
            while let Some((handle, existing_name)) = existing.peek() {
                match natural_cmp(&wide_name(existing_name), &name) {
                    std::cmp::Ordering::Less => {
                        previous = *handle;
                        existing.next();
                    }
                    _ => break,
                }
            }
            if let Some((handle, existing_name)) = existing.peek()
                && existing_name.eq_ignore_ascii_case(&folder.name)
            {
                previous = *handle;
                existing.next();
                continue;
            }
            previous = self.insert_folder(item, previous, format!("{base}{}", folder.name));
        }
        if let Some(ghost) = ghost {
            // SAFETY: our own control; the item's slot is freed by the
            // deletion notification.
            unsafe {
                SendMessageW(
                    self.tree,
                    TVM_DELETEITEM,
                    Some(WPARAM(0)),
                    Some(LPARAM(ghost.0)),
                )
            };
        }
        let (all, _) = self.folder_children(item);
        if all.is_empty() {
            self.set_has_children(item, false);
        }
    }

    fn next_item(&self, item: HTREEITEM, how: u32) -> HTREEITEM {
        // SAFETY: a query on our own control.
        let next = unsafe {
            SendMessageW(
                self.tree,
                TVM_GETNEXTITEM,
                Some(WPARAM(how as usize)),
                Some(LPARAM(item.0)),
            )
        };
        HTREEITEM(next.0)
    }

    fn key(path: &str) -> String {
        format!("{}\\", path.trim_end_matches('\\')).to_lowercase()
    }

    /// Expands the tree down to the current folder and selects it, without
    /// listing anything: each level not opened yet gets only the folder on
    /// the path and a ghost entry. Levels opened that way for an earlier
    /// folder, and not on the new path, are collapsed and their items freed.
    fn reveal(&mut self) {
        let target = Self::key(&self.current);

        // Prune the previous automatic reveal, deepest first.
        let previous = std::mem::take(&mut self.revealed);
        for &(item, index) in previous.iter().rev() {
            let node = &self.nodes[index];
            if node.state == NodeState::Partial && !target.starts_with(&Self::key(&node.path)) {
                // SAFETY: our own control; the reset deletes the children
                // (their slots freed by the notification).
                unsafe {
                    SendMessageW(
                        self.tree,
                        TVM_EXPAND,
                        Some(WPARAM((TVE_COLLAPSE.0 | TVE_COLLAPSERESET.0) as usize)),
                        Some(LPARAM(item.0)),
                    )
                };
                self.nodes[index].state = NodeState::Unloaded;
                self.set_has_children(item, true);
            }
        }

        // The root whose path is the longest prefix (Home before C:).
        let mut best: Option<(HTREEITEM, usize)> = None;
        let mut item = self.next_item(HTREEITEM(0), TVGN_CHILD);
        while item.0 != 0 {
            if let Some(index) = self.node_of(item) {
                let root = Self::key(&self.nodes[index].path);
                let longer = best
                    .is_none_or(|(_, b)| self.nodes[b].path.len() < self.nodes[index].path.len());
                if target.starts_with(&root) && longer {
                    best = Some((item, index));
                }
            }
            item = self.next_item(item, TVGN_NEXT);
        }
        let Some((mut item, mut index)) = best else {
            return;
        };
        let mut chain = vec![(item, index)];
        loop {
            let here = Self::key(&self.nodes[index].path);
            if here == target {
                break;
            }
            // The next folder on the path: its name is in the path itself.
            let rest = self
                .current
                .trim_end_matches('\\')
                .get(here.len()..)
                .unwrap_or("");
            let name = rest
                .trim_start_matches('\\')
                .split('\\')
                .next()
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                break;
            }
            let Some(prefix) = self.current.get(..here.len()) else {
                break;
            };
            let path = format!("{prefix}{name}");
            let (children, _) = self.folder_children(item);
            let found = children
                .iter()
                .find(|(_, n)| n.eq_ignore_ascii_case(&name))
                .map(|(h, _)| *h);
            let child = match found {
                Some(child) => child,
                None => {
                    if self.nodes[index].state == NodeState::Unloaded {
                        // Not opened yet: only this folder, and a ghost.
                        self.nodes[index].state = NodeState::Partial;
                        let child = self.insert_folder(item, TVI_FIRST, path);
                        let parent_path = self.nodes[index].path.clone();
                        self.insert_ghost(item, parent_path);
                        child
                    } else {
                        // Opened (fully or partly) but without this one (a
                        // hidden folder, or another branch shown before):
                        // added in order, before the ghost if any.
                        let wide_name: Vec<u16> = name.encode_utf16().collect();
                        let after = children
                            .iter()
                            .take_while(|(_, n)| {
                                natural_cmp(&n.encode_utf16().collect::<Vec<u16>>(), &wide_name)
                                    == std::cmp::Ordering::Less
                            })
                            .last()
                            .map_or(TVI_FIRST, |(h, _)| *h);
                        self.insert_folder(item, after, path)
                    }
                }
            };
            // SAFETY: our own control; the expanding notification does not
            // list a partly shown folder.
            unsafe {
                SendMessageW(
                    self.tree,
                    TVM_EXPAND,
                    Some(WPARAM(TVE_EXPAND.0 as usize)),
                    Some(LPARAM(item.0)),
                )
            };
            let Some(child_index) = self.node_of(child) else {
                break;
            };
            (item, index) = (child, child_index);
            chain.push((item, index));
        }
        self.revealed = chain;
        // SAFETY: our own control; the selection change it notifies is
        // `TVC_UNKNOWN`, which does not navigate.
        unsafe {
            SendMessageW(
                self.tree,
                TVM_SELECTITEM,
                Some(WPARAM(TVGN_CARET as usize)),
                Some(LPARAM(item.0)),
            );
            SendMessageW(
                self.tree,
                TVM_ENSUREVISIBLE,
                Some(WPARAM(0)),
                Some(LPARAM(item.0)),
            );
        }
    }

    fn selected_item(&self) -> Option<(HTREEITEM, usize)> {
        let item = self.next_item(HTREEITEM(0), TVGN_CARET);
        if item.0 == 0 {
            return None;
        }
        self.node_of(item).map(|index| (item, index))
    }

    fn post_show_all(hwnd: HWND, ghost: HTREEITEM) {
        // SAFETY: posted to our own window.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_TREE_SHOW_ALL, WPARAM(0), LPARAM(ghost.0)) };
    }

    /// The ghost was activated: its folder is listed in full.
    fn show_all(&mut self, ghost: HTREEITEM) {
        let parent = self.next_item(ghost, TVGN_PARENT);
        if parent.0 == 0 {
            return;
        }
        if let Some(index) = self.node_of(parent) {
            self.load_children(parent, index);
            // Selected by the user now: no longer pruned automatically.
            self.revealed.retain(|&(item, _)| item != parent);
            // SAFETY: our own control.
            unsafe {
                SendMessageW(
                    self.tree,
                    TVM_SELECTITEM,
                    Some(WPARAM(TVGN_CARET as usize)),
                    Some(LPARAM(parent.0)),
                )
            };
        }
    }

    fn set_tree_mode(&mut self, hwnd: HWND, mode: TreeMode) {
        self.tree_mode = mode;
        if mode != TreeMode::Hidden {
            self.reveal();
        }
        self.layout(hwnd);
        if mode == TreeMode::Flyout {
            // SAFETY: our own child.
            let _ = unsafe { SetFocus(Some(self.tree)) };
        }
        Self::invalidate(hwnd);
    }

    fn on_tree_notify(&mut self, hwnd: HWND, lparam: LPARAM) -> Option<LRESULT> {
        // SAFETY: WM_NOTIFY always carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        if header.hwndFrom != self.tree {
            return None;
        }
        match header.code {
            TVN_ITEMEXPANDINGW => {
                // SAFETY: the structure that goes with this code.
                let info = unsafe { &*(lparam.0 as *const NMTREEVIEWW) };
                let index = info.itemNew.lParam.0 as usize;
                // A folder never opened is listed when the user expands it;
                // a partly shown one keeps its ghost.
                if info.action.0 & TVE_EXPAND.0 != 0
                    && self
                        .nodes
                        .get(index)
                        .is_some_and(|n| n.state == NodeState::Unloaded)
                {
                    self.load_children(info.itemNew.hItem, index);
                }
                Some(LRESULT(0))
            }
            TVN_DELETEITEMW => {
                // SAFETY: the structure that goes with this code.
                let info = unsafe { &*(lparam.0 as *const NMTREEVIEWW) };
                let index = info.itemOld.lParam.0 as usize;
                if let Some(node) = self.nodes.get_mut(index) {
                    node.path = String::new();
                    node.ghost = false;
                    self.free_nodes.push(index);
                }
                Some(LRESULT(0))
            }
            NM_CUSTOMDRAW => {
                // SAFETY: the structure that goes with this code for a tree.
                let draw = unsafe { &mut *(lparam.0 as *mut NMTVCUSTOMDRAW) };
                if draw.nmcd.dwDrawStage == CDDS_PREPAINT {
                    return Some(LRESULT(CDRF_NOTIFYITEMDRAW as isize));
                }
                if draw.nmcd.dwDrawStage == CDDS_ITEMPREPAINT
                    && self
                        .nodes
                        .get(draw.nmcd.lItemlParam.0 as usize)
                        .is_some_and(|n| n.ghost)
                {
                    draw.clrText = COLORREF(0x0080_8080);
                }
                Some(LRESULT(CDRF_DODEFAULT as isize))
            }
            TVN_SELCHANGEDW => {
                // SAFETY: the structure that goes with this code.
                let info = unsafe { &*(lparam.0 as *const NMTREEVIEWW) };
                if info.action.0 == TVC_UNKNOWN.0 {
                    return Some(LRESULT(0));
                }
                let by_mouse = info.action.0 == TVC_BYMOUSE.0;
                let ghost = self
                    .nodes
                    .get(info.itemNew.lParam.0 as usize)
                    .is_some_and(|n| n.ghost);
                if ghost {
                    // Clicked: list the folder. By keyboard: wait for Enter.
                    if by_mouse {
                        Self::post_show_all(hwnd, info.itemNew.hItem);
                    }
                    return Some(LRESULT(0));
                }
                match (self.tree_mode, by_mouse) {
                    (TreeMode::Flyout, true) => self.go_from_tree(hwnd),
                    (TreeMode::Flyout, false) => {}
                    // Docked: the list follows; after a keyboard move, once
                    // the keys pause, so holding ↓ does not list every folder.
                    (_, true) => self.go_from_tree(hwnd),
                    (_, false) => {
                        // SAFETY: our own window.
                        unsafe { SetTimer(Some(hwnd), TREE_TIMER, 300, None) };
                    }
                }
                Some(LRESULT(0))
            }
            NM_RETURN => {
                self.go_from_tree(hwnd);
                Some(LRESULT(1))
            }
            TVN_KEYDOWN => {
                // SAFETY: the structure that goes with this code.
                let key = unsafe { &*(lparam.0 as *const NMTVKEYDOWN) }.wVKey;
                if key == VK_ESCAPE.0 && self.tree_mode == TreeMode::Flyout {
                    self.set_tree_mode(hwnd, TreeMode::Hidden);
                }
                Some(LRESULT(0))
            }
            NM_KILLFOCUS => {
                if self.tree_mode == TreeMode::Flyout {
                    // Posted: hiding the focused control from inside its own
                    // notification is asking for trouble.
                    // SAFETY: posted to our own window.
                    let _ = unsafe {
                        PostMessageW(Some(hwnd), WM_NAV_SHORTCUT, WPARAM(usize::MAX), LPARAM(0))
                    };
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    /// Enter or a click on a tree item: a folder is shown, a ghost lists
    /// its folder.
    fn go_from_tree(&mut self, hwnd: HWND) {
        let Some((item, index)) = self.selected_item() else {
            return;
        };
        if self.nodes[index].ghost {
            Self::post_show_all(hwnd, item);
            return;
        }
        let path = self.nodes[index].path.clone();
        if self.tree_mode == TreeMode::Flyout {
            self.set_tree_mode(hwnd, TreeMode::Hidden);
        }
        self.go_to(hwnd, &path);
    }

    // --- Layout and status ------------------------------------------------------

    fn layout(&self, hwnd: HWND) {
        let (width, height) = Self::client(hwnd);
        let mut status = RECT::default();
        // SAFETY: our own children.
        unsafe {
            SendMessageW(self.status, WM_SIZE, None, None);
            let _ = GetWindowRect(self.status, &mut status);
        }
        let top = self.bar_h() as i32;
        let bottom = height - (status.bottom - status.top);
        let tree_w = self.s(260.0) as i32;
        let list_x = if self.tree_mode == TreeMode::Docked {
            tree_w + 1
        } else {
            0
        };
        let Some(browser) = &self.browser else { return };
        // SAFETY: our own children.
        unsafe {
            let _ = SetWindowPos(
                browser.list.hwnd,
                None,
                list_x,
                top,
                width - list_x,
                bottom - top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            match self.tree_mode {
                TreeMode::Hidden => {
                    let _ = ShowWindow(self.tree, SW_HIDE);
                }
                TreeMode::Docked | TreeMode::Flyout => {
                    let _ = SetWindowPos(
                        self.tree,
                        Some(HWND_TOP),
                        0,
                        top,
                        if self.tree_mode == TreeMode::Flyout {
                            self.s(300.0) as i32
                        } else {
                            tree_w
                        },
                        bottom - top,
                        SWP_SHOWWINDOW,
                    );
                }
            }
        }
        self.layout_edit(hwnd);
    }

    fn update_status(&self) {
        let Some(browser) = &self.browser else { return };
        // SAFETY: a query on our own control.
        let items = unsafe { SendMessageW(self.tree, TVM_GETCOUNT, None, None) }.0;
        let tree = match self.tree_mode {
            TreeMode::Hidden => "hidden",
            TreeMode::Docked => "docked",
            TreeMode::Flyout => "flyout",
        };
        let listed = match &self.tree_listed {
            Some((path, time, count)) => format!(
                " (last listed: {count} in {:.1} ms, {path})",
                time.as_secs_f64() * 1000.0
            ),
            None => String::new(),
        };
        let text = wide(&format!(
            "{} · tree {tree}, {items} items{listed} · {}",
            browser.status(),
            memory().summary()
        ));
        // SAFETY: our own status bar, a NUL-terminated text.
        unsafe {
            SendMessageW(
                self.status,
                SB_SETTEXTW,
                Some(WPARAM(0)),
                Some(LPARAM(text.as_ptr() as isize)),
            )
        };
    }

    fn set_fonts(&mut self) {
        self.font = message_font(self.dpi);
        for child in [self.edit, self.tree, self.status] {
            // SAFETY: our own children; the font outlives them.
            unsafe {
                SendMessageW(
                    child,
                    WM_SETFONT,
                    Some(WPARAM(self.font.0 as usize)),
                    Some(LPARAM(1)),
                )
            };
        }
        if let Some(browser) = &self.browser {
            browser.list.set_font(self.font);
        }
    }

    fn create_children(&mut self, hwnd: HWND) -> Result<()> {
        self.dpi = unsafe { GetDpiForWindow(hwnd) };
        let mut browser = Browser::new(hwnd, LIST_ID, self.dpi, false, Method::HandleInfo)?;
        // The flyout tree lies over the list: the list must not paint over it.
        // SAFETY: our own child.
        unsafe {
            let style = GetWindowLongPtrW(browser.list.hwnd, GWL_STYLE);
            SetWindowLongPtrW(
                browser.list.hwnd,
                GWL_STYLE,
                style | WS_CLIPSIBLINGS.0 as isize,
            );
        }
        // SAFETY: plain child creation.
        unsafe {
            self.edit = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                windows::core::w!("EDIT"),
                PCWSTR::null(),
                WS_CHILD | WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                0,
                0,
                Some(hwnd),
                Some(HMENU(EDIT_ID as _)),
                None,
                None,
            )?;
            let _ = SetWindowSubclass(self.edit, Some(edit_subclass), 1, hwnd.0 as usize);
            self.tree = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                WC_TREEVIEWW,
                PCWSTR::null(),
                WS_CHILD
                    | WS_BORDER
                    | WS_CLIPSIBLINGS
                    | WINDOW_STYLE(
                        TVS_HASBUTTONS | TVS_LINESATROOT | TVS_SHOWSELALWAYS | TVS_FULLROWSELECT,
                    ),
                0,
                0,
                0,
                0,
                Some(hwnd),
                Some(HMENU(TREE_ID as _)),
                None,
                None,
            )?;
            let _ = SetWindowTheme(self.tree, windows::core::w!("Explorer"), PCWSTR::null());
            SendMessageW(
                self.tree,
                TVM_SETEXTENDEDSTYLE,
                Some(WPARAM(TVS_EX_DOUBLEBUFFER as usize)),
                Some(LPARAM(TVS_EX_DOUBLEBUFFER as isize)),
            );
            self.status = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                STATUSCLASSNAMEW,
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE | WINDOW_STYLE(SBARS_SIZEGRIP),
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                None,
                None,
            )?;
        }
        browser.navigate(&self.start);
        self.browser = Some(browser);
        self.popup = Popup::create(hwnd).ok();
        self.set_fonts();
        self.icons = Icons::load();
        // SAFETY: our own control; the shared system list is never destroyed.
        unsafe {
            SendMessageW(
                self.tree,
                TVM_SETIMAGELIST,
                Some(WPARAM(TVSIL_NORMAL as usize)),
                Some(LPARAM(system_image_list_small().0 as isize)),
            )
        };
        self.fill_roots();
        self.after_navigation(hwnd, false);
        self.layout(hwnd);
        // SAFETY: our own window.
        unsafe { SetTimer(Some(hwnd), STATUS_TIMER, 1000, None) };
        Ok(())
    }

    fn track(&mut self, hwnd: HWND) {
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

    fn click(&mut self, hwnd: HWND, hit: Hit) {
        let (width, _) = Self::client(hwnd);
        match hit {
            Hit::Back => self.history(hwnd, true),
            Hit::Forward => self.history(hwnd, false),
            Hit::Up => self.up(hwnd),
            Hit::Tree => {
                let mode = if self.tree_mode == TreeMode::Docked {
                    TreeMode::Hidden
                } else {
                    TreeMode::Docked
                };
                self.set_tree_mode(hwnd, mode);
            }
            Hit::Segment(i) => {
                if let Some(segment) = segments(&self.current).get(i) {
                    let path = segment.path.clone();
                    self.go_to(hwnd, &path);
                }
            }
            Hit::Chevron(i) => {
                if let Some(segment) = segments(&self.current).get(i) {
                    let text = format!("{}\\", segment.path.trim_end_matches('\\'));
                    self.open_box(hwnd, &text);
                }
            }
            Hit::Overflow => {
                // The folded segments, as a small menu.
                let crumbs = self.crumbs(width as f32);
                let first = crumbs
                    .iter()
                    .find_map(|(h, _)| {
                        if let Hit::Segment(i) = h {
                            Some(*i)
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                let all = segments(&self.current);
                let Ok(menu) = PopupMenu::new() else { return };
                for (index, segment) in all.iter().enumerate().take(first) {
                    let _ = menu.add_item(index as u32 + 1, &segment.path);
                }
                let mut at = POINT {
                    x: self.crumb_box(width as f32).x as i32,
                    y: self.bar_h() as i32,
                };
                // SAFETY: our own window.
                let _ = unsafe { ClientToScreen(hwnd, &mut at) };
                if let Some(id) = menu.track_below(hwnd, at)
                    && let Some(segment) = all.get(id as usize - 1)
                {
                    let path = segment.path.clone();
                    self.go_to(hwnd, &path);
                }
            }
            Hit::Empty => {
                let text = format!("{}\\", self.current.trim_end_matches('\\'));
                self.open_box(hwnd, &text);
            }
            Hit::None => {}
        }
    }

    fn shortcut(&mut self, hwnd: HWND, value: usize) {
        if value == usize::MAX {
            // The flyout lost the focus.
            if self.tree_mode == TreeMode::Flyout {
                self.set_tree_mode(hwnd, TreeMode::Hidden);
            }
            return;
        }
        match Shortcut::from(value) {
            Some(Shortcut::GoBox) => {
                let text = format!("{}\\", self.current.trim_end_matches('\\'));
                self.open_box(hwnd, &text);
            }
            Some(Shortcut::Back) => self.history(hwnd, true),
            Some(Shortcut::Forward) => self.history(hwnd, false),
            Some(Shortcut::Up) => self.up(hwnd),
            Some(Shortcut::TreeDock) => {
                let mode = if self.tree_mode == TreeMode::Docked {
                    TreeMode::Hidden
                } else {
                    TreeMode::Docked
                };
                self.set_tree_mode(hwnd, mode);
            }
            Some(Shortcut::TreeFlyout) => match self.tree_mode {
                TreeMode::Docked => {
                    // SAFETY: our own child.
                    let _ = unsafe { SetFocus(Some(self.tree)) };
                }
                TreeMode::Flyout => self.set_tree_mode(hwnd, TreeMode::Hidden),
                TreeMode::Hidden => self.set_tree_mode(hwnd, TreeMode::Flyout),
            },
            None => {}
        }
    }
}

/// The go-to box's subclass: hands the keys of the completion to the window.
unsafe extern "system" fn edit_subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    parent: usize,
) -> LRESULT {
    let parent = HWND(parent as _);
    if msg == WM_KEYDOWN || msg == WM_CHAR {
        let is_char = LPARAM(isize::from(msg == WM_CHAR));
        // SAFETY: sent to our own top-level window, same thread.
        let handled = unsafe { SendMessageW(parent, WM_NAV_KEY, Some(wparam), Some(is_char)) };
        if handled.0 != 0 {
            return LRESULT(0);
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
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
            WM_CREATE => match self.create_children(hwnd) {
                Ok(()) => Some(LRESULT(0)),
                Err(_) => Some(LRESULT(-1)),
            },
            WM_SIZE => {
                self.layout(hwnd);
                Self::invalidate(hwnd);
                None
            }
            WM_PAINT => {
                self.paint(hwnd);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_MOUSEMOVE => {
                if !self.tracking {
                    self.track(hwnd);
                }
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let hit = self.hit(hwnd, x, y);
                if hit != self.hover {
                    self.hover = hit;
                    Self::invalidate(hwnd);
                }
                Some(LRESULT(0))
            }
            WM_MOUSELEAVE => {
                self.tracking = false;
                self.hover = Hit::None;
                Self::invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_LBUTTONUP => {
                let x = (lparam.0 & 0xFFFF) as i16 as f32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
                let hit = self.hit(hwnd, x, y);
                self.click(hwnd, hit);
                Some(LRESULT(0))
            }
            WM_MOUSEWHEEL if self.go.is_some() => {
                // The box has the focus; the wheel scrolls the suggestions.
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16;
                if let Some(popup) = &self.popup {
                    popup
                        .view
                        .borrow_mut()
                        .scroll(if delta > 0 { -3 } else { 3 });
                    // SAFETY: our own popup.
                    let _ = unsafe { InvalidateRect(Some(popup.hwnd), None, false) };
                }
                Some(LRESULT(0))
            }
            WM_NAV_KEY => {
                let handled = self.on_box_key(hwnd, wparam.0, lparam.0 == 1);
                Some(LRESULT(isize::from(handled)))
            }
            WM_NAV_CHANGED => {
                let text = self.box_text();
                if self.go.as_ref().is_some_and(|go| go.shown != text) {
                    if let Some(go) = &mut self.go {
                        go.shown = text.clone();
                    }
                    self.refresh_box(hwnd, &text);
                }
                Some(LRESULT(0))
            }
            WM_NAV_PICK => {
                // A click on a suggestion confirms it.
                if self.accept(hwnd, Some(wparam.0)) {
                    // SAFETY: our own child.
                    let _ = unsafe { SetFocus(Some(self.edit)) };
                }
                Some(LRESULT(0))
            }
            WM_TREE_SHOW_ALL => {
                self.show_all(HTREEITEM(lparam.0));
                Some(LRESULT(0))
            }
            WM_NAV_SHORTCUT => {
                self.shortcut(hwnd, wparam.0);
                Some(LRESULT(0))
            }
            WM_COMMAND if (wparam.0 & 0xFFFF) as i32 == EDIT_ID => {
                let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                if code == EN_CHANGE {
                    // Read later: this arrives while we set the text too.
                    // SAFETY: posted to our own window.
                    let _ =
                        unsafe { PostMessageW(Some(hwnd), WM_NAV_CHANGED, WPARAM(0), LPARAM(0)) };
                } else if code == EN_KILLFOCUS {
                    self.close_box(hwnd, false);
                }
                Some(LRESULT(0))
            }
            WM_NOTIFY => {
                if let Some(result) = self.on_tree_notify(hwnd, lparam) {
                    return Some(result);
                }
                let result = self.browser.as_mut().and_then(|b| b.on_notify(lparam));
                self.after_navigation(hwnd, true);
                result
            }
            WM_LISTED => {
                if let Some(browser) = self.browser() {
                    browser.on_listed(wparam, lparam);
                }
                self.update_status();
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == TREE_TIMER => {
                // SAFETY: our own timer.
                let _ = unsafe { KillTimer(Some(hwnd), TREE_TIMER) };
                if let Some((_, index)) = self.selected_item()
                    && !self.nodes[index].ghost
                {
                    let path = self.nodes[index].path.clone();
                    self.go_to(hwnd, &path);
                }
                Some(LRESULT(0))
            }
            WM_TIMER => {
                self.update_status();
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                self.dpi = (wparam.0 & 0xFFFF) as u32;
                // SAFETY: the suggested rectangle Windows sends with this message.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
                if let Some(browser) = &self.browser {
                    browser.list.set_dpi(self.dpi);
                }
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
                // SAFETY: our own timers and GDI objects.
                unsafe {
                    let _ = KillTimer(Some(hwnd), STATUS_TIMER);
                    let _ = KillTimer(Some(hwnd), TREE_TIMER);
                    if !self.measure_dc.is_invalid() {
                        let _ = DeleteDC(self.measure_dc);
                    }
                }
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

/// Window-wide shortcuts, caught before the focused control sees them.
fn shortcut_for(msg: &MSG) -> Option<Shortcut> {
    if msg.message != WM_KEYDOWN && msg.message != WM_SYSKEYDOWN {
        return None;
    }
    let key = msg.wParam.0 as u16;
    let ctrl = key_down(VK_CONTROL.0);
    let alt = key_down(VK_MENU.0);
    let shift = key_down(VK_SHIFT.0);
    match (ctrl, alt, shift, key) {
        (true, false, false, k) if k == b'L' as u16 => Some(Shortcut::GoBox),
        (false, true, false, k) if k == b'D' as u16 => Some(Shortcut::GoBox),
        (false, false, false, k) if k == VK_F4.0 => Some(Shortcut::GoBox),
        (false, true, false, k) if k == VK_LEFT.0 => Some(Shortcut::Back),
        (false, true, false, k) if k == VK_RIGHT.0 => Some(Shortcut::Forward),
        (false, true, false, k) if k == VK_UP.0 => Some(Shortcut::Up),
        (true, false, true, k) if k == b'E' as u16 => Some(Shortcut::TreeDock),
        (true, false, false, k) if k == b'E' as u16 => Some(Shortcut::TreeFlyout),
        _ => None,
    }
}

fn main() -> Result<()> {
    let start = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("USERPROFILE").ok())
        .unwrap_or_else(|| "C:\\".into());
    let start = std::path::absolute(&start)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(start);
    let app = App {
        dpi: 96,
        browser: None,
        edit: HWND::default(),
        tree: HWND::default(),
        status: HWND::default(),
        popup: None,
        painter: gdi::Gdi::new(),
        measure_dc: HDC::default(),
        measure_font: HFONT::default(),
        font: HFONT::default(),
        current: String::new(),
        back: Vec::new(),
        forward: Vec::new(),
        hover: Hit::None,
        tracking: false,
        go: None,
        tree_mode: TreeMode::Hidden,
        nodes: Vec::new(),
        free_nodes: Vec::new(),
        revealed: Vec::new(),
        tree_listed: None,
        icons: Icons::default(),
        start,
    };
    let spec = WindowSpec::new("YpoLite.YPlore.S8", "s8-nav")
        .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
        .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (1100, 700));
    let main = window::create(&spec, Box::new(app))?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(main, SW_SHOW) };

    // Our own loop, so window-wide shortcuts work whichever child has the
    // focus (y_core's loop has no hook for that).
    let mut msg = MSG::default();
    // SAFETY: the standard message loop.
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if GetAncestor(msg.hwnd, GA_ROOT) == main
                && let Some(shortcut) = shortcut_for(&msg)
            {
                let _ = PostMessageW(
                    Some(main),
                    WM_NAV_SHORTCUT,
                    WPARAM(shortcut as usize),
                    LPARAM(0),
                );
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
