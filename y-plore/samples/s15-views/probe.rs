//! What is asked of the control: what is selected, what is on screen, and the
//! report of `Ctrl+I`.

use std::collections::HashSet;
use std::ops::Range;
use std::time::Instant;

use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Controls::{
    LVIR_BOUNDS, LVIS_FOCUSED, LVIS_SELECTED, LVITEMW, LVM_ENSUREVISIBLE, LVM_GETCOUNTPERPAGE,
    LVM_GETITEMCOUNT, LVM_GETITEMRECT, LVM_GETNEXTITEM, LVM_GETSELECTEDCOUNT, LVM_GETTOPINDEX,
    LVM_SETITEMSTATE, LVNI_FOCUSED, LVNI_SELECTED,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use y_plore::metrics;

use crate::options::Layout;
use crate::state::{Line, send, with};
use crate::visible;

/// Above this, a selection is counted but not carried over.
const CARRY: usize = 20_000;

pub fn item_rect(list: windows::Win32::Foundation::HWND, at: usize) -> Option<RECT> {
    let mut area = RECT {
        left: LVIR_BOUNDS as i32,
        ..Default::default()
    };
    (send(list, LVM_GETITEMRECT, at, &mut area as *mut _ as isize) != 0).then_some(area)
}

/// The items on screen by their rectangles, and the area they are seen in.
pub fn on_screen() -> Option<Range<usize>> {
    let (list, layout) = with(|s| (s.list, s.options.layout))?;
    let count = send(list, LVM_GETITEMCOUNT, 0, 0).max(0) as usize;
    let mut client = RECT::default();
    // SAFETY: our own child.
    unsafe { GetClientRect(list, &mut client) }.ok()?;
    let across = layout == Layout::List;
    let length = if across { client.right } else { client.bottom };
    Some(visible::range(count, length, |at| {
        let area = item_rect(list, at).unwrap_or_default();
        if across {
            (area.left, area.right)
        } else {
            (area.top, area.bottom)
        }
    }))
}

/// The same, asking about every item: to check the quick way against.
fn on_screen_one_by_one() -> Option<(usize, usize, usize)> {
    let list = with(|s| s.list)?;
    let count = send(list, LVM_GETITEMCOUNT, 0, 0).max(0) as usize;
    if count > CARRY {
        return None;
    }
    let mut client = RECT::default();
    // SAFETY: our own child.
    unsafe { GetClientRect(list, &mut client) }.ok()?;
    let mut found = (usize::MAX, 0, 0);
    for at in 0..count {
        let Some(area) = item_rect(list, at) else {
            continue;
        };
        if area.bottom > 0 && area.top < client.bottom && area.right > 0 && area.left < client.right
        {
            found = (found.0.min(at), at + 1, found.2 + 1);
        }
    }
    Some(found)
}

fn next(list: windows::Win32::Foundation::HWND, after: isize, flags: u32) -> Option<usize> {
    usize::try_from(send(list, LVM_GETNEXTITEM, after as usize, flags as isize)).ok()
}

fn row_of(at: usize) -> Option<usize> {
    with(|s| match s.lines.get(at) {
        Some(&Line::Item(row)) => Some(row),
        _ => None,
    })
    .flatten()
}

/// What is to be found again after a change: rows, not places.
#[derive(Default)]
pub struct Kept {
    selected: HashSet<usize>,
    focused: Option<usize>,
    first: Option<usize>,
}

pub fn keep() -> Kept {
    let Some(list) = with(|s| s.list) else {
        return Kept::default();
    };
    let mut kept = Kept::default();
    if send(list, LVM_GETSELECTEDCOUNT, 0, 0) as usize <= CARRY {
        let mut at = -1isize;
        while let Some(found) = next(list, at, LVNI_SELECTED) {
            kept.selected.extend(row_of(found));
            at = found as isize;
        }
    }
    kept.focused = next(list, -1, LVNI_FOCUSED).and_then(row_of);
    kept.first = on_screen().and_then(|shown| shown.into_iter().find_map(row_of));
    kept
}

pub fn set_state(at: usize, selected: bool, focused: bool) {
    let Some(list) = with(|s| s.list) else {
        return;
    };
    let mut bits = 0;
    if selected {
        bits |= LVIS_SELECTED.0;
    }
    if focused {
        bits |= LVIS_FOCUSED.0;
    }
    let item = LVITEMW {
        state: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(bits),
        stateMask: windows::Win32::UI::Controls::LIST_VIEW_ITEM_STATE_FLAGS(
            LVIS_SELECTED.0 | LVIS_FOCUSED.0,
        ),
        ..Default::default()
    };
    send(list, LVM_SETITEMSTATE, at, &item as *const _ as isize);
}

pub fn select_all() {
    let Some((list, lines)) = with(|s| (s.list, s.lines.clone())) else {
        return;
    };
    let item = LVITEMW {
        state: LVIS_SELECTED,
        stateMask: LVIS_SELECTED,
        ..Default::default()
    };
    let started = Instant::now();
    send(
        list,
        LVM_SETITEMSTATE,
        usize::MAX,
        &item as *const _ as isize,
    );
    // Our own headings are not items.
    let none = LVITEMW {
        stateMask: LVIS_SELECTED,
        ..Default::default()
    };
    for (at, line) in lines.iter().enumerate() {
        if matches!(line, Line::Heading(_)) {
            send(list, LVM_SETITEMSTATE, at, &none as *const _ as isize);
        }
    }
    with(|s| s.took = started.elapsed());
}

pub fn restore(kept: &Kept) {
    let Some((list, lines)) = with(|s| (s.list, s.lines.clone())) else {
        return;
    };
    set_state(usize::MAX, false, false);
    let mut first = None;
    for (at, line) in lines.iter().enumerate() {
        let Line::Item(row) = *line else { continue };
        let focused = kept.focused == Some(row);
        let selected = kept.selected.contains(&row);
        if selected || focused {
            set_state(at, selected, focused);
        }
        if kept.first == Some(row) {
            first = Some(at);
        }
    }
    let Some(first) = first else { return };
    // To put it at the start: go past it, then back.
    send(list, LVM_ENSUREVISIBLE, lines.len().saturating_sub(1), 0);
    send(list, LVM_ENSUREVISIBLE, first, 0);
}

/// The text of `Ctrl+I`.
pub fn report() -> String {
    let Some((list, hint, description)) = with(|s| (s.list, s.hint.clone(), s.describe())) else {
        return String::new();
    };
    let started = Instant::now();
    let quick = on_screen().unwrap_or(0..0);
    let took = started.elapsed().as_secs_f64() * 1000.0;
    let slow = on_screen_one_by_one().map_or_else(
        || "not tried (too many items)".to_string(),
        |(first, end, count)| {
            if count == 0 {
                "none".to_string()
            } else {
                format!("{first}..{end}, {count} items")
            }
        },
    );
    let memory = metrics::memory();
    format!(
        "{description}\r\n\r\n\
         Items in the control: {}\r\n\
         Selected: {}\r\n\
         On screen, by binary search: {}..{} ({took:.2} ms)\r\n\
         On screen, every item asked: {slow}\r\n\
         LVM_GETTOPINDEX: {}\r\n\
         LVM_GETCOUNTPERPAGE: {}\r\n\
         Last cache hint: {}\r\n\
         Memory: {}\r\n\r\n\
         Ctrl+C copies this text.",
        send(list, LVM_GETITEMCOUNT, 0, 0),
        send(list, LVM_GETSELECTEDCOUNT, 0, 0),
        quick.start,
        quick.end,
        send(list, LVM_GETTOPINDEX, 0, 0),
        send(list, LVM_GETCOUNTPERPAGE, 0, 0),
        hint.map_or_else(|| "none".to_string(), |h| format!("{}..{}", h.start, h.end)),
        memory.summary(),
    )
}
