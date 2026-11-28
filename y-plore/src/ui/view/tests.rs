//! The real list control, in a window **never shown**: whatever moves its
//! rows, what is selected stays on the same items. The control knows its
//! selection by row, so a mistake here gives `Delete` other files than the
//! ones picked. The rows are made up: nothing is read from or written to disk.

use std::sync::Arc;
use std::time::Duration;

use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, GdiFlush,
};
use windows::Win32::UI::Controls::{
    ICC_LISTVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LVM_GETSELECTIONMARK,
};
use windows::Win32::UI::Shell::RemoveWindowSubclass;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
};
use windows::Win32::UI::WindowsAndMessaging::{PRF_CLIENT, WM_PRINTCLIENT};
use windows::core::w;
use y_plore::vcs::status::{Priority, RepoStatus, State as GitState};
use y_plore::vcs::style::{GitStyle, Symbol as GitSymbol};

use super::*;

const DIR: &str = r"C:\nowhere";
const HIDDEN: u32 = 0x2;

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
    fn new() -> Self {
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
        let mut view = View::new(parent, 1, 96, true).expect("the list");
        view.dir = DIR.to_string();
        view.listing.set_hide_hidden(true);
        Self { view, parent }
    }

    /// A folder read to its end, sorted by name.
    fn listed(names: &[&str]) -> Self {
        let mut fixture = Self::new();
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

    fn name_at(&self, row: isize) -> Option<String> {
        let row = usize::try_from(row).ok()?;
        let (index, _) = self.view.listing.row(row)?;
        Some(String::from_utf16_lossy(self.view.listing.name(index)))
    }

    /// Selects these items, as clicks would: the first is the focused one and
    /// where a Shift+click starts.
    fn pick(&self, names: &[&str]) {
        for (at, name) in names.iter().enumerate() {
            let row = self
                .view
                .listing
                .find_shown_name(name)
                .and_then(|index| self.view.listing.row_of(index))
                .expect("a row");
            let state = if at == 0 {
                LIST_VIEW_ITEM_STATE_FLAGS(LVIS_SELECTED.0 | LVIS_FOCUSED.0)
            } else {
                LVIS_SELECTED
            };
            let item = LVITEMW {
                mask: LVIF_STATE,
                state,
                stateMask: state,
                ..Default::default()
            };
            self.view
                .list
                .send(LVM_SETITEMSTATE, row, &item as *const _ as isize);
            if at == 0 {
                self.view.list.send(LVM_SETSELECTIONMARK, 0, row as isize);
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
        self.name_at(
            self.view
                .list
                .send(LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize),
        )
    }

    fn mark(&self) -> Option<String> {
        self.name_at(self.view.list.send(LVM_GETSELECTIONMARK, 0, 0))
    }

    fn rows(&self) -> Vec<String> {
        (0..self.view.rows() as isize)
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

#[test]
fn a_sort_asked_for_keeps_the_selection_on_its_files() {
    let mut fixture = Fixture::listed(&["a", "b", "c", "d", "e"]);
    fixture.pick(&["b", "a"]);
    fixture.view.set_sort((SortKey::Name, true));
    assert_eq!(fixture.rows(), ["e", "d", "c", "b", "a"]);
    assert_on(&fixture, &["a", "b"], "b");
    assert_eq!(fixture.for_delete(), [path("a"), path("b")]);
}

#[test]
fn showing_and_hiding_hidden_files_keeps_the_selection_on_its_files() {
    let mut fixture = Fixture::new();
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

#[test]
fn when_all_that_was_selected_is_hidden_nothing_is() {
    let mut fixture = Fixture::new();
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

#[test]
fn the_sort_at_the_end_of_a_listing_keeps_what_was_picked_meanwhile() {
    let mut fixture = Fixture::new();
    fixture.arrive(&[("z", 0), ("a", 0), ("m", 0)]);
    fixture.pick(&["z"]);
    fixture.finish();
    assert_eq!(fixture.rows(), ["a", "m", "z"]);
    assert_on(&fixture, &["z"], "z");
    assert_eq!(fixture.for_delete(), [path("z")]);
}

#[test]
fn the_filter_leaves_the_focus_on_its_item() {
    let mut fixture = Fixture::listed(&["a", "m1", "m2", "z"]);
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

#[test]
fn a_name_being_edited_ends_if_its_row_moves() {
    let mut fixture = Fixture::listed(&["a", "b", "c"]);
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

#[test]
fn deleted_rows_come_and_go_without_moving_the_selection_off_its_files() {
    let mut fixture = Fixture::listed(&["m", "z"]);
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

#[test]
fn the_column_follows_the_settings_and_a_sort_by_it_keeps_the_selection() {
    let mut fixture = Fixture::listed(&["a", "m", "u"]);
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

#[test]
fn deleted_rows_alone_are_given_to_no_action() {
    let mut fixture = Fixture::listed(&["m"]);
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

// ------------------------------------------------------------------ painting

thread_local! {
    /// How many of the list's custom-draw notifications the view answered.
    static ANSWERED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
        if let Some((result, _)) = view.on_notify(lparam) {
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
    let mut fixture = Fixture::new();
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
