//! The control: making it, giving it a layout, and its groups.
//!
//! A layout is changed on the live control (`LVM_SETVIEW`). A change of the
//! grouping or of its way makes **a new control**: virtual and stored lists
//! cannot be switched into each other (documented), and no group is left over.

use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::InvalidateRect;
use windows::Win32::UI::Controls::{
    LV_VIEW_DETAILS, LV_VIEW_ICON, LV_VIEW_LIST, LV_VIEW_TILE, LVCF_FMT, LVCF_TEXT, LVCF_WIDTH,
    LVCFMT_LEFT, LVCFMT_RIGHT, LVCOLUMNW, LVGF_GROUPID, LVGF_HEADER, LVGF_ITEMS, LVGF_STATE,
    LVGROUP, LVGS_COLLAPSIBLE, LVIF_COLUMNS, LVIF_GROUPID, LVIF_IMAGE, LVIF_TEXT, LVIS_CUT,
    LVIS_OVERLAYMASK, LVITEMW, LVM_ARRANGE, LVM_ENABLEGROUPVIEW, LVM_GETHEADER, LVM_GETTOOLTIPS,
    LVM_INSERTCOLUMNW, LVM_INSERTGROUP, LVM_INSERTITEMW, LVM_SETBKCOLOR, LVM_SETCALLBACKMASK,
    LVM_SETCOLUMNWIDTH, LVM_SETEXTENDEDLISTVIEWSTYLE, LVM_SETICONSPACING, LVM_SETIMAGELIST,
    LVM_SETITEMCOUNT, LVM_SETITEMTEXTW, LVM_SETTEXTBKCOLOR, LVM_SETTEXTCOLOR, LVM_SETTILEVIEWINFO,
    LVM_SETVIEW, LVS_ALIGNTOP, LVS_AUTOARRANGE, LVS_EDITLABELS, LVS_EX_DOUBLEBUFFER,
    LVS_EX_FULLROWSELECT, LVS_EX_INFOTIP, LVS_ICON, LVS_NOCOLUMNHEADER, LVS_NOLABELWRAP,
    LVS_OWNERDATA, LVS_REPORT, LVS_SHAREIMAGELISTS, LVS_SHOWSELALWAYS, LVSIL_NORMAL, LVSIL_SMALL,
    LVTILEVIEWINFO, LVTVIF_FIXEDSIZE, LVTVIM_COLUMNS, LVTVIM_TILESIZE, SetWindowTheme, WC_LISTVIEW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GWL_STYLE, GetClientRect, GetWindowLongPtrW, HMENU,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW,
    SetWindowPos, WINDOW_EX_STYLE, WINDOW_STYLE, WM_SETFONT, WM_THEMECHANGED, WS_CHILD,
    WS_CLIPSIBLINGS, WS_TABSTOP, WS_VISIBLE,
};
use windows::core::{PCWSTR, PWSTR};
use y_plore::dark::AppMode;
use y_plore::ui::{scale, wide};

use crate::images::Images;
use crate::options::{Layout, Way};
use crate::owner_groups;
use crate::state::{Line, metrics, send, with};

/// "Ask me": `LPSTR_TEXTCALLBACKW` and `I_IMAGECALLBACK`.
const ASK_TEXT: PWSTR = PWSTR(usize::MAX as *mut u16);
const ASK_IMAGE: i32 = -1;
/// `I_COLUMNSCALLBACK`.
const ASK_COLUMNS: u32 = u32::MAX;

const COLUMNS: [(&str, i32, bool); 3] = [
    ("Name", 340, false),
    ("Modified", 140, false),
    ("Size", 90, true),
];

fn create(parent: HWND, stored: bool, font: usize) -> Option<HWND> {
    let mut style = LVS_REPORT
        | LVS_SHAREIMAGELISTS
        | LVS_SHOWSELALWAYS
        | LVS_AUTOARRANGE
        | LVS_ALIGNTOP
        | LVS_EDITLABELS;
    if !stored {
        style |= LVS_OWNERDATA;
    }
    // SAFETY: plain child creation; the parent outlives the child.
    let list = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            WC_LISTVIEW,
            PCWSTR::null(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_CLIPSIBLINGS | WINDOW_STYLE(style),
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(1 as _)),
            None,
            None,
        )
    }
    .ok()?;
    let extended = (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_INFOTIP) as usize;
    send(
        list,
        LVM_SETEXTENDEDLISTVIEWSTYLE,
        extended,
        extended as isize,
    );
    for (column, (title, width, right)) in COLUMNS.into_iter().enumerate() {
        let mut title = wide(title);
        let info = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
            fmt: if right { LVCFMT_RIGHT } else { LVCFMT_LEFT },
            cx: width,
            pszText: PWSTR(title.as_mut_ptr()),
            ..Default::default()
        };
        send(list, LVM_INSERTCOLUMNW, column, &info as *const _ as isize);
    }
    send(
        list,
        LVM_SETCALLBACKMASK,
        (LVIS_OVERLAYMASK.0 | LVIS_CUT.0) as usize,
        0,
    );
    send(list, WM_SETFONT, font, 1);
    Some(list)
}

/// Sets or clears window styles on the live control.
fn set_style(list: HWND, bits: u32, on: bool) {
    // SAFETY: our own child window.
    unsafe {
        let style = GetWindowLongPtrW(list, GWL_STYLE);
        let bits = bits as isize;
        let wanted = if on { style | bits } else { style & !bits };
        if wanted != style {
            SetWindowLongPtrW(list, GWL_STYLE, wanted);
            let _ = SetWindowPos(
                list,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

/// The widths of the columns. Content rows are one column as wide as the list.
pub fn fit_columns() {
    let Some((list, layout, dpi)) = with(|s| (s.list, s.options.layout, s.dpi)) else {
        return;
    };
    match layout {
        Layout::Content => {
            let mut client = Default::default();
            // SAFETY: our own child.
            let _ = unsafe { GetClientRect(list, &mut client) };
            for (column, width) in [(0, client.right), (1, 0), (2, 0)] {
                send(list, LVM_SETCOLUMNWIDTH, column, width as isize);
            }
        }
        Layout::Details | Layout::Tiles => {
            for (column, (_, width, _)) in COLUMNS.into_iter().enumerate() {
                send(list, LVM_SETCOLUMNWIDTH, column, scale(width, dpi) as isize);
            }
        }
        // In list view, every column is as wide as the first message says.
        Layout::List => {
            let width = with(|s| metrics(&s.options, s.dpi).cell.0).unwrap_or(200);
            send(list, LVM_SETCOLUMNWIDTH, 0, width as isize);
        }
        Layout::Grid => {}
    }
}

fn view_of(layout: Layout) -> u32 {
    match layout {
        Layout::Details | Layout::Content => LV_VIEW_DETAILS,
        Layout::List => LV_VIEW_LIST,
        Layout::Grid => LV_VIEW_ICON,
        Layout::Tiles => LV_VIEW_TILE,
    }
}

/// Gives the live control the layout, size and density of the options.
pub fn apply_layout() {
    let Some((list, options, dpi, font)) = with(|s| (s.list, s.options, s.dpi, s.font)) else {
        return;
    };
    let sizes = metrics(&options, dpi);
    let images = Images::new(sizes.side, sizes.canvas.0, sizes.canvas.1);
    let handle = images.list;
    set_style(list, LVS_NOCOLUMNHEADER, options.layout == Layout::Content);
    set_style(
        list,
        LVS_NOLABELWRAP,
        options.layout == Layout::Grid && !options.two_lines,
    );
    // The old images are dropped only once the control has the new ones.
    let old = with(|s| s.images.replace(images));
    send(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, handle.0);
    send(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, handle.0);
    drop(old);
    if send(list, LVM_SETVIEW, view_of(options.layout) as usize, 0) != 1 {
        with(|s| s.problem = format!("LVM_SETVIEW refused {}", s.options.layout.name()));
    }
    // The row height follows the images once the font is set again (S14).
    send(list, WM_SETFONT, font.0 as usize, 1);
    fit_columns();
    if options.layout == Layout::Grid {
        let spacing = (sizes.cell.1 << 16) | (sizes.cell.0 & 0xFFFF);
        send(list, LVM_SETICONSPACING, 0, spacing as isize);
        send(list, LVM_ARRANGE, 0, 0);
    }
    if options.layout == Layout::Tiles {
        let mut info = LVTILEVIEWINFO {
            cbSize: size_of::<LVTILEVIEWINFO>() as u32,
            dwMask: LVTVIM_TILESIZE | LVTVIM_COLUMNS,
            dwFlags: LVTVIF_FIXEDSIZE,
            cLines: 2,
            ..Default::default()
        };
        info.sizeTile.cx = sizes.cell.0;
        info.sizeTile.cy = sizes.cell.1;
        send(list, LVM_SETTILEVIEWINFO, 0, &info as *const _ as isize);
    }
    // SAFETY: repaint our own child.
    let _ = unsafe { InvalidateRect(Some(list), None, true) };
}

pub fn apply_theme() {
    let Some((list, parent, dark, colors)) = with(|s| {
        s.ux.set_app_mode(if s.options.dark {
            AppMode::ForceDark
        } else {
            AppMode::ForceLight
        });
        s.ux.allow_for_window(s.list, s.options.dark);
        (s.list, s.parent, s.options.dark, s.colors())
    }) else {
        return;
    };
    let theme = |control: HWND, dark_name: &str, light_name: &str| {
        let name = wide(if dark { dark_name } else { light_name });
        // SAFETY: our own control; a NUL-terminated name.
        let _ = unsafe { SetWindowTheme(control, PCWSTR(name.as_ptr()), PCWSTR::null()) };
        send(control, WM_THEMECHANGED, 0, 0);
    };
    theme(list, "DarkMode_Explorer", "Explorer");
    let header = HWND(send(list, LVM_GETHEADER, 0, 0) as _);
    theme(header, "DarkMode_ItemsView", "ItemsView");
    let tooltips = HWND(send(list, LVM_GETTOOLTIPS, 0, 0) as _);
    if !tooltips.is_invalid() {
        theme(tooltips, "DarkMode_Explorer", "Explorer");
    }
    send(list, LVM_SETBKCOLOR, 0, colors.0.0 as isize);
    send(list, LVM_SETTEXTBKCOLOR, 0, colors.0.0 as isize);
    send(list, LVM_SETTEXTCOLOR, 0, colors.1.0 as isize);
    crate::caption::set_dark(parent, dark);
    // SAFETY: repaint our own child.
    let _ = unsafe { InvalidateRect(Some(list), None, true) };
}

/// Adds the control's groups, one per section; the id is the section's
/// number. Returns how many were refused.
fn insert_groups(list: HWND, groups: &[(Vec<u16>, usize, usize)], owner_data: bool) -> usize {
    let mut refused = 0;
    for (id, (title, first, count)) in groups.iter().enumerate() {
        let mut title = title.clone();
        let mut group = LVGROUP {
            cbSize: size_of::<LVGROUP>() as u32,
            mask: LVGF_HEADER | LVGF_GROUPID | LVGF_STATE,
            pszHeader: PWSTR(title.as_mut_ptr()),
            iGroupId: id as i32,
            state: LVGS_COLLAPSIBLE,
            stateMask: LVGS_COLLAPSIBLE,
            ..Default::default()
        };
        // On a virtual list the group says how many items it has.
        if owner_data {
            group.mask |= LVGF_ITEMS;
            group.cItems = *count as u32;
            group.iFirstItem = *first as i32;
        }
        if send(
            list,
            LVM_INSERTGROUP,
            usize::MAX,
            &group as *const _ as isize,
        ) < 0
        {
            refused += 1;
        }
    }
    refused
}

/// Gives a new control its items, and its groups if the control has them.
fn fill(list: HWND) {
    let Some((way, count, groups, sections)) = with(|s| {
        let groups: Vec<(Vec<u16>, usize, usize)> = s
            .sections
            .list
            .iter()
            .map(|g| {
                (
                    wide(&format!("{} ({})", g.title, g.count)),
                    g.first,
                    g.count,
                )
            })
            .collect();
        (
            s.options.grouped_by(),
            s.lines.len(),
            groups,
            s.sections.clone(),
        )
    }) else {
        return;
    };
    let mut problem = String::new();
    match way {
        None | Some(Way::C) => {
            send(list, LVM_SETITEMCOUNT, count, 0);
        }
        Some(Way::A) => {
            send(list, LVM_SETITEMCOUNT, count, 0);
            match owner_groups::register(list, sections) {
                Some(registration) => {
                    with(|s| s.registration = Some(registration));
                    let refused = insert_groups(list, &groups, true);
                    if refused > 0 {
                        problem = format!("{refused} groups refused");
                    }
                    if send(list, LVM_ENABLEGROUPVIEW, 1, 0) < 0 {
                        problem = "LVM_ENABLEGROUPVIEW failed".to_string();
                    }
                }
                None => problem = "the callback was refused".to_string(),
            }
        }
        Some(Way::B) => {
            // SAFETY: only stops painting while the items go in.
            send(
                list,
                windows::Win32::UI::WindowsAndMessaging::WM_SETREDRAW,
                0,
                0,
            );
            if send(list, LVM_ENABLEGROUPVIEW, 1, 0) < 0 {
                problem = "LVM_ENABLEGROUPVIEW failed".to_string();
            }
            if insert_groups(list, &groups, false) > 0 {
                problem = "groups refused".to_string();
            }
            insert_items(list, &sections);
            send(
                list,
                windows::Win32::UI::WindowsAndMessaging::WM_SETREDRAW,
                1,
                0,
            );
        }
    }
    with(|s| s.problem = problem);
}

/// Way B: one stored item per row, its text and image asked for when painted.
fn insert_items(list: HWND, sections: &crate::groups::Sections) {
    send(list, LVM_SETITEMCOUNT, sections.order.len(), 0);
    for (id, section) in sections.list.iter().enumerate() {
        for at in section.first..section.first + section.count {
            let item = LVITEMW {
                mask: LVIF_TEXT | LVIF_IMAGE | LVIF_GROUPID | LVIF_COLUMNS,
                iItem: at as i32,
                pszText: ASK_TEXT,
                iImage: ASK_IMAGE,
                iGroupId: id as i32,
                cColumns: ASK_COLUMNS,
                ..Default::default()
            };
            send(list, LVM_INSERTITEMW, 0, &item as *const _ as isize);
            for column in 1..COLUMNS.len() as i32 {
                let text = LVITEMW {
                    iSubItem: column,
                    pszText: ASK_TEXT,
                    ..Default::default()
                };
                send(list, LVM_SETITEMTEXTW, at, &text as *const _ as isize);
            }
        }
    }
}

/// A new control for the options, filled; the old one goes.
pub fn rebuild() {
    let started = Instant::now();
    let Some((parent, old, registration, stored, font)) = with(|s| {
        s.hint = None;
        (
            s.parent,
            std::mem::take(&mut s.list),
            s.registration.take(),
            s.options.stored_items(),
            s.font,
        )
    }) else {
        return;
    };
    if !old.is_invalid() {
        // SAFETY: our own child, which no state refers to any more.
        let _ = unsafe { DestroyWindow(old) };
    }
    // The callback goes only after the control that holds it.
    drop(registration);
    let Some(list) = create(parent, stored, font.0 as usize) else {
        with(|s| s.problem = "the control was not made".to_string());
        return;
    };
    with(|s| s.list = list);
    crate::layout_window(parent);
    apply_theme();
    apply_layout();
    fill(list);
    with(|s| s.took = started.elapsed());
}

/// Way C, after folding: the same control, another count.
pub fn recount() {
    if let Some((list, count)) = with(|s| (s.list, s.lines.len())) {
        send(list, LVM_SETITEMCOUNT, count, 0);
    }
}

/// Whether a line is a heading of our own.
pub fn is_heading(at: usize) -> bool {
    with(|s| matches!(s.lines.get(at), Some(Line::Heading(_)))).unwrap_or(false)
}

/// So that `LVS_ICON` stays named: it is 0, the icon view's style.
const _: u32 = LVS_ICON;
