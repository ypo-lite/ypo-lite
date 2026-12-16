//! The providers, called directly in windows never shown: what each says of
//! an item, and when an item is not there. (What a real client gets, and the
//! the selection read of 100 000 rows, are in `list/controller/tests.rs`.)

use std::cell::RefCell;
use std::rc::Rc;

use crate::controls::text::message_font;
use crate::list::read::{Collation, Listing, SortKey};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetUBound};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::{
    HDI_MASK, HDI_ORDER, HDITEMW, HDN_BEGINDRAG, HDN_DIVIDERDBLCLICKW, HDN_ENDDRAG, NMHDR,
    NMHEADERW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_POPUP,
};
use windows::core::{BSTR, Interface, w};

use super::*;
use crate::list::control::OwnList;
use crate::list::controller::control::ListControl;
use crate::list::controller::rows::{SharedRows, colors, rgba};

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn parent() -> HWND {
    // SAFETY: a plain window of a system class, never shown.
    unsafe {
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
    .expect("a hidden window")
}

fn rows_of(names: &[&str]) -> SharedRows {
    let font = message_font(96);
    let mut listing = Listing::default();
    for name in names {
        listing.push(&units(name), 0, 1, 0);
    }
    listing.sort(SortKey::Name, false, Collation::Fast);
    Rc::new(RefCell::new(Rows {
        listing,
        dir: r"C:\nowhere".to_string(),
        folder_looks: Default::default(),
        local: false,
        dark: false,
        text_color: rgba(colors(false).1),
        git: None,
        badges: None,
        deleted: None,
        font,
        struck: font,
        dpi: 96,
        pixels: crate::icons::listimages::base(),
    }))
}

/// A list of ours with `names` listed, in a window never shown.
struct Setup {
    parent: HWND,
    list: OwnList,
    rows: SharedRows,
}

impl Setup {
    fn new(names: &[&str]) -> Self {
        let parent = parent();
        let rows = rows_of(names);
        let font = rows.borrow().font;
        let mut list = OwnList::create(parent, 96, font, rows.clone()).expect("the list");
        list.set_count(names.len(), true);
        Self { parent, list, rows }
    }

    fn ctx(&self) -> Ctx {
        Ctx {
            core: self.list.core.clone(),
        }
    }

    /// The rows moved, as the view tells the list.
    fn moved(&mut self, change: impl FnOnce(&mut Listing)) {
        let count = {
            let mut rows = self.rows.borrow_mut();
            change(&mut rows.listing);
            rows.listing.rows()
        };
        self.list.reset(count, &[], None, None);
    }

    /// The row of `name` now.
    fn row_of(&self, name: &str) -> usize {
        let rows = self.rows.borrow();
        let index = rows.listing.find_shown_name(name).expect("a name");
        rows.listing.row_of(index).expect("shown")
    }

    fn row(&self, name: &str) -> IRawElementProviderSimple {
        self.ctx().row_at(self.row_of(name)).expect("a row").into()
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        // SAFETY: our own window; the list goes with it. Already gone in the
        // test that destroys it.
        let _ = unsafe { DestroyWindow(self.parent) };
    }
}

fn name_of(provider: &IRawElementProviderSimple) -> windows::core::Result<String> {
    // SAFETY: a provider of ours.
    let value = unsafe { provider.GetPropertyValue(UIA_NamePropertyId) }?;
    Ok(String::from_utf16_lossy(&BSTR::try_from(&value)?))
}

/// Whether the provider says it is not available.
fn is_gone(result: windows::core::Result<String>) -> bool {
    result.is_err_and(|error| error.code().0 == UIA_E_ELEMENTNOTAVAILABLE as i32)
}

fn count_of(array: *mut SAFEARRAY) -> usize {
    // SAFETY: an array a provider made, destroyed once here.
    unsafe {
        let last = SafeArrayGetUBound(array, 1).expect("a vector");
        let _ = SafeArrayDestroy(array);
        usize::try_from(last + 1).unwrap()
    }
}

#[test]
fn a_row_held_is_still_its_file_after_a_sort_and_a_filter() {
    let mut setup = Setup::new(&["a", "b", "c", "d", "e"]);
    let held = setup.row("b");
    assert_eq!(name_of(&held).unwrap(), "b");
    let before = setup.row_of("b");

    // Sorted the other way: the file is on another row, and it is the same.
    setup.moved(|listing| listing.sort(SortKey::Name, true, Collation::Fast));
    assert_ne!(setup.row_of("b"), before);
    assert_eq!(name_of(&held).unwrap(), "b");
    // Its neighbours are those of its new place.
    let fragment: IRawElementProviderFragment = held.cast().unwrap();
    // SAFETY: a provider of ours.
    let next = unsafe { fragment.Navigate(NavigateDirection_NextSibling) }.unwrap();
    let next: IRawElementProviderSimple = next.cast().unwrap();
    assert_eq!(name_of(&next).unwrap(), "a");

    // Filtered out: not available, and no other file takes its place.
    setup.moved(|listing| {
        listing.set_filter("c");
    });
    assert!(is_gone(name_of(&held)));
    // Shown again: the same file.
    setup.moved(|listing| {
        listing.set_filter("");
    });
    assert_eq!(name_of(&held).unwrap(), "b");
}

#[test]
fn what_belongs_to_another_folder_is_not_available() {
    let mut setup = Setup::new(&["a", "b"]);
    let held = setup.row("b");
    assert_eq!(name_of(&held).unwrap(), "b");
    // Another folder, with a file that has the same number.
    {
        let mut rows = setup.rows.borrow_mut();
        rows.listing = Listing::default();
        rows.listing.push(&units("x"), 0, 1, 0);
        rows.listing.push(&units("y"), 0, 1, 0);
        rows.listing.sort(SortKey::Name, false, Collation::Fast);
    }
    setup.list.set_count(0, false);
    setup.list.set_count(2, true);
    assert!(is_gone(name_of(&held)), "not 'y'");
    assert_eq!(name_of(&setup.row("y")).unwrap(), "y");
}

#[test]
fn the_selection_is_given_by_item_and_follows_the_files() {
    let mut setup = Setup::new(&["a", "b", "c", "d"]);
    setup.list.select(setup.row_of("b"));
    setup.list.select(setup.row_of("d"));
    let root: ISelectionProvider = setup.ctx().root().into();
    // SAFETY: a provider of ours.
    let selected = count_of(unsafe { root.GetSelection() }.unwrap());
    assert_eq!(selected, 2);
    let held = setup.row("d");
    let item: ISelectionItemProvider = held.cast().unwrap();
    // SAFETY: a provider of ours.
    assert!(unsafe { item.IsSelected() }.unwrap().as_bool());
    // The rows move as the view moves them, and puts the selection back.
    setup.moved(|listing| listing.sort(SortKey::Name, true, Collation::Fast));
    let rows: Vec<usize> = ["b", "d"].iter().map(|n| setup.row_of(n)).collect();
    setup.list.reset(4, &rows, None, None);
    // SAFETY: a provider of ours.
    assert!(unsafe { item.IsSelected() }.unwrap().as_bool());
    // What a screen reader selects is the file it holds.
    let other: ISelectionItemProvider = setup.row("a").cast().unwrap();
    // SAFETY: a provider of ours.
    unsafe { other.Select() }.unwrap();
    assert_eq!(setup.list.selected_count(), 1);
    assert!(!unsafe { item.IsSelected() }.unwrap().as_bool());
}

#[test]
fn two_windows_are_two_lists() {
    let one = Setup::new(&["one-a", "one-b"]);
    let two = Setup::new(&["two-a", "two-b", "two-c"]);
    let grid = |setup: &Setup| -> i32 {
        let root: IGridProvider = setup.ctx().root().into();
        // SAFETY: a provider of ours.
        unsafe { root.RowCount() }.unwrap()
    };
    assert_eq!((grid(&one), grid(&two)), (2, 3));
    assert_eq!(name_of(&one.row("one-b")).unwrap(), "one-b");
    assert_eq!(name_of(&two.row("two-c")).unwrap(), "two-c");
}

#[test]
fn what_a_screen_reader_holds_of_a_closed_window_is_not_available() {
    let setup = Setup::new(&["a", "b"]);
    let held = setup.row("a");
    let root: IRawElementProviderSimple = setup.ctx().root().into();
    // As if a client had asked: the window answers `WM_GETOBJECT`.
    with(&setup.list.core, |s| s.said.asked = true);
    // SAFETY: our own window.
    unsafe { DestroyWindow(setup.parent) }.unwrap();
    assert!(is_gone(name_of(&held)));
    // SAFETY: a provider of ours.
    assert!(unsafe { root.GetPropertyValue(UIA_HasKeyboardFocusPropertyId) }.is_err());
}

#[test]
fn everything_of_100_000_selected_gives_a_few_thousand_items_and_the_first_and_the_last() {
    let names: Vec<String> = (0..100_000).map(|n| format!("file-{n:06}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut setup = Setup::new(&names);
    let all: Vec<usize> = (0..names.len()).collect();
    setup.list.reset(names.len(), &all, None, None);
    let root: ISelectionProvider = setup.ctx().root().into();
    // SAFETY: a provider of ours.
    assert_eq!(
        count_of(unsafe { root.GetSelection() }.unwrap()),
        MOST_SELECTED,
        "not 100 000"
    );
    // The newer interface says what a reader needs, without the list.
    let newer: ISelectionProvider2 = setup.ctx().root().into();
    // SAFETY: providers of ours.
    unsafe {
        assert_eq!(newer.ItemCount().unwrap(), 100_000);
        assert_eq!(
            name_of(&newer.FirstSelectedItem().unwrap()).unwrap(),
            "file-000000"
        );
        assert_eq!(
            name_of(&newer.LastSelectedItem().unwrap()).unwrap(),
            "file-099999"
        );
        // No focus: the first of them.
        assert_eq!(
            name_of(&newer.CurrentSelectedItem().unwrap()).unwrap(),
            "file-000000"
        );
    }
    let simple: IRawElementProviderSimple = setup.ctx().root().into();
    // SAFETY: a provider of ours.
    assert!(unsafe { simple.GetPatternProvider(UIA_SelectionPattern2Id) }.is_ok());

    // Nothing selected: nothing to say, not a mistake.
    setup.list.clear_selection();
    // SAFETY: a provider of ours.
    unsafe {
        assert!(newer.FirstSelectedItem().is_err());
        assert!(newer.CurrentSelectedItem().is_err());
    }

    // A walk by siblings, each step from the one before.
    let ctx = setup.ctx();
    let mut fragment: IRawElementProviderFragment = ctx.row_at(0).unwrap().into();
    let mut met = 1;
    // SAFETY: providers of ours.
    while let Ok(next) = unsafe { fragment.Navigate(NavigateDirection_NextSibling) } {
        fragment = next;
        met += 1;
    }
    assert_eq!(met, 100_000);
}

#[test]
fn a_screen_reader_gets_git_s_states_in_words_in_a_column_of_its_own() {
    use crate::vcs::marks::RowStates;
    use crate::vcs::status::RepoStatus;
    use std::sync::Arc;
    let mut setup = Setup::new(&["a", "m", "u"]);
    let columns = |setup: &Setup| -> i32 {
        let grid: IGridProvider = setup.ctx().root().into();
        // SAFETY: a provider of ours.
        unsafe { grid.ColumnCount() }.unwrap()
    };
    assert_eq!(columns(&setup), 3);

    let status = Arc::new(RepoStatus::parse(b"1 .M N... 1 1 1 a b m\x00? u\x00"));
    setup.rows.borrow_mut().git = RowStates::new(r"C:\nowhere", r"C:\nowhere", status);
    setup.list.set_git_column(Some(false), 96);
    assert_eq!(columns(&setup), 4);

    // The headings, in the order shown: git is the second.
    let table: ITableProvider = setup.ctx().root().into();
    // SAFETY: a provider of ours; the array is destroyed once.
    let headings = unsafe { table.GetColumnHeaders() }.unwrap();
    assert_eq!(count_of(headings), 4);
    let heading: IRawElementProviderSimple = setup
        .ctx()
        .headers()
        .into_iter()
        .nth(1)
        .expect("the second heading");
    assert_eq!(name_of(&heading).unwrap(), "Git");

    // A cell of it: the words of the file's state, none for a clean one.
    let grid: IGridProvider = setup.ctx().root().into();
    let cell = |row: i32| {
        // SAFETY: a provider of ours.
        let item = unsafe { grid.GetItem(row, 1) }.unwrap();
        name_of(&item).unwrap()
    };
    let (modified, untracked, clean) = (cell(1), cell(2), cell(0));
    assert!(
        !modified.is_empty() && !untracked.is_empty(),
        "{modified:?} {untracked:?}"
    );
    assert_ne!(modified, untracked, "each state says its own word");
    assert!(
        clean.is_empty(),
        "a file with no state says nothing: {clean:?}"
    );
    // The cells after it are the next columns.
    let size = {
        // SAFETY: a provider of ours.
        let item = unsafe { grid.GetItem(0, 3) }.unwrap();
        name_of(&item).unwrap()
    };
    assert!(size.ends_with("KB"), "{size:?}");

    // Without git, three again.
    setup.rows.borrow_mut().git = None;
    setup.list.set_git_column(None, 96);
    assert_eq!(columns(&setup), 3);
}

/// What the header says to the window, as it does when the user works it: the
/// answer the window gives.
fn header_says(setup: &Setup, code: u32, item: i32, order: Option<i32>) -> isize {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_NOTIFY};
    let header = setup.ctx().ask(|s| s.header).unwrap();
    let mut info = HDITEMW {
        mask: if order.is_some() {
            HDI_ORDER
        } else {
            HDI_MASK(0)
        },
        iOrder: order.unwrap_or(0),
        ..Default::default()
    };
    let message = NMHEADERW {
        hdr: NMHDR {
            hwndFrom: header,
            idFrom: 0,
            code,
        },
        iItem: item,
        pitem: &mut info,
        ..Default::default()
    };
    // SAFETY: a notification to our own window; the structures live over the call.
    unsafe {
        SendMessageW(
            setup.list.hwnd(),
            WM_NOTIFY,
            Some(WPARAM(0)),
            Some(LPARAM(&message as *const NMHEADERW as isize)),
        )
    }
    .0
}

fn headings(setup: &Setup) -> Vec<String> {
    setup
        .ctx()
        .headers()
        .iter()
        .map(|heading| name_of(heading).unwrap())
        .collect()
}

#[test]
fn columns_can_be_moved_but_not_the_name_and_nothing_goes_before_it() {
    let setup = Setup::new(&["a", "b"]);
    assert_eq!(headings(&setup), ["Name", "Modified", "Size"]);
    // Size dropped in the place of Modified: allowed, and the others follow.
    assert_eq!(header_says(&setup, HDN_ENDDRAG, 2, Some(1)), 0);
    assert_eq!(headings(&setup), ["Name", "Size", "Modified"]);
    // The name is not dragged; the others are.
    assert_eq!(header_says(&setup, HDN_BEGINDRAG, 0, None), 1);
    assert_eq!(header_says(&setup, HDN_BEGINDRAG, 1, None), 0);
    // Nothing is dropped before the name, and the same place twice changes nothing.
    assert_eq!(header_says(&setup, HDN_ENDDRAG, 1, Some(0)), 1);
    assert_eq!(headings(&setup), ["Name", "Size", "Modified"]);
    // What the cells show follows: the second cell of a row is its size now.
    let grid: IGridProvider = setup.ctx().root().into();
    // SAFETY: a provider of ours.
    let item = unsafe { grid.GetItem(0, 1) }.unwrap();
    assert!(name_of(&item).unwrap().ends_with("KB"));
}

#[test]
fn a_double_click_on_a_divider_fits_the_column_to_the_rows_in_view() {
    let width = |setup: &Setup| setup.ctx().ask(|s| s.columns.width(Column::Name)).unwrap();
    let long = "x".repeat(90);
    let wide = Setup::new(&["a", &long]);
    let before = width(&wide);
    assert_eq!(header_says(&wide, HDN_DIVIDERDBLCLICKW, 0, None), 0);
    assert!(width(&wide) > before, "a long name makes it wider");

    let narrow = Setup::new(&["a", "b"]);
    let before = width(&narrow);
    header_says(&narrow, HDN_DIVIDERDBLCLICKW, 0, None);
    assert!(width(&narrow) < before, "short names make it narrower");
    // Never narrower than a title and a little room.
    assert!(width(&narrow) >= 40);
}

// The tip over a name (`tip.rs`) is tested here, with the same set-up.

#[test]
fn a_name_has_a_tip_only_when_it_is_cut_off_or_git_has_a_note() {
    use crate::vcs::marks::RowStates;
    use crate::vcs::status::RepoStatus;
    use std::sync::Arc;
    let long = "x".repeat(90);
    let setup = Setup::new(&["short", "renamed", &long]);
    let hover = |setup: &Setup, row: Option<usize>| {
        with(&setup.list.core, |s| {
            s.hover = row;
            super::super::tip::text(s)
        })
        .unwrap()
    };
    // Rows: long ("x…") sorts after "renamed" and "short"? By name: renamed, short, xxx.
    assert_eq!(hover(&setup, None), None, "nothing under the pointer");
    assert_eq!(hover(&setup, Some(1)), None, "a name that fits has no tip");
    assert_eq!(
        hover(&setup, Some(2)).as_deref(),
        Some(long.as_str()),
        "a name that is cut off says all of it"
    );

    // What git knows of a renamed file is on its tip, with the name if it is cut off.
    let status = Arc::new(RepoStatus::parse(
        b"2 R. N... 1 1 1 a b R100 renamed\x00was-old\x00",
    ));
    setup.rows.borrow_mut().git = RowStates::new(r"C:\nowhere", r"C:\nowhere", status);
    assert_eq!(
        hover(&setup, Some(0)).as_deref(),
        Some("Renamed from was-old")
    );
    assert_eq!(hover(&setup, Some(1)), None, "the others have none");
}

#[test]
fn the_tooltip_asks_for_its_text_when_it_is_about_to_show_and_gets_that_of_the_row() {
    use windows::Win32::UI::Controls::{NMHDR, NMTTDISPINFOW, TTN_GETDISPINFOW};
    use windows::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_NOTIFY};
    let long = "y".repeat(90);
    let setup = Setup::new(&["short", &long]);
    let tip = with(&setup.list.core, |s| s.tip).unwrap();
    assert!(!tip.is_invalid(), "the tooltip was made");
    let ask = |setup: &Setup, row: Option<usize>| -> String {
        with(&setup.list.core, |s| s.hover = row);
        let mut message = NMTTDISPINFOW {
            hdr: NMHDR {
                hwndFrom: tip,
                idFrom: 1,
                code: TTN_GETDISPINFOW,
            },
            ..Default::default()
        };
        // SAFETY: a notification to our own window; the structure lives over the call.
        unsafe {
            SendMessageW(
                setup.list.hwnd(),
                WM_NOTIFY,
                Some(WPARAM(1)),
                Some(LPARAM(&mut message as *mut NMTTDISPINFOW as isize)),
            );
            message.lpszText.to_string().unwrap_or_default()
        }
    };
    assert_eq!(ask(&setup, Some(1)), long);
    assert_eq!(ask(&setup, Some(0)), "", "no text: no tip");
    assert_eq!(ask(&setup, None), "");
}

/// A file cut or copied says so to a screen reader ("Cut", "Copied"); the
/// others say nothing.
#[test]
fn a_file_cut_or_copied_says_so() {
    let setup = Setup::new(&["alpha", "beta"]);
    let status = |name: &str| {
        // SAFETY: a provider of ours.
        let value =
            unsafe { setup.row(name).GetPropertyValue(UIA_ItemStatusPropertyId) }.expect("a value");
        BSTR::try_from(&value)
            .map(|text| String::from_utf16_lossy(&text))
            .ok()
            .filter(|text| !text.is_empty())
    };
    assert_eq!(status("alpha"), None, "nothing on the clipboard");
    crate::list::clipmarks::set_for_test(&[r"C:\nowhere\alpha".to_string()], true);
    assert_eq!(status("alpha").as_deref(), Some("Cut"));
    assert_eq!(status("beta"), None);
    crate::list::clipmarks::set_for_test(&[r"C:\nowhere\beta".to_string()], false);
    assert_eq!(status("beta").as_deref(), Some("Copied"));
    assert_eq!(status("alpha"), None, "the clipboard changed");
}

/// The list left by a folder with rows, then an empty one: the paint must
/// cover what was there, in every layout (nothing else erases it).
#[test]
fn an_empty_folder_is_painted_over_in_every_layout() {
    use crate::tab::display::{Display, Layout};
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Foundation::WPARAM;
    use windows::Win32::Graphics::Gdi::{GetPixel, SetPixel};
    use windows::Win32::UI::WindowsAndMessaging::{
        SWP_NOZORDER, SendMessageW, SetWindowPos, WM_PRINTCLIENT,
    };
    use y_core::gdi::{Dib, MemoryDc, Rows as DibRows};

    const LEFT_OVER: COLORREF = COLORREF(0x00FF00FF);
    for layout in Layout::ALL {
        let mut setup = Setup::new(&["a"]);
        let list = setup.list.hwnd();
        // SAFETY: our own window.
        let _ = unsafe { SetWindowPos(list, None, 0, 0, 300, 200, SWP_NOZORDER) };
        let mut display = Display::default();
        display.layout = layout;
        setup.list.set_display(display);
        setup.rows.borrow_mut().listing = Listing::default();
        setup.list.set_count(0, false);

        let image = Dib::new(300, 200, DibRows::TopDown).expect("a bitmap");
        let dc = MemoryDc::new(None).expect("a DC");
        let _selected = dc.select(image.handle());
        let probe = (150, 100);
        // SAFETY: our own DC with our bitmap selected.
        unsafe {
            SetPixel(dc.handle(), probe.0, probe.1, LEFT_OVER);
            SendMessageW(
                list,
                WM_PRINTCLIENT,
                Some(WPARAM(dc.handle().0 as usize)),
                None,
            );
            assert_ne!(
                GetPixel(dc.handle(), probe.0, probe.1),
                LEFT_OVER,
                "{layout:?}"
            );
        }
    }
}
