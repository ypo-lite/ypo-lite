//! Spike S14, the git plan's **GS1** (`docs/design/git-plan.md`, G1–G3): how a
//! badge is drawn on a row's icon, and which badges can be read there. See
//! `docs/spikes.md`.
//!
//! ```text
//! s14-badges [icon-file...]
//! ```
//!
//! The app's own list control, with made-up rows (nothing on disk is listed
//! or changed, and git is not run): every state on files of one type, on
//! folders and on other types, ghost rows, clean rows, and the two-symbol git
//! column. Icon files given (`.ico`, `.exe`, `.dll`) are read, and add a set
//! of badges made of them.
//!
//! | Key | Changes |
//! | --- | --- |
//! | `0` `1` `2` `3` | The method: no badge; **A** composed images; **B** overlays of the image list; **C** drawn after the row |
//! | `S` | The badges: shapes, one shape for all, catalog glyphs, the files given |
//! | `+` `-` | The badge's size |
//! | `H` | Its edge |
//! | `F` | A folder's badge |
//! | `G` | How a ghost row's icon is faded |
//! | `I` | The icons' size (what a larger display scaling would use) |
//! | `T` | Light, dark |
//! | `C` | The git column's symbols: shown, or not |
//! | `P` | Times the repainting with each method |
//!
//! Shift reverses `S`, `H`, `F`, `G` and `I`.
//!
//! Spike limits: icons larger than the system's small ones are scaled down
//! from its large ones; the header's text stays dark in the dark theme; a
//! move to a monitor of another scaling does not change the icons' size.

#![windows_subsystem = "windows"]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::time::Instant;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, AlphaBlend, BI_RGB, BITMAPINFO,
    BITMAPINFOHEADER, BLENDFUNCTION, COLOR_WINDOW, COLOR_WINDOWTEXT, CreateCompatibleDC,
    CreateDIBSection, CreateFontIndirectW, CreateFontW, DIB_RGB_COLORS, DT_CENTER, DT_NOCLIP,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, FONT_CHARSET,
    FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, GdiFlush, GetObjectW, GetSysColor, HDC, HFONT,
    InvalidateRect, LOGFONTW, RDW_ERASE, RDW_INVALIDATE, RDW_UPDATENOW, RedrawWindow, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Controls::{
    CDDS_ITEMPOSTPAINT, CDDS_ITEMPREPAINT, CDDS_PREPAINT, CDDS_SUBITEM, CDRF_DODEFAULT,
    CDRF_NEWFONT, CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, CDRF_NOTIFYSUBITEMDRAW, HIMAGELIST,
    ILC_COLOR32, ILC_MASK, ILD_TRANSPARENT, ImageList_Create, ImageList_Destroy, ImageList_GetIcon,
    ImageList_GetIconSize, ImageList_ReplaceIcon, ImageList_SetOverlayImage,
    LIST_VIEW_ITEM_STATE_FLAGS, LVIF_IMAGE, LVIF_STATE, LVIF_TEXT, LVIR_ICON, LVIS_CUT,
    LVIS_OVERLAYMASK, LVIS_SELECTED, LVITEMW, LVM_GETHEADER, LVM_GETITEMRECT, LVM_GETSUBITEMRECT,
    LVM_GETTOOLTIPS, LVM_SETBKCOLOR, LVM_SETCALLBACKMASK, LVM_SETIMAGELIST, LVM_SETITEMSTATE,
    LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVN_GETDISPINFOW, LVN_KEYDOWN, LVSIL_SMALL,
    NM_CUSTOMDRAW, NMHDR, NMLVCUSTOMDRAW, NMLVDISPINFOW, NMLVKEYDOWN, SB_SETTEXTW,
    STATUSCLASSNAMEW, SetWindowTheme,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_ADD, VK_NUMPAD0, VK_OEM_MINUS, VK_OEM_PLUS, VK_SHIFT, VK_SUBTRACT,
};
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_LARGEICON, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGSI_ICONLOCATION,
    SHGetFileInfoW, SHGetStockIconInfo, SHSTOCKICONINFO, SIID_LINK,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CW_USEDEFAULT, CreateWindowExW, GetClientRect, GetWindowRect, MB_OK, MessageBoxW, MoveWindow,
    PostMessageW, SW_SHOW, SWP_NOACTIVATE, SWP_NOZORDER, SendMessageW, SetWindowPos, ShowWindow,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CREATE, WM_DESTROY, WM_DPICHANGED, WM_NOTIFY,
    WM_SETFOCUS, WM_SETFONT, WM_SIZE, WM_THEMECHANGED, WS_CHILD, WS_CLIPCHILDREN,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};
use windows::core::{HSTRING, PCWSTR, PWSTR, Result, w};
use y_core::icon::Icon;
use y_core::window::{self, WindowHandler, WindowSpec};
use y_plore::dark::{AppMode, UxDark};
use y_plore::icons::{IconIndex, system_image_list_small};
use y_plore::look::Catalog;
use y_plore::ui::{
    COLUMN_GIT, COLUMN_MODIFIED, COLUMN_NAME, COLUMN_SIZE, FileList, message_font, scale, wide,
};
use y_plore::vcs::marks::{self, Shape};
use y_plore::vcs::status::{Priority, State};

/// A key, posted by the list's notification: `wParam` is the virtual key.
const WM_KEY: u32 = WM_APP + 1;

/// Repaints timed per method.
const REPAINTS: u32 = 200;

const METHODS: [&str; 4] = [
    "no badge",
    "A: composed images",
    "B: image list overlays",
    "C: drawn after the row",
];
const EDGES: [&str; 5] = [
    "none",
    "ring in the window's colour",
    "white ring",
    "black ring",
    "white disc",
];
const FOLDERS: [&str; 3] = ["as a file's", "smaller", "hollow"];
const FADES: [&str; 3] = ["the list's (LVIS_CUT)", "our own", "not faded"];
/// 0: the system's small icons.
const SIZES: [i32; 5] = [0, 16, 20, 24, 32];
const SHAPE_SETS: [&str; 6] = [
    "the plan's shapes",
    "the plan's, a check for staged",
    "one dot (colour alone)",
    "one square (colour alone)",
    "catalog glyphs, set 1",
    "catalog glyphs, set 2",
];

/// The catalog glyphs of the two sets, by state, in [`State::ALL`]'s order
/// once looked up with [`glyph_name`].
fn glyph_name(set: usize, state: State) -> &'static str {
    let names = match state {
        State::Conflict => ["flag", "settings"],
        State::Deleted => ["lock", "package"],
        State::Modified => ["star", "code"],
        State::Renamed => ["tag", "book"],
        State::Staged => ["heart", "home"],
        State::Untracked => ["cloud", "download"],
        State::Ignored => ["globe", "document"],
    };
    names[set]
}

#[derive(Clone, Copy)]
struct Settings {
    method: usize,
    shapes: usize,
    /// The badge's side in pixels on a 16 px icon.
    badge: i32,
    edge: usize,
    folder: usize,
    fade: usize,
    size: usize,
    dark: bool,
    column: bool,
}

struct Row {
    /// NUL-terminated.
    name: Vec<u16>,
    folder: bool,
    /// Windows' shortcut arrow is on the icon, lower left.
    arrow: bool,
    /// Deleted: no longer on disk.
    ghost: bool,
    /// Staged, then not staged.
    states: [Option<State>; 2],
    /// In the system image list (the small and large lists share it).
    icon: i32,
}

/// A picture of straight-alpha `0xAARRGGBB` words, square.
#[derive(Clone)]
struct Picture {
    side: i32,
    pixels: Vec<u32>,
}

/// An image of our list, for method A, or a base image.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ImageKey {
    icon: i32,
    arrow: bool,
    faded: bool,
    /// The badge composed in, and whether it is a folder's.
    badge: Option<(State, bool)>,
}

struct Spike {
    list: HWND,
    status: HWND,
    dpi: u32,
    font: HFONT,
    strike: HFONT,
    ux: UxDark,
    settings: Settings,
    rows: Vec<Row>,
    catalog: Catalog,
    /// Icon files given on the command line.
    files: Vec<String>,
    images: HIMAGELIST,
    /// The images' side, in pixels.
    side: i32,
    slots: HashMap<ImageKey, i32>,
    count: i32,
    badges: HashMap<(State, bool), Picture>,
    /// The git column's symbols, as drawn.
    symbols: HashMap<State, Picture>,
    text: Vec<u16>,
}

thread_local! {
    // Not in the window's handler: the list sends notifications while we send
    // it messages. No borrow is held across such a message.
    static SPIKE: RefCell<Option<Spike>> = const { RefCell::new(None) };
}

fn with<T>(work: impl FnOnce(&mut Spike) -> T) -> Option<T> {
    SPIKE.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(work))
}

fn send(hwnd: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: messages to our own windows and controls.
    unsafe { SendMessageW(hwnd, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

// ---------------------------------------------------------------- the rows

fn rows() -> Vec<Row> {
    use State::{Conflict, Deleted, Ignored, Modified, Renamed, Staged, Untracked};
    let cases: [(&str, [Option<State>; 2]); 10] = [
        ("modified", [None, Some(Modified)]),
        ("staged", [Some(Staged), None]),
        ("staged then modified", [Some(Staged), Some(Modified)]),
        ("untracked", [None, Some(Untracked)]),
        ("renamed", [Some(Renamed), None]),
        ("conflict", [Some(Conflict), Some(Conflict)]),
        ("deleted, not staged", [None, Some(Deleted)]),
        ("deletion staged", [Some(Deleted), None]),
        ("ignored", [None, Some(Ignored)]),
        ("clean", [None, None]),
    ];
    let mut lookup = IconIndex::new(false);
    let mut row = |name: &str, folder: bool, arrow: bool, ghost: bool, states| {
        let text: Vec<u16> = name.encode_utf16().collect();
        let attributes = if folder {
            FILE_ATTRIBUTE_DIRECTORY.0
        } else {
            FILE_ATTRIBUTE_NORMAL.0
        };
        let icon = lookup.index(&[], &text, attributes);
        Row {
            name: text.into_iter().chain(Some(0)).collect(),
            folder,
            arrow,
            ghost,
            states,
            icon,
        }
    };
    let gone = |states: [Option<State>; 2]| states.contains(&Some(Deleted));
    let mut rows = Vec::new();
    // Folders first, as in the list.
    for (what, states) in cases {
        let name = format!("folder, {what}");
        rows.push(row(&name, true, false, gone(states), states));
    }
    rows.push(row(
        "folder holding a deletion",
        true,
        false,
        false,
        [None, Some(Deleted)],
    ));
    // One type for every state: only the badge differs.
    for (what, states) in cases {
        let name = format!("{what}.rs");
        rows.push(row(&name, false, false, gone(states), states));
    }
    for extension in [
        "md", "txt", "exe", "png", "zip", "pdf", "html", "json", "dll",
    ] {
        for (what, states) in &cases[..6] {
            let name = format!("{what}.{extension}");
            rows.push(row(&name, false, false, false, *states));
        }
    }
    for (what, states) in &cases[..6] {
        let name = format!("shortcut, {what}.exe");
        rows.push(row(&name, false, true, false, *states));
    }
    // A long, mostly clean list, to scroll.
    for at in 0..2000usize {
        let (what, states) = if at % 7 == 0 {
            cases[at / 7 % 6]
        } else {
            cases[9]
        };
        let name = format!("{what} {at:04}.{}", ["rs", "md", "txt", "toml"][at % 4]);
        rows.push(row(&name, false, false, false, states));
    }
    rows
}

/// The state the badge on the icon shows: the most urgent of both sides.
fn overlay_state(states: [Option<State>; 2]) -> Option<State> {
    let priority = Priority::default();
    priority
        .order()
        .iter()
        .copied()
        .find(|&state| states.contains(&Some(state)))
}

// ---------------------------------------------------------------- pictures

/// `over` on `under`, straight alpha.
fn blend_pixel(under: u32, over: u32) -> u32 {
    let top = over >> 24;
    let bottom = (under >> 24) * (255 - top);
    let top = top * 255;
    let both = top + bottom;
    if both == 0 {
        return 0;
    }
    let channel = |shift: u32| {
        let sum = ((over >> shift) & 0xFF) * top + ((under >> shift) & 0xFF) * bottom;
        ((sum + both / 2) / both) << shift
    };
    ((both + 127) / 255) << 24 | channel(16) | channel(8) | channel(0)
}

impl Picture {
    fn of_coverage(side: i32, coverage: &[u8], rgb: u32) -> Self {
        let pixels = coverage
            .iter()
            .map(|&alpha| u32::from(alpha) << 24 | rgb)
            .collect();
        Self { side, pixels }
    }

    /// Draws `over` with its top left corner at (`x`, `y`); what is outside
    /// is left out.
    fn paste(&mut self, over: &Picture, x: i32, y: i32) {
        for row in 0..over.side {
            for column in 0..over.side {
                let (at_x, at_y) = (x + column, y + row);
                if (0..self.side).contains(&at_x) && (0..self.side).contains(&at_y) {
                    let at = (at_y * self.side + at_x) as usize;
                    let from = (row * over.side + column) as usize;
                    self.pixels[at] = blend_pixel(self.pixels[at], over.pixels[from]);
                }
            }
        }
    }

    /// The same, `margin` larger on every side, over a ring that follows its
    /// outline.
    fn ringed(&self, margin: i32, rgb: u32) -> Picture {
        let side = self.side + 2 * margin;
        let alpha_at = |x: i32, y: i32| {
            if (0..self.side).contains(&x) && (0..self.side).contains(&y) {
                self.pixels[(y * self.side + x) as usize] >> 24
            } else {
                0
            }
        };
        let mut ring = Vec::with_capacity((side * side) as usize);
        for y in 0..side {
            for x in 0..side {
                let mut most = 0;
                for down in -margin..=margin {
                    for across in -margin..=margin {
                        if across * across + down * down <= margin * margin + margin / 2 {
                            most = most.max(alpha_at(x - margin + across, y - margin + down));
                        }
                    }
                }
                ring.push(most << 24 | rgb);
            }
        }
        let mut out = Picture { side, pixels: ring };
        out.paste(self, margin, margin);
        out
    }

    /// The same on a disc `margin` larger on every side.
    fn on_disc(&self, margin: i32, rgb: u32) -> Picture {
        let side = self.side + 2 * margin;
        let disc = coverage_of(side as usize, |x, y| {
            (x - 0.5) * (x - 0.5) + (y - 0.5) * (y - 0.5) <= 0.25
        });
        let mut out = Picture::of_coverage(side, &disc, rgb);
        out.paste(self, margin, margin);
        out
    }

    /// Only the outline, `stroke` pixels wide.
    fn hollow(&self, stroke: i32) -> Picture {
        let side = self.side;
        let mut inner: Vec<u32> = self.pixels.iter().map(|p| p >> 24).collect();
        for _ in 0..stroke {
            let before = inner.clone();
            let at = |x: i32, y: i32| {
                if (0..side).contains(&x) && (0..side).contains(&y) {
                    before[(y * side + x) as usize]
                } else {
                    0
                }
            };
            for y in 0..side {
                for x in 0..side {
                    inner[(y * side + x) as usize] = at(x, y)
                        .min(at(x - 1, y))
                        .min(at(x + 1, y))
                        .min(at(x, y - 1))
                        .min(at(x, y + 1));
                }
            }
        }
        let pixels = self
            .pixels
            .iter()
            .zip(inner)
            .map(|(&pixel, inside)| (pixel >> 24).saturating_sub(inside) << 24 | pixel & 0xFF_FFFF)
            .collect();
        Picture { side, pixels }
    }

    fn faded(mut self) -> Picture {
        for pixel in &mut self.pixels {
            *pixel = ((*pixel >> 24) * 45 / 100) << 24 | *pixel & 0xFF_FFFF;
        }
        self
    }

    fn icon(&self) -> Option<Icon> {
        Icon::from_pixels(self.side, &self.pixels)
    }

    /// Blends it on `hdc` at (`x`, `y`), as the app's git column does.
    fn blend_on(&self, hdc: HDC, x: i32, y: i32) {
        let size = self.side;
        let info = dib_info(size);
        // `AlphaBlend` takes colours already multiplied by the alpha.
        let ready: Vec<u32> = self
            .pixels
            .iter()
            .map(|&pixel| {
                let alpha = pixel >> 24;
                let part = |shift: u32| (((pixel >> shift) & 0xFF) * alpha / 255) << shift;
                alpha << 24 | part(16) | part(8) | part(0)
            })
            .collect();
        // SAFETY: a DIB section of `size`² words, filled with as many, and a
        // DC of ours; both freed here.
        unsafe {
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                return;
            };
            if !bits.is_null() {
                std::ptr::copy_nonoverlapping(ready.as_ptr(), bits.cast::<u32>(), ready.len());
                let source = CreateCompatibleDC(Some(hdc));
                let old = SelectObject(source, bitmap.into());
                let function = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };
                let _ = AlphaBlend(hdc, x, y, size, size, source, 0, 0, size, size, function);
                SelectObject(source, old);
                let _ = DeleteDC(source);
            }
            let _ = DeleteObject(bitmap.into());
        }
    }
}

fn dib_info(side: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: side,
            biHeight: -side,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// How much of each pixel of a `side`×`side` picture lies where `inside` says
/// (of the unit square).
fn coverage_of(side: usize, inside: impl Fn(f32, f32) -> bool) -> Vec<u8> {
    const SAMPLES: usize = 4;
    let step = 1.0 / (side * SAMPLES) as f32;
    let mut pixels = Vec::with_capacity(side * side);
    for row in 0..side {
        for column in 0..side {
            let mut hits = 0;
            for down in 0..SAMPLES {
                for across in 0..SAMPLES {
                    let x = ((column * SAMPLES + across) as f32 + 0.5) * step;
                    let y = ((row * SAMPLES + down) as f32 + 0.5) * step;
                    hits += usize::from(inside(x, y));
                }
            }
            pixels.push((hits * 255 / (SAMPLES * SAMPLES)) as u8);
        }
    }
    pixels
}

/// A check mark, which the app has not got: two strokes.
fn check(side: usize) -> Vec<u8> {
    let near = |(x, y): (f32, f32), (ax, ay): (f32, f32), (bx, by): (f32, f32)| {
        let (dx, dy) = (bx - ax, by - ay);
        let along = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        let (off_x, off_y) = (x - ax - along * dx, y - ay - along * dy);
        off_x * off_x + off_y * off_y <= 0.13 * 0.13
    };
    coverage_of(side, |x, y| {
        near((x, y), (0.14, 0.52), (0.40, 0.78)) || near((x, y), (0.40, 0.78), (0.86, 0.24))
    })
}

/// The glyph of the icon font, `side` high, as the app's list draws glyphs.
fn glyph_coverage(glyph: char, side: i32) -> Option<Vec<u8>> {
    let info = dib_info(side);
    let face = wide(icon_face());
    let mut text: Vec<u16> = glyph.encode_utf16(&mut [0; 2]).to_vec();
    let mut area = RECT {
        left: 0,
        top: 0,
        right: side,
        bottom: side,
    };
    // SAFETY: a DIB section of `side`² pixels, which starts black, with a DC
    // and a font of ours; read after a flush, and all freed here.
    unsafe {
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(
            -side,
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
            ANTIALIASED_QUALITY,
            0,
            PCWSTR(face.as_ptr()),
        );
        let old_bitmap = SelectObject(dc, bitmap.into());
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        DrawTextW(
            dc,
            &mut text,
            &mut area,
            DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX | DT_NOCLIP,
        );
        let _ = GdiFlush();
        let pixels = (!bits.is_null()).then(|| {
            std::slice::from_raw_parts(bits.cast::<u32>(), (side * side) as usize)
                .iter()
                .map(|pixel| (pixel >> 8) as u8)
                .collect()
        });
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

/// Segoe Fluent Icons is Windows 11's; GDI would silently take another face
/// on Windows 10, which the app tests for and this spike does not.
fn icon_face() -> &'static str {
    "Segoe Fluent Icons"
}

// ---------------------------------------------------------------- the spike

impl Spike {
    fn shape_set_name(&self, set: usize) -> String {
        match SHAPE_SETS.get(set) {
            Some(name) => (*name).to_string(),
            None => format!("icon {}", self.files[set - SHAPE_SETS.len()]),
        }
    }

    fn window_colors(&self) -> (COLORREF, COLORREF) {
        if self.settings.dark {
            (COLORREF(0x0020_2020), COLORREF(0x00F0_F0F0))
        } else {
            // SAFETY: plain system colour queries.
            unsafe {
                (
                    COLORREF(GetSysColor(COLOR_WINDOW)),
                    COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
                )
            }
        }
    }

    /// The symbol of `state`, `side` pixels, in the badges chosen.
    fn symbol(&self, state: State, side: i32) -> Picture {
        let dark = self.settings.dark;
        let (mut shape, color) = marks::mark(state);
        let rgb = color
            .and_then(|name| self.catalog.color(name))
            .map_or(if dark { 0x9A_9A9A } else { 0x76_7676 }, |c| c.rgb(dark));
        let size = side.max(1) as usize;
        let drawn = |shape| Picture::of_coverage(side, &marks::coverage(shape, size), rgb);
        match self.settings.shapes {
            0 => drawn(shape),
            1 if state == State::Staged => Picture::of_coverage(side, &check(size), rgb),
            1 => drawn(shape),
            2 | 3 => {
                shape = if self.settings.shapes == 2 {
                    Shape::Dot
                } else {
                    Shape::Square
                };
                drawn(shape)
            }
            set @ (4 | 5) => {
                let glyph = match self.catalog.icon(glyph_name(set - 4, state)) {
                    Some(y_plore::look::Source::Glyph(glyph)) => *glyph,
                    _ => '?',
                };
                match glyph_coverage(glyph, side) {
                    Some(coverage) => Picture::of_coverage(side, &coverage, rgb),
                    None => drawn(shape),
                }
            }
            // An icon file, as it is: the same for every state.
            set => Icon::extract(&self.files[set - SHAPE_SETS.len()], 0, side)
                .and_then(|icon| icon.to_straight_pixels(side))
                .map_or_else(|| drawn(shape), |pixels| Picture { side, pixels }),
        }
    }

    /// The badge on an icon: its size, a folder's variant, its edge.
    fn badge(&mut self, state: State, folder: bool) -> Picture {
        if let Some(found) = self.badges.get(&(state, folder)) {
            return found.clone();
        }
        let mut side = (self.settings.badge * self.side + 8) / 16;
        if folder && self.settings.folder == 1 {
            side = (side * 3 / 4).max(4);
        }
        let mut picture = self.symbol(state, side);
        if folder && self.settings.folder == 2 {
            picture = picture.hollow((side / 8).max(1));
        }
        let margin = (self.side / 16).max(1);
        let window = {
            let [red, green, blue, _] = self.window_colors().0.0.to_le_bytes();
            u32::from_be_bytes([0, red, green, blue])
        };
        picture = match self.settings.edge {
            1 => picture.ringed(margin, window),
            2 => picture.ringed(margin, 0xFF_FFFF),
            3 => picture.ringed(margin, 0),
            4 => picture.on_disc((side / 6).max(1), 0xFF_FFFF),
            _ => picture,
        };
        self.badges.insert((state, folder), picture.clone());
        picture
    }

    /// The icon of a row without a badge.
    fn base(&self, icon: i32, arrow: bool, faded: bool) -> Option<Picture> {
        let side = self.side;
        let (mut width, mut height) = (16, 16);
        // SAFETY: the system's list, its size asked.
        let _ = unsafe {
            ImageList_GetIconSize(
                system_image_list_small(),
                Some(&mut width),
                Some(&mut height),
            )
        };
        let source = if side > width {
            system_image_list_large()
        } else {
            system_image_list_small()
        };
        // SAFETY: a system list; the icon made is ours to destroy.
        let icon = unsafe {
            let icon = ImageList_GetIcon(source, icon, ILD_TRANSPARENT);
            (!icon.is_invalid()).then(|| Icon::from_raw(icon.0 as isize))
        }?;
        let mut picture = Picture {
            side,
            pixels: icon.to_straight_pixels(side)?,
        };
        if arrow && let Some(arrow) = shortcut_arrow(side) {
            picture.paste(&arrow, 0, 0);
        }
        Some(if faded { picture.faded() } else { picture })
    }

    fn add(&mut self, picture: &Picture) -> i32 {
        let Some(icon) = picture.icon() else {
            return 0;
        };
        // SAFETY: our own list and a live icon, which it copies.
        let slot = unsafe { ImageList_ReplaceIcon(self.images, -1, icon.handle()) };
        self.count = self.count.max(slot + 1);
        slot
    }

    fn slot(&mut self, key: ImageKey) -> i32 {
        if let Some(&slot) = self.slots.get(&key) {
            return slot;
        }
        let Some(mut picture) = self.base(key.icon, key.arrow, key.faded) else {
            return 0;
        };
        if let Some((state, folder)) = key.badge {
            let badge = self.badge(state, folder);
            let at = self.side - badge.side;
            picture.paste(&badge, at, at);
        }
        let slot = self.add(&picture);
        self.slots.insert(key, slot);
        slot
    }

    /// The overlay's number of a state, 1 to 14: files', then folders'. An
    /// image list has 15.
    fn overlay(state: State, folder: bool) -> usize {
        let at = State::ALL.iter().position(|&s| s == state).unwrap_or(0);
        1 + at + if folder { State::ALL.len() } else { 0 }
    }

    /// A new image list for the settings; the old one, to destroy once the
    /// control has the new one.
    fn new_images(&mut self) -> HIMAGELIST {
        let old = self.images;
        let wanted = SIZES[self.settings.size];
        let (mut width, mut height) = (16, 16);
        // SAFETY: the system's list, its size asked; a list of our own.
        self.images = unsafe {
            let _ = ImageList_GetIconSize(
                system_image_list_small(),
                Some(&mut width),
                Some(&mut height),
            );
            self.side = if wanted == 0 { width } else { wanted };
            ImageList_Create(self.side, self.side, ILC_COLOR32 | ILC_MASK, 64, 64)
        };
        self.slots.clear();
        self.badges.clear();
        self.symbols.clear();
        self.count = 0;
        if self.settings.method == 2 {
            for folder in [false, true] {
                for state in State::ALL {
                    // A full-size image, empty but for the badge.
                    let side = self.side;
                    let mut whole = Picture {
                        side,
                        pixels: vec![0; (side * side) as usize],
                    };
                    let badge = self.badge(state, folder);
                    let at = side - badge.side;
                    whole.paste(&badge, at, at);
                    let slot = self.add(&whole);
                    // SAFETY: an image of our own list.
                    let _ = unsafe {
                        ImageList_SetOverlayImage(
                            self.images,
                            slot,
                            Self::overlay(state, folder) as i32,
                        )
                    };
                }
            }
        }
        old
    }

    fn describe(&self) -> String {
        let s = &self.settings;
        format!(
            "{}  |  {}  |  badge {} px, edge: {}  |  folder: {}  |  ghost: {}  |  icons {} px{}  |  {} images",
            METHODS[s.method],
            self.shape_set_name(s.shapes),
            (s.badge * self.side + 8) / 16,
            EDGES[s.edge],
            FOLDERS[s.folder],
            FADES[s.fade],
            self.side,
            if s.size == 0 { " (system)" } else { "" },
            self.count,
        )
    }

    fn on_dispinfo(&mut self, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVDISPINFOW for this code.
        let info = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
        let item = &mut info.item;
        let at = item.iItem as usize;
        let Some(row) = self.rows.get(at) else {
            return;
        };
        let (icon, arrow, folder, ghost) = (row.icon, row.arrow, row.folder, row.ghost);
        let state = overlay_state(row.states);
        let method = self.settings.method;
        if item.mask.contains(LVIF_STATE) {
            let mut bits = 0;
            if method == 2
                && let Some(state) = state
            {
                bits |= (Self::overlay(state, folder) as u32) << 8;
            }
            if ghost && self.settings.fade == 0 {
                bits |= LVIS_CUT.0;
            }
            item.state = LIST_VIEW_ITEM_STATE_FLAGS(bits);
            item.stateMask = LIST_VIEW_ITEM_STATE_FLAGS(LVIS_OVERLAYMASK.0 | LVIS_CUT.0);
        }
        if item.mask.contains(LVIF_IMAGE) {
            item.iImage = self.slot(ImageKey {
                icon,
                arrow,
                faded: ghost && self.settings.fade == 1,
                badge: state.filter(|_| method == 1).map(|state| (state, folder)),
            });
        }
        if !item.mask.contains(LVIF_TEXT) {
            return;
        }
        let row = &self.rows[at];
        if item.iSubItem == COLUMN_NAME {
            item.pszText = PWSTR(row.name.as_ptr() as *mut u16);
            return;
        }
        let text = match item.iSubItem {
            COLUMN_MODIFIED if !row.ghost => "2026-11-28 09:40",
            COLUMN_SIZE if !row.ghost && !row.folder => "12 KB",
            _ => "",
        };
        self.text.clear();
        self.text.extend(text.encode_utf16().chain(Some(0)));
        item.pszText = PWSTR(self.text.as_mut_ptr());
    }

    fn on_custom_draw(&mut self, lparam: LPARAM) -> LRESULT {
        // SAFETY: a list view sends an NMLVCUSTOMDRAW with this code.
        let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
        let stage = draw.nmcd.dwDrawStage;
        let at = draw.nmcd.dwItemSpec;
        let column = draw.iSubItem;
        let answer = if stage == CDDS_PREPAINT {
            CDRF_NOTIFYITEMDRAW
        } else if stage == CDDS_ITEMPREPAINT {
            CDRF_NOTIFYSUBITEMDRAW
        } else if stage.0 == CDDS_ITEMPREPAINT.0 | CDDS_SUBITEM.0 {
            // A ghost's name is dimmed and struck through.
            let ghost = self.rows.get(at).is_some_and(|row| row.ghost);
            let struck = ghost && column == COLUMN_NAME;
            let font = if struck { self.strike } else { self.font };
            // SAFETY: the DC the control draws the cell with, our own fonts.
            unsafe { SelectObject(draw.nmcd.hdc, font.into()) };
            draw.clrText = if ghost {
                COLORREF(if self.settings.dark {
                    0x0080_8080
                } else {
                    0x008A_8A8A
                })
            } else {
                self.window_colors().1
            };
            CDRF_NEWFONT | CDRF_NOTIFYPOSTPAINT
        } else if stage.0 == CDDS_ITEMPOSTPAINT.0 | CDDS_SUBITEM.0 {
            if column == COLUMN_NAME && self.settings.method == 3 {
                self.draw_badge(draw.nmcd.hdc, at);
            }
            if column == COLUMN_GIT && self.settings.column {
                self.draw_column(draw.nmcd.hdc, at);
            }
            CDRF_DODEFAULT
        } else {
            CDRF_DODEFAULT
        };
        LRESULT(answer as isize)
    }

    /// Method C.
    fn draw_badge(&mut self, hdc: HDC, at: usize) {
        let Some(row) = self.rows.get(at) else {
            return;
        };
        let folder = row.folder;
        let Some(state) = overlay_state(row.states) else {
            return;
        };
        let mut icon = RECT {
            left: LVIR_ICON as i32,
            ..Default::default()
        };
        if send(self.list, LVM_GETITEMRECT, at, &mut icon as *mut _ as isize) == 0 {
            return;
        }
        let badge = self.badge(state, folder);
        let top = icon.top + (icon.bottom - icon.top - self.side) / 2;
        let corner = self.side - badge.side;
        badge.blend_on(hdc, icon.left + corner, top + corner);
    }

    /// The git column's two places, as `ui/gitcolumn.rs` lays them out.
    fn draw_column(&mut self, hdc: HDC, at: usize) {
        let Some(states) = self.rows.get(at).map(|row| row.states) else {
            return;
        };
        let mut cell = RECT {
            left: 0, // LVIR_BOUNDS
            top: COLUMN_GIT,
            ..Default::default()
        };
        if send(
            self.list,
            LVM_GETSUBITEMRECT,
            at,
            &mut cell as *mut _ as isize,
        ) == 0
        {
            return;
        }
        let (size, place) = (scale(10, self.dpi), scale(16, self.dpi));
        let first = (cell.left + (cell.right - cell.left - 2 * place) / 2).max(cell.left);
        let top = cell.top + (cell.bottom - cell.top - size) / 2;
        for (side, state) in (0i32..).zip(states) {
            let left = first + side * place + (place - size) / 2;
            if let Some(state) = state
                && left + size <= cell.right
            {
                if !self.symbols.contains_key(&state) {
                    let drawn = self.symbol(state, size);
                    self.symbols.insert(state, drawn);
                }
                self.symbols[&state].blend_on(hdc, left, top);
            }
        }
    }
}

fn system_image_list_large() -> HIMAGELIST {
    let mut info = SHFILEINFOW::default();
    // SAFETY: the name is a NUL-terminated literal, `info` a valid buffer.
    let list = unsafe {
        SHGetFileInfoW(
            w!(".txt"),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_SYSICONINDEX | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES,
        )
    };
    HIMAGELIST(list as _)
}

fn shortcut_arrow(side: i32) -> Option<Picture> {
    let mut info = SHSTOCKICONINFO {
        cbSize: size_of::<SHSTOCKICONINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: a structure of the size given; only where the icon is.
    unsafe { SHGetStockIconInfo(SIID_LINK, SHGSI_ICONLOCATION, &mut info) }.ok()?;
    let end = info.szPath.iter().position(|&c| c == 0)?;
    let file = String::from_utf16_lossy(&info.szPath[..end]);
    let pixels = Icon::extract(&file, info.iIcon, side)?.to_straight_pixels(side)?;
    Some(Picture { side, pixels })
}

// ---------------------------------------------------------------- the window

/// Makes the images again and shows the list with them, in the theme chosen.
fn refresh() {
    let Some((list, status, old, new, colors)) = with(|spike| {
        let old = spike.new_images();
        (
            spike.list,
            spike.status,
            old,
            spike.images,
            spike.window_colors(),
        )
    }) else {
        return;
    };
    send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, new.0);
    if !old.is_invalid() {
        // SAFETY: our own list, which the control no longer has.
        let _ = unsafe { ImageList_Destroy(Some(old)) };
    }
    let (window, text) = colors;
    send(list, LVM_SETBKCOLOR, 0, window.0 as isize);
    send(list, LVM_SETTEXTBKCOLOR, 0, window.0 as isize);
    send(list, LVM_SETTEXTCOLOR, 0, text.0 as isize);
    // The row height follows the images once the font is set again.
    if let Some(font) = with(|spike| spike.font) {
        send(list, WM_SETFONT, font.0 as usize, 1);
    }
    // SAFETY: repaint our own child.
    let _ = unsafe { InvalidateRect(Some(list), None, true) };
    // SAFETY: repaint our own child at once, so the count below is right.
    let _ = unsafe { RedrawWindow(Some(list), None, None, RDW_UPDATENOW) };
    show_status(status);
}

fn show_status(status: HWND) {
    if let Some(text) = with(|spike| spike.describe()) {
        let text = wide(&text);
        send(status, SB_SETTEXTW, 0, text.as_ptr() as isize);
    }
}

fn set_theme(hwnd: HWND, list: HWND) {
    let Some(dark) = with(|spike| {
        let dark = spike.settings.dark;
        spike.ux.set_app_mode(if dark {
            AppMode::ForceDark
        } else {
            AppMode::ForceLight
        });
        spike.ux.allow_for_window(list, dark);
        dark
    }) else {
        return;
    };
    let theme = |control: HWND, dark_name: &str, light_name: &str| {
        let name = wide(if dark { dark_name } else { light_name });
        // SAFETY: our own control; a NUL-terminated name.
        unsafe {
            let _ = SetWindowTheme(control, PCWSTR(name.as_ptr()), PCWSTR::null());
            SendMessageW(control, WM_THEMECHANGED, None, None);
        }
    };
    theme(list, "DarkMode_Explorer", "Explorer");
    let header = HWND(send(list, LVM_GETHEADER, 0, 0) as _);
    theme(header, "DarkMode_ItemsView", "ItemsView");
    let tooltips = HWND(send(list, LVM_GETTOOLTIPS, 0, 0) as _);
    if !tooltips.is_invalid() {
        theme(tooltips, "DarkMode_Explorer", "Explorer");
    }
    let value = windows::core::BOOL::from(dark);
    // SAFETY: our own window; the attribute takes a BOOL of that size.
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&raw const value).cast(),
            size_of_val(&value) as u32,
        )
    };
}

/// `at` moved by one in a ring of `count`.
fn step(at: usize, count: usize, back: bool) -> usize {
    (at + if back { count - 1 } else { 1 }) % count
}

fn on_key(hwnd: HWND, key: u16) {
    // SAFETY: only reads the keyboard's state.
    let back = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
    if key == u16::from(b'P') {
        measure(hwnd);
        return;
    }
    let changed = with(|spike| {
        let sets = SHAPE_SETS.len() + spike.files.len();
        let s = &mut spike.settings;
        let numpad = |digit: u16| key == VK_NUMPAD0.0 + digit;
        if let Some(method) =
            (0..4u16).find(|&digit| key == u16::from(b'0') + digit || numpad(digit))
        {
            s.method = usize::from(method);
        } else if key == u16::from(b'S') {
            s.shapes = step(s.shapes, sets, back);
        } else if key == u16::from(b'H') {
            s.edge = step(s.edge, EDGES.len(), back);
        } else if key == u16::from(b'F') {
            s.folder = step(s.folder, FOLDERS.len(), back);
        } else if key == u16::from(b'G') {
            s.fade = step(s.fade, FADES.len(), back);
        } else if key == u16::from(b'I') {
            s.size = step(s.size, SIZES.len(), back);
        } else if key == u16::from(b'T') {
            s.dark = !s.dark;
        } else if key == u16::from(b'C') {
            s.column = !s.column;
        } else if key == VK_OEM_PLUS.0 || key == VK_ADD.0 {
            s.badge = (s.badge + 1).min(14);
        } else if key == VK_OEM_MINUS.0 || key == VK_SUBTRACT.0 {
            s.badge = (s.badge - 1).max(5);
        } else {
            return None;
        }
        Some((spike.list, key == u16::from(b'T')))
    })
    .flatten();
    if let Some((list, theme)) = changed {
        if theme {
            set_theme(hwnd, list);
        }
        refresh();
    }
}

/// Repaints the rows shown [`REPAINTS`] times with each method, and says how
/// long one repaint took.
fn measure(hwnd: HWND) {
    let Some((list, chosen)) = with(|spike| (spike.list, spike.settings.method)) else {
        return;
    };
    let repaint = || {
        // SAFETY: our own child.
        let _ = unsafe {
            RedrawWindow(
                Some(list),
                None,
                None,
                RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW,
            )
        };
    };
    let mut report = format!("One repaint of the rows shown (average of {REPAINTS}):\r\n\r\n");
    for (method, name) in METHODS.iter().enumerate() {
        with(|spike| spike.settings.method = method);
        refresh();
        repaint();
        let started = Instant::now();
        for _ in 0..REPAINTS {
            repaint();
        }
        // SAFETY: no arguments.
        let _ = unsafe { GdiFlush() };
        let each = started.elapsed().as_secs_f64() * 1000.0 / f64::from(REPAINTS);
        let images = with(|spike| spike.count).unwrap_or(0);
        report.push_str(&format!("{name}: {each:.2} ms, {images} images\r\n"));
    }
    with(|spike| spike.settings.method = chosen);
    refresh();
    if let Some(described) = with(|spike| spike.describe()) {
        report.push_str(&format!("\r\n{described}\r\n\r\nCtrl+C copies this text."));
    }
    // SAFETY: our own window and NUL-terminated strings; no state is borrowed
    // while its loop runs.
    unsafe {
        MessageBoxW(
            Some(hwnd),
            &HSTRING::from(report),
            w!("s14-badges: repainting"),
            MB_OK,
        )
    };
}

/// All the state is in [`SPIKE`].
struct App {
    files: Vec<String>,
}

fn create_children(hwnd: HWND, files: Vec<String>) -> Result<()> {
    // SAFETY: our own window.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    // SAFETY: plain child creation.
    let status = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            STATUSCLASSNAMEW,
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WINDOW_STYLE(0),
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
    let font = message_font(dpi);
    let mut log_font = LOGFONTW::default();
    // SAFETY: a font, and a buffer of the size given.
    let strike = unsafe {
        GetObjectW(
            font.into(),
            size_of::<LOGFONTW>() as i32,
            Some((&raw mut log_font).cast()),
        );
        log_font.lfStrikeOut = 1;
        CreateFontIndirectW(&log_font)
    };
    // The app's list, with the system's images until ours are made.
    let list = FileList::create(hwnd, 1, dpi, system_image_list_small())?;
    list.set_font(font);
    list.set_git_column(true, dpi);
    list.send(
        LVM_SETCALLBACKMASK,
        (LVIS_OVERLAYMASK.0 | LVIS_CUT.0) as usize,
        0,
    );
    send(status, WM_SETFONT, font.0 as usize, 1);
    let spike = Spike {
        list: list.hwnd,
        status,
        dpi,
        font,
        strike,
        ux: UxDark::load(),
        settings: Settings {
            method: 1,
            shapes: 0,
            badge: 8,
            edge: 0,
            folder: 0,
            fade: 0,
            size: 0,
            dark: false,
            column: true,
        },
        rows: rows(),
        catalog: Catalog::default(),
        files,
        images: HIMAGELIST::default(),
        side: 16,
        slots: HashMap::new(),
        count: 0,
        badges: HashMap::new(),
        symbols: HashMap::new(),
        text: Vec::new(),
    };
    let count = spike.rows.len();
    SPIKE.set(Some(spike));
    set_theme(hwnd, list.hwnd);
    refresh();
    list.set_count(count, false);
    // Some selected rows, to see badges on that colour.
    let select = LVITEMW {
        mask: LVIF_STATE,
        state: LVIS_SELECTED,
        stateMask: LVIS_SELECTED,
        ..Default::default()
    };
    for row in [2usize, 5, 13, 16] {
        list.send(LVM_SETITEMSTATE, row, &select as *const _ as isize);
    }
    Ok(())
}

fn layout(hwnd: HWND) {
    let Some((list, status)) = with(|spike| (spike.list, spike.status)) else {
        return;
    };
    let mut client = RECT::default();
    let mut bar = RECT::default();
    // SAFETY: our own windows.
    unsafe {
        let _ = GetClientRect(hwnd, &mut client);
        SendMessageW(status, WM_SIZE, None, None);
        let _ = GetWindowRect(status, &mut bar);
        let _ = MoveWindow(
            list,
            0,
            0,
            client.right,
            client.bottom - (bar.bottom - bar.top),
            true,
        );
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
                if create_children(hwnd, std::mem::take(&mut self.files)).is_err() {
                    return Some(LRESULT(-1));
                }
                layout(hwnd);
                Some(LRESULT(0))
            }
            WM_SIZE => {
                layout(hwnd);
                Some(LRESULT(0))
            }
            WM_SETFOCUS => {
                if let Some(list) = with(|spike| spike.list) {
                    // SAFETY: our own child.
                    let _ = unsafe { SetFocus(Some(list)) };
                }
                Some(LRESULT(0))
            }
            WM_NOTIFY => {
                // SAFETY: WM_NOTIFY carries an NMHDR.
                let header = unsafe { &*(lparam.0 as *const NMHDR) };
                if with(|spike| spike.list) != Some(header.hwndFrom) {
                    return None;
                }
                match header.code {
                    LVN_GETDISPINFOW => {
                        with(|spike| spike.on_dispinfo(lparam));
                        Some(LRESULT(0))
                    }
                    NM_CUSTOMDRAW => with(|spike| spike.on_custom_draw(lparam)),
                    LVN_KEYDOWN => {
                        // SAFETY: this code carries an NMLVKEYDOWN.
                        let key = unsafe { (*(lparam.0 as *const NMLVKEYDOWN)).wVKey };
                        // Handled once the list is done with the key.
                        // SAFETY: our own window.
                        let _ = unsafe {
                            PostMessageW(Some(hwnd), WM_KEY, WPARAM(usize::from(key)), LPARAM(0))
                        };
                        Some(LRESULT(0))
                    }
                    _ => None,
                }
            }
            WM_KEY => {
                on_key(hwnd, wparam.0 as u16);
                Some(LRESULT(0))
            }
            WM_DPICHANGED => {
                // SAFETY: the suggested rectangle Windows sends with this message.
                let rect = unsafe { &*(lparam.0 as *const RECT) };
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
                window::quit(0);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}

fn main() -> Result<()> {
    // SAFETY: once, on the thread that asks the shell for icons.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let files = std::env::args().skip(1).collect();
    let spec = WindowSpec::new(
        "YpoLite.YPlore.S14",
        "s14-badges — 0 1 2 3 method · S badges · +/− size · H edge · F folders · G ghost · I icons · T theme · C column · P time",
    )
    .with_style(WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, WINDOW_EX_STYLE(0))
    .with_bounds((CW_USEDEFAULT, CW_USEDEFAULT), (1300, 900));
    let hwnd = window::create(&spec, Box::new(App { files }))?;
    // SAFETY: our own window.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOW) };
    window::run_message_loop()
}
