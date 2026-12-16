//! The selection of a document, and copying it: as the text shown, or as the
//! Markdown it was written in.

use std::ops::Range;

use y_text::TextSource;

use super::Doc;
use crate::layout::Measure;
use crate::select;

/// The longest selection copied as shown text: every segment of it has to be
/// laid out.
const MAX_TEXT: u64 = 2 * 1024 * 1024;
/// The longest selection copied as Markdown, which is read as it is.
const MAX_SOURCE: u64 = 64 * 1024 * 1024;
/// How far back the start of a line is looked for, to take its marks.
const MARKS_BACK: u64 = 64;

impl Doc {
    /// The selected bytes of the source.
    pub fn selection(&self) -> Option<Range<u64>> {
        self.selection.map(|(from, to)| from..to)
    }

    /// Selects what lies between `a` and `b`, in either order; nothing if
    /// they are the same.
    pub fn select(&mut self, a: u64, b: u64) {
        let (from, to) = (a.min(b), a.max(b).min(self.size));
        self.selection = (from < to).then_some((from, to));
    }

    pub fn select_all(&mut self) {
        self.select(0, self.size);
    }

    /// The part of the selection in segment `i`, in its own offsets.
    pub(crate) fn selected_in(&self, i: usize) -> Option<Range<u32>> {
        let (from, to) = self.selection?;
        let seg = &self.segs[i];
        (from < seg.end && to > seg.start)
            .then(|| (from.max(seg.start) - seg.start) as u32..(to.min(seg.end) - seg.start) as u32)
    }

    /// The selected text as the page shows it: no marks, list numbers or
    /// bullets; table cells are parted by tabs. `None` with no selection, or
    /// one too long.
    pub fn selected_text(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
    ) -> Option<String> {
        let (from, to) = self.selection?;
        if to - from > MAX_TEXT {
            return None;
        }
        let mut out = String::new();
        for i in self.segment_of(from)..=self.segment_of(to - 1) {
            self.ensure(measure, source, i);
            let selected = self.selected_in(i);
            if let (Some(selected), Some(layout)) = (selected, self.layout_of(i)) {
                select::copy_text(layout, &selected, &mut out);
            }
        }
        Some(out)
    }

    /// The selection as it is written in the source, grown over the marks
    /// that belong to it. `None` with no selection, or one too long.
    pub fn selected_source(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
    ) -> Option<String> {
        let (mut from, mut to) = self.selection?;
        if to - from > MAX_SOURCE {
            return None;
        }
        for edge in [self.segment_of(from), self.segment_of(to - 1)] {
            self.ensure(measure, source, edge);
            let Some(layout) = self.layout_of(edge) else {
                continue;
            };
            let (start, end) = (self.segs[edge].start, self.segs[edge].end);
            let inside = |at: u64| (at.clamp(start, end) - start) as u32;
            let grown = select::with_marks(&layout.spans, inside(from)..inside(to));
            from = from.min(start + u64::from(grown.start));
            to = to.max(start + u64::from(grown.end));
        }
        let back = from.min(MARKS_BACK);
        let before = source.read(from - back, back as usize);
        let line = before
            .iter()
            .rposition(|&b| b == b'\n')
            .map_or(0, |i| i + 1);
        let whole_line = line > 0 || back == from;
        let marks = std::str::from_utf8(&before[line..]).ok();
        if whole_line && marks.is_some_and(select::is_block_marks) {
            from -= (before.len() - line) as u64;
        }
        let bytes = source.read(from, (to - from) as usize);
        Some(
            String::from_utf8_lossy(&bytes)
                .trim_end_matches(['\n', '\r'])
                .to_string(),
        )
    }
}
