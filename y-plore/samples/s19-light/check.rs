//! A check **without a visible window**: each mode is made in a window never
//! shown, and asked what the measuring asks. A hidden window is not painted,
//! so the light list's painting is checked into a bitmap. Nothing here
//! measures memory.
//!
//! ```text
//! cargo test -p y-plore --bin s19-light -- --ignored --nocapture
//! ```

use std::rc::Rc;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_END};
use windows::Win32::UI::WindowsAndMessaging::DestroyWindow;

use crate::light::{self, Keys};
use crate::paint::{self, Surface};
use crate::{List, Mode, list_of, load, make_window, measure, options};

fn listing(rows: &str) -> Rc<y_plore::listing::Listing> {
    let arguments = ["--light", "--rows", rows].map(String::from);
    Rc::new(load(&options(arguments.into_iter()).unwrap()).unwrap())
}

/// The pixels of the list's first rows that are not the background.
fn painted_pixels() -> usize {
    light::with(|list| {
        let (width, height) = list.client();
        let whole = RECT {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        };
        // SAFETY: the screen's DC, only to make a bitmap like it.
        let screen = unsafe { GetDC(None) };
        let target = Surface::new(screen, width, height);
        // SAFETY: the DC just asked for.
        unsafe { ReleaseDC(None, screen) };
        paint::draw(list, target.dc, whole, true);
        let top = list.top_edge();
        let row = list.metrics().row;
        (0..400)
            .flat_map(|x| (top..top + row * 3).map(move |y| (x, y)))
            // SAFETY: a pixel of our own bitmap.
            .filter(|&(x, y)| unsafe { GetPixel(target.dc, x, y) }.0 != 0x00FF_FFFF)
            .count()
    })
    .unwrap()
}

#[test]
#[ignore = "makes real windows (never shown)"]
fn every_mode_scrolls_to_the_end_and_selects_all() {
    for mode in [Mode::Today, Mode::Light, Mode::LightWindow] {
        let class = format!("YpoLite.YPlore.S19.Check.{}", mode.name());
        let window = make_window(&class, mode, listing("2000"), true).unwrap();
        let list = list_of(window);
        assert!(!list.is_none(), "{mode:?}");
        let per_page = list.rows_per_page();
        let pages = measure::scroll_through(list.hwnd()).len();
        list.select_all();
        println!(
            "{}: {per_page} rows a page, {pages} pages, {} selected",
            mode.name(),
            list.selected()
        );
        assert_eq!(list.selected(), 2000, "{mode:?}");
        assert!(per_page > 5, "{mode:?}");
        assert!(pages >= 2000 / per_page - 2, "{mode:?}: {pages} pages");
        if matches!(list, List::Light(_)) {
            keys();
        }
        // SAFETY: our own window.
        unsafe { DestroyWindow(window) }.unwrap();
    }
}

/// The light list's keys, and that it paints something.
fn keys() {
    let selected = || light::with(|l| l.selection.count()).unwrap();
    let focus = || light::with(|l| l.focus).unwrap();
    light::key(VK_END.0, Keys::default());
    assert_eq!((focus(), selected()), (Some(1999), 1));
    light::key(
        windows::Win32::UI::Input::KeyboardAndMouse::VK_HOME.0,
        Keys::default(),
    );
    let shift = Keys {
        shift: true,
        control: false,
    };
    light::key(VK_DOWN.0, shift);
    light::key(VK_DOWN.0, shift);
    assert_eq!((focus(), selected()), (Some(2), 3));
    light::typed('k');
    assert_eq!(selected(), 1);
    light::key(
        windows::Win32::UI::Input::KeyboardAndMouse::VK_HOME.0,
        Keys::default(),
    );
    assert!(painted_pixels() > 200);
}

/// The whole measured run, timers and all, in a window never shown: it ends,
/// and writes what `run.ps1` reads. `S19_RESULTS=<file>` keeps the lines.
#[test]
#[ignore = "makes real windows (never shown), and waits some seconds"]
fn a_measured_run_ends_and_writes_its_lines() {
    let out = std::env::var_os("S19_RESULTS").map_or_else(
        || std::env::temp_dir().join(format!("s19-check-{}.txt", std::process::id())),
        std::path::PathBuf::from,
    );
    let _ = std::fs::remove_file(&out);
    let window = make_window(
        "YpoLite.YPlore.S19.Check.run",
        Mode::Light,
        listing("2000"),
        true,
    )
    .unwrap();
    measure::start(measure::Asked {
        window,
        list: list_of(window),
        mode: Mode::Light,
        data: "made-up".to_string(),
        rows: 2000,
        maximized: false,
        out: out.clone(),
    });
    y_core::window::run_message_loop().unwrap();
    let written = std::fs::read_to_string(&out).unwrap();
    println!("{written}");
    if std::env::var_os("S19_RESULTS").is_none() {
        let _ = std::fs::remove_file(&out);
    }
    let count = |kind: &str| written.lines().filter(|l| l.starts_with(kind)).count();
    assert_eq!(count("memory|"), 5);
    assert_eq!(count("scroll|"), 1);
    assert_eq!(count("view|"), 1);
    assert_eq!(count("problem|"), 0);
}
