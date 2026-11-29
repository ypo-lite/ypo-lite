//! The control in a window **never shown**: its keys and clicks sent as
//! messages, painting into a bitmap, times at 100 000 rows. Nothing goes to
//! the desktop.
//!
//! ```text
//! cargo test -p y-plore --bin s18-owngrid -- --ignored --nocapture
//! ```
//!
//! With `S18_PICTURES` set to a folder, what is painted is also written there
//! as PNG files, to be compared with the reference. The header is painted
//! with it; the scroll bar is not.

#![cfg(test)]

mod png;

use std::time::Instant;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, SelectObject, SetViewportOrgEx,
};
use windows::Win32::UI::Controls::{EM_GETLINECOUNT, EM_POSFROMCHAR};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_DOWN, VK_END, VK_HOME, VK_LEFT, VK_NEXT, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, PRF_CLIENT, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos, WM_CHAR,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PRINTCLIENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, PRF_ERASEBKGND, PRF_NONCLIENT, WM_PRINT,
};
use y_plore::metrics;

use crate::control::{self, with};
use crate::groups::Key;
use crate::lines::Line;
use crate::menu::{self, Command};
use crate::settings::Layout;
use crate::state_send::send;
use crate::{make_window, rows, when};

fn list() -> HWND {
    with(|l| l.hwnd).expect("a list")
}

/// Has the list and its header paint into a bitmap; gives the pixels.
fn paint() -> (usize, usize, Vec<u32>) {
    let (width, height, header, top) = with(|l| {
        let (width, height) = l.client();
        (width.max(1), height.max(1), l.header, l.top_edge())
    })
    .expect("a list");
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a DIB section of `width` by `height` words, painted into and
    // read after a flush; all freed here.
    unsafe {
        let mut bits = std::ptr::null_mut();
        let bitmap =
            CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("a bitmap");
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bitmap.into());
        send(list(), WM_PRINTCLIENT, dc.0 as usize, PRF_CLIENT as isize);
        let edit = with(|l| l.edit).unwrap_or_default();
        if !edit.is_invalid() {
            let (x, y, ..) = place_of(edit);
            let _ = SetViewportOrgEx(dc, x, y, None);
            let everything = PRF_CLIENT | PRF_NONCLIENT | PRF_ERASEBKGND;
            send(edit, WM_PRINT, dc.0 as usize, everything as isize);
            let _ = SetViewportOrgEx(dc, 0, 0, None);
        }
        if top > 0 {
            let _ = SetViewportOrgEx(dc, 0, 0, None);
            send(header, WM_PRINTCLIENT, dc.0 as usize, PRF_CLIENT as isize);
        }
        let _ = GdiFlush();
        let pixels =
            std::slice::from_raw_parts(bits.cast::<u32>(), (width * height) as usize).to_vec();
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        (width as usize, height as usize, pixels)
    }
}

fn picture(name: &str) {
    let (width, height, pixels) = paint();
    if let Ok(folder) = std::env::var("S18_PICTURES") {
        let path = std::path::Path::new(&folder).join(format!("{name}.png"));
        std::fs::write(&path, png::encode(width, height, &pixels)).expect("the picture");
        println!("  written: {}", path.display());
    }
}

fn run(command: Command) {
    let window = with(|l| l.parent).expect("a window");
    menu::run(window, command);
}

fn key(code: u16) {
    send(list(), WM_KEYDOWN, usize::from(code), 0);
}

fn click(x: i32, y: i32, flags: usize) {
    let place = ((y << 16) | (x & 0xFFFF)) as isize;
    send(list(), WM_LBUTTONDOWN, flags, place);
    send(list(), WM_LBUTTONUP, flags, place);
}

fn focus() -> Option<Line> {
    with(|l| l.selection.focus).flatten()
}

fn selected() -> usize {
    with(|l| l.selection.count()).unwrap_or(0)
}

/// The middle of a line, down.
fn middle(line: usize) -> i32 {
    with(|l| {
        let area = l.line_rect(line);
        (area.top + area.bottom) / 2
    })
    .expect("a list")
}

fn keyboard_and_mouse() {
    println!("\n== Keys and clicks, as messages ==");
    key(VK_HOME.0);
    let first = with(|l| l.lines.sections().list[0].count).unwrap();
    assert_eq!(focus(), Some(Line::Heading(0)));
    assert_eq!(selected(), first, "a focused heading selects its items");
    key(VK_DOWN.0);
    assert!(matches!(focus(), Some(Line::Item(_))));
    assert_eq!(selected(), 1);
    key(VK_UP.0);
    key(VK_LEFT.0);
    assert!(with(|l| l.lines.is_folded(0)).unwrap(), "left folds");
    assert_eq!(selected(), 0, "a folded heading selects nothing");
    key(VK_DOWN.0);
    assert_eq!(focus(), Some(Line::Heading(1)), "folded items are passed");
    key(VK_UP.0);
    key(VK_RIGHT.0);
    assert!(!with(|l| l.lines.is_folded(0)).unwrap(), "right unfolds");
    assert_eq!(selected(), first);
    key(VK_NEXT.0);
    key(VK_END.0);
    let last = with(|l| l.lines.len() - 1).unwrap();
    assert_eq!(with(|l| l.focus_line()).unwrap(), Some(last));
    key(VK_HOME.0);

    // Clicks: an item, then the second heading's title, then its chevron.
    click(100, middle(1), 0);
    assert_eq!(selected(), 1);
    let heading = with(|l| l.lines.line_of(Line::Heading(1)))
        .unwrap()
        .unwrap();
    control::show_line(heading);
    let count = with(|l| l.lines.sections().list[1].count).unwrap();
    click(100, middle(heading), 0);
    assert_eq!(selected(), count, "a click on a heading selects its group");
    click(10, middle(heading), 0);
    assert!(with(|l| l.lines.is_folded(1)).unwrap(), "the chevron folds");
    click(10, middle(heading), 0);

    // Type-ahead finds a name further down.
    key(VK_HOME.0);
    for c in "delta".chars() {
        send(list(), WM_CHAR, c as usize, 0);
    }
    let name = match focus() {
        Some(Line::Item(row)) => with(|l| l.rows[row].text()).unwrap(),
        other => format!("{other:?}"),
    };
    assert!(name.starts_with("delta"), "type-ahead found {name}");

    // The rubber band, from the empty space right of the columns.
    control::apply(|s| s.layout = Layout::Details);
    key(VK_HOME.0);
    let right = with(|l| l.highlight_right()).unwrap();
    let width = with(|l| l.client().0).unwrap();
    if right + 4 < width {
        let down = ((middle(1) << 16) | (right + 2)) as isize;
        let to = ((middle(4) << 16) | 60) as isize;
        send(list(), WM_LBUTTONDOWN, 0, down);
        send(list(), WM_MOUSEMOVE, 1, to);
        assert_eq!(selected(), 4, "the band takes the lines it crosses");
        send(list(), WM_LBUTTONUP, 0, to);
    } else {
        println!("  no empty space beside the columns: the band was not tried");
    }

    // The rename box comes and goes, and changes nothing.
    key(VK_HOME.0);
    key(VK_DOWN.0);
    control::start_rename();
    assert!(!with(|l| l.edit.is_invalid()).unwrap(), "the box is there");
    key(VK_DOWN.0);
    control::apply(|_| {});
    assert!(with(|l| l.edit.is_invalid()).unwrap(), "the box is gone");
    println!("  all as expected");
}

fn many(count: usize) {
    println!("\n== {count} made-up rows ==");
    let before = metrics::memory();
    let rows = rows::made_up(count, when::now());
    println!(
        "  the rows themselves: {} -> {}",
        before.summary(),
        metrics::memory().summary()
    );
    // SAFETY: our own window.
    let _ = unsafe { DestroyWindow(with(|l| l.parent).unwrap()) };
    control::LIST.set(None);
    let before = metrics::memory();
    let started = Instant::now();
    let window = make_window("YpoLite.YPlore.S18.Check", rows).expect("a window");
    println!(
        "  control made in {:.0} ms\n  memory before {}\n  after {}",
        started.elapsed().as_secs_f64() * 1000.0,
        before.summary(),
        metrics::memory().summary()
    );
    size(window);
    for key_of in [Key::Name, Key::Modified, Key::None] {
        let started = Instant::now();
        run(Command::Group(key_of));
        let made = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        paint();
        let first = started.elapsed().as_secs_f64() * 1000.0;
        self::key(VK_END.0);
        let started = Instant::now();
        paint();
        let end = started.elapsed().as_secs_f64() * 1000.0;
        self::key(VK_HOME.0);
        let started = Instant::now();
        for _ in 0..200 {
            self::key(VK_DOWN.0);
        }
        let moves = started.elapsed().as_secs_f64() * 1000.0 / 200.0;
        let started = Instant::now();
        control::select_all();
        let all = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        control::fold_all(true);
        control::fold_all(false);
        let folds = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "  {}: sorted and grouped {made:.0} ms; paint {first:.1} ms, at the end {end:.1} ms; \
             one arrow down {moves:.2} ms; select all {all:.1} ms; fold and unfold all {folds:.0} ms",
            key_of.name()
        );
    }
    run(Command::Group(Key::Modified));
    for layout in [Layout::Grid, Layout::List, Layout::Content, Layout::Details] {
        let started = Instant::now();
        run(Command::Layout(layout));
        paint();
        let change = started.elapsed().as_secs_f64() * 1000.0;
        self::key(VK_END.0);
        let started = Instant::now();
        paint();
        let end = started.elapsed().as_secs_f64() * 1000.0;
        self::key(VK_HOME.0);
        let started = Instant::now();
        for _ in 0..200 {
            self::key(VK_DOWN.0);
        }
        let moves = started.elapsed().as_secs_f64() * 1000.0 / 200.0;
        println!(
            "  to {} and paint {change:.0} ms; paint at the end {end:.1} ms; one arrow down {moves:.2} ms",
            layout.name()
        );
    }
    println!("  memory at the end {}", metrics::memory().summary());
}

/// The line something is on.
fn line_of(what: Line) -> usize {
    with(|l| l.lines.line_of(what)).flatten().expect("a line")
}

fn grid_and_list() {
    println!("\n== Grid and list ==");
    run(Command::Group(Key::Name));
    run(Command::Layout(Layout::Grid));
    key(VK_HOME.0);
    let (per, first) = with(|l| (l.plan.spec.per, l.lines.sections().list[0].count)).unwrap();
    println!("  grid: {per} cells in a row, first group of {first}");
    assert!(per > 1 && first > per, "the check needs two rows");
    key(VK_DOWN.0);
    assert_eq!(with(|l| l.focus_line()).unwrap(), Some(1), "the first item");
    key(VK_DOWN.0);
    assert_eq!(
        with(|l| l.focus_line()).unwrap(),
        Some(1 + per),
        "a row down"
    );
    key(VK_RIGHT.0);
    assert_eq!(with(|l| l.focus_line()).unwrap(), Some(2 + per));
    key(VK_LEFT.0);
    key(VK_UP.0);
    key(VK_UP.0);
    assert_eq!(focus(), Some(Line::Heading(0)), "up to the heading");
    key(VK_LEFT.0);
    assert!(
        with(|l| l.lines.is_folded(0)).unwrap(),
        "left folds in the grid"
    );

    // The list shows every group; leaving it, the folded one is folded.
    run(Command::Layout(Layout::List));
    assert!(
        !with(|l| l.lines.is_folded(0)).unwrap(),
        "the list shows all"
    );
    key(VK_LEFT.0);
    assert!(
        !with(|l| l.lines.is_folded(0)).unwrap(),
        "and does not fold"
    );
    key(VK_HOME.0);
    assert_eq!(selected(), first);
    key(VK_RIGHT.0);
    assert_eq!(focus(), Some(Line::Heading(1)), "heading to heading");
    key(VK_LEFT.0);
    assert_eq!(focus(), Some(Line::Heading(0)));
    key(VK_DOWN.0);
    let per = with(|l| l.plan.spec.per).unwrap();
    key(VK_RIGHT.0);
    assert_eq!(
        with(|l| l.focus_line()).unwrap(),
        Some(1 + per),
        "a column over"
    );
    run(Command::Layout(Layout::Details));
    assert!(with(|l| l.lines.is_folded(0)).unwrap(), "folded again");
    assert_eq!(selected(), 0, "and nothing hidden is selected");
    assert_eq!(focus(), Some(Line::Heading(0)));
    key(VK_RIGHT.0);

    // A click on a grid cell and on a list heading.
    for layout in [Layout::Grid, Layout::List] {
        run(Command::Layout(layout));
        key(VK_HOME.0);
        let item = line_of(Line::Item(with(|l| l.lines.rows_of(0)[1]).unwrap()));
        let (x, y) = with(|l| {
            let area = l.line_rect(item);
            ((area.left + area.right) / 2, (area.top + area.bottom) / 2)
        })
        .unwrap();
        click(x, y, 0);
        assert_eq!(with(|l| l.focus_line()).unwrap(), Some(item), "{layout:?}");
        assert_eq!(selected(), 1);
        control::start_rename();
        assert!(!with(|l| l.edit.is_invalid()).unwrap());
        control::apply(|_| {});
    }
    println!("  all as expected");

    println!("\n== Pictures, grid and list ==");
    run(Command::Group(Key::Modified));
    for (name, layout) in [("grid-dark", Layout::Grid), ("list-dark", Layout::List)] {
        run(Command::Layout(layout));
        key(VK_HOME.0);
        for _ in 0..3 {
            key(VK_DOWN.0);
        }
        picture(name);
    }
    key(VK_END.0);
    picture("list-scrolled-to-the-end");
    run(Command::Layout(Layout::Grid));
    key(VK_HOME.0);
    picture("grid-heading-focused");
}

/// The rename box against the name it replaces: where the control says its
/// first letter is, and a picture with the box on.
fn rename_boxes() {
    println!("\n== The rename box ==");
    run(Command::Group(Key::Name));
    for layout in [Layout::Details, Layout::Content, Layout::Grid, Layout::List] {
        run(Command::Layout(layout));
        key(VK_HOME.0);
        with(|l| l.typed.0.clear());
        // A long name: it takes more lines than the grid shows.
        for c in "a much".chars() {
            send(list(), WM_CHAR, c as usize, 0);
        }
        control::start_rename();
        let (edit, name) = with(|l| {
            let line = l.lines.line_of(l.edited.expect("a box")).expect("a line");
            (l.edit, l.name_box(l.line_rect(line)))
        })
        .unwrap();
        let (x, y, width, height) = place_of(edit);
        // `EM_POSFROMCHAR`: the first letter, in the box's client area.
        let first = send(edit, EM_POSFROMCHAR, 0, 0);
        let (cx, cy) = ((first & 0xFFFF) as i16 as i32, (first >> 16) as i16 as i32);
        let (tx, ty) = (x + 1 + cx, y + 1 + cy);
        let lines = send(edit, EM_GETLINECOUNT, 0, 0);
        println!(
            "  {}: name at ({}, {}), box's first letter at ({tx}, {ty}); {lines} line(s), box {width}x{height}",
            layout.name(),
            name.area.left,
            name.area.top
        );

        assert!((ty - name.area.top).abs() <= 1, "the same height");
        if name.wraps {
            assert!(lines > 2, "the whole name shows");
        } else {
            assert!((tx - name.area.left).abs() <= 1, "the same left edge");
            assert_eq!(lines, 1);
        }
        picture(&format!("rename-{}", layout.name().to_lowercase()));
        // Typing more makes it grow.
        for _ in 0..30 {
            send(edit, WM_CHAR, 'w' as usize, 0);
        }
        let before = (width, height);
        for _ in 0..60 {
            send(edit, WM_CHAR, 'w' as usize, 0);
        }
        let (_, _, wider, higher) = place_of(edit);
        println!(
            "    after typing: box {wider}x{higher} (was {}x{})",
            before.0, before.1
        );
        control::apply(|_| {});
    }

    // A short name: a one-line box widens with what is typed.
    run(Command::Layout(Layout::Details));
    key(VK_HOME.0);
    key(VK_DOWN.0);
    control::start_rename();
    let edit = with(|l| l.edit).unwrap();
    let (_, _, narrow, _) = place_of(edit);
    for _ in 0..8 {
        send(edit, WM_CHAR, 'w' as usize, 0);
    }
    let (_, _, wider, _) = place_of(edit);
    println!("  a short name: box {narrow} wide, {wider} after typing");
    assert!(wider > narrow);
    control::apply(|_| {});
}

/// A child of the list: its place in it, and its size.
fn place_of(child: HWND) -> (i32, i32, i32, i32) {
    let mut outer = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: our own windows, valid out pointers.
    unsafe {
        GetWindowRect(child, &mut outer).expect("a rectangle");
        let _ = ClientToScreen(list(), &mut origin);
    }
    (
        outer.left - origin.x,
        outer.top - origin.y,
        outer.right - outer.left,
        outer.bottom - outer.top,
    )
}

/// A client area about as wide as the screenshots.
fn size(window: HWND) {
    // SAFETY: our own window, which stays hidden.
    let _ = unsafe {
        SetWindowPos(
            window,
            None,
            0,
            0,
            880,
            900,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
}

#[test]
#[ignore = "makes windows and takes a while: see the top of check.rs"]
fn the_control_in_a_hidden_window() {
    let rows = rows::made_up(400, when::now());
    let window = make_window("YpoLite.YPlore.S18.Check", rows).expect("a window never shown");
    size(window);
    // WM_SIZE is not sent to a window never shown: place the list ourselves.
    send(
        window,
        windows::Win32::UI::WindowsAndMessaging::WM_SIZE,
        0,
        0,
    );

    keyboard_and_mouse();

    println!("\n== Pictures ==");
    run(Command::Group(Key::Modified));
    for (name, command) in [
        ("details-dark", Command::Layout(Layout::Details)),
        ("content-dark", Command::Layout(Layout::Content)),
        ("content-light", Command::Theme),
        ("details-light", Command::Layout(Layout::Details)),
    ] {
        run(command);
        key(VK_HOME.0);
        for _ in 0..3 {
            key(VK_DOWN.0);
        }
        picture(name);
    }
    run(Command::Theme);
    run(Command::Density);
    picture("details-compact");
    run(Command::Layout(Layout::Content));
    key(VK_HOME.0);
    picture("content-compact-heading-focused");
    key(VK_LEFT.0);
    picture("content-folded");
    run(Command::Density);
    run(Command::UnfoldAll);

    grid_and_list();
    rename_boxes();

    many(100_000);
    // SAFETY: our own window.
    let _ = unsafe { DestroyWindow(with(|l| l.parent).unwrap()) };
}
