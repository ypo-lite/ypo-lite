//! The layout of a segment cut in the middle of a construct: what was read
//! again before it is not of its source, and a code block cut in two is one
//! box.

use super::blocks::CODE_PADDING;
use super::{GAP, Item, Join, Layout};

/// How a segment's layout meets those around it.
#[derive(Clone, Copy, Default)]
pub struct Cut {
    /// The bytes read again before the segment's own.
    pub again: u32,
    /// It starts inside the code block of the segment before.
    pub code_above: bool,
    /// Its code block goes on in the next one.
    pub code_below: bool,
}

impl Layout {
    /// Makes the offsets those of the segment, and joins the code boxes.
    pub fn join(&mut self, cut: Cut, scale: f32) {
        let pad = CODE_PADDING * scale;
        if cut.again > 0 {
            self.forget(cut.again);
        }
        if cut.code_above {
            // The box starts where the segment before ended, unpadded.
            if let Some(Item::Fill { h, radius, .. }) = self.items.first_mut() {
                (*h, *radius) = (*h - pad, 0.0);
            }
            for item in self.items.iter_mut().skip(1) {
                item.lift(pad);
            }
            for block in &mut self.blocks {
                block.top = (block.top - pad).max(0.0);
                block.bottom -= pad;
            }
            self.height -= pad;
        }
        if cut.code_below {
            let end = self.height - GAP * scale;
            let last = self.items.iter_mut().rev().find_map(|item| match item {
                Item::Fill { y, h, radius, .. } if (*y + *h - end).abs() < 0.5 => Some((h, radius)),
                _ => None,
            });
            if let Some((h, radius)) = last {
                (*h, *radius) = (*h - pad, 0.0);
                self.height = end - pad;
            }
        }
    }

    /// The first `again` bytes of the text laid out are shown, not selected
    /// or copied.
    fn forget(&mut self, again: u32) {
        let mut first = true;
        for item in &mut self.items {
            let Item::Text(run) = item else {
                continue;
            };
            if run.map.iter().all(|piece| piece.src < again) {
                run.map.clear();
                continue;
            }
            for piece in &mut run.map {
                piece.src = piece.src.saturating_sub(again);
            }
            // Copied text goes on as if it had not been cut.
            if std::mem::take(&mut first) {
                run.join = Join::Line;
            }
        }
        self.spans.retain(|span| span.outer.end > again);
        for span in &mut self.spans {
            for range in [&mut span.outer, &mut span.inner] {
                range.start = range.start.saturating_sub(again);
                range.end = range.end.saturating_sub(again);
            }
        }
    }
}
