//! Fit a column to its content: a double-click on the divider after its title.
//!
//! **Only the rows in view are measured** (and the title), not all of a big
//! folder's: measuring 100 000 names would be a pause of its own. A simplification
//! of today's control, which does the same for a list that does not hold its
//! rows (to be seen side by side).

use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::UI::Controls::{HDI_WIDTH, HDITEMW, HDM_SETITEMW};
use windows::Win32::UI::WindowsAndMessaging::SendMessageW;
use y_plore::ui::scale;

use super::columns::Column;
use super::rename::width_of;
use super::{Core, place_header, repaint, update_scroll, with};

/// Sizes the column of the header's item `item` to what the rows in view
/// hold, and the title, with the room a cell and the sort arrow take.
pub(super) fn to_content(core: &Core, item: usize) {
    let Some(Some((header, column, width))) = with(core, |s| {
        let column = s.items.get(item).copied()?;
        let rows = s.rows.try_borrow().ok()?;
        let (g, metrics, pad) = (s.geometry(), s.metrics(), scale(6, s.dpi));
        let measure = |text: &str| width_of(s.hwnd, rows.font, text);
        let mut widest = measure(column.title()) + scale(20, s.dpi);
        let first = g.first_row();
        for row in first..=(first + g.rows_per_page()).min(s.count.saturating_sub(1)) {
            let Some((entry, listed)) = rows.listing.row(row) else {
                continue;
            };
            let mut units = Vec::new();
            let text = match column {
                Column::Name => rows.name(entry),
                Column::Git => rows.git_text(entry),
                Column::Modified | Column::Size => {
                    rows.push_cell(
                        listed,
                        if column == Column::Size { 2 } else { 1 },
                        &mut units,
                    );
                    String::from_utf16_lossy(&units)
                }
            };
            let mut wide = measure(&text) + 2 * pad;
            if column == Column::Name {
                wide += metrics.indent + metrics.picture;
            }
            widest = widest.max(wide);
        }
        // A symbol column keeps its own width: two symbols and no more.
        let width = if column == Column::Git && s.columns.width(Column::Git) < scale(100, s.dpi) {
            s.columns.width(Column::Git)
        } else {
            widest.max(scale(40, s.dpi))
        };
        s.columns.set_width(column, width);
        Some((s.header, column, width))
    }) else {
        return;
    };
    let _ = column;
    let item_info = HDITEMW {
        mask: HDI_WIDTH,
        cxy: width,
        ..Default::default()
    };
    // SAFETY: our own header, and a structure that lives over the call.
    unsafe {
        SendMessageW(
            header,
            HDM_SETITEMW,
            Some(WPARAM(item)),
            Some(LPARAM(&item_info as *const _ as isize)),
        );
    }
    update_scroll(core);
    place_header(core);
    repaint(core);
}
