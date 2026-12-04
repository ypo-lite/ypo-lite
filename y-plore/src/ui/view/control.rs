//! What the [`View`](super::View) asks of its list, and what a list tells it.
//! A list is behind this and nothing else: no message of one kind of list is
//! sent outside its own files.
//!
//! A list does not hold the rows' content: it reads it from the
//! [`SharedRows`](super::rows::SharedRows) it is created with (see
//! [`rows`](super::rows) for the rules). It knows what is selected, **by row**:
//! the view, which knows what each row is of, puts the selection back when rows
//! move ([`ListControl::reset`]).
//!
//! Besides this, whatever list it is:
//!
//! * [`hwnd`](ListControl::hwnd) is the window that has the focus, takes drops
//!   and gets the context menu's message;
//! * a middle click on a row posts [`WM_LIST_MIDDLE`] to the parent;
//! * the rename box is given to [`rename::install`](crate::ui::rename) by the
//!   view, when the list says an edit started;
//! * the window answers [`WM_LIST_ROW_SHOWN`] and [`WM_LIST_ROW_REDRAW`],
//!   which the file icons' cache sends with the window alone.
//!
//! [`WM_LIST_MIDDLE`]: y_plore::msgs::WM_LIST_MIDDLE
//! [`WM_LIST_ROW_SHOWN`]: y_plore::msgs::WM_LIST_ROW_SHOWN
//! [`WM_LIST_ROW_REDRAW`]: y_plore::msgs::WM_LIST_ROW_REDRAW

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT};
use windows::Win32::Graphics::Gdi::InvalidateRect;
use y_plore::dark::UxDark;
use y_plore::listing::SortKey;
use y_plore::model::display::Display;

pub use super::edgescroll::Area;
pub use crate::ui::ownlist::Column;

/// What a list tells the view.
#[derive(Debug, PartialEq, Eq)]
pub enum Notice {
    /// Enter or a double-click, on this row.
    Activated(usize),
    /// A key went down in the list (the virtual key; the view reads `Ctrl`
    /// and `Shift`).
    Key(u16),
    /// A click on a column's header.
    HeaderClicked(SortKey),
    /// A right click on the header: `column` the one under the pointer (if
    /// any), `at` where (screen).
    HeaderMenu {
        column: Option<Column>,
        at: (i32, i32),
    },
    SelectionChanged,
    /// The user started dragging the selection out.
    DragStarted,
    /// `Ctrl` and the wheel: the pictures larger (`true`) or smaller.
    Zoom(bool),
    /// `row`'s name is being edited, in `edit`. Never for a deleted row: the
    /// list refuses that edit itself.
    EditStarted {
        row: usize,
        edit: HWND,
    },
    /// The edit ended: what was typed, or `None` if it was cancelled. The
    /// list goes on showing the names of the rows, not the text typed.
    EditEnded(Option<String>),
}

/// A list of the folder's rows. Rows are numbered from 0, as shown.
pub trait ListControl {
    fn hwnd(&self) -> HWND;

    /// A message of the parent's `WM_NOTIFY`: `None` if it is not from this
    /// list, or nothing it answers; else the answer to give back, and what the
    /// view is told.
    fn on_notify(&mut self, lparam: LPARAM) -> Option<(LRESULT, Option<Notice>)>;

    // --- Looks ------------------------------------------------------------

    /// The font (the caller's, kept alive while the list uses it) and the
    /// columns' widths at `dpi`; `git` is the git column there is, if any,
    /// and whether it is in words.
    fn set_dpi(&mut self, dpi: u32, font: windows::Win32::Graphics::Gdi::HFONT, git: Option<bool>);

    /// The dark or light look, from the colours of the shared rows.
    fn apply_theme(&mut self, ux: &UxDark, dark: bool);

    /// The git column: `None` takes it away, `Some(words)` shows it, after
    /// the name.
    fn set_git_column(&mut self, git: Option<bool>, dpi: u32);

    /// Whether the git column is there.
    #[cfg(test)]
    fn has_git_column(&self) -> bool;

    fn set_sort_arrow(&mut self, key: SortKey, descending: bool);

    fn repaint(&self) {
        // SAFETY: repaint the list's own window.
        let _ = unsafe { InvalidateRect(Some(self.hwnd()), None, false) };
    }

    // --- Rows -------------------------------------------------------------

    /// There are `rows` rows now. `growing`: rows were only added at the
    /// end, so the place is kept and little is repainted.
    fn set_count(&mut self, rows: usize, growing: bool);

    /// The rows moved: there are `rows` of them, and exactly `selected` are
    /// selected, with the focus and the start of a Shift+click where said.
    /// `None` is no row, never another one. Every row given is below `rows`.
    fn reset(
        &mut self,
        rows: usize,
        selected: &[usize],
        focused: Option<usize>,
        anchor: Option<usize>,
    );

    // --- Selection and focus ----------------------------------------------

    /// The first selected row after `after` (`None`: the first of all).
    fn next_selected(&self, after: Option<usize>) -> Option<usize>;

    fn selected_count(&self) -> usize;

    /// The row with the focus.
    fn focused(&self) -> Option<usize>;

    /// Where a Shift+click starts.
    fn anchor(&self) -> Option<usize>;

    /// Adds `row` to the selection.
    fn select(&mut self, row: usize);

    fn clear_selection(&mut self);

    /// Gives `row` the focus and selects it, the others as they are.
    fn focus_row(&mut self, row: usize);

    #[cfg(test)]
    fn set_anchor(&mut self, row: usize);

    // --- Places -----------------------------------------------------------

    /// The first row shown.
    fn top_row(&self) -> usize;

    /// Scrolls as little as needed for `row` to show.
    fn ensure_visible(&self, row: usize);

    /// Scrolls so that `row` is at the top, as far as `rows` rows let it.
    fn scroll_to_top(&self, row: usize, rows: usize);

    /// The row under a point of the list's own area.
    fn row_at(&self, client: POINT) -> Option<usize>;

    /// Where `row`'s name is, in the list's own area.
    fn name_rect(&self, row: usize) -> Option<RECT>;

    // --- Drop -------------------------------------------------------------

    /// Shows `row` as the folder that files dragged over it would go into;
    /// `None`: no row is.
    fn set_drop_row(&mut self, row: Option<usize>);

    /// The row shown as a drop's folder.
    #[cfg(test)]
    fn drop_row(&self) -> Option<usize>;

    /// Where the rows are seen (under the header), and a row's height: the
    /// edges a drag scrolls at.
    fn rows_area(&self) -> Area;

    /// Scrolls by `by` pixels (negative: up; sideways where the area says
    /// so: left), as far as the rows go.
    fn scroll_pixels(&mut self, by: i32);

    // --- Rename -----------------------------------------------------------

    /// Starts editing `row`'s name in place. A list that makes the edit box
    /// itself gives it back, and the view puts its subclass on it; one that
    /// tells the view by [`Notice::EditStarted`] (today's, from inside the call)
    /// gives `None`.
    fn edit_name(&mut self, row: usize) -> Option<HWND>;

    /// Ends an edit without renaming.
    fn cancel_edit(&mut self);

    // --- Columns (the header's menu) --------------------------------------
    // Today's list has none of these: it shows every column (`None`, nothing
    // done).

    /// The columns a user may hide that this list has now (git only when it
    /// is there), and whether each is shown.
    fn optional_columns(&self) -> Option<Vec<(Column, bool)>> {
        None
    }

    /// Hides exactly `hidden` (never the name).
    fn set_hidden_columns(&mut self, _hidden: &[Column]) {}

    /// Sizes `column` to what the rows in view hold.
    fn fit_column(&mut self, _column: Column) {}

    /// The columns as at first: widths, order, none hidden.
    fn reset_columns(&mut self) {}

    /// Whether this list shows a tab's [`Display`]: today's list does not
    /// (`--legacy-list`), it has one look.
    fn has_displays(&self) -> bool {
        false
    }

    /// Shows the rows as `display` says, the same rows staying in view.
    fn set_display(&mut self, _display: Display) {}
}
