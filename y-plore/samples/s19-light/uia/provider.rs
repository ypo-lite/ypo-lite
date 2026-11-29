//! Spike S20: the light list as **UI Automation** sees it, after what today's
//! list says (`client.rs` prints both):
//!
//! ```text
//! list            Selection, Scroll, Grid, Table
//!   list item     SelectionItem, ScrollItem      (one a row)
//!     text        GridItem, TableItem            (one a column)
//! ```
//!
//! **Nothing is kept for a row.** A provider is a few bytes (the window, a row
//! number), made when a client asks and freed when it lets go; what it says
//! is read from the list's state then.
//!
//! Calls come on the list's own thread (`ProviderOptions_UseComThreading`).
//! What acts on the list sends messages, so it runs with nothing borrowed.
//!
//! Spike limits: a provider says a **row number**, and the listing never
//! changes here (the app will have to say which item); no `ItemContainer` or
//! `VirtualizedItem` (today's list has neither); groups are not tried.

#![allow(non_upper_case_globals)] // Windows' constants, matched by name

use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::core::{BOOL, BSTR, Error, IUnknown, Interface, Result};
use windows_core::implement;
use y_plore::ui::{push_size, push_time};

use crate::light::{self, Light, Pick, with};

const COLUMNS: [&str; 3] = ["Name", "Modified", "Size"];

/// "Nothing here": success, and no object.
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}

/// The list is gone, or busy.
fn gone() -> Error {
    Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

fn ask<T>(work: impl FnOnce(&mut Light) -> T) -> Result<T> {
    with(work).ok_or_else(gone)
}

/// A row's text in a column.
fn cell_text(list: &Light, row: usize, column: usize) -> String {
    let Some((index, entry)) = list.listing.row(row) else {
        return String::new();
    };
    let mut units = Vec::new();
    match column {
        0 => units.extend_from_slice(list.listing.name(index)),
        1 => push_time(&mut units, entry.modified),
        _ if !entry.is_dir() => push_size(&mut units, entry.size),
        _ => {}
    }
    String::from_utf16_lossy(&units)
}

fn array_of_ids(ids: &[i32]) -> Result<*mut SAFEARRAY> {
    // SAFETY: a vector of the length given; each element put inside it.
    unsafe {
        let array = SafeArrayCreateVector(VT_I4, 0, ids.len() as u32);
        if array.is_null() {
            return Err(Error::from_hresult(
                windows::Win32::Foundation::E_OUTOFMEMORY,
            ));
        }
        for (at, id) in ids.iter().enumerate() {
            let at = at as i32;
            if let Err(error) = SafeArrayPutElement(array, &at, (&raw const *id).cast()) {
                let _ = SafeArrayDestroy(array);
                return Err(error);
            }
        }
        Ok(array)
    }
}

fn array_of(providers: Vec<IRawElementProviderSimple>) -> Result<*mut SAFEARRAY> {
    // SAFETY: as above; the array takes its own reference of each.
    unsafe {
        let array = SafeArrayCreateVector(VT_UNKNOWN, 0, providers.len() as u32);
        if array.is_null() {
            return Err(Error::from_hresult(
                windows::Win32::Foundation::E_OUTOFMEMORY,
            ));
        }
        for (at, provider) in providers.iter().enumerate() {
            let at = at as i32;
            if let Err(error) = SafeArrayPutElement(array, &at, provider.as_raw()) {
                let _ = SafeArrayDestroy(array);
                return Err(error);
            }
        }
        Ok(array)
    }
}

/// Which element, for the parts every kind answers alike.
#[derive(Clone, Copy)]
struct At {
    window: isize,
}

impl At {
    fn hwnd(self) -> HWND {
        HWND(self.window as _)
    }

    fn root(self) -> RootProvider {
        RootProvider { at: self }
    }

    fn row(self, row: usize) -> RowProvider {
        RowProvider { at: self, row }
    }

    fn cell(self, row: usize, column: usize) -> CellProvider {
        CellProvider {
            at: self,
            row,
            column,
        }
    }

    fn headers(self) -> Vec<IRawElementProviderSimple> {
        (0..COLUMNS.len())
            .map(|column| ColumnProvider { at: self, column }.into())
            .collect()
    }

    fn rows(self) -> Result<usize> {
        ask(|l| l.listing.rows())
    }

    fn has_keyboard(self) -> bool {
        // SAFETY: only asks which window has the keyboard.
        unsafe { GetFocus() == self.hwnd() }
    }

    /// A rectangle of the window's client area, on the screen.
    fn on_screen(self, left: i32, top: i32, width: i32, height: i32) -> UiaRect {
        let mut origin = POINT { x: left, y: top };
        // SAFETY: our own window, a point that lives over the call.
        let _ = unsafe { ClientToScreen(self.hwnd(), &mut origin) };
        UiaRect {
            left: f64::from(origin.x),
            top: f64::from(origin.y),
            width: f64::from(width.max(0)),
            height: f64::from(height.max(0)),
        }
    }

    /// A row's rectangle (or a cell's), and whether none of it is in sight.
    fn row_rect(self, row: usize, column: Option<usize>) -> Result<(UiaRect, bool)> {
        let (left, top, width, height, out) = ask(|l| {
            let height = l.metrics().row;
            let view_top = l.top_edge();
            let top = view_top + row as i32 * height - l.scroll;
            let (left, width) = match column {
                Some(column) => (l.widths[..column].iter().sum(), l.widths[column]),
                None => (0, l.widths.iter().sum()),
            };
            let out = top + height <= view_top || top >= l.client().1;
            (left, top, width, height, out)
        })?;
        Ok((self.on_screen(left, top, width, height), out))
    }
}

fn text(value: &str) -> VARIANT {
    VARIANT::from(BSTR::from(value))
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    ISelectionProvider,
    IScrollProvider,
    IGridProvider,
    ITableProvider
)]
struct RootProvider {
    at: At,
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    ISelectionItemProvider,
    IScrollItemProvider
)]
struct RowProvider {
    at: At,
    row: usize,
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IGridItemProvider,
    ITableItemProvider
)]
struct CellProvider {
    at: At,
    row: usize,
    column: usize,
}

/// A column's heading, as a cell names it. Windows' header control shows it;
/// this only gives it a name.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment)]
struct ColumnProvider {
    at: At,
    column: usize,
}

const OPTIONS: ProviderOptions =
    ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0);

fn pattern_of<T: Interface>(object: T) -> Result<IUnknown> {
    object.cast()
}

// ----- The list -----

impl IRawElementProviderSimple_Impl for RootProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let me = || self.at.root();
        match id {
            UIA_SelectionPatternId => pattern_of::<ISelectionProvider>(me().into()),
            UIA_ScrollPatternId => pattern_of::<IScrollProvider>(me().into()),
            UIA_GridPatternId => pattern_of::<IGridProvider>(me().into()),
            UIA_TablePatternId => pattern_of::<ITableProvider>(me().into()),
            _ => nothing(),
        }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_ListControlTypeId.0),
            UIA_NamePropertyId => text("Files"),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => {
                let on_a_row = ask(|l| l.focus.is_some())?;
                VARIANT::from(self.at.has_keyboard() && !on_a_row)
            }
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: our own window.
        unsafe { UiaHostProviderFromHwnd(self.at.hwnd()) }
    }
}

impl IRawElementProviderFragment_Impl for RootProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let rows = self.at.rows()?;
        match direction {
            NavigateDirection_FirstChild if rows > 0 => Ok(self.at.row(0).into()),
            NavigateDirection_LastChild if rows > 0 => Ok(self.at.row(rows - 1).into()),
            _ => nothing(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // The window's own provider gives the list its number.
        Ok(std::ptr::null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        // As above.
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        // SAFETY: our own window; nothing is borrowed.
        unsafe { SetFocus(Some(self.at.hwnd())) }.map(|_| ())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.at.root().into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for RootProvider_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let mut point = POINT {
            x: x as i32,
            y: y as i32,
        };
        // SAFETY: our own window, a point that lives over the call.
        let _ = unsafe { ScreenToClient(self.at.hwnd(), &mut point) };
        match ask(|l| l.row_at(point.x, point.y))? {
            Some(row) => Ok(self.at.row(row).into()),
            None => nothing(),
        }
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match ask(|l| l.focus)? {
            Some(row) => Ok(self.at.row(row).into()),
            None => nothing(),
        }
    }
}

impl ISelectionProvider_Impl for RootProvider_Impl {
    /// Every selected row: with all of 100 000 selected, as many providers.
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let rows: Vec<usize> = ask(|l| {
            (0..l.listing.rows())
                .filter(|&row| l.row_selected(row))
                .collect()
        })?;
        array_of(
            rows.into_iter()
                .map(|row| self.at.row(row).into())
                .collect(),
        )
    }

    fn CanSelectMultiple(&self) -> Result<BOOL> {
        Ok(true.into())
    }

    fn IsSelectionRequired(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

impl IScrollProvider_Impl for RootProvider_Impl {
    fn Scroll(&self, _: ScrollAmount, vertical: ScrollAmount) -> Result<()> {
        let wanted = ask(|l| {
            let row = l.metrics().row;
            let page = l.rows_per_page() as i32 * row;
            let by = match vertical {
                ScrollAmount_LargeDecrement => -page,
                ScrollAmount_SmallDecrement => -row,
                ScrollAmount_LargeIncrement => page,
                ScrollAmount_SmallIncrement => row,
                _ => 0,
            };
            l.scroll + by
        })?;
        light::scroll_to(wanted);
        Ok(())
    }

    fn SetScrollPercent(&self, _: f64, vertical: f64) -> Result<()> {
        // -1 asks for no change.
        if vertical >= 0.0 {
            let wanted = ask(|l| (f64::from(l.max_scroll()) * vertical / 100.0) as i32)?;
            light::scroll_to(wanted);
        }
        Ok(())
    }

    fn HorizontalScrollPercent(&self) -> Result<f64> {
        Ok(UIA_ScrollPatternNoScroll)
    }

    fn VerticalScrollPercent(&self) -> Result<f64> {
        ask(|l| match l.max_scroll() {
            0 => UIA_ScrollPatternNoScroll,
            most => f64::from(l.scroll) * 100.0 / f64::from(most),
        })
    }

    fn HorizontalViewSize(&self) -> Result<f64> {
        Ok(100.0)
    }

    fn VerticalViewSize(&self) -> Result<f64> {
        ask(|l| {
            let all = l.listing.rows() as f64 * f64::from(l.metrics().row);
            (f64::from(l.view_height()) * 100.0 / all.max(1.0)).min(100.0)
        })
    }

    fn HorizontallyScrollable(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn VerticallyScrollable(&self) -> Result<BOOL> {
        ask(|l| (l.max_scroll() > 0).into())
    }
}

impl IGridProvider_Impl for RootProvider_Impl {
    fn GetItem(&self, row: i32, column: i32) -> Result<IRawElementProviderSimple> {
        let rows = self.at.rows()?;
        match (usize::try_from(row), usize::try_from(column)) {
            (Ok(row), Ok(column)) if row < rows && column < COLUMNS.len() => {
                Ok(self.at.cell(row, column).into())
            }
            _ => Err(Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            )),
        }
    }

    fn RowCount(&self) -> Result<i32> {
        Ok(self.at.rows()? as i32)
    }

    fn ColumnCount(&self) -> Result<i32> {
        Ok(COLUMNS.len() as i32)
    }
}

impl ITableProvider_Impl for RootProvider_Impl {
    fn GetRowHeaders(&self) -> Result<*mut SAFEARRAY> {
        array_of(Vec::new())
    }

    fn GetColumnHeaders(&self) -> Result<*mut SAFEARRAY> {
        array_of(self.at.headers())
    }

    fn RowOrColumnMajor(&self) -> Result<RowOrColumnMajor> {
        Ok(RowOrColumnMajor_RowMajor)
    }
}

// ----- A row -----

impl IRawElementProviderSimple_Impl for RowProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let me = || self.at.row(self.row);
        match id {
            UIA_SelectionItemPatternId => pattern_of::<ISelectionItemProvider>(me().into()),
            UIA_ScrollItemPatternId => pattern_of::<IScrollItemProvider>(me().into()),
            _ => nothing(),
        }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let row = self.row;
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_ListItemControlTypeId.0),
            UIA_NamePropertyId => text(&ask(|l| cell_text(l, row, 0))?),
            UIA_IsKeyboardFocusablePropertyId | UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => {
                let focused = ask(|l| l.focus == Some(row))?;
                VARIANT::from(focused && self.at.has_keyboard())
            }
            UIA_IsOffscreenPropertyId => VARIANT::from(self.at.row_rect(row, None)?.1),
            // Today's list says neither; they cost nothing here.
            UIA_PositionInSetPropertyId => VARIANT::from(row as i32 + 1),
            UIA_SizeOfSetPropertyId => VARIANT::from(self.at.rows()? as i32),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRawElementProviderFragment_Impl for RowProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        match direction {
            NavigateDirection_Parent => Ok(self.at.root().into()),
            NavigateDirection_NextSibling if self.row + 1 < self.at.rows()? => {
                Ok(self.at.row(self.row + 1).into())
            }
            NavigateDirection_PreviousSibling if self.row > 0 => {
                Ok(self.at.row(self.row - 1).into())
            }
            NavigateDirection_FirstChild => Ok(self.at.cell(self.row, 0).into()),
            NavigateDirection_LastChild => Ok(self.at.cell(self.row, COLUMNS.len() - 1).into()),
            _ => nothing(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        array_of_ids(&[UiaAppendRuntimeId as i32, self.row as i32, 0])
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(self.at.row_rect(self.row, None)?.0)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        // SAFETY: our own window; nothing is borrowed.
        let _ = unsafe { SetFocus(Some(self.at.hwnd())) };
        light::pick(self.row, Pick::Focus);
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.at.root().into())
    }
}

impl ISelectionItemProvider_Impl for RowProvider_Impl {
    fn Select(&self) -> Result<()> {
        light::pick(self.row, Pick::Only);
        Ok(())
    }

    fn AddToSelection(&self) -> Result<()> {
        light::pick(self.row, Pick::Add);
        Ok(())
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        light::pick(self.row, Pick::Remove);
        Ok(())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        ask(|l| l.row_selected(self.row).into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Ok(self.at.root().into())
    }
}

impl IScrollItemProvider_Impl for RowProvider_Impl {
    fn ScrollIntoView(&self) -> Result<()> {
        light::show_row(self.row);
        Ok(())
    }
}

// ----- A cell -----

impl IRawElementProviderSimple_Impl for CellProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let me = || self.at.cell(self.row, self.column);
        match id {
            UIA_GridItemPatternId => pattern_of::<IGridItemProvider>(me().into()),
            UIA_TableItemPatternId => pattern_of::<ITableItemProvider>(me().into()),
            _ => nothing(),
        }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let (row, column) = (self.row, self.column);
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_TextControlTypeId.0),
            UIA_NamePropertyId => text(&ask(|l| cell_text(l, row, column))?),
            UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_IsOffscreenPropertyId => VARIANT::from(self.at.row_rect(row, Some(column))?.1),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRawElementProviderFragment_Impl for CellProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (row, column) = (self.row, self.column);
        match direction {
            NavigateDirection_Parent => Ok(self.at.row(row).into()),
            NavigateDirection_NextSibling if column + 1 < COLUMNS.len() => {
                Ok(self.at.cell(row, column + 1).into())
            }
            NavigateDirection_PreviousSibling if column > 0 => {
                Ok(self.at.cell(row, column - 1).into())
            }
            _ => nothing(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        array_of_ids(&[
            UiaAppendRuntimeId as i32,
            self.row as i32,
            self.column as i32 + 1,
        ])
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(self.at.row_rect(self.row, Some(self.column))?.0)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.at.root().into())
    }
}

impl IGridItemProvider_Impl for CellProvider_Impl {
    fn Row(&self) -> Result<i32> {
        Ok(self.row as i32)
    }

    fn Column(&self) -> Result<i32> {
        Ok(self.column as i32)
    }

    fn RowSpan(&self) -> Result<i32> {
        Ok(1)
    }

    fn ColumnSpan(&self) -> Result<i32> {
        Ok(1)
    }

    fn ContainingGrid(&self) -> Result<IRawElementProviderSimple> {
        Ok(self.at.root().into())
    }
}

impl ITableItemProvider_Impl for CellProvider_Impl {
    fn GetRowHeaderItems(&self) -> Result<*mut SAFEARRAY> {
        array_of(Vec::new())
    }

    fn GetColumnHeaderItems(&self) -> Result<*mut SAFEARRAY> {
        let column = ColumnProvider {
            at: self.at,
            column: self.column,
        };
        array_of(vec![column.into()])
    }
}

// ----- A column's heading -----

impl IRawElementProviderSimple_Impl for ColumnProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_HeaderItemControlTypeId.0),
            UIA_NamePropertyId => text(COLUMNS[self.column]),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRawElementProviderFragment_Impl for ColumnProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        match direction {
            NavigateDirection_Parent => Ok(self.at.root().into()),
            _ => nothing(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        array_of_ids(&[UiaAppendRuntimeId as i32, -1, self.column as i32])
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.at.root().into())
    }
}

// ----- The window's side -----

thread_local! {
    /// Whether a client asked for the list: then it is let go of at the end.
    static ASKED: Cell<bool> = const { Cell::new(false) };
    /// The focus and the selection's size, as last announced.
    static SAID: Cell<(Option<usize>, usize, bool)> = const { Cell::new((None, 0, false)) };
}

/// `WM_GETOBJECT`: the answer when UI Automation asks, else `None`.
pub fn on_get_object(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    // The id is in the low 32 bits, and negative.
    if lparam.0 as i32 != UiaRootObjectId {
        return None;
    }
    ASKED.set(true);
    let root: IRawElementProviderSimple = At {
        window: hwnd.0 as isize,
    }
    .root()
    .into();
    // SAFETY: our own window and a provider of it.
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &root) })
}

/// `WM_DESTROY`: what clients hold is cut off.
pub fn on_destroy(hwnd: HWND) {
    if ASKED.replace(false) {
        // SAFETY: tells UI Automation the window's provider is going.
        unsafe {
            UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
            let _ = UiaDisconnectAllProviders();
        }
    }
}

/// After a change: the events a screen reader speaks from, if one listens.
/// With nothing borrowed.
pub fn announce(hwnd: HWND) {
    // SAFETY: plain queries.
    if !ASKED.get() || !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    let at = At {
        window: hwnd.0 as isize,
    };
    let Some((focus, count, on_focus)) = with(|l| {
        let on_focus = l.focus.is_some_and(|row| l.row_selected(row));
        (l.focus, l.selection.count(), on_focus)
    }) else {
        return;
    };
    let keyboard = at.has_keyboard();
    let before = SAID.replace((focus, count, on_focus));
    let raise = |provider: IRawElementProviderSimple, event| {
        // SAFETY: a provider of ours.
        let _ = unsafe { UiaRaiseAutomationEvent(&provider, event) };
    };
    if before == (focus, count, on_focus) {
        return;
    }
    if let Some(row) = focus
        && keyboard
        && before.0 != focus
    {
        raise(at.row(row).into(), UIA_AutomationFocusChangedEventId);
    }
    match focus {
        Some(row) if count == 1 && on_focus => {
            raise(at.row(row).into(), UIA_SelectionItem_ElementSelectedEventId);
        }
        _ if (before.1, before.2) != (count, on_focus) => {
            raise(at.root().into(), UIA_Selection_InvalidatedEventId);
        }
        _ => {}
    }
}

/// The keyboard came to the list: say which row has it.
pub fn focus_gained(hwnd: HWND) {
    // SAFETY: a plain query.
    if !ASKED.get() || !unsafe { UiaClientsAreListening() }.as_bool() {
        return;
    }
    if let Some(row) = with(|l| l.focus).flatten() {
        let provider: IRawElementProviderSimple = At {
            window: hwnd.0 as isize,
        }
        .row(row)
        .into();
        // SAFETY: a provider of ours.
        let _ = unsafe { UiaRaiseAutomationEvent(&provider, UIA_AutomationFocusChangedEventId) };
    }
}
