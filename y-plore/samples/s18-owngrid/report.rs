//! The text of `Ctrl+I`.

use y_plore::metrics;

use crate::control::with;

pub fn text() -> String {
    let Some(text) = with(|l| {
        let (shown, _) = l.plan.visible(l.scroll, l.view_length());
        let paints = &l.paints;
        let average = paints.total.checked_div(paints.count).unwrap_or_default();
        format!(
            "{}\r\n\r\n\
             Sections: {} ({} folded)\r\n\
             Lines: {}\r\n\
             Lines on screen: {}..{}\r\n\
             Cells in a row or a column: {}\r\n\
             Items selected: {}\r\n\
             Last sort and grouping: {:.0} ms\r\n\
             Last paint: {:.1} ms; average of {}: {:.1} ms\r\n",
            l.describe(),
            l.lines.sections().list.len(),
            l.lines.folded_count(),
            l.lines.len(),
            shown.start,
            shown.end,
            l.plan.spec.per,
            l.selection.count(),
            l.arranged.as_secs_f64() * 1000.0,
            paints.last.as_secs_f64() * 1000.0,
            paints.count,
            average.as_secs_f64() * 1000.0,
        )
    }) else {
        return String::new();
    };
    format!(
        "{text}Memory: {}\r\n\r\nCtrl+C copies this text.",
        metrics::memory().summary()
    )
}
