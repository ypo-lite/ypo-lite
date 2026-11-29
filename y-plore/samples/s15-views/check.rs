//! What the control answers, asked in a window **never shown**, on made-up
//! rows: layouts, row heights, the three ways to group, painting into a
//! bitmap. It prints what it finds; nobody sees the picture, so looks,
//! keyboard and mouse stay for the live run.
//!
//! It takes about a minute, so it is ignored by `cargo test`. To run it:
//!
//! ```text
//! cargo test -p y-plore --bin s15-views -- --ignored --nocapture
//! ```
//!
//! The groups need the common controls of version 6: the build script's
//! manifest is linked into this test executable too.

use std::time::Instant;

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GdiFlush, SelectObject,
};
use windows::Win32::UI::Controls::{
    LVGS_COLLAPSED, LVM_ENSUREVISIBLE, LVM_GETCOUNTPERPAGE, LVM_GETGROUPCOUNT, LVM_GETGROUPSTATE,
    LVM_GETITEMCOUNT, LVM_GETTOPINDEX, LVM_GETVIEW, LVM_ISGROUPVIEWENABLED,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, GetClientRect, PRF_CLIENT, WM_PRINTCLIENT,
};
use y_plore::metrics;

use crate::commands::{self, Command};
use crate::groups::Key;
use crate::options::{Layout, Options, Way};
use crate::probe::{item_rect, on_screen};
use crate::state::{send, with};
use crate::{make_window, rows};

/// Has the control paint itself into a bitmap, so that it asks everything a
/// paint asks. Returns whether anything but one colour came out.
fn paint(list: HWND) -> bool {
    let mut client = RECT::default();
    // SAFETY: our own child.
    unsafe { GetClientRect(list, &mut client) }.expect("the client area");
    let (width, height) = (client.right.max(1), client.bottom.max(1));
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
        send(list, WM_PRINTCLIENT, dc.0 as usize, PRF_CLIENT as isize);
        let _ = GdiFlush();
        let pixels =
            std::slice::from_raw_parts(bits.cast::<u32>(), (width * height) as usize).to_vec();
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        pixels.iter().any(|&p| p != pixels[0])
    }
}

fn list() -> HWND {
    with(|s| s.list).expect("a list")
}

/// The pixels between the tops of items `at` and `at + 1`, down.
fn pitch(at: usize) -> i32 {
    let top = |at| item_rect(list(), at).map_or(0, |r| r.top);
    top(at + 1) - top(at)
}

fn first_rects() -> String {
    (0..3)
        .filter_map(|at| item_rect(list(), at))
        .map(|r| {
            format!(
                "({},{} {}x{})",
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The binary search against asking every item.
fn visible_agrees() -> String {
    let mut client = RECT::default();
    // SAFETY: our own child.
    unsafe { GetClientRect(list(), &mut client) }.expect("the client area");
    let count = send(list(), LVM_GETITEMCOUNT, 0, 0) as usize;
    let quick = on_screen().expect("a range");
    let seen: Vec<usize> = (0..count)
        .filter(|&at| {
            item_rect(list(), at).is_some_and(|r| {
                r.bottom > 0 && r.top < client.bottom && r.right > 0 && r.left < client.right
            })
        })
        .collect();
    let slow = seen.first().map_or(0..0, |&first| {
        first..seen.last().copied().unwrap_or(first) + 1
    });
    if slow == quick && seen.len() == quick.len() {
        format!("agrees ({quick:?})")
    } else {
        format!(
            "DIFFERS: search {quick:?}, every item {slow:?} ({} items)",
            seen.len()
        )
    }
}

fn run(command: Command) {
    let window = with(|s| s.parent).expect("a window");
    commands::run(window, command);
}

fn layouts() {
    println!("\n== Layouts, 600 made-up rows ==");
    // With the made-up badges and faded rows, so that painting them runs too.
    run(Command::Marks);
    for layout in Layout::ALL {
        with(|s| s.asked = [0; 3]);
        run(Command::Layout(layout));
        let problem = with(|s| s.problem.clone()).unwrap();
        let painted = paint(list());
        println!(
            "{}: view {}, painted {painted}, problem '{problem}'\n  rects {}\n  visible {}",
            layout.name(),
            send(list(), LVM_GETVIEW, 0, 0),
            first_rects(),
            visible_agrees(),
        );
        let [columns, texts, states] = with(|s| s.asked).unwrap();
        println!("  asked: tile lines {columns}, column texts {texts}, overlay state {states}");
        send(list(), LVM_ENSUREVISIBLE, 300, 0);
        println!(
            "  scrolled to 300: visible {}, top index {}, per page {}",
            visible_agrees(),
            send(list(), LVM_GETTOPINDEX, 0, 0),
            send(list(), LVM_GETCOUNTPERPAGE, 0, 0),
        );
        send(list(), LVM_ENSUREVISIBLE, 0, 0);
    }
}

fn row_heights() {
    println!("\n== Details: row height, changed on the live control ==");
    run(Command::Layout(Layout::Details));
    let mut line = Vec::new();
    for step in [
        None,
        Some(true),
        Some(true),
        Some(true),
        Some(false),
        Some(false),
        Some(false),
    ] {
        match step {
            Some(true) => run(Command::Bigger),
            Some(false) => run(Command::Smaller),
            None => {}
        }
        line.push(format!(
            "{}px icon → {}",
            with(|s| s.options.size()).unwrap(),
            pitch(0)
        ));
    }
    println!("compact: {}", line.join(", "));
    run(Command::Density);
    println!("normal at 16: {}", pitch(0));
    run(Command::Density);
    println!("compact again at 16: {}", pitch(0));
}

fn grouping() {
    println!("\n== Grouping by name, 600 rows ==");
    for way in Way::ALL {
        run(Command::Layout(Layout::Details));
        run(Command::Group(Key::None));
        run(Command::Way(way));
        run(Command::Group(Key::Name));
        let (second, sections) =
            with(|s| (s.sections.list[1].first, s.sections.list.len())).unwrap();
        println!(
            "\n{}\n  problem '{}', {sections} sections, control says {} groups, group view {}",
            way.name(),
            with(|s| s.problem.clone()).unwrap(),
            send(list(), LVM_GETGROUPCOUNT, 0, 0),
            send(list(), LVM_ISGROUPVIEWENABLED, 0, 0),
        );
        for layout in Layout::ALL {
            run(Command::Layout(layout));
            let painted = paint(list());
            // With the control's groups, a heading's room is between the last
            // item of a section and the first of the next.
            let gap = item_rect(list(), second)
                .zip(item_rect(list(), second - 1))
                .map(|(after, before)| (after.top - before.top, after.left - before.left));
            println!(
                "  {}: painted {painted}, section 2 starts at item {second}, (down, across) from the item before {gap:?}, inside a section {}\n    visible {}",
                layout.name(),
                pitch(0),
                visible_agrees(),
            );
            send(list(), LVM_ENSUREVISIBLE, 400, 0);
            let painted = paint(list());
            println!(
                "    scrolled to 400: painted {painted}, visible {}",
                visible_agrees()
            );
            send(list(), LVM_ENSUREVISIBLE, 0, 0);
        }
        if way != Way::C {
            run(Command::Layout(Layout::Details));
            crate::probe::set_state(0, true, true);
            run(Command::Fold);
            let state = send(list(), LVM_GETGROUPSTATE, 0, LVGS_COLLAPSED.0 as isize);
            println!(
                "  folded section 1: state {state}, item 0 {:?}, item {second} {:?}\n    visible {}",
                item_rect(list(), 0).map(|r| (r.top, r.bottom)),
                item_rect(list(), second).map(|r| (r.top, r.bottom)),
                visible_agrees(),
            );
            println!("    painted {}", paint(list()));
            run(Command::Fold);
        }
    }
}

fn many(count: usize) {
    println!("\n== {count} made-up rows ==");
    let rows = rows::made_up(count, crate::state::now());
    with(|s| {
        s.rows = std::rc::Rc::new(rows);
        s.options = Options::default();
        s.regroup();
    });
    crate::list::rebuild();
    for (way, key) in [
        (Way::A, Key::None),
        (Way::A, Key::Name),
        (Way::A, Key::Modified),
        (Way::C, Key::Name),
        (Way::B, Key::Name),
    ] {
        run(Command::Group(Key::None));
        run(Command::Way(way));
        let before = metrics::memory();
        let started = Instant::now();
        run(Command::Group(key));
        let made = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        paint(list());
        let painted = started.elapsed().as_secs_f64() * 1000.0;
        println!(
            "way {way:?}, {}: made in {made:.0} ms, first paint {painted:.0} ms, problem '{}'\n  memory before {}\n  after {}",
            key.name(),
            with(|s| s.problem.clone()).unwrap(),
            before.summary(),
            metrics::memory().summary(),
        );
        for layout in [Layout::Grid, Layout::Details] {
            let started = Instant::now();
            run(Command::Layout(layout));
            paint(list());
            println!(
                "  to {} and paint: {:.0} ms",
                layout.name(),
                started.elapsed().as_secs_f64() * 1000.0
            );
        }
        let started = Instant::now();
        send(list(), LVM_ENSUREVISIBLE, count / 2, 0);
        paint(list());
        let jump = started.elapsed().as_secs_f64() * 1000.0;
        let started = Instant::now();
        let shown = on_screen();
        println!(
            "  jump to the middle and paint: {jump:.0} ms; visible {shown:?} found in {:.2} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
        let started = Instant::now();
        run(Command::SelectAll);
        println!(
            "  select all: {:.0} ms",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}

#[test]
#[ignore = "takes about a minute: see the top of check.rs"]
fn what_the_control_answers() {
    let rows = rows::made_up(600, crate::state::now());
    let window = make_window("YpoLite.YPlore.S15.Check", rows, Options::default())
        .expect("a window never shown");
    layouts();
    row_heights();
    grouping();
    many(100_000);
    // SAFETY: our own window.
    let _ = unsafe { DestroyWindow(window) };
}
