//! What of the page is under a point.

use std::ops::Range;

use super::{Ctx, View};
use crate::layout::{Item, Layout, TextRun};
use crate::render::{self, Surface};
use crate::select;

/// The place in the text nearest to a point.
pub(super) struct Hit {
    /// The source byte between the two characters nearest the point.
    pub byte: u64,
    /// The word there, for a double click.
    pub word: Range<u64>,
    /// The point is on a link.
    pub link: Option<String>,
    /// The point is on text.
    pub over_text: bool,
}

/// How far a point is from a run: by lines first, then along the line.
fn distance(run: &TextRun, x: f32, y: f32) -> (f32, f32) {
    let away = |at: f32, from: f32, length: f32| (from - at).max(at - (from + length)).max(0.0);
    (away(y, run.y, run.h), away(x, run.x, run.w))
}

/// The link of the picture or the run that is under the point.
fn link_at(layout: &Layout, x: f32, y: f32) -> Option<&String> {
    let inside = |ix: f32, iy: f32, w: f32, h: f32| x >= ix && x < ix + w && y >= iy && y < iy + h;
    let link = layout.items.iter().find_map(|item| match item {
        Item::Text(run) if inside(run.x, run.y, run.w, run.h) => run.link,
        Item::Picture {
            x, y, w, h, link, ..
        } if inside(*x, *y, *w, *h) => *link,
        _ => None,
    })?;
    layout.links.get(link)
}

/// The byte of `run`'s text whose left edge is nearest to `x` (from the
/// run's own left edge).
fn index_at(surface: &mut dyn Surface, run: &TextRun, x: f32) -> usize {
    nearest_edge(&run.text, x, |part| {
        surface.text_width(part, run.font, run.size)
    })
}

/// The end of a character of `text` (or its start) nearest to `x`, found by
/// halving: a run may be a very long word.
fn nearest_edge(text: &str, x: f32, mut width_of: impl FnMut(&str) -> f32) -> usize {
    let ends: Vec<usize> = text
        .char_indices()
        .map(|(at, c)| at + c.len_utf8())
        .collect();
    let (mut low, mut high) = (0, ends.len());
    while low < high {
        let middle = (low + high) / 2;
        if width_of(&text[..ends[middle]]) < x {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    let Some(&end) = ends.get(low) else {
        return text.len();
    };
    let start = low.checked_sub(1).map_or(0, |before| ends[before]);
    if x - width_of(&text[..start]) < width_of(&text[..end]) - x {
        start
    } else {
        end
    }
}

/// The word of `run` around byte `index` of its text.
fn word_at(run: &TextRun, index: usize) -> Range<usize> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let index = run.text.floor_char_boundary(index);
    let start = run.text[..index].rfind(|c| !part(c)).map_or(0, |i| {
        i + run.text[i..].chars().next().map_or(1, char::len_utf8)
    });
    let end = run.text[index..]
        .find(|c| !part(c))
        .map_or(run.text.len(), |i| index + i);
    start..end.max(start)
}

impl View {
    /// The picture of the page at (`x`, `y`) of the window, as the text names
    /// it.
    pub fn picture_at(&mut self, ctx: &mut Ctx, x: i32, y: i32) -> Option<String> {
        if !self.contains(x, y) || self.on_scrollbar(x) {
            return None;
        }
        let view_h = self.place.h as f32;
        let (left, _) = render::column(self.place.w, self.scale);
        let (x, y) = ((x - self.place.x) as f32 - left, (y - self.place.y) as f32);
        let shown = self.doc.visible(&mut *ctx.surface, ctx.source, view_h);
        shown.iter().find_map(|&(i, seg_y)| {
            let at = y - seg_y;
            self.doc
                .layout_of(i)?
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Picture {
                        x: px,
                        y: py,
                        w,
                        h,
                        src,
                        ..
                    } if x >= *px && x < px + w && at >= *py && at < py + h => Some(src.clone()),
                    _ => None,
                })
        })
    }

    pub(super) fn hit(&mut self, ctx: &mut Ctx, x: i32, y: i32) -> Option<Hit> {
        let view_h = self.place.h as f32;
        let (left, _) = render::column(self.place.w, self.scale);
        let (x, y) = ((x - self.place.x) as f32 - left, (y - self.place.y) as f32);
        let shown = self.doc.visible(&mut *ctx.surface, ctx.source, view_h);
        let mut best: Option<((f32, f32), usize, &TextRun, f32)> = None;
        let mut link = None;
        for &(i, seg_y) in &shown {
            let Some(layout) = self.doc.layout_of(i) else {
                continue;
            };
            link = link.or_else(|| link_at(layout, x, y - seg_y).cloned());
            for item in &layout.items {
                let Item::Text(run) = item else {
                    continue;
                };
                if run.map.is_empty() {
                    continue;
                }
                let d = distance(run, x, y - seg_y);
                if best.as_ref().is_none_or(|b| d < b.0) {
                    best = Some((d, i, run, y - seg_y));
                }
            }
        }
        let (d, i, run, local_y) = best?;
        // Above a line is its start, below it its end.
        let index = if local_y < run.y {
            0
        } else if local_y >= run.y + run.h {
            run.text.len()
        } else {
            index_at(&mut *ctx.surface, run, x - run.x)
        };
        let start = self.doc.segment_start(i);
        let byte = |index: usize| start + u64::from(select::source_at(run, index));
        // A double click is on a character, not between two: look at the one
        // under the point.
        let word = word_at(
            run,
            index_at(&mut *ctx.surface, run, x - run.x - run.size * 0.25),
        );
        Some(Hit {
            byte: byte(index),
            word: byte(word.start)..byte(word.end),
            link,
            over_text: d == (0.0, 0.0),
        })
    }
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    #[test]
    fn the_nearest_edge_is_found_by_halving() {
        // Ten pixels a character.
        let width = |part: &str| 10.0 * part.chars().count() as f32;
        for (x, at) in [(-5.0, 0), (4.0, 0), (6.0, 1), (24.0, 3), (99.0, 5)] {
            assert_eq!(nearest_edge("aébc", x, width), at, "{x}");
        }
        assert_eq!(nearest_edge("", 3.0, width), 0);
    }
}
