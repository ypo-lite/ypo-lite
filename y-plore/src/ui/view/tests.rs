//! The real list control, in a window **never shown**: whatever moves its
//! rows, what is selected stays on the same items. The control knows its
//! selection by row, so a mistake here gives `Delete` other files than the
//! ones picked. The rows are made up: nothing is read from or written to disk.

use std::sync::Arc;
use std::time::Duration;

use windows::Win32::Graphics::Gdi::SelectObject;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, GdiFlush,
};
use windows::Win32::UI::Controls::{
    ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, NM_CUSTOMDRAW, NMHDR,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    PRF_CLIENT, SendMessageW, WM_CAPTURECHANGED, WM_CHAR, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NOTIFY, WM_PRINTCLIENT, WM_RBUTTONDOWN, WM_TIMER,
};
use windows::core::w;
use y_plore::vcs::status::{Priority, RepoStatus, State as GitState};
use y_plore::vcs::style::{GitStyle, Symbol as GitSymbol};

use super::rows::folder_on_disk;
use super::*;

const DIR: &str = r"C:\nowhere";
const HIDDEN: u32 = 0x2;

/// Which list the view is made with: the tests of what must stay true run on
/// both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Native,
    Own,
}

/// A view in a hidden window of its own, destroyed after it.
struct Fixture {
    view: View,
    parent: HWND,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // SAFETY: our own window; the list goes with it.
        let _ = unsafe { DestroyWindow(self.parent) };
    }
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn listing_of(entries: &[(&str, u32)]) -> Listing {
    let mut listing = Listing::default();
    for &(name, attributes) in entries {
        listing.push(&units(name), attributes, 1, 0);
    }
    listing
}

impl Fixture {
    fn new(kind: Kind) -> Self {
        let classes = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LISTVIEW_CLASSES,
        };
        // SAFETY: a structure of the size given.
        let _ = unsafe { InitCommonControlsEx(&classes) };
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
        let view = View::with_list(parent, 1, 96, true, kind == Kind::Own).expect("the list");
        {
            let mut rows = view.model.borrow_mut();
            rows.dir = DIR.to_string();
            rows.listing.set_hide_hidden(true);
        }
        Self { view, parent }
    }

    /// A folder read to its end, sorted by name.
    fn listed(kind: Kind, names: &[&str]) -> Self {
        let mut fixture = Self::new(kind);
        let entries: Vec<(&str, u32)> = names.iter().map(|&name| (name, 0)).collect();
        fixture.arrive(&entries);
        fixture.finish();
        fixture
    }

    fn update(&mut self, update: Update) {
        let boxed = Box::into_raw(Box::new(update));
        let generation = self.view.generation as usize;
        self.view
            .on_listed(WPARAM(generation), LPARAM(boxed as isize));
    }

    fn arrive(&mut self, entries: &[(&str, u32)]) {
        self.view.state = State::Loading;
        self.update(Update::Batch(listing_of(entries)));
    }

    fn finish(&mut self) {
        self.update(Update::Done {
            elapsed: Duration::ZERO,
            first_batch: None,
            error: None,
            written: 0,
            icon_types: 0,
            icon_file_lookups: 0,
        });
    }

    fn name_at(&self, row: usize) -> Option<String> {
        let rows = self.view.model.borrow();
        let (index, _) = rows.listing.row(row)?;
        Some(rows.name(index))
    }

    /// Selects these items, as clicks would: the first is the focused one and
    /// where a Shift+click starts.
    fn pick(&mut self, names: &[&str]) {
        for (at, name) in names.iter().enumerate() {
            let row = {
                let listing = &self.view.model.borrow().listing;
                listing
                    .find_shown_name(name)
                    .and_then(|index| listing.row_of(index))
                    .expect("a row")
            };
            if at == 0 {
                self.view.list.focus_row(row);
                self.view.list.set_anchor(row);
            } else {
                self.view.list.select(row);
            }
        }
    }

    fn selected(&self) -> Vec<String> {
        let mut names = self.view.capture().selected;
        names.sort();
        names
    }

    /// What `Delete` would be given.
    fn for_delete(&self) -> Vec<String> {
        let mut paths = self.view.selected_paths();
        paths.sort();
        paths
    }

    fn focused(&self) -> Option<String> {
        self.view.list.focused().and_then(|row| self.name_at(row))
    }

    fn mark(&self) -> Option<String> {
        self.view.list.anchor().and_then(|row| self.name_at(row))
    }

    fn rows(&self) -> Vec<String> {
        (0..self.view.rows())
            .filter_map(|row| self.name_at(row))
            .collect()
    }
}

fn path(name: &str) -> String {
    format!(r"{DIR}\{name}")
}

fn assert_on(fixture: &Fixture, picked: &[&str], first: &str) {
    assert_eq!(fixture.selected(), picked, "rows: {:?}", fixture.rows());
    assert_eq!(fixture.focused().as_deref(), Some(first), "the focus");
    assert_eq!(
        fixture.mark().as_deref(),
        Some(first),
        "Shift+click's start"
    );
}

fn a_sort_asked_for_keeps_the_selection_on_its_files(kind: Kind) {
    let mut fixture = Fixture::listed(kind, &["a", "b", "c", "d", "e"]);
    fixture.pick(&["b", "a"]);
    fixture.view.set_sort((SortKey::Name, true));
    assert_eq!(fixture.rows(), ["e", "d", "c", "b", "a"]);
    assert_on(&fixture, &["a", "b"], "b");
    assert_eq!(fixture.for_delete(), [path("a"), path("b")]);
}

fn showing_and_hiding_hidden_files_keeps_the_selection_on_its_files(kind: Kind) {
    let mut fixture = Fixture::new(kind);
    fixture.arrive(&[("m", 0), (".h", HIDDEN), ("z", 0)]);
    fixture.finish();
    fixture.pick(&["m"]);
    fixture.view.toggle_hidden();
    assert_eq!(fixture.rows(), [".h", "m", "z"]);
    assert_on(&fixture, &["m"], "m");

    // What is hidden again leaves the selection: nothing takes its place.
    fixture.pick(&["z", ".h"]);
    fixture.view.toggle_hidden();
    assert_eq!(fixture.rows(), ["m", "z"]);
    assert_eq!(fixture.for_delete(), [path("m"), path("z")]);
}

fn when_all_that_was_selected_is_hidden_nothing_is(kind: Kind) {
    let mut fixture = Fixture::new(kind);
    fixture.arrive(&[("m", 0), (".h", HIDDEN), ("z", 0)]);
    fixture.finish();
    fixture.view.toggle_hidden();
    fixture.pick(&[".h"]);
    fixture.view.toggle_hidden();
    assert!(
        fixture.for_delete().is_empty(),
        "{:?}",
        fixture.for_delete()
    );
    assert_eq!(fixture.focused(), None);
    assert_eq!(fixture.mark(), None);
}

fn the_sort_at_the_end_of_a_listing_keeps_what_was_picked_meanwhile(kind: Kind) {
    let mut fixture = Fixture::new(kind);
    fixture.arrive(&[("z", 0), ("a", 0), ("m", 0)]);
    fixture.pick(&["z"]);
    fixture.finish();
    assert_eq!(fixture.rows(), ["a", "m", "z"]);
    assert_on(&fixture, &["z"], "z");
    assert_eq!(fixture.for_delete(), [path("z")]);
}

fn the_filter_leaves_the_focus_on_its_item(kind: Kind) {
    let mut fixture = Fixture::listed(kind, &["a", "m1", "m2", "z"]);
    fixture.pick(&["m2"]);
    // The filter drops the selection, by design; F2 and Shift+click still
    // start from an item.
    fixture.view.set_filter("m");
    assert!(fixture.selected().is_empty());
    assert_eq!(fixture.focused().as_deref(), Some("m2"));
    assert_eq!(fixture.mark().as_deref(), Some("m2"));
    fixture.view.set_filter("");
    assert_eq!(fixture.focused().as_deref(), Some("m2"));

    // Filtered out: no other takes its place.
    fixture.view.set_filter("z");
    assert_eq!(fixture.focused(), None);
    assert_eq!(fixture.mark(), None);
}

fn a_name_being_edited_ends_if_its_row_moves(kind: Kind) {
    let mut fixture = Fixture::listed(kind, &["a", "b", "c"]);
    // As the control does when an edit starts, on the first row.
    fixture.view.editing = Some((0, HWND::default()));
    fixture.view.set_sort((SortKey::Name, true));
    assert!(
        fixture.view.editing.is_none(),
        "its row is another file now"
    );

    // A sort that leaves the row where it is leaves the edit alone.
    fixture.view.editing = Some((1, HWND::default()));
    fixture.view.set_sort((SortKey::Name, false));
    assert!(fixture.view.editing.is_some());
}

fn deleted_rows_come_and_go_without_moving_the_selection_off_its_files(kind: Kind) {
    let mut fixture = Fixture::listed(kind, &["m", "z"]);
    fixture.pick(&["z"]);
    let status = Arc::new(RepoStatus::parse(
        b"1 .D N... 1 1 1 a b a-gone\x001 .D N... 1 1 1 a b n-gone\x00",
    ));
    fixture.view.set_deleted(Some(DeletedFade::Windows));
    fixture
        .view
        .set_git(RowStates::new(DIR, DIR, status.clone()));
    assert_eq!(fixture.rows(), ["a-gone", "m", "n-gone", "z"]);
    assert_on(&fixture, &["z"], "z");
    assert_eq!(fixture.for_delete(), [path("z")]);

    // A deleted row picked with a file: only the file is for `Delete`; as
    // text, both.
    fixture.pick(&["n-gone", "m"]);
    assert_eq!(fixture.for_delete(), [path("m"), path("z")]);
    assert_eq!(fixture.view.selected_path_texts().len(), 3);
    assert!(!fixture.view.only_deleted_selected());
    assert!(fixture.view.path_of_row(2).is_none());

    // git hidden: they go, and what they held leaves the selection.
    fixture.view.set_git(None);
    assert_eq!(fixture.rows(), ["m", "z"]);
    assert_eq!(fixture.for_delete(), [path("m"), path("z")]);
}

fn the_column_follows_the_settings_and_a_sort_by_it_keeps_the_selection(kind: Kind) {
    let mut fixture = Fixture::listed(kind, &["a", "m", "u"]);
    let status = Arc::new(RepoStatus::parse(b"1 .M N... 1 1 1 a b m\x00? u\x00"));
    fixture.view.set_git(RowStates::new(DIR, DIR, status));
    assert!(fixture.view.list.has_git_column());
    fixture.view.set_sort((SortKey::Git, false));
    assert_eq!(fixture.rows(), ["m", "u", "a"], "modified before untracked");
    fixture.pick(&["u"]);

    // Untracked made the most urgent.
    let mut style = GitStyle::default();
    style.order = Priority::new(&[GitState::Untracked]);
    gitstyle::set(&style);
    fixture.view.looks_changed();
    assert_eq!(fixture.rows(), ["u", "m", "a"]);
    assert_on(&fixture, &["u"], "u");

    // Words, then no column at all: sorted by name, the wish kept.
    style.words = true;
    gitstyle::set(&style);
    fixture.view.looks_changed();
    assert!(fixture.view.list.has_git_column());
    style.column = false;
    gitstyle::set(&style);
    fixture.view.looks_changed();
    assert!(!fixture.view.list.has_git_column());
    assert_eq!(fixture.rows(), ["a", "m", "u"]);
    assert_on(&fixture, &["u"], "u");

    gitstyle::set(&GitStyle::default());
    fixture.view.looks_changed();
    assert_eq!(fixture.rows(), ["m", "u", "a"]);
    assert_on(&fixture, &["u"], "u");
}

#[test]
fn without_folder_marks_a_deleted_folder_keeps_its_own() {
    let status = Arc::new(RepoStatus::parse(b"1 .D N... 1 1 1 a b gone/x\x00"));
    let git = RowStates::new(DIR, DIR, status).expect("the root");
    let mut listing = Listing::default();
    listing.set_ghosts(&[("gone".to_string(), true, 0)]);
    let (_, entry) = listing.row(0).expect("its row");
    let marked = |on_disk| git.totals("gone", on_disk, false).is_some();
    assert!(marked(folder_on_disk(entry)));
    // The same folder, were it there, would say nothing.
    assert!(!marked(true));
}

fn deleted_rows_alone_are_given_to_no_action(kind: Kind) {
    let mut fixture = Fixture::listed(kind, &["m"]);
    let status = Arc::new(RepoStatus::parse(b"1 .D N... 1 1 1 a b gone/x\x00"));
    fixture.view.set_deleted(Some(DeletedFade::Windows));
    fixture.view.set_git(RowStates::new(DIR, DIR, status));
    assert_eq!(fixture.rows(), ["gone", "m"], "a folder: first");
    fixture.pick(&["gone"]);
    assert!(fixture.view.only_deleted_selected());
    assert!(fixture.for_delete().is_empty());
    assert!(fixture.view.selected_folders().is_empty());
    assert!(!fixture.view.first_selected_is_dir());
    assert_eq!(fixture.view.selected_path_texts(), [path("gone")]);
}

/// **The worst failure a file list can have:** `Delete`, copy or a drag
/// given other files than the ones shown selected. Whatever the rows go
/// through, what the actions are given is what is selected, and nothing else.
fn the_paths_given_to_the_actions_are_those_of_the_rows_shown_selected(kind: Kind) {
    const DIRECTORY: u32 = 0x10;
    let mut fixture = Fixture::new(kind);
    fixture.arrive(&[
        ("a", 0),
        (".h", HIDDEN),
        ("b", 0),
        ("c", 0),
        ("sub", DIRECTORY),
    ]);
    fixture.finish();
    // What the actions are given, and how many more the paths *as text* (for
    // copying only) hold: the deleted rows', of which there are none here.
    let given = |fixture: &Fixture| {
        let mut paths = fixture.view.selected_paths();
        paths.sort();
        let more = fixture.view.selected_path_texts().len() - paths.len();
        (paths, more)
    };

    // Picked, with a folder among them.
    fixture.pick(&["b", "sub"]);
    assert_eq!(given(&fixture), (vec![path("b"), path("sub")], 0));
    assert_eq!(fixture.view.selected_folders(), [path("sub")]);

    // Sorted the other way: the same files.
    fixture.view.set_sort((SortKey::Name, true));
    assert_eq!(given(&fixture), (vec![path("b"), path("sub")], 0));

    // A filter drops the selection (its rows moved): nothing is given, never
    // another file; what is picked then is what is given.
    fixture.view.set_filter("b");
    assert_eq!(given(&fixture), (vec![], 0));
    assert!(fixture.view.selected_folders().is_empty());
    fixture.pick(&["b"]);
    assert_eq!(given(&fixture), (vec![path("b")], 0));
    fixture.view.set_filter("");
    assert_eq!(given(&fixture), (vec![], 0), "dropped again");

    // Hidden files: what is picked while they show is given; hidden again,
    // it is not selected, so not given.
    fixture.view.toggle_hidden();
    fixture.pick(&[".h", "c"]);
    assert_eq!(given(&fixture), (vec![path(".h"), path("c")], 0));
    fixture.view.toggle_hidden();
    assert_eq!(given(&fixture), (vec![path("c")], 0));
    assert!(fixture.view.selected_folders().is_empty());
}

/// Files dragged over the list go into the folder row under the pointer;
/// over a file, a deleted folder or below the rows, into the folder shown
/// (`folder_at` says `None`). The row is shown as the drop's while asked.
fn a_drop_goes_into_the_folder_row_under_the_pointer(kind: Kind) {
    const DIRECTORY: u32 = 0x10;
    let mut fixture = Fixture::new(kind);
    fixture.arrive(&[("a.txt", 0), ("sub", DIRECTORY)]);
    fixture.finish();
    let status = Arc::new(RepoStatus::parse(b"1 .D N... 1 1 1 a b gone/x "));
    fixture.view.set_deleted(Some(DeletedFade::Windows));
    fixture.view.set_git(RowStates::new(DIR, DIR, status));
    fixture.view.place(0, 0, WIDE, HIGH);
    let rows = fixture.rows();
    let row_of = |name: &str| rows.iter().position(|r| r == name).expect(name);
    let on_screen = |client: (i32, i32)| {
        let mut point = POINT {
            x: client.0,
            y: client.1,
        };
        // SAFETY: converts for our own list window.
        let _ = unsafe { ClientToScreen(fixture.view.hwnd(), &mut point) };
        point
    };
    let over = |name: &str| on_screen(middle_of(&fixture, row_of(name)));

    let sub = row_of("sub");
    assert_eq!(
        fixture.view.folder_at(over("sub")),
        Some((sub, path("sub")))
    );
    assert_eq!(fixture.view.folder_at(over("a.txt")), None, "a file");
    assert_eq!(
        fixture.view.folder_at(over("gone")),
        None,
        "a deleted folder"
    );
    assert_eq!(
        fixture.view.folder_at(on_screen((20, HIGH - 4))),
        None,
        "below the rows"
    );

    fixture.view.set_drop_row(Some(sub));
    assert_eq!(fixture.view.drop_row(), Some(sub));
    fixture.view.set_drop_row(None);
    assert_eq!(fixture.view.drop_row(), None);
}

/// Files held near the bottom of the list scroll it down after the delay,
/// near the top back up; in the middle, nothing moves.
fn files_held_at_an_edge_scroll_the_list(kind: Kind) {
    use super::edgescroll::DELAY;
    let names: Vec<String> = (0..200).map(|i| format!("file {i:03}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = Fixture::listed(kind, &names);
    fixture.view.place(0, 0, WIDE, HIGH);
    let on_screen = |y: i32| {
        let mut point = POINT { x: 100, y };
        // SAFETY: converts for our own list window.
        let _ = unsafe { ClientToScreen(fixture.view.hwnd(), &mut point) };
        point
    };
    let area = fixture.view.list.rows_area();
    assert!(
        area.top > 0 && area.bottom > area.top + 3 * area.row,
        "{area:?}"
    );
    let (bottom, middle, top) = (
        on_screen(area.bottom - 2),
        on_screen((area.top + area.bottom) / 2),
        on_screen(area.top + 2),
    );
    let t = Instant::now();
    let at = |ms: u64| t + Duration::from_millis(ms);
    let wait = DELAY.as_millis() as u64;

    fixture.view.drag_scroll_at(Some(middle), at(0));
    fixture.view.drag_scroll_at(Some(middle), at(wait + 500));
    assert_eq!(fixture.view.list.top_row(), 0, "the middle");

    fixture.view.drag_scroll_at(Some(bottom), at(1_000));
    fixture
        .view
        .drag_scroll_at(Some(bottom), at(1_000 + wait / 2));
    assert_eq!(fixture.view.list.top_row(), 0, "not before the delay");
    for step in 0..10 {
        fixture
            .view
            .drag_scroll_at(Some(bottom), at(1_000 + wait + 50 * step));
    }
    let down = fixture.view.list.top_row();
    assert!(down > 0, "scrolled down");
    // Small steps add up to rows, on today's list too (whole rows only).
    for _ in 0..area.row {
        fixture.view.list.scroll_pixels(1);
    }
    assert_eq!(fixture.view.list.top_row(), down + 1);
    let down = down + 1;

    // Left (dropped): back at the top edge, the delay again, then up.
    fixture.view.drag_scroll(None);
    fixture.view.drag_scroll_at(Some(top), at(5_000));
    assert_eq!(fixture.view.list.top_row(), down);
    for step in 0..10 {
        fixture
            .view
            .drag_scroll_at(Some(top), at(5_000 + wait + 50 * step));
    }
    assert!(fixture.view.list.top_row() < down, "scrolled up");
}

/// Runs each of the tests above once with each list.
macro_rules! on_both_lists {
    ($($name:ident),* $(,)?) => {
        mod native_list {
            use super::*;
            $(#[test]
            fn $name() {
                super::$name(Kind::Native);
            })*
        }
        mod own_list {
            use super::*;
            $(#[test]
            fn $name() {
                super::$name(Kind::Own);
            })*
        }
    };
}

on_both_lists!(
    a_sort_asked_for_keeps_the_selection_on_its_files,
    showing_and_hiding_hidden_files_keeps_the_selection_on_its_files,
    when_all_that_was_selected_is_hidden_nothing_is,
    the_sort_at_the_end_of_a_listing_keeps_what_was_picked_meanwhile,
    the_filter_leaves_the_focus_on_its_item,
    a_name_being_edited_ends_if_its_row_moves,
    deleted_rows_come_and_go_without_moving_the_selection_off_its_files,
    the_column_follows_the_settings_and_a_sort_by_it_keeps_the_selection,
    deleted_rows_alone_are_given_to_no_action,
    the_paths_given_to_the_actions_are_those_of_the_rows_shown_selected,
    a_drop_goes_into_the_folder_row_under_the_pointer,
    files_held_at_an_edge_scroll_the_list,
);

// ------------------------------------------------------------------ painting

thread_local! {
    /// How many of the list's custom-draw notifications the view answered.
    static ANSWERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// What the list's notifications became, for the app.
    static EVENTS: std::cell::RefCell<Vec<Event>> = const { std::cell::RefCell::new(Vec::new()) };
}

fn take_events() -> Vec<Event> {
    EVENTS.with_borrow_mut(std::mem::take)
}

/// The parent's part of the app: the list's notifications go to the view.
unsafe extern "system" fn to_the_view(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    view: usize,
) -> LRESULT {
    if msg == WM_NOTIFY {
        // SAFETY: WM_NOTIFY carries an NMHDR.
        let header = unsafe { &*(lparam.0 as *const NMHDR) };
        // SAFETY: the view outlives the subclass, and no other borrow of it is
        // held while the list is asked to paint.
        let view = unsafe { &mut *(view as *mut View) };
        if let Some((result, event)) = view.on_notify(lparam) {
            EVENTS.with_borrow_mut(|events| events.extend(event));
            if header.code == NM_CUSTOMDRAW {
                ANSWERED.set(ANSWERED.get() + 1);
            }
            return result;
        }
    }
    // SAFETY: the default for everything else.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

const WIDE: i32 = 640;
const HIGH: i32 = 240;

/// Has `window` paint itself in a bitmap, and gives its pixels. This runs the
/// real drawing code: notifications, symbols, texts.
fn painted(window: HWND) -> Vec<u32> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: WIDE,
            biHeight: -HIGH,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a DIB section of ours selected in a DC of ours, read after a
    // flush, and both freed here.
    unsafe {
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bitmap =
            CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).expect("a bitmap");
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bitmap.into());
        SendMessageW(
            window,
            WM_PRINTCLIENT,
            Some(WPARAM(dc.0 as usize)),
            Some(LPARAM(PRF_CLIENT as isize)),
        );
        let _ = GdiFlush();
        let pixels =
            std::slice::from_raw_parts(bits.cast::<u32>(), (WIDE * HIGH) as usize).to_vec();
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        pixels
    }
}

#[test]
fn the_list_paints_every_look_of_git_off_screen() {
    let mut fixture = Fixture::new(Kind::Native);
    fixture.arrive(&[
        ("folder", 0x10),
        ("m", 0),
        ("new", 0),
        ("renamed", 0),
        ("clean", 0),
    ]);
    fixture.finish();
    fixture.view.place(0, 0, WIDE, HIGH);
    let view = &raw mut fixture.view;
    // SAFETY: our own window; the view outlives it (the fixture destroys it).
    let _ = unsafe { SetWindowSubclass(fixture.parent, Some(to_the_view), 7, view as usize) };
    let list = fixture.view.hwnd();
    let plain = painted(list);

    let status = Arc::new(RepoStatus::parse(
        b"1 MM N... 1 1 1 a b m\x00? new\x002 R. N... 1 1 1 a b R100 renamed\x00was\x00\
          1 .M N... 1 1 1 a b folder/x\x001 .D N... 1 1 1 a b gone\x00",
    ));
    fixture.view.set_deleted(Some(DeletedFade::Own));
    fixture.view.set_badges(Some(BadgeLook::default()));
    fixture.view.set_git(RowStates::new(DIR, DIR, status));
    ANSWERED.set(0);
    let symbols = painted(list);
    assert!(
        ANSWERED.get() > 5,
        "the custom drawing ran: {}",
        ANSWERED.get()
    );
    assert!(symbols != plain, "git's marks are drawn");

    let mut style = GitStyle::default();
    style.words = true;
    style.name_color = true;
    gitstyle::set(&style);
    fixture.view.looks_changed();
    let words = painted(list);
    assert!(words != symbols);

    // Every shape, a glyph, an icon the catalog has not, and nothing.
    style.words = false;
    for (state, symbol) in [
        (GitState::Modified, GitSymbol::of_shape("dotted")),
        (GitState::Staged, Some(GitSymbol::Icon("star".into()))),
        (GitState::Untracked, Some(GitSymbol::Icon("no such".into()))),
        (GitState::Renamed, GitSymbol::of_shape("none")),
        (GitState::Deleted, GitSymbol::of_shape("diamond")),
    ] {
        style.of_mut(state).symbol = symbol;
    }
    style.folders = false;
    gitstyle::set(&style);
    fixture.view.looks_changed();
    assert!(painted(list) != words);

    // Every state without a symbol: badges and cells empty, no picture bad.
    for state in GitState::ALL {
        style.of_mut(state).symbol = Some(GitSymbol::Nothing);
    }
    gitstyle::set(&style);
    fixture.view.looks_changed();
    painted(list);

    gitstyle::set(&GitStyle::default());
    fixture.view.looks_changed();
    painted(list);
    // SAFETY: our own subclass, taken off before the view goes.
    let _ = unsafe { RemoveWindowSubclass(fixture.parent, Some(to_the_view), 7) };
}

// ------------------------------------------------------------- the list of ours

fn send(window: HWND, message: u32, wparam: usize, lparam: isize) {
    // SAFETY: a message to a window of ours, with nothing pointed to.
    unsafe {
        SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam)));
    }
}

fn click(window: HWND, x: i32, y: i32, flags: usize) {
    send(
        window,
        WM_LBUTTONDOWN,
        flags,
        ((y as isize) << 16) | (x as isize & 0xFFFF),
    );
}

/// Our list, in a window never shown, with `names` listed. Once the fixture
/// is where it stays, [`attach`] has the parent pass the list's notices to the
/// view, and [`let_go`] takes that off.
fn own_list_with(names: &[&str]) -> Fixture {
    let fixture = Fixture::listed(Kind::Own, names);
    fixture.view.place(0, 0, WIDE, HIGH);
    fixture
}

fn attach(fixture: &mut Fixture) {
    let view = &raw mut fixture.view;
    // SAFETY: our own window; the view outlives it (the fixture destroys it).
    let _ = unsafe { SetWindowSubclass(fixture.parent, Some(to_the_view), 7, view as usize) };
    take_events();
}

fn let_go(fixture: &Fixture) {
    // SAFETY: our own subclass, taken off before the view goes.
    let _ = unsafe { RemoveWindowSubclass(fixture.parent, Some(to_the_view), 7) };
}

/// The mark of a file cut or copied: a bar at the row's left edge, dashed for
/// a cut; nothing else of the row changes (its picture is not faded).
#[test]
fn a_file_cut_or_copied_has_a_bar_at_its_left_edge() {
    let fixture = own_list_with(&["alpha", "beta", "gamma"]);
    let list = fixture.view.hwnd();
    let plain = painted(list);
    let row = fixture.view.list.name_rect(1).expect("beta's row");
    let changed = |pixels: &[u32]| -> Vec<(i32, i32)> {
        (0..WIDE * HIGH)
            .filter(|&at| pixels[at as usize] != plain[at as usize])
            .map(|at| (at % WIDE, at / WIDE))
            .collect()
    };

    crate::ui::clipmarks::set_for_test(&[path("beta")], false);
    let copied = painted(list);
    let whole = changed(&copied);
    assert!(!whole.is_empty(), "the bar is drawn");
    for &(x, y) in &whole {
        assert!(x < 4, "only the bar, at the left edge: {x}, {y}");
        assert!(row.top <= y && y < row.bottom, "only beta's row: {y}");
    }

    crate::ui::clipmarks::set_for_test(&[path("beta")], true);
    let dashed = changed(&painted(list));
    assert!(
        !dashed.is_empty() && dashed.len() < whole.len(),
        "a cut's is dashed"
    );
    assert!(dashed.iter().all(|point| whole.contains(point)));

    crate::ui::clipmarks::set_for_test(&[], false);
    assert_eq!(painted(list), plain, "gone with the clipboard");
}

/// `<marks>` changes how a mark looks: a fill over the whole row, the name's
/// colour, the picture faded, or nothing; each kind keeps its own.
#[test]
fn the_marks_look_as_the_settings_say() {
    use crate::ui::clipmarks;
    use y_plore::settings::{MarkStyles, Settings};
    let fixture = own_list_with(&["alpha", "beta", "gamma"]);
    let list = fixture.view.hwnd();
    let plain = painted(list);
    let row = fixture.view.list.name_rect(1).expect("beta's row");
    let changed = |pixels: &[u32]| -> Vec<(i32, i32)> {
        (0..WIDE * HIGH)
            .filter(|&at| pixels[at as usize] != plain[at as usize])
            .map(|at| (at % WIDE, at / WIDE))
            .collect()
    };
    let with = |marks: &str| {
        let loaded = Settings::parse(&format!("<y-plore><marks>{marks}</marks></y-plore>"));
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        clipmarks::set_style(&loaded.settings.marks);
        changed(&painted(list))
    };
    let in_row =
        |points: &[(i32, i32)]| points.iter().all(|&(_, y)| row.top <= y && y < row.bottom);
    clipmarks::set_for_test(&[path("beta")], true);

    let tint = with(r#"<mark kind="cut" style="tint"/>"#);
    assert!(in_row(&tint), "only beta's row");
    assert!(tint.iter().any(|&(x, _)| x > 300), "across the row");

    let text = with(r#"<mark kind="cut" style="text"/>"#);
    assert!(!text.is_empty() && in_row(&text));
    assert!(
        text.iter().all(|&(x, _)| x >= row.left),
        "the name only: {text:?}"
    );

    let explorer = with(r#"<mark kind="cut" style="explorer"/>"#);
    assert!(!explorer.is_empty() && in_row(&explorer));
    assert!(
        explorer.iter().all(|&(x, _)| 4 <= x && x < row.left),
        "the picture only"
    );

    assert!(with(r#"<mark kind="cut" style="none"/>"#).is_empty());
    // The copy's mark is its own: a copy still has its bar.
    clipmarks::set_for_test(&[path("beta")], false);
    let bar = with(r#"<mark kind="cut" style="none"/>"#);
    assert!(!bar.is_empty() && bar.iter().all(|&(x, _)| x < 4));

    clipmarks::set_style(&MarkStyles::default());
    clipmarks::set_for_test(&[], false);
}

/// The header's menu (N2): our list hides and shows its columns (never the
/// name), fits one, and resets them; today's list offers none of it.
#[test]
fn the_columns_can_be_hidden_fitted_and_reset_on_our_list_only() {
    use crate::ui::view::control::Column;
    use windows::Win32::UI::Controls::{HDM_GETITEMCOUNT, WC_HEADERW};
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    use windows::core::PCWSTR;
    let native = Fixture::listed(Kind::Native, &["a"]);
    assert_eq!(native.view.optional_columns(), None, "today's list");

    let mut fixture = own_list_with(&[
        "alpha",
        "a much longer name than the column holds, longer still, and longer again",
    ]);
    let list = fixture.view.hwnd();
    let all = [(Column::Modified, true), (Column::Size, true)];
    assert_eq!(fixture.view.optional_columns(), Some(all.to_vec()));
    // The header's items are the columns shown.
    // SAFETY: our own windows; a message that takes nothing.
    let header =
        unsafe { FindWindowExW(Some(list), None, WC_HEADERW, PCWSTR::null()) }.expect("the header");
    let items = || unsafe { SendMessageW(header, HDM_GETITEMCOUNT, None, None) }.0;
    assert_eq!(items(), 3);

    fixture
        .view
        .set_hidden_columns(&[Column::Size, Column::Name]);
    assert_eq!(
        fixture.view.optional_columns(),
        Some(vec![(Column::Modified, true), (Column::Size, false)]),
        "the name is never hidden"
    );
    assert_eq!(items(), 2, "the size column is gone");
    // Its rows are still found where they were.
    let (x, y) = middle_of(&fixture, 1);
    assert_eq!(fixture.view.list.row_at(POINT { x, y }), Some(1));

    // Fitted to the long name: the name column grows.
    let before = fixture.view.list.name_rect(1).expect("a row");
    fixture.view.fit_column(Column::Name);
    let after = fixture.view.list.name_rect(1).expect("a row");
    assert!(after.right > before.right, "{before:?} {after:?}");

    fixture.view.reset_columns();
    assert_eq!(fixture.view.optional_columns(), Some(all.to_vec()));
    assert_eq!(items(), 3);
    assert_eq!(fixture.view.list.name_rect(1), Some(before), "as at first");
}

#[test]
fn esc_in_the_list_clears_the_filter_first_then_cancels_a_cut() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    let mut fixture = own_list_with(&["alpha", "beta"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    fixture.view.set_filter("a");
    take_events();
    send(list, WM_KEYDOWN, usize::from(VK_ESCAPE.0), 0);
    assert_eq!(take_events(), [Event::ClearFilter]);
    fixture.view.set_filter("");
    take_events();
    send(list, WM_KEYDOWN, usize::from(VK_ESCAPE.0), 0);
    assert_eq!(take_events(), [Event::CancelCut]);
    let_go(&fixture);
}

/// The middle of row `row`, in the list's own area.
fn middle_of(fixture: &Fixture, row: usize) -> (i32, i32) {
    let rect = fixture.view.list.name_rect(row).expect("a row");
    (rect.left + 20, (rect.top + rect.bottom) / 2)
}

#[test]
fn the_list_of_ours_tells_the_app_what_the_user_did() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DELETE, VK_F5, VK_RETURN, VK_UP};
    const SHIFT: usize = 0x4;
    let mut fixture = own_list_with(&["a", "b", "c", "d"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();

    let (x, y) = middle_of(&fixture, 1);
    click(list, x, y, 0);
    assert_eq!(fixture.selected(), ["b"]);
    // What the actions would be given is the file clicked, and no other.
    assert_eq!(fixture.view.selected_paths(), [path("b")]);
    assert_eq!(fixture.focused().as_deref(), Some("b"));
    assert_eq!(take_events(), [Event::Selection]);

    let (x, y) = middle_of(&fixture, 3);
    click(list, x, y, SHIFT);
    assert_eq!(fixture.selected(), ["b", "c", "d"]);
    assert_eq!(
        fixture.view.selected_paths(),
        [path("b"), path("c"), path("d")]
    );
    take_events();

    // A key of movement, then Enter on the row it came to.
    send(list, WM_KEYDOWN, usize::from(VK_UP.0), 0);
    assert_eq!(fixture.focused().as_deref(), Some("c"));
    assert_eq!(fixture.selected(), ["c"]);
    assert_eq!(fixture.view.selected_paths(), [path("c")]);
    send(list, WM_KEYDOWN, usize::from(VK_RETURN.0), 0);
    assert_eq!(take_events(), [Event::Selection, Event::Open(2)]);

    // What is not the list's own goes to the view, which says what it is.
    send(list, WM_KEYDOWN, usize::from(VK_F5.0), 0);
    send(list, WM_KEYDOWN, usize::from(VK_DELETE.0), 0);
    assert_eq!(
        take_events(),
        [Event::Refresh, Event::Delete { permanent: false }]
    );

    // Letters jump to a name.
    send(list, WM_CHAR, usize::from(b'd'), 0);
    assert_eq!(fixture.focused().as_deref(), Some("d"));
    take_events();

    // Two clicks on a row open it.
    let (x, y) = middle_of(&fixture, 0);
    click(list, x, y, 0);
    click(list, x, y, 0);
    let events = take_events();
    assert_eq!(events.last(), Some(&Event::Open(0)), "{events:?}");

    // A right click is about the row under it: not selected, it becomes the
    // selection alone; selected, the selection stays (the menu acts on it).
    let (x, y) = middle_of(&fixture, 2);
    click(list, x, y, 0);
    let (x1, y1) = middle_of(&fixture, 3);
    click(list, x1, y1, SHIFT);
    assert_eq!(fixture.selected(), ["c", "d"]);
    send(
        list,
        WM_RBUTTONDOWN,
        0,
        ((y as isize) << 16) | (x as isize & 0xFFFF),
    );
    assert_eq!(fixture.selected(), ["c", "d"], "on a selected row");
    let (xa, ya) = middle_of(&fixture, 0);
    send(
        list,
        WM_RBUTTONDOWN,
        0,
        ((ya as isize) << 16) | (xa as isize & 0xFFFF),
    );
    assert_eq!(fixture.selected(), ["a"], "on another row");
    assert_eq!(fixture.view.selected_paths(), [path("a")]);
    take_events();

    // A click on nothing selects nothing.
    click(list, 2, 2, 0);
    click(list, 400, 2_000, 0);
    assert!(fixture.selected().is_empty());
    let_go(&fixture);
}

#[test]
fn the_list_of_ours_paints_every_state_off_screen() {
    let mut fixture = own_list_with(&["folder", "m", "new", "z"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let plain = painted(list);
    assert!(
        plain.iter().any(|&pixel| pixel != plain[0]),
        "rows are drawn"
    );

    // Selected, with the focus.
    fixture.pick(&["m", "z"]);
    let selected = painted(list);
    assert!(selected != plain, "the selection is drawn");

    // git's badges and a deleted row, faded the two ways.
    let status = Arc::new(RepoStatus::parse(
        b"1 MM N... 1 1 1 a b m\x00? new\x001 .D N... 1 1 1 a b gone\x00",
    ));
    fixture.view.set_badges(Some(BadgeLook::default()));
    for fade in [DeletedFade::Windows, DeletedFade::Own] {
        fixture.view.set_deleted(Some(fade));
        fixture
            .view
            .set_git(RowStates::new(DIR, DIR, status.clone()));
        assert!(painted(list) != selected, "git shows");
    }
    let mut style = GitStyle::default();
    style.name_color = true;
    gitstyle::set(&style);
    fixture.view.looks_changed();
    painted(list);

    // Scrolled past the rows, and with none.
    fixture.view.list.scroll_to_top(1_000, 6);
    painted(list);
    fixture.view.set_git(None);
    gitstyle::set(&GitStyle::default());
    fixture.view.list.set_count(0, false);
    painted(list);
    let_go(&fixture);
}

// --------------------------------------------------------------- screen readers

/// What a UI Automation client reads of the list in `window`, said in text;
/// `None` if this machine has no UI Automation to make a client of.
fn read_by_a_client(window: HWND) -> Option<String> {
    let handle = window.0 as isize;
    crate::ui::ownlist::access::client::ask(move |client| client.digest(HWND(handle as _)))
        .map(|read| read.expect("the client read the list"))
}

/// What a client reads of each list with `names` listed and `picked` selected,
/// as listed, sorted the other way and filtered by `filter`; the two lists
/// must say the same each time. Said and passed if there is no UI Automation.
fn both_lists_say_the_same(names: &[&str], picked: &[&str], filter: &str) -> Option<String> {
    let mut said: Vec<[String; 3]> = Vec::new();
    for kind in [Kind::Native, Kind::Own] {
        let mut fixture = Fixture::listed(kind, names);
        fixture.view.place(0, 0, WIDE, HIGH);
        attach(&mut fixture);
        fixture.pick(picked);
        let list = fixture.view.hwnd();
        let Some(first) = read_by_a_client(list) else {
            println!("no UI Automation here: not checked");
            let_go(&fixture);
            return None;
        };
        // The rows move: sorted the other way, then filtered.
        fixture.view.set_sort((SortKey::Name, true));
        let sorted = read_by_a_client(list).expect("a client");
        fixture.view.set_filter(filter);
        let filtered = read_by_a_client(list).expect("a client");
        let_go(&fixture);
        said.push([first, sorted, filtered]);
    }
    for (at, when) in ["as listed", "sorted the other way", "filtered"]
        .iter()
        .enumerate()
    {
        assert_eq!(
            said[0][at], said[1][at],
            "{when}\n--- today's:\n{}\n--- ours:\n{}",
            said[0][at], said[1][at]
        );
    }
    Some(said[1][1].clone())
}

#[test]
fn a_screen_reader_gets_the_same_from_both_lists_also_after_the_rows_move() {
    let names = ["alpha", "beta", "gamma", "delta", "epsilon"];
    let Some(sorted) = both_lists_say_the_same(&names, &["beta", "delta"], "a") else {
        return;
    };
    // What was said is what is there: the selected files, by name.
    assert!(sorted.contains("selection: 2: delta, beta"), "{sorted}");
    assert!(sorted.contains("scroll=false"), "all of it is in sight");
}

#[test]
fn a_screen_reader_gets_the_same_from_both_lists_when_the_rows_need_scrolling() {
    let names: Vec<String> = (0..300).map(|n| format!("file-{n:03}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let Some(sorted) = both_lists_say_the_same(&names, &["file-007", "file-150"], "-1") else {
        return;
    };
    assert!(sorted.contains("scroll=true"), "{sorted}");
    assert!(sorted.contains("grid: 300 rows"), "{sorted}");
}

/// The early check of step 2: everything of 100 000 selected, and a client
/// asking for the selection, on both lists. Run by hand:
/// `cargo test -p y-plore --release --bin y-plore everything_selected -- --ignored`
///
/// **The result is in a file**, `y-plore-everything-selected.txt` in the
/// temporary folder (`%TEMP%`): the program has no console (`main.rs` is a
/// windows-subsystem program, and so is its test), so what it prints is not
/// seen when it runs from a terminal.
#[test]
#[ignore = "a measurement: makes 100 000 rows twice and reads them all"]
fn everything_selected_of_100_000_costs_what_with_a_screen_reader() {
    use std::io::Write;
    let file = std::env::temp_dir().join("y-plore-everything-selected.txt");
    let _ = std::fs::remove_file(&file);
    // Each line is written as it is made, so that a crash keeps the others.
    let note = |line: String| {
        println!("{line}");
        if let Ok(mut out) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)
        {
            let _ = writeln!(out, "{line}");
        }
    };
    let names: Vec<String> = (0..100_000).map(|n| format!("file-{n:06}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let all: Vec<usize> = (0..names.len()).collect();
    for kind in [Kind::Native, Kind::Own] {
        note(format!("{kind:?}: starting"));
        let mut fixture = Fixture::listed(kind, &names);
        fixture.view.place(0, 0, WIDE, HIGH);
        attach(&mut fixture);
        fixture.view.list.reset(names.len(), &all, Some(0), Some(0));
        let list = fixture.view.hwnd();
        let handle = list.0 as isize;
        let before = y_plore::metrics::memory();
        let said = crate::ui::ownlist::access::client::ask(move |client| {
            client.selected(HWND(handle as _))
        });
        let after = y_plore::metrics::memory();
        let_go(&fixture);
        let Some(said) = said else {
            note("no UI Automation here: nothing to measure".to_string());
            return;
        };
        match said {
            Ok((count, took)) => note(format!(
                "{kind:?}: {count} selected, told in {:.2} s; private working set {:.2} MB -> {:.2} MB (the client's own thread included)",
                took.as_secs_f64(),
                before.private_working_set as f64 / 1_048_576.0,
                after.private_working_set as f64 / 1_048_576.0,
            )),
            Err(error) => note(format!("{kind:?}: the client failed: {error}")),
        }
    }
    note("done".to_string());
}

// --------------------------------------------------- the mouse in the list of ours

const MK_LBUTTON: usize = 0x1;
const MK_CONTROL: usize = 0x8;

fn point(x: i32, y: i32) -> isize {
    ((y as isize) << 16) | (x as isize & 0xFFFF)
}

/// The pointer at (`x`, `y`) with the left button down.
fn drag_to(window: HWND, x: i32, y: i32, flags: usize) {
    send(window, WM_MOUSEMOVE, MK_LBUTTON | flags, point(x, y));
}

fn release(window: HWND, x: i32, y: i32) {
    send(window, WM_LBUTTONUP, 0, point(x, y));
}

/// A point on no row: under the last one, inside the columns.
fn empty_place(fixture: &Fixture, rows: usize) -> (i32, i32) {
    let (x, y) = middle_of(fixture, rows - 1);
    (x, y + 40)
}

#[test]
fn a_press_on_a_selected_row_keeps_the_others_until_the_button_is_up() {
    let mut fixture = own_list_with(&["a", "b", "c", "d", "e"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let (x, y) = middle_of(&fixture, 1);
    click(list, x, y, 0);
    release(list, x, y);
    let (x3, y3) = middle_of(&fixture, 3);
    click(list, x3, y3, MK_CONTROL);
    release(list, x3, y3);
    assert_eq!(fixture.selected(), ["b", "d"]);

    // Down on one of them: the other stays selected, so they can be dragged
    // together.
    click(list, x, y, 0);
    assert_eq!(fixture.selected(), ["b", "d"], "not yet");
    assert_eq!(fixture.focused().as_deref(), Some("b"));
    // Up without having moved: it was a click on that one alone.
    release(list, x, y);
    assert_eq!(fixture.selected(), ["b"]);
    assert_eq!(fixture.view.selected_paths(), [path("b")]);

    // Control keeps it as it was: a click that adds or takes away is at once.
    click(list, x3, y3, MK_CONTROL);
    release(list, x3, y3);
    click(list, x3, y3, MK_CONTROL);
    release(list, x3, y3);
    assert_eq!(fixture.selected(), ["b"]);
    let_go(&fixture);
}

#[test]
fn a_press_that_goes_far_starts_a_drag_of_the_whole_selection() {
    let mut fixture = own_list_with(&["a", "b", "c", "d", "e"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let (x, y) = middle_of(&fixture, 1);
    click(list, x, y, 0);
    release(list, x, y);
    let (x3, y3) = middle_of(&fixture, 3);
    click(list, x3, y3, MK_CONTROL);
    release(list, x3, y3);
    take_events();

    // Down on a selected row, and a small move: still only a press.
    click(list, x, y, 0);
    take_events(); // the focus came to the row
    drag_to(list, x + 1, y, 0);
    assert!(take_events().is_empty());
    // A far one: the drag starts, with both files, and nothing was dropped.
    drag_to(list, x + 60, y + 30, 0);
    assert_eq!(take_events(), [Event::Drag]);
    assert_eq!(fixture.selected(), ["b", "d"]);
    assert_eq!(fixture.view.selected_paths(), [path("b"), path("d")]);
    // Once, and the button's release then does nothing more.
    drag_to(list, x + 90, y + 40, 0);
    release(list, x + 90, y + 40);
    assert!(take_events().is_empty());
    assert_eq!(fixture.selected(), ["b", "d"]);

    // Down on a row that is not selected: it is the selection, and goes.
    let (x0, y0) = middle_of(&fixture, 0);
    click(list, x0, y0, 0);
    drag_to(list, x0 + 60, y0 + 30, 0);
    assert_eq!(take_events().last(), Some(&Event::Drag));
    assert_eq!(fixture.view.selected_paths(), [path("a")]);
    let_go(&fixture);
}

#[test]
fn a_rectangle_selects_the_rows_it_touches() {
    let mut fixture = own_list_with(&["a", "b", "c", "d", "e"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let (x, y) = middle_of(&fixture, 2);
    let (empty_x, empty_y) = empty_place(&fixture, 5);

    // From under the last row up to the third: it touches the third to the
    // last, and no more.
    click(list, empty_x, empty_y, 0);
    assert!(fixture.selected().is_empty(), "nothing yet");
    drag_to(list, empty_x, y, 0);
    assert_eq!(fixture.selected(), ["c", "d", "e"]);
    // Smaller: what it left is not selected any more.
    let (_, y3) = middle_of(&fixture, 3);
    drag_to(list, empty_x, y3, 0);
    assert_eq!(fixture.selected(), ["d", "e"]);
    // Up to the top, past the first row: all of them.
    drag_to(list, empty_x, 2, 0);
    assert_eq!(fixture.selected(), ["a", "b", "c", "d", "e"]);
    release(list, empty_x, 2);
    assert_eq!(fixture.selected().len(), 5);
    assert_eq!(fixture.view.selected_paths().len(), 5);

    // A new rectangle without Control starts from nothing...
    click(list, empty_x, empty_y, 0);
    assert!(fixture.selected().is_empty());
    release(list, empty_x, empty_y);
    // ...with Control it adds to what there was.
    let (x0, y0) = middle_of(&fixture, 0);
    click(list, x0, y0, 0);
    release(list, x0, y0);
    click(list, empty_x, empty_y, MK_CONTROL);
    drag_to(list, empty_x, y3, MK_CONTROL);
    assert_eq!(fixture.selected(), ["a", "d", "e"]);
    release(list, empty_x, y3);
    assert_eq!(fixture.selected(), ["a", "d", "e"]);

    // A rectangle right of the columns touches no row.
    click(list, 590, empty_y, 0);
    drag_to(list, 600, y, 0);
    assert!(fixture.selected().is_empty());
    release(list, 600, y);
    let _ = x;
    let_go(&fixture);
}

#[test]
fn a_rectangle_is_painted_and_ends_when_the_mouse_is_taken() {
    let mut fixture = own_list_with(&["a", "b", "c", "d", "e"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let plain = painted(list);
    let (x, y) = middle_of(&fixture, 1);
    let (empty_x, empty_y) = empty_place(&fixture, 5);
    click(list, empty_x, empty_y, 0);
    drag_to(list, x + 100, y, 0);
    let drawn = painted(list);
    assert!(drawn != plain, "the rectangle and the selection show");
    // Something else takes the mouse (a menu, another window): it is over,
    // and what it selected stays.
    send(list, WM_CAPTURECHANGED, 0, 0);
    assert_eq!(fixture.selected(), ["b", "c", "d", "e"]);
    // A later move with the button down does nothing more.
    drag_to(list, empty_x, 2, 0);
    assert_eq!(fixture.selected(), ["b", "c", "d", "e"]);
    let_go(&fixture);
}

// ------------------------------------------------------------- the rename box of ours

/// The box of the edit in progress.
fn box_of(fixture: &Fixture) -> HWND {
    fixture.view.editing.expect("an edit").1
}

fn is_there(window: HWND) -> bool {
    // SAFETY: a plain query about a window that may be gone.
    unsafe { windows::Win32::UI::WindowsAndMessaging::IsWindow(Some(window)) }.as_bool()
}

/// The box's own text, as the user types: put in, as a keystroke would.
fn type_in(edit: HWND, text: &str) {
    let units = y_plore::ui::wide(text);
    // SAFETY: our own edit control; a NUL-terminated text.
    let _ = unsafe {
        windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(
            edit,
            windows::core::PCWSTR(units.as_ptr()),
        )
    };
}

/// Picks `name` and starts the app's edit on it. (Called once the fixture is
/// where it stays and [`attach`]ed: it must not be moved after that.)
fn begin(fixture: &mut Fixture, name: &str) {
    fixture.pick(&[name]);
    fixture.view.begin_rename();
    assert!(fixture.view.is_editing());
    take_events();
}

#[test]
fn the_rename_box_lands_on_the_name_and_grows_as_it_is_typed_in() {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::MapWindowPoints;
    use windows::Win32::UI::Controls::{EM_GETSEL, EM_POSFROMCHAR};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
    let mut fixture = own_list_with(&["alpha", "beta.txt", "gamma"]);
    attach(&mut fixture);
    begin(&mut fixture, "beta.txt");
    let (edit, row) = (box_of(&fixture), fixture.view.editing.unwrap().0);
    assert_eq!(row, 1);
    // What is in it: the name, without its extension selected.
    assert_eq!(text_of(edit), "beta.txt");
    let (mut start, mut end) = (0u32, 0u32);
    send_ptr(edit, EM_GETSEL, &mut start, &mut end);
    assert_eq!((start, end), (0, 4), "the name but for `.txt`");

    // Where it is: its first letter on the name's, at the name's height.
    let rect_of = |edit: HWND| {
        let mut rect = RECT::default();
        // SAFETY: our own windows, valid out pointers.
        unsafe {
            let _ = GetWindowRect(edit, &mut rect);
            let mut corners = [
                POINT {
                    x: rect.left,
                    y: rect.top,
                },
                POINT {
                    x: rect.right,
                    y: rect.bottom,
                },
            ];
            MapWindowPoints(None, Some(fixture.view.hwnd()), &mut corners);
            RECT {
                left: corners[0].x,
                top: corners[0].y,
                right: corners[1].x,
                bottom: corners[1].y,
            }
        }
    };
    let name = fixture.view.list.name_rect(row).expect("the name");
    let before = rect_of(edit);
    let first = send_value(edit, EM_POSFROMCHAR, 0, 0);
    let letter_x = before.left + 1 + (first & 0xFFFF) as i16 as i32;
    assert!(
        (letter_x - name.left).abs() <= 1,
        "the first letter at {letter_x}, the name's at {}",
        name.left
    );
    let middle = (before.top + before.bottom) / 2;
    assert!(
        (middle - (name.top + name.bottom) / 2).abs() <= 2,
        "the box is on the row"
    );

    // Typed in, it grows, and stays in the name's column.
    type_in(edit, "a much longer name than it was, by far.txt");
    let after = rect_of(edit);
    assert!(after.right - after.left > before.right - before.left);
    assert_eq!(
        after.left, before.left,
        "its first letter stays where it was"
    );
    let column = fixture.view.list.name_rect(row).unwrap().right;
    assert!(
        after.right <= column + 8,
        "not past the column: {after:?}, {column}"
    );
    let_go(&fixture);
}

fn text_of(window: HWND) -> String {
    let mut units = [0u16; 400];
    // SAFETY: our own edit control and a buffer of the size given.
    let got =
        unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(window, &mut units) };
    String::from_utf16_lossy(&units[..got.max(0) as usize])
}

fn send_value(window: HWND, message: u32, wparam: usize, lparam: isize) -> isize {
    // SAFETY: a message to our own window, with nothing pointed to.
    unsafe { SendMessageW(window, message, Some(WPARAM(wparam)), Some(LPARAM(lparam))) }.0
}

fn send_ptr(window: HWND, message: u32, first: &mut u32, second: &mut u32) {
    // SAFETY: `EM_GETSEL` writes through two valid pointers.
    unsafe {
        SendMessageW(
            window,
            message,
            Some(WPARAM(first as *mut u32 as usize)),
            Some(LPARAM(second as *mut u32 as isize)),
        );
    }
}

#[test]
fn enter_renames_and_what_is_not_a_new_valid_name_renames_nothing() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN};
    let rename_to = |fixture: &Fixture, text: &str, key: u16| {
        let edit = box_of(fixture);
        type_in(edit, text);
        send(edit, WM_KEYDOWN, usize::from(key), 0);
        assert!(!is_there(edit), "the box is gone");
        assert!(!fixture.view.is_editing());
        take_events()
    };
    let named = ["alpha", "beta.txt", "gamma"];

    // Enter with a new name: the app is asked to rename that row.
    let mut fixture = own_list_with(&named);
    attach(&mut fixture);
    begin(&mut fixture, "beta.txt");
    assert_eq!(
        rename_to(&fixture, "bigger.txt", VK_RETURN.0),
        [Event::Renamed {
            row: 1,
            name: "bigger.txt".into()
        }]
    );
    let_go(&fixture);

    // Esc, the same name, a name that is taken (any case), an empty one:
    // nothing is renamed.
    for (text, key) in [
        ("another", VK_ESCAPE.0),
        ("beta.txt", VK_RETURN.0),
        ("GAMMA", VK_RETURN.0),
        ("", VK_RETURN.0),
        ("   ", VK_RETURN.0),
    ] {
        let mut fixture = own_list_with(&named);
        attach(&mut fixture);
        begin(&mut fixture, "beta.txt");
        assert_eq!(
            rename_to(&fixture, text, key),
            [],
            "{text:?} with key {key}"
        );
        let_go(&fixture);
    }

    // The box losing the keyboard (a click elsewhere) is Enter.
    let mut fixture = own_list_with(&named);
    attach(&mut fixture);
    begin(&mut fixture, "alpha");
    let edit = box_of(&fixture);
    type_in(edit, "zeta");
    send(edit, WM_KILLFOCUS, 0, 0);
    assert!(!is_there(edit));
    assert_eq!(
        take_events(),
        [Event::Renamed {
            row: 0,
            name: "zeta".into()
        }]
    );
    let_go(&fixture);
}

#[test]
fn a_row_that_moves_while_its_name_is_edited_ends_the_edit_without_renaming() {
    // The first row goes to the last: the box is of another file now.
    let mut fixture = own_list_with(&["alpha", "beta.txt", "gamma"]);
    attach(&mut fixture);
    begin(&mut fixture, "alpha");
    let edit = box_of(&fixture);
    type_in(edit, "renamed");
    fixture.view.set_sort((SortKey::Name, true));
    assert!(!fixture.view.is_editing());
    assert!(!is_there(edit), "the box is taken away");
    assert!(take_events().is_empty(), "and nothing is renamed");
    let_go(&fixture);

    // A sort that leaves the row where it is leaves the box alone, and it
    // follows the file (the middle one stays in the middle).
    let mut fixture = own_list_with(&["alpha", "beta.txt", "gamma"]);
    attach(&mut fixture);
    begin(&mut fixture, "beta.txt");
    let edit = box_of(&fixture);
    fixture.view.set_sort((SortKey::Name, true));
    assert!(fixture.view.is_editing());
    assert!(is_there(edit));
    let_go(&fixture);
}

#[test]
fn another_folder_or_a_row_out_of_sight_takes_the_box_away() {
    // Another folder.
    let mut fixture = own_list_with(&["alpha", "beta.txt", "gamma"]);
    attach(&mut fixture);
    begin(&mut fixture, "beta.txt");
    let edit = box_of(&fixture);
    fixture.view.list.set_count(0, false);
    assert!(!is_there(edit));
    assert!(!fixture.view.is_editing());
    let_go(&fixture);

    // Scrolled away: the box would be where the name is not.
    let names: Vec<String> = (0..300).map(|n| format!("file-{n:03}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = own_list_with(&names);
    attach(&mut fixture);
    fixture.pick(&["file-150"]);
    fixture.view.begin_rename();
    let edit = box_of(&fixture);
    assert!(is_there(edit));
    fixture.view.list.scroll_to_top(0, 300);
    assert!(!is_there(edit));
    assert!(!fixture.view.is_editing(), "the app is not kept waiting");
    let_go(&fixture);
}

#[test]
fn a_new_folder_is_named_as_soon_as_it_is_listed() {
    let mut fixture = own_list_with(&["alpha", "gamma"]);
    attach(&mut fixture);
    fixture.view.select_when_listed("New folder", true);
    fixture.arrive(&[("New folder", 0x10)]);
    fixture.finish();
    fixture.view.apply_pending();
    assert!(fixture.view.is_editing());
    assert_eq!(text_of(box_of(&fixture)), "New folder");
    assert_eq!(fixture.selected(), ["New folder"]);
    // Esc leaves it with the name it has.
    let edit = box_of(&fixture);
    send(
        edit,
        WM_KEYDOWN,
        usize::from(windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE.0),
        0,
    );
    assert!(!is_there(edit));
    assert!(take_events().is_empty());
    let_go(&fixture);
}

#[test]
fn a_second_click_on_a_selected_name_renames_it_unless_another_comes() {
    const RENAME_TIMER: usize = 2;
    let mut fixture = own_list_with(&["alpha", "beta.txt", "gamma"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let (x, y) = middle_of(&fixture, 1);
    // The first click selects.
    click(list, x, y, 0);
    release(list, x, y);
    take_events();
    // The second, on the name, waits for a third: when none comes, F2.
    click(list, x, y, 0);
    release(list, x, y);
    take_events();
    send(list, WM_TIMER, RENAME_TIMER, 0);
    assert!(take_events().contains(&Event::Rename));
    let _ = fixture.selected();
    let_go(&fixture);
}

// ----------------------------------------------------------- the git column of ours

/// The header control of the list, which is a child of it.
fn header_of(list: HWND) -> HWND {
    use windows::Win32::UI::Controls::WC_HEADERW;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;
    // SAFETY: a query for a child of our own window.
    unsafe { FindWindowExW(Some(list), None, WC_HEADERW, None) }.expect("the header")
}

/// The titles of the header's items, in order.
fn titles_of(header: HWND) -> Vec<String> {
    use windows::Win32::UI::Controls::{HDI_TEXT, HDITEMW, HDM_GETITEMCOUNT, HDM_GETITEMW};
    let count = send_value(header, HDM_GETITEMCOUNT, 0, 0).max(0) as usize;
    (0..count)
        .map(|at| {
            let mut units = [0u16; 40];
            let mut item = HDITEMW {
                mask: HDI_TEXT,
                pszText: windows::core::PWSTR(units.as_mut_ptr()),
                cchTextMax: units.len() as i32,
                ..Default::default()
            };
            send_value(header, HDM_GETITEMW, at, &mut item as *mut _ as isize);
            let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
            String::from_utf16_lossy(&units[..end])
        })
        .collect()
}

#[test]
fn the_git_column_of_ours_is_in_the_header_after_the_name_and_a_click_on_it_sorts() {
    use windows::Win32::UI::Controls::{HDN_ITEMCLICKW, NMHEADERW};
    let mut fixture = own_list_with(&["a", "m", "u"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let header = header_of(list);
    assert_eq!(titles_of(header), ["Name", "Modified", "Size"]);

    let status = Arc::new(RepoStatus::parse(b"1 .M N... 1 1 1 a b m\x00? u\x00"));
    fixture.view.set_git(RowStates::new(DIR, DIR, status));
    assert_eq!(titles_of(header), ["Name", "Git", "Modified", "Size"]);

    // A click on its title, as the header says it: the app is asked to sort
    // by git, and the arrow is on that title.
    let click = NMHEADERW {
        hdr: NMHDR {
            hwndFrom: header,
            idFrom: 0,
            code: HDN_ITEMCLICKW,
        },
        iItem: 1,
        ..Default::default()
    };
    send_value(list, WM_NOTIFY, 0, &click as *const _ as isize);
    assert_eq!(take_events(), [Event::Sort(SortKey::Git)]);
    fixture.view.set_sort((SortKey::Git, false));
    assert_eq!(fixture.rows(), ["m", "u", "a"], "modified, then untracked");

    // In words, and gone with git: back to three columns, and the sort
    // by it falls back to the name.
    let mut style = GitStyle::default();
    style.words = true;
    gitstyle::set(&style);
    fixture.view.looks_changed();
    assert_eq!(titles_of(header), ["Name", "Git", "Modified", "Size"]);
    fixture.view.set_git(None);
    assert_eq!(titles_of(header), ["Name", "Modified", "Size"]);
    assert_eq!(fixture.rows(), ["a", "m", "u"]);
    gitstyle::set(&GitStyle::default());
    let_go(&fixture);
}

#[test]
fn the_git_column_of_ours_is_painted_in_symbols_and_in_words() {
    let mut fixture = own_list_with(&["a", "m", "u"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let status = Arc::new(RepoStatus::parse(b"1 .M N... 1 1 1 a b m\x00? u\x00"));
    let mut style = GitStyle::default();
    style.column = false;
    gitstyle::set(&style);
    fixture.view.set_git(RowStates::new(DIR, DIR, status));
    let without = painted(list);

    style.column = true;
    gitstyle::set(&style);
    fixture.view.looks_changed();
    let symbols = painted(list);
    assert!(symbols != without, "the symbols are drawn in their column");

    style.words = true;
    gitstyle::set(&style);
    fixture.view.looks_changed();
    let words = painted(list);
    assert!(words != symbols, "and the words");

    gitstyle::set(&GitStyle::default());
    fixture.view.looks_changed();
    let_go(&fixture);
}

// ------------------------------------------------------------- sideways scrolling

#[test]
fn the_columns_scroll_sideways_with_the_header_and_clicks_follow_them() {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::MapWindowPoints;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, WM_HSCROLL, WM_MOUSEHWHEEL};
    const LINE_RIGHT: usize = 1; // SB_LINERIGHT
    const LINE_LEFT: usize = 0; // SB_LINELEFT
    let mut fixture = own_list_with(&["alpha", "beta", "gamma"]);
    // The columns (550 px at 100 %) do not fit in 300.
    fixture.view.place(0, 0, 300, HIGH);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let header_left = |fixture: &Fixture| {
        let mut rect = RECT::default();
        let mut corner = POINT::default();
        // SAFETY: our own windows, valid out pointers.
        unsafe {
            let _ = GetWindowRect(header_of(fixture.view.hwnd()), &mut rect);
            corner.x = rect.left;
            corner.y = rect.top;
            MapWindowPoints(
                None,
                Some(fixture.view.hwnd()),
                std::slice::from_mut(&mut corner),
            );
        }
        corner.x
    };
    let name_left = |fixture: &Fixture| fixture.view.list.name_rect(0).unwrap().left;
    let (before, header_before) = (name_left(&fixture), header_left(&fixture));
    assert_eq!(header_before, 0);

    // The bar's line: the names, and the header with them, move to the left.
    send(list, WM_HSCROLL, LINE_RIGHT, 0);
    let moved = before - name_left(&fixture);
    assert!(moved > 0, "the names moved");
    assert_eq!(header_left(&fixture), -moved, "and the header with them");

    // A click on what is at the same place on the screen is on the same row
    // (the rows are 300 px wide here, the columns 550: all in reach).
    let (x, y) = middle_of(&fixture, 1);
    click(list, x, y, 0);
    release(list, x, y);
    assert_eq!(fixture.selected(), ["beta"]);

    // The sideways wheel: to the right when it turns that way, and never past
    // the end of the columns.
    for _ in 0..40 {
        send(list, WM_MOUSEHWHEEL, 120usize << 16, 0);
    }
    let end = before - name_left(&fixture);
    assert!(end > moved, "the wheel went on");
    send(list, WM_MOUSEHWHEEL, 120usize << 16, 0);
    assert_eq!(before - name_left(&fixture), end, "and stopped at the end");
    assert!(end < 550, "less than all of the columns: {end}");
    // Back with the bar, to the start and no further.
    for _ in 0..200 {
        send(list, WM_HSCROLL, LINE_LEFT, 0);
    }
    assert_eq!(name_left(&fixture), before);
    assert_eq!(header_left(&fixture), 0);
    let_go(&fixture);

    // Wide enough for the columns: nothing to scroll.
    let mut fixture = own_list_with(&["alpha"]);
    fixture.view.place(0, 0, 900, HIGH);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let before = name_left(&fixture);
    send(list, WM_HSCROLL, LINE_RIGHT, 0);
    send(list, WM_MOUSEHWHEEL, 120usize << 16, 0);
    assert_eq!(name_left(&fixture), before);
    let_go(&fixture);
}

// ------------------------------------------------------------------ other scalings

#[test]
fn the_list_of_ours_follows_the_dpi_the_window_goes_to() {
    let mut fixture = own_list_with(&["alpha", "beta", "gamma"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let size_of_row = |fixture: &Fixture| {
        let rect = fixture.view.list.name_rect(0).expect("a row");
        (rect.bottom - rect.top, rect.right)
    };
    let (row_100, right_100) = size_of_row(&fixture);
    // 150 %, 200 %, and back: a window moved between screens.
    let mut last = (row_100, right_100);
    for dpi in [144, 192] {
        fixture.view.set_dpi(dpi);
        let now = size_of_row(&fixture);
        assert!(now.0 >= last.0, "a row at {dpi}: {} then {}", last.0, now.0);
        assert!(now.1 > last.1, "the name's column grows with the dpi");
        last = now;
        // What is under the pointer is still found, and painted.
        let (x, y) = middle_of(&fixture, 1);
        click(list, x, y, 0);
        release(list, x, y);
        assert_eq!(fixture.selected(), ["beta"], "at {dpi}");
        painted(list);
    }
    // 200 % is about twice the width of the name's column at 100 %.
    assert!(
        (last.1 as f64 / right_100 as f64 - 2.0).abs() < 0.1,
        "{last:?} {right_100}"
    );
    fixture.view.set_dpi(96);
    assert_eq!(size_of_row(&fixture), (row_100, right_100));
    let_go(&fixture);
}

/// Normal spacing makes our list's rows taller, the row at the top staying at
/// the top; today's list has one look and is not asked.
#[test]
fn normal_spacing_makes_the_rows_taller_and_keeps_the_top_row() {
    use y_plore::model::display::{Display, Spacing};
    let names: Vec<String> = (0..80).map(|n| format!("file {n:02}.txt")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = own_list_with(&names);
    assert!(fixture.view.has_displays());
    fixture.view.list.scroll_to_top(20, names.len());
    let height = |fixture: &Fixture| {
        let rect = fixture.view.list.name_rect(20).expect("a row");
        rect.bottom - rect.top
    };
    let compact = height(&fixture);
    assert_eq!(fixture.view.list.top_row(), 20);
    let normal = Display::default().with_spacing(Spacing::Normal);
    fixture.view.set_display(normal);
    assert!(height(&fixture) > compact, "taller rows");
    assert_eq!(fixture.view.list.top_row(), 20, "the same row at the top");
    fixture.view.set_display(Display::default());
    assert_eq!(height(&fixture), compact);
    assert_eq!(fixture.view.list.top_row(), 20);

    let native = Fixture::listed(Kind::Native, &names);
    assert!(!native.view.has_displays());
}

/// A larger size: taller rows, the pictures drawn from an image list of that
/// size, which goes when the list is back at 16.
#[test]
fn a_larger_size_has_its_own_images_freed_when_left() {
    use crate::ui::listimages;
    use y_plore::model::display::Display;
    let names = ["a folder", "notes.txt", "program.exe", "picture.png"];
    let mut fixture = own_list_with(&names);
    let list = fixture.view.list.hwnd();
    let height = |fixture: &Fixture| {
        let rect = fixture.view.list.name_rect(1).expect("a row");
        rect.bottom - rect.top
    };
    let small = height(&fixture);
    let at_small = painted(list);
    let mut display = Display::default();
    display.set_size(32);
    let pixels = listimages::pixels(32);
    fixture.view.set_display(display);
    assert!(listimages::is_held(pixels));
    assert!(height(&fixture) >= pixels, "a row holds its picture");
    assert!(height(&fixture) > small);
    assert!(painted(list) != at_small, "drawn larger");
    fixture.view.set_display(Display::default());
    assert_eq!(height(&fixture), small);
    assert!(!listimages::is_held(pixels), "nothing shows 32 any more");
    assert!(painted(list) == at_small, "as it was");
}

/// The grid (display plan, step 4): no header, cells across then down, the
/// arrows both ways, a press on a cell's empty part starting a rectangle that
/// selects the cells it touches.
#[test]
fn the_grid_lays_cells_across_and_the_arrows_go_both_ways() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_LEFT, VK_RIGHT};
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, WS_VISIBLE};
    use y_plore::model::display::{Display, Layout};
    // The window is never shown: the header's own style says if it would be.
    // SAFETY: a plain query of our own window.
    let shown = |header| unsafe { GetWindowLongW(header, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0;
    let names: Vec<String> = (0..30).map(|n| format!("file {n:02}.txt")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = own_list_with(&names);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let details = painted(list);
    fixture
        .view
        .set_display(Display::default().with_layout(Layout::Grid));
    assert!(!shown(header_of(list)), "no header");
    assert!(painted(list) != details, "drawn otherwise");
    let name = |row| fixture.view.list.name_rect(row).expect("an item");
    let per = (0..30)
        .take_while(|&row| name(row).top == name(0).top)
        .count();
    assert!(per > 2, "{per} to a lane");
    assert!(name(1).left > name(0).right - 4, "beside");
    assert!(name(per).top > name(0).bottom, "the next lane under");

    // A click on the picture (above the name) picks the item.
    let on_picture = |row| {
        let rect = name(row);
        ((rect.left + rect.right) / 2, rect.top - 10)
    };
    let (x, y) = on_picture(0);
    click(list, x, y, 0);
    release(list, x, y);
    assert_eq!(fixture.focused().as_deref(), Some("file 00.txt"));
    let key = |code: u16| send(list, WM_KEYDOWN, usize::from(code), 0);
    key(VK_RIGHT.0);
    assert_eq!(fixture.focused().as_deref(), Some("file 01.txt"));
    key(VK_DOWN.0);
    assert_eq!(fixture.focused(), Some(format!("file {:02}.txt", per + 1)));
    key(VK_LEFT.0);
    assert_eq!(fixture.focused(), Some(format!("file {per:02}.txt")));
    assert_eq!(fixture.selected().len(), 1);

    // From the empty foot of the first cell to the second item of the next
    // lane: the four cells it touches.
    let first = name(0);
    click(list, first.left + 1, first.bottom + 1, 0);
    assert!(fixture.selected().is_empty(), "a rectangle, not a pick");
    let (x, y) = on_picture(per + 1);
    drag_to(list, x, y, 0);
    let mut picked = fixture.selected();
    picked.sort();
    let want = [0, 1, per, per + 1].map(|row| format!("file {row:02}.txt"));
    assert_eq!(picked, want);
    release(list, x, y);

    // A screen reader reads named items, with no columns.
    if let Some(read) = read_by_a_client(list) {
        assert!(read.contains("file 00.txt"), "{read}");
        assert!(
            !read.contains("grid:") && !read.contains("column headers"),
            "{read}"
        );
    }

    // Back to details: the header again.
    fixture.view.set_display(Display::default());
    assert!(shown(header_of(list)));
    let_go(&fixture);
}

/// A probe (run alone, `--nocapture`): the display goes through every size of
/// both layouts and back to details at 16, three times. Which image lists are
/// left, and the memory after each round.
#[test]
#[ignore = "a probe of memory: run alone"]
fn probe_memory_through_the_sizes() {
    use crate::ui::listimages;
    use y_plore::model::display::{Display, Layout};
    let kinds = [
        "txt", "rs", "png", "pdf", "zip", "md", "toml", "json", "html", "css", "js", "jpg", "gif",
        "mp3", "mp4", "doc", "docx", "xls", "xlsx", "ppt", "csv", "xml", "bat", "ps1", "py", "c",
        "h", "cpp", "ini", "log", "svg", "wav", "7z", "iso", "msi", "dll",
    ];
    let names: Vec<String> = kinds.iter().map(|k| format!("file.{k}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let fixture = own_list_with(&names);
    let mut fixture = fixture;
    let list = fixture.view.hwnd();
    let _ = painted(list);
    let mb = |bytes: usize| bytes as f64 / 1_048_576.0;
    let start = y_plore::metrics::memory();
    eprintln!("start: private {:.1} MB", mb(start.private_bytes));
    for round in 1..=3 {
        for layout in [Layout::Grid, Layout::Details] {
            for &size in layout.sizes() {
                let mut display = Display::default().with_layout(layout);
                display.set_size(size);
                fixture.view.set_display(display);
                let _ = painted(list);
            }
        }
        fixture.view.set_display(Display::default());
        let _ = painted(list);
        let now = y_plore::metrics::memory();
        eprintln!(
            "round {round}: private {:.1} MB, lists {:?}, images {}",
            mb(now.private_bytes),
            listimages::alive_sizes(),
            listimages::count()
        );
    }
}

/// Content rows (display plan, step 5): no header, full width, the name in a
/// larger font, the size labelled in a column at the right, the keys of
/// details, a screen reader's list of named items.
#[test]
fn content_rows_span_the_list_with_a_larger_name_and_labels_at_the_right() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_DOWN;
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, GetWindowLongW, WS_VISIBLE};
    use y_plore::model::display::{Display, Layout};
    // SAFETY: a plain query of our own window.
    let shown = |header| unsafe { GetWindowLongW(header, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0;
    let mut fixture = own_list_with(&["alpha.txt", "beta.txt", "gamma.txt", "delta.txt"]);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    let details_name = fixture.view.list.name_rect(0).expect("a row");
    let details = painted(list);
    fixture
        .view
        .set_display(Display::default().with_layout(Layout::Content));
    assert!(!shown(header_of(list)), "no header");
    let pixels = painted(list);
    assert!(pixels != details, "drawn otherwise");
    let name = |row| fixture.view.list.name_rect(row).expect("an item");

    assert!(name(0).top < 26, "from the top: no header above");
    assert!(
        name(0).bottom - name(0).top > details_name.bottom - details_name.top - 2,
        "a name's line at least as high"
    );
    assert!(name(1).top - name(0).top > 30, "taller rows");
    // The size, labelled, in the right column of the first row: some ink
    // there, on the line under the name.
    let background = pixels[(name(0).top as usize) * WIDE as usize + 2];
    let (top, bottom) = (name(0).bottom, name(0).bottom + 12);
    let inked = (top..bottom).any(|y| {
        (WIDE * 63 / 100..WIDE - 30).any(|x| pixels[(y * WIDE + x) as usize] != background)
    });
    assert!(inked, "the size is written at the right");

    // A click on the row picks it; Down goes to the next.
    let (x, y) = middle_of(&fixture, 0);
    click(list, x, y, 0);
    release(list, x, y);
    assert_eq!(fixture.focused().as_deref(), Some("alpha.txt"));
    send(list, WM_KEYDOWN, usize::from(VK_DOWN.0), 0);
    assert_eq!(fixture.focused().as_deref(), Some("beta.txt"));

    if let Some(read) = read_by_a_client(list) {
        assert!(read.contains("alpha.txt"), "{read}");
        assert!(!read.contains("column headers"), "{read}");
    }
    fixture.view.set_display(Display::default());
    assert!(shown(header_of(list)));
    let_go(&fixture);
}

/// The list (display plan, step 6): no header, items down then across in
/// columns as wide as the widest name, the arrows both ways, the end of the
/// list brought in by scrolling sideways, the wheel scrolling sideways too.
#[test]
fn the_list_flows_down_then_across_and_scrolls_sideways() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_END, VK_HOME, VK_RIGHT};
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongW, WM_MOUSEWHEEL, WS_VISIBLE,
    };
    use y_plore::model::display::{Display, Layout};
    // SAFETY: a plain query of our own window.
    let shown = |header| unsafe { GetWindowLongW(header, GWL_STYLE) } as u32 & WS_VISIBLE.0 != 0;
    let mut names: Vec<String> = (0..80).map(|n| format!("item {n:02}")).collect();
    names[50] = "item 50 with a much longer name than the others".to_string();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = own_list_with(&names);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    fixture
        .view
        .set_display(Display::default().with_layout(Layout::List));
    assert!(!shown(header_of(list)), "no header");
    let name = |row| fixture.view.list.name_rect(row).expect("an item");
    let per = (0..80)
        .take_while(|&row| name(row).left == name(0).left)
        .count();
    assert!(per > 3, "{per} to a column");
    assert!(name(1).top >= name(0).bottom - 1, "the next under it");
    let width = name(per).left - name(0).left;
    assert!(width > 200, "as wide as the longest name: {width}");

    // Keys: down through the items, right a column over, End to the last,
    // which is brought in sideways.
    let (x, y) = middle_of(&fixture, 0);
    click(list, x, y, 0);
    release(list, x, y);
    let key = |code: u16| send(list, WM_KEYDOWN, usize::from(code), 0);
    key(VK_DOWN.0);
    assert_eq!(fixture.focused().as_deref(), Some("item 01"));
    key(VK_RIGHT.0);
    assert_eq!(fixture.focused(), Some(format!("item {:02}", per + 1)));
    key(VK_END.0);
    assert_eq!(fixture.focused().as_deref(), Some("item 79"));
    assert!(name(0).left < 0, "scrolled sideways");
    assert!(name(79).right <= WIDE, "the last in sight");
    key(VK_HOME.0);
    assert!(name(0).left >= 0, "back at the left");

    // The wheel scrolls sideways.
    send(
        list,
        WM_MOUSEWHEEL,
        (-120i32 as u16 as usize) << 16,
        point(10, 10),
    );
    assert!(name(0).left < 0, "the wheel went right");
    key(VK_HOME.0);

    fixture.view.set_display(Display::default());
    assert!(shown(header_of(list)));
    let name = |row| fixture.view.list.name_rect(row).expect("a row");
    assert_eq!(name(1).left, name(0).left, "rows again");
    let_go(&fixture);
}

/// In the list a rectangle, started right of the last column, selects the
/// cells it crosses, across columns.
#[test]
fn a_rectangle_in_the_list_selects_across_columns() {
    use y_plore::model::display::{Display, Layout};
    let names: Vec<String> = (0..30).map(|n| format!("n{n:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = own_list_with(&names);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    fixture
        .view
        .set_display(Display::default().with_layout(Layout::List));
    let name = |row| fixture.view.list.name_rect(row).expect("an item");
    let per = (0..30)
        .take_while(|&row| name(row).left == name(0).left)
        .count();
    let last = name(29);
    assert!(last.right < WIDE - 40, "room right of the last column");
    // From the empty right, at the first item's height, to the second item
    // of the second column.
    let start = (WIDE - 20, name(0).top + 2);
    let target = name(per + 1);
    click(list, start.0, start.1, 0);
    assert!(fixture.selected().is_empty(), "a rectangle");
    let to = (target.left + 2, (target.top + target.bottom) / 2);
    drag_to(list, to.0, to.1, 0);
    let mut picked = fixture.selected();
    picked.sort();
    let mut want: Vec<String> = Vec::new();
    for column in 1..=(29 / per) {
        for row in 0..2 {
            let item = column * per + row;
            if item < 30 {
                want.push(format!("n{item:02}"));
            }
        }
    }
    want.sort();
    assert_eq!(picked, want);
    release(list, to.0, to.1);
    let_go(&fixture);
}

/// Files held at the list layout's right edge scroll it sideways, at its
/// left edge back.
#[test]
fn files_held_at_the_lists_side_scroll_it_sideways() {
    use super::edgescroll::DELAY;
    use y_plore::model::display::{Display, Layout};
    let names: Vec<String> = (0..300).map(|i| format!("file {i:03}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = own_list_with(&names);
    attach(&mut fixture);
    fixture
        .view
        .set_display(Display::default().with_layout(Layout::List));
    let area = fixture.view.list.rows_area();
    assert!(area.sideways && area.bottom == WIDE, "{area:?}");
    let on_screen = |x: i32| {
        let mut point = POINT { x, y: HIGH / 2 };
        // SAFETY: converts for our own list window.
        let _ = unsafe { ClientToScreen(fixture.view.hwnd(), &mut point) };
        point
    };
    let (right, left) = (on_screen(WIDE - 2), on_screen(2));
    let first = |f: &Fixture| f.view.list.name_rect(0).expect("an item").left;
    let t = Instant::now();
    let wait = DELAY.as_millis() as u64;
    let at = |ms: u64| t + Duration::from_millis(ms);
    fixture.view.drag_scroll_at(Some(right), at(0));
    for step in 0..10 {
        fixture
            .view
            .drag_scroll_at(Some(right), at(wait + 50 * step));
    }
    let scrolled = first(&fixture);
    assert!(scrolled < 0, "scrolled right: {scrolled}");
    fixture.view.drag_scroll(None);
    fixture.view.drag_scroll_at(Some(left), at(5_000));
    for step in 0..10 {
        fixture
            .view
            .drag_scroll_at(Some(left), at(5_000 + wait + 50 * step));
    }
    assert!(first(&fixture) > scrolled, "back to the left");
    let_go(&fixture);
}

/// In the grid, the selected item's name that needs more than two lines opens
/// over the cell below, which a click there does not reach: it is the
/// opened item's.
#[test]
fn a_long_name_selected_in_the_grid_opens_over_the_cell_below() {
    use y_plore::model::display::{Display, Layout};
    let mut names: Vec<String> = (0..30).map(|n| format!("n{n:02}")).collect();
    names[0] = "a name long enough to need many more lines than the two of a cell".into();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut fixture = own_list_with(&names);
    attach(&mut fixture);
    let list = fixture.view.hwnd();
    fixture
        .view
        .set_display(Display::default().with_layout(Layout::Grid));
    let name = |f: &Fixture, row| f.view.list.name_rect(row).expect("an item");
    let per = (0..30)
        .take_while(|&row| name(&fixture, row).top == name(&fixture, 0).top)
        .count();
    let below = name(&fixture, per);
    // A point in the cell below, under its picture's top: before the name
    // opens, nothing there (not on its picture: the cell's space above).
    let at = ((below.left + below.right) / 2, name(&fixture, 0).bottom + 4);
    painted(list);
    assert_ne!(
        fixture.view.list.row_at(POINT { x: at.0, y: at.1 }),
        Some(0)
    );
    // Selected: it opens, once painted.
    let first = name(&fixture, 0);
    let (x, y) = ((first.left + first.right) / 2, first.top - 10);
    click(list, x, y, 0);
    release(list, x, y);
    assert_eq!(fixture.focused().as_deref(), Some(names[0]));
    painted(list);
    assert_eq!(
        fixture.view.list.row_at(POINT { x: at.0, y: at.1 }),
        Some(0)
    );
    // Another selected: closed again.
    let other = name(&fixture, 1);
    let (x, y) = ((other.left + other.right) / 2, other.top - 10);
    click(list, x, y, 0);
    release(list, x, y);
    painted(list);
    assert_ne!(
        fixture.view.list.row_at(POINT { x: at.0, y: at.1 }),
        Some(0)
    );
    let_go(&fixture);
}
