//! A Markdown text as segments laid out on demand.
//!
//! The text is cut once, by a scan that keeps only offsets, into segments of
//! about 16 KB at a blank line outside a code fence, before a line that
//! starts at the margin (so a list item or an indented block is never cut
//! from its continuation). A segment is read, parsed and laid out when the
//! view comes near it; a few stay in a cache. The view is anchored to a
//! segment and an offset inside it, so laying out a neighbour never moves
//! what is on screen. The scrollbar uses the heights known so far and, for
//! the others, an estimate from their bytes, refined as they are laid out.
//!
//! The text itself is not held: every call that may read takes the
//! [`TextSource`], so that the text can belong to an editor (its buffer,
//! unsaved changes included) or be a file, and can be swapped. When the
//! source changes, [`Doc::sync`] cuts it again and keeps the place.
//!
//! Selecting is in `doc/copy.rs`.
//!
//! Not handled, by design of a window: a link or footnote *defined* in
//! another segment than where it is used.

use std::path::PathBuf;

use y_text::TextSource;

use crate::layout::{self, Item, Layout, Measure, Page};
use crate::picture;
use crate::theme::Theme;

mod copy;
#[cfg(test)]
mod tests;

/// About how many bytes a segment has.
const TARGET: u64 = 16 * 1024;
/// Segments kept laid out.
const KEPT: usize = 5;
/// Pixels of height per byte of Markdown, before any segment is measured
/// (at 100% scale).
const FIRST_GUESS: f32 = 0.6;
/// How much the scan reads at a time, and the longest line it keeps whole:
/// a longer one is treated as several (a minified file on one line).
const CHUNK: usize = 64 * 1024;
const MAX_LINE: usize = 1 << 20;

struct Seg {
    start: u64,
    end: u64,
    /// Known once laid out at the current width.
    height: Option<f32>,
}

pub struct Doc {
    size: u64,
    revision: u64,
    segs: Vec<Seg>,
    cache: Vec<(usize, Layout)>,
    width: f32,
    scale: f32,
    view_h: f32,
    theme: Theme,
    pub(crate) pictures: picture::Store,
    /// The selected bytes of the source, never empty.
    selection: Option<(u64, u64)>,
    /// The anchor: the segment at the top of the view, and how far down in
    /// it the view's top is.
    seg: usize,
    off: f32,
    /// Milliseconds the last layout took.
    pub layout_ms: f64,
}

impl Doc {
    /// Cuts `source` into segments. Reads all of it once, in chunks, and
    /// keeps nothing of it.
    pub fn new(source: &mut dyn TextSource) -> Doc {
        Doc {
            size: source.len(),
            revision: source.revision(),
            segs: scan(source, TARGET),
            cache: Vec::new(),
            width: 0.0,
            scale: 1.0,
            view_h: 0.0,
            theme: Theme::light(),
            pictures: picture::Store::default(),
            selection: None,
            seg: 0,
            off: 0.0,
            layout_ms: 0.0,
        }
    }

    pub fn size(&self) -> u64 {
        self.size
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The colours of the page; a change lays it out again.
    pub fn set_theme(&mut self, theme: Theme) {
        if theme != self.theme {
            self.theme = theme;
            self.cache.clear();
        }
    }

    /// The folder of the text, where its pictures are looked for; with none
    /// no picture is shown.
    pub fn set_base(&mut self, base: Option<PathBuf>) {
        self.pictures.set_base(base);
        self.forget_layouts();
    }

    fn forget_layouts(&mut self) {
        self.cache.clear();
        for seg in &mut self.segs {
            seg.height = None;
        }
    }

    /// Takes the source's changes in: if its revision or its length is not
    /// what was cut, cuts it again and keeps the place (the segment that
    /// holds the byte the view was at, and the offset in it if that segment
    /// still starts there). The selection is dropped. Says whether anything
    /// changed.
    pub fn sync(&mut self, source: &mut dyn TextSource) -> bool {
        if source.revision() == self.revision && source.len() == self.size {
            return false;
        }
        let anchor = self.segs[self.seg].start;
        self.size = source.len();
        self.revision = source.revision();
        self.segs = scan(source, TARGET);
        self.cache.clear();
        self.selection = None;
        let seg = self.segment_of(anchor);
        if self.segs[seg].start != anchor {
            self.off = 0.0;
        }
        self.seg = seg;
        true
    }

    /// The segment that holds source byte `byte`.
    fn segment_of(&self, byte: u64) -> usize {
        self.segs.partition_point(|s| s.start <= byte).max(1) - 1
    }

    /// Where segment `i` starts in the source.
    pub(crate) fn segment_start(&self, i: usize) -> u64 {
        self.segs[i].start
    }

    /// Where the view is, to tell whether a move moved anything.
    pub fn anchor(&self) -> (usize, f32) {
        (self.seg, self.off)
    }

    /// The byte at the top of the view's segment: where to look in the text.
    pub fn top_byte(&self) -> u64 {
        self.segs[self.seg].start
    }

    pub fn segments(&self) -> usize {
        self.segs.len()
    }

    /// Items held by the laid-out segments.
    pub fn items_held(&self) -> usize {
        self.cache.iter().map(|(_, l)| l.items.len()).sum()
    }

    /// A new column width or scale makes every height unknown again.
    pub fn set_width(&mut self, width: f32, scale: f32) {
        if (width - self.width).abs() < 0.5 && scale == self.scale {
            return;
        }
        if self.width > 0.0 {
            self.off *= self.width / width;
        }
        self.width = width;
        self.scale = scale;
        self.forget_layouts();
    }

    /// The view's height, which pictures are shrunk to fit in. The heights
    /// known so far are kept: they are near enough until laid out again.
    pub fn set_view_height(&mut self, height: f32) {
        if height != self.view_h {
            self.view_h = height;
            self.cache.clear();
        }
    }

    // --- Heights -------------------------------------------------------------

    /// Pixels per byte, from the segments laid out so far.
    fn ratio(&self) -> f32 {
        let (mut h, mut b) = (0.0f32, 0u64);
        for seg in &self.segs {
            if let Some(height) = seg.height {
                h += height;
                b += seg.end - seg.start;
            }
        }
        if b > 0 {
            h / b as f32
        } else {
            FIRST_GUESS * self.scale
        }
    }

    fn estimate(&self, i: usize, ratio: f32) -> f32 {
        let seg = &self.segs[i];
        seg.height
            .unwrap_or((seg.end - seg.start) as f32 * ratio)
    }

    /// The height of the whole document (estimated) and the view's top in it.
    pub fn extent(&self) -> (f32, f32) {
        let ratio = self.ratio();
        let (mut total, mut above) = (0.0, 0.0);
        for i in 0..self.segs.len() {
            let h = self.estimate(i, ratio);
            if i < self.seg {
                above += h;
            }
            total += h;
        }
        (total, above + self.off)
    }

    // --- Layout --------------------------------------------------------------

    /// Lays segment `i` out if it is not, evicting the one farthest away.
    fn ensure(&mut self, measure: &mut dyn Measure, source: &mut dyn TextSource, i: usize) {
        if self.cache.iter().any(|(k, _)| *k == i) {
            return;
        }
        if self.cache.len() >= KEPT {
            let far = (0..self.cache.len())
                .max_by_key(|&c| self.cache[c].0.abs_diff(i))
                .unwrap_or(0);
            self.cache.swap_remove(far);
        }
        let (start, end) = (self.segs[i].start, self.segs[i].end);
        let bytes = source.read(start, (end - start) as usize);
        let text = String::from_utf8_lossy(&bytes);
        let began = std::time::Instant::now();
        let page = Page {
            theme: &self.theme,
            width: self.width,
            scale: self.scale,
            height: self.view_h,
        };
        let layout = layout::build(measure, &mut self.pictures, &text, page);
        self.layout_ms = began.elapsed().as_secs_f64() * 1000.0;
        self.segs[i].height = Some(layout.height.max(1.0));
        self.cache.push((i, layout));
    }

    fn height(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
        i: usize,
    ) -> f32 {
        self.ensure(measure, source, i);
        self.segs[i].height.unwrap_or(1.0)
    }

    pub fn layout_of(&self, i: usize) -> Option<&Layout> {
        self.cache.iter().find(|(k, _)| *k == i).map(|(_, l)| l)
    }

    // --- Moving --------------------------------------------------------------

    /// Brings the anchor into range: inside its segment, and not so far down
    /// that the end of the document leaves the view.
    pub fn settle(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
        view_h: f32,
    ) {
        let last = self.segs.len() - 1;
        if self.seg >= last {
            self.seg = last;
            let h = self.height(measure, source, last);
            self.off = self.off.min((h - view_h).max(0.0));
        }
        while self.off < 0.0 {
            if self.seg == 0 {
                self.off = 0.0;
                break;
            }
            self.seg -= 1;
            self.off += self.height(measure, source, self.seg);
        }
        loop {
            let h = self.height(measure, source, self.seg);
            if self.off < h || self.seg == last {
                break;
            }
            self.off -= h;
            self.seg += 1;
        }
        if self.seg == last {
            let h = self.height(measure, source, last);
            self.off = self.off.min((h - view_h).max(0.0));
        }
    }

    pub fn scroll_by(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
        dy: f32,
        view_h: f32,
    ) {
        self.off += dy;
        self.settle(measure, source, view_h);
    }

    pub fn home(&mut self) {
        (self.seg, self.off) = (0, 0.0);
    }

    pub fn end(&mut self, measure: &mut dyn Measure, source: &mut dyn TextSource, view_h: f32) {
        self.seg = self.segs.len() - 1;
        self.off = f32::MAX / 4.0;
        self.settle(measure, source, view_h);
    }

    /// Jumps to a fraction of the way the view can travel (the estimated
    /// height less the view's), the same measure the thumb is drawn with.
    pub fn seek(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
        fraction: f32,
        view_h: f32,
    ) {
        let ratio = self.ratio();
        let total: f32 = (0..self.segs.len()).map(|i| self.estimate(i, ratio)).sum();
        let mut target = fraction.clamp(0.0, 1.0) * (total - view_h).max(0.0);
        let last = self.segs.len() - 1;
        let mut i = 0;
        while i < last && target >= self.estimate(i, ratio) {
            target -= self.estimate(i, ratio);
            i += 1;
        }
        (self.seg, self.off) = (i, target);
        self.settle(measure, source, view_h);
    }

    /// Puts the view's top at the line that shows source byte `byte`. Used to
    /// follow an editor.
    pub fn seek_byte(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
        byte: u64,
        view_h: f32,
    ) {
        let i = self.segment_of(byte);
        // With no width yet nothing can be laid out: the segment's top.
        let mut off = 0.0;
        if self.width > 0.0 {
            self.ensure(measure, source, i);
            let relative = (byte.saturating_sub(self.segs[i].start)) as u32;
            let at = |layout: &Layout| {
                layout.items.iter().find_map(|item| match item {
                    Item::Text(run) => run
                        .map
                        .last()
                        .filter(|p| p.src + p.len > relative)
                        .map(|_| run.y),
                    _ => None,
                })
            };
            // At the start of a segment keep its top margin in view.
            if relative > 0 {
                off = self.layout_of(i).and_then(at).unwrap_or(0.0);
            }
        }
        (self.seg, self.off) = (i, off);
        self.settle(measure, source, view_h);
    }

    /// Goes to the heading (or footnote) `slug` names, as `#slug` in a link
    /// does. Reads the text until it is found. Says whether it was.
    pub fn seek_anchor(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
        slug: &str,
        view_h: f32,
    ) -> bool {
        for i in 0..self.segs.len() {
            let (start, end) = (self.segs[i].start, self.segs[i].end);
            let bytes = source.read(start, (end - start) as usize);
            if let Some(at) = find_anchor(&String::from_utf8_lossy(&bytes), slug) {
                self.seek_byte(measure, source, start + at as u64, view_h);
                return true;
            }
        }
        false
    }

    /// The laid-out segments the view of height `view_h` shows, each with the
    /// `y` of its top in the view.
    pub fn visible(
        &mut self,
        measure: &mut dyn Measure,
        source: &mut dyn TextSource,
        view_h: f32,
    ) -> Vec<(usize, f32)> {
        let mut out = Vec::new();
        let (mut i, mut y) = (self.seg, -self.off);
        while y < view_h && i < self.segs.len() {
            let h = self.height(measure, source, i);
            out.push((i, y));
            y += h;
            i += 1;
        }
        out
    }
}

/// The offset in `text` of the `#` heading whose anchor is `slug`, or of the
/// definition of the footnote `fn-name`.
fn find_anchor(text: &str, slug: &str) -> Option<usize> {
    let footnote = slug.strip_prefix("fn-").map(|name| format!("[^{name}]:"));
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if footnote.as_deref().is_some_and(|f| trimmed.starts_with(f)) {
            return Some(at);
        }
        let title = trimmed.trim_start_matches('#');
        if title.len() < trimmed.len() && title.starts_with(' ') && anchor_of(title) == slug {
            return Some(at);
        }
        at += line.len();
    }
    None
}

/// A heading's anchor as GitHub makes it: lowercase, spaces as hyphens,
/// punctuation gone.
fn anchor_of(title: &str) -> String {
    title
        .trim()
        .trim_end_matches('#')
        .trim_end()
        .chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            ' ' => Some('-'),
            '-' | '_' => Some(c),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

/// What the scan knows between two lines.
struct Scanner {
    target: u64,
    segs: Vec<Seg>,
    start: u64,
    at: u64,
    in_fence: bool,
    prev_blank: bool,
}

impl Scanner {
    /// One line (or the piece of a very long one), line break included.
    fn line(&mut self, line: &[u8]) {
        let content = line.trim_ascii_end();
        let blank = content.is_empty();
        let at_margin = content.first().is_some_and(|b| !b.is_ascii_whitespace());
        if !self.in_fence && self.prev_blank && at_margin && self.at - self.start >= self.target {
            self.segs.push(Seg {
                start: self.start,
                end: self.at,
                height: None,
            });
            self.start = self.at;
        }
        let indent = content.len() - content.trim_ascii_start().len();
        let rest = content.trim_ascii_start();
        if indent < 4 && (rest.starts_with(b"```") || rest.starts_with(b"~~~")) {
            self.in_fence = !self.in_fence;
        }
        self.prev_blank = blank;
        self.at += line.len() as u64;
    }
}

/// Cuts the text into segments; keeps offsets only.
fn scan(source: &mut dyn TextSource, target: u64) -> Vec<Seg> {
    let size = source.len();
    let mut scanner = Scanner {
        target,
        segs: Vec::new(),
        start: 0,
        at: 0,
        in_fence: false,
        prev_blank: false,
    };
    let (mut offset, mut carry) = (0u64, Vec::<u8>::new());
    while offset < size {
        let chunk = source.read(offset, CHUNK);
        if chunk.is_empty() {
            break;
        }
        offset += chunk.len() as u64;
        carry.extend_from_slice(&chunk);
        let mut from = 0;
        while let Some(nl) = carry[from..].iter().position(|&b| b == b'\n') {
            let end = from + nl + 1;
            scanner.line(&carry[from..end]);
            from = end;
        }
        carry.drain(..from);
        if carry.len() > MAX_LINE {
            scanner.line(&carry);
            carry.clear();
        }
    }
    if !carry.is_empty() {
        scanner.line(&carry);
    }
    scanner.segs.push(Seg {
        start: scanner.start,
        end: scanner.at.max(size),
        height: None,
    });
    scanner.segs
}
