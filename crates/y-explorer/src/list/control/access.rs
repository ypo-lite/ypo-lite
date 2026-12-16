//! The list as **UI Automation** sees it (screen readers), after what today's
//! list says (spike S20):
//!
//! ```text
//! list            Selection, Scroll, Grid, Table
//!   list item     SelectionItem, ScrollItem      (one a row)
//!     text        GridItem, TableItem            (one a column)
//! ```
//!
//! **A row is named by its item, not by its row number**, so a screen reader
//! that holds a row still has the same file after a sort or a filter: a
//! provider says the *entry* of the listing, and the row is looked for when it
//! is asked (the row it was made at is tried first, which keeps a walk of 100
//! 000 rows fast). An item that is no longer shown, or belongs to a folder
//! shown before (the *generation*), is *not available*.
//!
//! **Nothing is kept for a row**: a provider is a few words, made when a client
//! asks and freed when it lets go; what it says is read from the window's
//! state then. A provider holds the window's [`Core`] (so several windows are
//! several lists), which is emptied when the window is destroyed: what a
//! client still holds then answers *not available*.
//!
//! Calls come on the list's own thread (`ProviderOptions_UseComThreading`).
//! What acts on the list changes its state, then calls Windows, with nothing
//! borrowed.
//!
//! **A big selection is not sent whole.** `ISelectionProvider2` says the first,
//! the last and the current selected item and the number of items, which is
//! what a reader needs; and the old call, [`GetSelection`], gives at most
//! [`MOST_SELECTED`] items. With everything of 100 000 selected, the whole
//! list cost S20's measure 7 MB more than today's (and was 12 times faster);
//! nobody listens to 100 000 names.
//!
//! **The list says when it changes**: [`announce`] (the focus and the
//! selection) and [`rows_changed`] (sorted, filtered, another folder, read
//! again), if a client is listening.

#![allow(non_upper_case_globals)] // Windows' constants, matched by name

#[cfg(test)]
pub mod client;
#[cfg(test)]
mod tests;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::core::{BOOL, BSTR, Error, IUnknown, Interface, Result};
use windows_core::implement;

use super::columns::Column;
use super::select::Keys;
use super::{Core, State, repaint, scroll_to, show_row, with};
use crate::list::clipmarks;
use crate::list::controller::rows::Rows;

/// The most items `GetSelection` gives. A screen reader that needs more asks
/// for the first and the last (`ISelectionProvider2`).
const MOST_SELECTED: usize = 2_000;

/// "Nothing here": success, and no object.
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}

/// The list is gone, or busy, or the element is not in it any more.
fn gone() -> Error {
    Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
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

fn text(value: &str) -> VARIANT {
    VARIANT::from(BSTR::from(value))
}

fn pattern_of<T: Interface>(object: T) -> Result<IUnknown> {
    object.cast()
}

/// Which item: the entry of the listing, the row it was at when the provider
/// was made (a hint), and the folder it belongs to.
#[derive(Clone, Copy)]
struct Place {
    generation: u64,
    entry: usize,
    row: usize,
}

/// Where the item is now: its row, if it is still shown in the folder it was
/// made for.
fn resolve(s: &State, place: Place) -> Option<usize> {
    if s.generation != place.generation {
        return None;
    }
    let rows = s.rows.try_borrow().ok()?;
    let listing = &rows.listing;
    if listing
        .order
        .get(place.row)
        .is_some_and(|&entry| entry as usize == place.entry)
    {
        return Some(place.row);
    }
    listing.row_of(place.entry)
}

/// The item shown at `row`.
fn place_of(s: &State, row: usize) -> Option<Place> {
    let rows = s.rows.try_borrow().ok()?;
    let (entry, _) = rows.listing.row(row)?;
    Some(Place {
        generation: s.generation,
        entry,
        row,
    })
}

/// A row's text in a column.
fn cell_text(rows: &Rows, entry: usize, column: Column) -> String {
    let mut units = Vec::new();
    match column {
        Column::Name => units.extend_from_slice(rows.listing.name(entry)),
        // What a screen reader says of git's symbols: the words.
        Column::Git => return rows.git_text(entry),
        Column::Modified | Column::Size => {
            rows.push_cell(rows.listing.entry(entry), column, &mut units)
        }
    }
    String::from_utf16_lossy(&units)
}

/// The status of a file cut or copied ("Cut", "Copied"); none for the others
/// and for a deleted row.
fn clip_status(rows: &Rows, entry: usize) -> Option<&'static str> {
    if rows.listing.entry(entry).ghost {
        return None;
    }
    clipmarks::of(&rows.dir, rows.listing.name(entry)).map(|kind| kind.word())
}

/// A row's (or a cell's) rectangle in the window's client area, and whether
/// none of it is in sight.
fn row_rect(s: &State, row: usize, column: Option<usize>) -> (i32, i32, i32, i32, bool) {
    let g = s.geometry();
    if !s.has_columns() {
        // A cell or a full row; neither has columns.
        let cell = g.cell(row).unwrap_or_default();
        let out =
            cell.bottom <= g.top || cell.top >= g.height || cell.right <= 0 || cell.left >= g.width;
        return (cell.left, cell.top, cell.right - cell.left, g.row, out);
    }
    let top = g.row_top(row);
    let (left, width) = match column.and_then(|place| s.columns.at(place)) {
        Some(column) => (s.columns.left(column) - s.scroll_x, s.columns.width(column)),
        None => (-s.scroll_x, s.columns.total()),
    };
    let out = top + g.row <= g.top || top >= g.height;
    (left, top, width, g.row, out)
}

/// Which of the selected items.
#[derive(Clone, Copy)]
enum Which {
    First,
    Last,
    Current,
}

/// What the providers share: the window's state.
#[derive(Clone)]
struct Ctx {
    core: Core,
}

// SAFETY: `windows` asks a COM object to be `Send + Sync`. A `Ctx` (an `Rc`)
// never leaves the list's thread: the providers are made there and, with
// `ProviderOptions_UseComThreading`, UI Automation calls them there too.
unsafe impl Send for Ctx {}
// SAFETY: as above.
unsafe impl Sync for Ctx {}

impl Ctx {
    fn ask<T>(&self, work: impl FnOnce(&mut State) -> T) -> Result<T> {
        with(&self.core, work).ok_or_else(gone)
    }

    fn hwnd(&self) -> Result<HWND> {
        self.ask(|s| s.hwnd)
    }

    /// `work` on the item's row and the rows' content; *not available* if the
    /// item is not shown.
    fn item<T>(&self, place: Place, work: impl FnOnce(&State, usize, &Rows) -> T) -> Result<T> {
        self.ask(|s| {
            let row = resolve(s, place)?;
            let rows = s.rows.try_borrow().ok()?;
            Some(work(s, row, &rows))
        })?
        .ok_or_else(gone)
    }

    fn root(&self) -> RootProvider {
        RootProvider { ctx: self.clone() }
    }

    fn row(&self, place: Place) -> RowProvider {
        RowProvider {
            ctx: self.clone(),
            place,
        }
    }

    fn cell(&self, place: Place, column: usize) -> CellProvider {
        CellProvider {
            ctx: self.clone(),
            place,
            column,
        }
    }

    /// The provider of the item at `row`.
    fn row_at(&self, row: usize) -> Result<RowProvider> {
        let place = self.ask(|s| place_of(s, row))?.ok_or_else(gone)?;
        Ok(self.row(place))
    }

    /// The selected item `which` says, or *nothing* if none is selected.
    fn selected(&self, which: Which) -> Result<IRawElementProviderSimple> {
        let place = self.ask(|s| {
            let rows = s.rows.try_borrow().ok()?;
            let listing = &rows.listing;
            let has = |row: usize| {
                listing
                    .row(row)
                    .is_some_and(|(entry, _)| s.picker.selection.has(entry))
            };
            let first = || (0..s.count).find(|&row| has(row));
            let row = match which {
                Which::First => first(),
                Which::Last => (0..s.count).rev().find(|&row| has(row)),
                // The focused item if it is selected, else the first.
                Which::Current => s.picker.focus.filter(|&row| has(row)).or_else(first),
            };
            Some(row.and_then(|row| place_of(s, row)))
        })?;
        match place.ok_or_else(gone)? {
            Some(place) => Ok(self.row(place).into()),
            None => nothing(),
        }
    }

    fn headers(&self) -> Vec<IRawElementProviderSimple> {
        let count = self.ask(|s| s.columns.count()).unwrap_or(0);
        (0..count)
            .map(|column| {
                ColumnProvider {
                    ctx: self.clone(),
                    column,
                }
                .into()
            })
            .collect()
    }

    fn rows(&self) -> Result<usize> {
        self.ask(|s| s.count)
    }

    fn has_keyboard(&self) -> bool {
        // SAFETY: only asks which window has the keyboard.
        self.hwnd().is_ok_and(|hwnd| unsafe { GetFocus() } == hwnd)
    }

    /// A rectangle of the window's client area, on the screen.
    fn on_screen(&self, left: i32, top: i32, width: i32, height: i32) -> Result<UiaRect> {
        let mut origin = POINT { x: left, y: top };
        // SAFETY: our own window, a point that lives over the call.
        let _ = unsafe { ClientToScreen(self.hwnd()?, &mut origin) };
        Ok(UiaRect {
            left: f64::from(origin.x),
            top: f64::from(origin.y),
            width: f64::from(width.max(0)),
            height: f64::from(height.max(0)),
        })
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot,
    ISelectionProvider,
    ISelectionProvider2,
    IScrollProvider,
    IGridProvider,
    ITableProvider
)]
struct RootProvider {
    ctx: Ctx,
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    ISelectionItemProvider,
    IScrollItemProvider
)]
struct RowProvider {
    ctx: Ctx,
    place: Place,
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IGridItemProvider,
    ITableItemProvider
)]
struct CellProvider {
    ctx: Ctx,
    place: Place,
    column: usize,
}

/// A column's heading, as a cell names it. Windows' header control shows it;
/// this only gives it a name.
#[implement(IRawElementProviderSimple, IRawElementProviderFragment)]
struct ColumnProvider {
    ctx: Ctx,
    column: usize,
}

const OPTIONS: ProviderOptions =
    ProviderOptions(ProviderOptions_ServerSideProvider.0 | ProviderOptions_UseComThreading.0);

// ----- The list -----

impl IRawElementProviderSimple_Impl for RootProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let me = || self.ctx.root();
        match id {
            UIA_SelectionPatternId => pattern_of::<ISelectionProvider>(me().into()),
            UIA_SelectionPattern2Id => pattern_of::<ISelectionProvider2>(me().into()),
            // As Windows' list view: only when there is something to scroll.
            UIA_ScrollPatternId if self.ctx.ask(|s| s.geometry().max_scroll() > 0)? => {
                pattern_of::<IScrollProvider>(me().into())
            }
            // The grid layout has no columns: a list of named items.
            UIA_GridPatternId | UIA_TablePatternId if self.ctx.ask(|s| !s.has_columns())? => {
                nothing()
            }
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
                let on_a_row = self.ctx.ask(|s| s.picker.focus.is_some())?;
                VARIANT::from(self.ctx.has_keyboard() && !on_a_row)
            }
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: our own window.
        unsafe { UiaHostProviderFromHwnd(self.ctx.hwnd()?) }
    }
}

impl IRawElementProviderFragment_Impl for RootProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let rows = self.ctx.rows()?;
        match direction {
            NavigateDirection_FirstChild if rows > 0 => Ok(self.ctx.row_at(0)?.into()),
            NavigateDirection_LastChild if rows > 0 => Ok(self.ctx.row_at(rows - 1)?.into()),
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
        unsafe { SetFocus(Some(self.ctx.hwnd()?)) }.map(|_| ())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.ctx.root().into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for RootProvider_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let mut point = POINT {
            x: x as i32,
            y: y as i32,
        };
        // SAFETY: our own window, a point that lives over the call.
        let _ = unsafe { ScreenToClient(self.ctx.hwnd()?, &mut point) };
        match self.ctx.ask(|s| s.row_at(point.x, point.y))? {
            Some(row) => Ok(self.ctx.row_at(row)?.into()),
            None => nothing(),
        }
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        match self.ctx.ask(|s| s.picker.focus)? {
            Some(row) => Ok(self.ctx.row_at(row)?.into()),
            None => nothing(),
        }
    }
}

impl ISelectionProvider_Impl for RootProvider_Impl {
    /// The selected items, the first [`MOST_SELECTED`] of them.
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        let places: Vec<Place> = self.ctx.ask(|s| {
            let Ok(rows) = s.rows.try_borrow() else {
                return Vec::new();
            };
            let listing = &rows.listing;
            (0..s.count)
                .filter_map(|row| listing.row(row).map(|(entry, _)| (row, entry)))
                .filter(|&(_, entry)| s.picker.selection.has(entry))
                .take(MOST_SELECTED)
                .map(|(row, entry)| Place {
                    generation: s.generation,
                    entry,
                    row,
                })
                .collect()
        })?;
        array_of(
            places
                .into_iter()
                .map(|place| self.ctx.row(place).into())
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

impl ISelectionProvider2_Impl for RootProvider_Impl {
    fn FirstSelectedItem(&self) -> Result<IRawElementProviderSimple> {
        self.ctx.selected(Which::First)
    }

    fn LastSelectedItem(&self) -> Result<IRawElementProviderSimple> {
        self.ctx.selected(Which::Last)
    }

    fn CurrentSelectedItem(&self) -> Result<IRawElementProviderSimple> {
        self.ctx.selected(Which::Current)
    }

    /// The items of the list, selected or not.
    fn ItemCount(&self) -> Result<i32> {
        Ok(self.ctx.rows()? as i32)
    }
}

impl IScrollProvider_Impl for RootProvider_Impl {
    fn Scroll(&self, _: ScrollAmount, vertical: ScrollAmount) -> Result<()> {
        let wanted = self.ctx.ask(|s| {
            let g = s.geometry();
            let page = g.rows_per_page() as i32 * g.row;
            let by = match vertical {
                ScrollAmount_LargeDecrement => -page,
                ScrollAmount_SmallDecrement => -g.row,
                ScrollAmount_LargeIncrement => page,
                ScrollAmount_SmallIncrement => g.row,
                _ => 0,
            };
            s.scroll + by
        })?;
        scroll_to(&self.ctx.core, wanted);
        Ok(())
    }

    fn SetScrollPercent(&self, _: f64, vertical: f64) -> Result<()> {
        // -1 asks for no change.
        if vertical >= 0.0 {
            let wanted = self
                .ctx
                .ask(|s| (f64::from(s.geometry().max_scroll()) * vertical / 100.0) as i32)?;
            scroll_to(&self.ctx.core, wanted);
        }
        Ok(())
    }

    fn HorizontalScrollPercent(&self) -> Result<f64> {
        Ok(UIA_ScrollPatternNoScroll)
    }

    fn VerticalScrollPercent(&self) -> Result<f64> {
        self.ctx.ask(|s| match s.geometry().max_scroll() {
            0 => UIA_ScrollPatternNoScroll,
            most => f64::from(s.scroll) * 100.0 / f64::from(most),
        })
    }

    fn HorizontalViewSize(&self) -> Result<f64> {
        Ok(100.0)
    }

    fn VerticalViewSize(&self) -> Result<f64> {
        self.ctx.ask(|s| {
            let g = s.geometry();
            let all = f64::from(g.content_height());
            (f64::from(g.view_height()) * 100.0 / all.max(1.0)).min(100.0)
        })
    }

    fn HorizontallyScrollable(&self) -> Result<BOOL> {
        Ok(false.into())
    }

    fn VerticallyScrollable(&self) -> Result<BOOL> {
        self.ctx.ask(|s| (s.geometry().max_scroll() > 0).into())
    }
}

impl IGridProvider_Impl for RootProvider_Impl {
    fn GetItem(&self, row: i32, column: i32) -> Result<IRawElementProviderSimple> {
        let rows = self.ctx.rows()?;
        match (usize::try_from(row), usize::try_from(column)) {
            (Ok(row), Ok(column))
                if row < rows && column < self.ctx.ask(|s| s.columns.count())? =>
            {
                let place = self.ctx.ask(|s| place_of(s, row))?.ok_or_else(gone)?;
                Ok(self.ctx.cell(place, column).into())
            }
            _ => Err(Error::from_hresult(
                windows::Win32::Foundation::E_INVALIDARG,
            )),
        }
    }

    fn RowCount(&self) -> Result<i32> {
        Ok(self.ctx.rows()? as i32)
    }

    fn ColumnCount(&self) -> Result<i32> {
        Ok(self.ctx.ask(|s| s.columns.count())? as i32)
    }
}

impl ITableProvider_Impl for RootProvider_Impl {
    fn GetRowHeaders(&self) -> Result<*mut SAFEARRAY> {
        array_of(Vec::new())
    }

    fn GetColumnHeaders(&self) -> Result<*mut SAFEARRAY> {
        array_of(self.ctx.headers())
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
        let me = || self.ctx.row(self.place);
        match id {
            UIA_SelectionItemPatternId => pattern_of::<ISelectionItemProvider>(me().into()),
            UIA_ScrollItemPatternId => pattern_of::<IScrollItemProvider>(me().into()),
            _ => nothing(),
        }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let (ctx, place) = (&self.ctx, self.place);
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_ListItemControlTypeId.0),
            UIA_NamePropertyId => text(&ctx.item(place, |_, _, rows| {
                cell_text(rows, place.entry, Column::Name)
            })?),
            UIA_IsKeyboardFocusablePropertyId | UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => {
                let focused = ctx.item(place, |s, row, _| s.picker.focus == Some(row))?;
                VARIANT::from(focused && ctx.has_keyboard())
            }
            UIA_IsOffscreenPropertyId => {
                VARIANT::from(ctx.item(place, |s, row, _| row_rect(s, row, None).4)?)
            }
            // Today's list says neither; they cost nothing here.
            UIA_PositionInSetPropertyId => {
                VARIANT::from(ctx.item(place, |_, row, _| row as i32 + 1)?)
            }
            UIA_SizeOfSetPropertyId => VARIANT::from(ctx.rows()? as i32),
            // A file cut or copied says so, as Explorer's say "Cut".
            UIA_ItemStatusPropertyId => {
                match ctx.item(place, |_, _, rows| clip_status(rows, place.entry))? {
                    Some(word) => text(word),
                    None => VARIANT::default(),
                }
            }
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRawElementProviderFragment_Impl for RowProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (ctx, place) = (&self.ctx, self.place);
        let row = ctx.item(place, |_, row, _| row)?;
        match direction {
            NavigateDirection_Parent => Ok(ctx.root().into()),
            NavigateDirection_NextSibling if row + 1 < ctx.rows()? => {
                Ok(ctx.row_at(row + 1)?.into())
            }
            NavigateDirection_PreviousSibling if row > 0 => Ok(ctx.row_at(row - 1)?.into()),
            NavigateDirection_FirstChild | NavigateDirection_LastChild
                if ctx.ask(|s| !s.has_columns())? =>
            {
                nothing()
            }
            NavigateDirection_FirstChild => Ok(ctx.cell(Place { row, ..place }, 0).into()),
            NavigateDirection_LastChild => Ok(ctx
                .cell(Place { row, ..place }, ctx.ask(|s| s.columns.count())? - 1)
                .into()),
            _ => nothing(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        // The folder and the item: the same file keeps its number through a
        // sort, and another folder's never repeats it.
        let p = self.place;
        array_of_ids(&[
            UiaAppendRuntimeId as i32,
            p.generation as i32,
            p.entry as i32,
            0,
        ])
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let (left, top, width, height, _) = self
            .ctx
            .item(self.place, |s, row, _| row_rect(s, row, None))?;
        self.ctx.on_screen(left, top, width, height)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        // SAFETY: our own window; nothing is borrowed.
        let _ = unsafe { SetFocus(Some(self.ctx.hwnd()?)) };
        pick(&self.ctx.core, self.place, Pick::Focus);
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.ctx.root().into())
    }
}

impl ISelectionItemProvider_Impl for RowProvider_Impl {
    fn Select(&self) -> Result<()> {
        pick(&self.ctx.core, self.place, Pick::Only);
        Ok(())
    }

    fn AddToSelection(&self) -> Result<()> {
        pick(&self.ctx.core, self.place, Pick::Add);
        Ok(())
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        pick(&self.ctx.core, self.place, Pick::Remove);
        Ok(())
    }

    fn IsSelected(&self) -> Result<BOOL> {
        let entry = self.place.entry;
        self.ctx
            .item(self.place, |s, _, _| s.picker.selection.has(entry).into())
    }

    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        Ok(self.ctx.root().into())
    }
}

impl IScrollItemProvider_Impl for RowProvider_Impl {
    fn ScrollIntoView(&self) -> Result<()> {
        let row = self.ctx.item(self.place, |_, row, _| row)?;
        show_row(&self.ctx.core, row);
        Ok(())
    }
}

// ----- A cell -----

impl IRawElementProviderSimple_Impl for CellProvider_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(OPTIONS)
    }

    fn GetPatternProvider(&self, id: UIA_PATTERN_ID) -> Result<IUnknown> {
        let me = || self.ctx.cell(self.place, self.column);
        match id {
            UIA_GridItemPatternId => pattern_of::<IGridItemProvider>(me().into()),
            UIA_TableItemPatternId => pattern_of::<ITableItemProvider>(me().into()),
            _ => nothing(),
        }
    }

    fn GetPropertyValue(&self, id: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let (ctx, place, column) = (&self.ctx, self.place, self.column);
        Ok(match id {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_TextControlTypeId.0),
            UIA_NamePropertyId => text(&ctx.item(place, |s, _, rows| {
                s.columns
                    .at(column)
                    .map_or_else(String::new, |column| cell_text(rows, place.entry, column))
            })?),
            UIA_IsEnabledPropertyId => VARIANT::from(true),
            UIA_IsOffscreenPropertyId => {
                VARIANT::from(ctx.item(place, |s, row, _| row_rect(s, row, Some(column)).4)?)
            }
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}

impl IRawElementProviderFragment_Impl for CellProvider_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let (ctx, place, column) = (&self.ctx, self.place, self.column);
        let row = ctx.item(place, |_, row, _| row)?;
        let place = Place { row, ..place };
        match direction {
            NavigateDirection_Parent => Ok(ctx.row(place).into()),
            NavigateDirection_NextSibling if column + 1 < ctx.ask(|s| s.columns.count())? => {
                Ok(ctx.cell(place, column + 1).into())
            }
            NavigateDirection_PreviousSibling if column > 0 => {
                Ok(ctx.cell(place, column - 1).into())
            }
            _ => nothing(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        let p = self.place;
        array_of_ids(&[
            UiaAppendRuntimeId as i32,
            p.generation as i32,
            p.entry as i32,
            self.column as i32 + 1,
        ])
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let column = self.column;
        let (left, top, width, height, _) = self
            .ctx
            .item(self.place, |s, row, _| row_rect(s, row, Some(column)))?;
        self.ctx.on_screen(left, top, width, height)
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(self.ctx.root().into())
    }
}

impl IGridItemProvider_Impl for CellProvider_Impl {
    fn Row(&self) -> Result<i32> {
        self.ctx.item(self.place, |_, row, _| row as i32)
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
        Ok(self.ctx.root().into())
    }
}

impl ITableItemProvider_Impl for CellProvider_Impl {
    fn GetRowHeaderItems(&self) -> Result<*mut SAFEARRAY> {
        array_of(Vec::new())
    }

    fn GetColumnHeaderItems(&self) -> Result<*mut SAFEARRAY> {
        let column = ColumnProvider {
            ctx: self.ctx.clone(),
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
            UIA_NamePropertyId => text(
                self.ctx
                    .ask(|s| s.columns.at(self.column))?
                    .map_or("", Column::title),
            ),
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
            NavigateDirection_Parent => Ok(self.ctx.root().into()),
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
        Ok(self.ctx.root().into())
    }
}

// ----- What a screen reader may ask of one item -----

#[derive(Clone, Copy)]
enum Pick {
    /// The focus on it, the selection as it is.
    Focus,
    /// It and nothing else.
    Only,
    Add,
    Remove,
}

/// Does what a screen reader asked of an item, if it is still there, then
/// shows it and tells the view, as the user's own input does.
fn pick(core: &Core, place: Place, how: Pick) {
    let row = with(core, |s| {
        let row = resolve(s, place)?;
        match how {
            Pick::Focus => s.picker.focus = Some(row),
            Pick::Only => s.pick(|picker, order| picker.go(row, Keys::default(), order)),
            Pick::Add => s.pick(|picker, order| picker.set(row, true, order)),
            Pick::Remove => s.pick(|picker, order| picker.set(row, false, order)),
        }
        Some(row)
    })
    .flatten();
    let Some(row) = row else { return };
    if matches!(how, Pick::Focus | Pick::Only) {
        show_row(core, row);
    }
    repaint(core);
    super::handler::selection_changed(core);
}

// ----- The window's side -----

/// What the window remembers of the screen readers: whether one asked, and
/// what was last announced.
#[derive(Default)]
pub struct Said {
    asked: bool,
    /// The focus, the selection's size, and whether the focus is selected.
    last: (Option<usize>, usize, bool),
}

/// `WM_GETOBJECT`: the answer when UI Automation asks, else `None`.
pub(super) fn on_get_object(
    core: &Core,
    hwnd: HWND,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<LRESULT> {
    // The id is in the low 32 bits, and negative.
    if lparam.0 as i32 != UiaRootObjectId {
        return None;
    }
    with(core, |s| s.said.asked = true)?;
    let root: IRawElementProviderSimple = Ctx { core: core.clone() }.root().into();
    // SAFETY: our own window and a provider of it.
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &root) })
}

/// `WM_DESTROY`: what clients hold is cut off, and the state is emptied, so
/// that every provider still held answers *not available*.
pub(super) fn on_destroy(core: &Core, hwnd: HWND) {
    if with(core, |s| std::mem::take(&mut s.said.asked)) == Some(true) {
        let root: IRawElementProviderSimple = Ctx { core: core.clone() }.root().into();
        // SAFETY: tells UI Automation this window's provider is going.
        unsafe {
            UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
            let _ = UiaDisconnectProvider(&root);
        }
    }
    if let Ok(mut state) = core.try_borrow_mut() {
        *state = None;
    }
}

/// Whether a screen reader asked for this list and one listens.
fn listening(core: &Core) -> bool {
    // SAFETY: a plain query.
    with(core, |s| s.said.asked) == Some(true) && unsafe { UiaClientsAreListening() }.as_bool()
}

fn raise(provider: IRawElementProviderSimple, event: UIA_EVENT_ID) {
    // SAFETY: a provider of ours.
    let _ = unsafe { UiaRaiseAutomationEvent(&provider, event) };
}

/// After a change of the focus or the selection: the events a screen reader
/// speaks from, if one listens. With nothing borrowed.
pub(super) fn announce(core: &Core) {
    if !listening(core) {
        return;
    }
    let ctx = Ctx { core: core.clone() };
    let Some((hwnd, focus, count, on_focus, place, before)) = with(core, |s| {
        let rows = s.rows.try_borrow().ok();
        let on_focus = s.picker.focus.is_some_and(|row| {
            rows.as_ref()
                .and_then(|rows| rows.listing.row(row))
                .is_some_and(|(entry, _)| s.picker.selection.has(entry))
        });
        let place = s.picker.focus.and_then(|row| place_of(s, row));
        let now = (s.picker.focus, s.picker.selection.count(), on_focus);
        let before = std::mem::replace(&mut s.said.last, now);
        (s.hwnd, now.0, now.1, on_focus, place, before)
    }) else {
        return;
    };
    if before == (focus, count, on_focus) {
        return;
    }
    // SAFETY: only asks which window has the keyboard.
    let keyboard = unsafe { GetFocus() } == hwnd;
    if let Some(place) = place
        && keyboard
        && before.0 != focus
    {
        raise(ctx.row(place).into(), UIA_AutomationFocusChangedEventId);
    }
    match place {
        Some(place) if count == 1 && on_focus => {
            raise(
                ctx.row(place).into(),
                UIA_SelectionItem_ElementSelectedEventId,
            );
        }
        _ if (before.1, before.2) != (count, on_focus) => {
            raise(ctx.root().into(), UIA_Selection_InvalidatedEventId);
        }
        _ => {}
    }
}

/// The rows moved (`reordered`: a sort, a filter, hidden files) or were
/// replaced (another folder, read again): a screen reader that holds some of
/// them is told, and asks again.
pub(super) fn rows_changed(core: &Core, reordered: bool) {
    if !listening(core) {
        return;
    }
    let kind = if reordered {
        StructureChangeType_ChildrenReordered
    } else {
        StructureChangeType_ChildrenInvalidated
    };
    let root: IRawElementProviderSimple = Ctx { core: core.clone() }.root().into();
    // SAFETY: a provider of ours; no runtime id: the list itself.
    let _ = unsafe { UiaRaiseStructureChangedEvent(&root, kind, std::ptr::null_mut(), 0) };
}

/// The keyboard came to the list: say which row has it.
pub(super) fn focus_gained(core: &Core) {
    if !listening(core) {
        return;
    }
    let ctx = Ctx { core: core.clone() };
    if let Some(Some(place)) = with(core, |s| s.picker.focus.and_then(|row| place_of(s, row))) {
        raise(ctx.row(place).into(), UIA_AutomationFocusChangedEventId);
    }
}
