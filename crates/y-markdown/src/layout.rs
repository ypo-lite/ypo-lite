//! Markdown events to positioned items.
//!
//! One pass over `pulldown-cmark`'s events builds a flat list of [`Item`]s
//! (a run of text, a filled rectangle, a picture) at document coordinates,
//! for a given width, styled after GitHub's Markdown. [`Block`]s cut the list
//! in top-level pieces so the painter finds the visible ones by a binary
//! search. Every run of text also keeps where it came from in the source
//! ([`Piece`]), and how it joins the run before it ([`Join`]): that is what
//! selecting and copying work from.
//!
//! This file walks the events; `inline` breaks styled words into lines,
//! `blocks` draws code, quotes, markers and boxes, `table` the tables, and
//! `html` reads the few HTML tags that are understood.
//!
//! Left out on purpose: syntax colours beyond `y_text`'s line lexer, SVG and
//! remote pictures (their alt text is shown in a frame), HTML beyond the
//! tags of `html`.

use std::ops::Range;

use pulldown_cmark::{Alignment, BlockQuoteKind, Event, Options, Parser, Tag, TagEnd};
use y_core::paint::{Font, Gdi, Rgba};

use crate::theme::Theme;

mod blocks;
pub(crate) mod html;
mod inline;
mod join;
mod table;
#[cfg(test)]
mod tests;

use inline::{HAlign, Style, Tok, Word};
use table::TableState;

/// Sizes in pixels at 100% scale, GitHub's.
const BODY: f32 = 16.0;
const HEADINGS: [f32; 6] = [32.0, 24.0, 20.0, 16.0, 14.0, 13.6];
/// The space under a paragraph, a list, a box.
pub(crate) use join::Cut;

const GAP: f32 = 16.0;
/// How far a list level and a quote level push the text right.
const LIST_INDENT: f32 = 32.0;
const QUOTE_INDENT: f32 = 20.0;

/// What the layout needs from a renderer: the width of a piece of text. The
/// items it produces are plain data, so any painter can draw them.
pub trait Measure {
    /// The width of `text` in `font` at `size`, in pixels.
    fn text_width(&mut self, text: &str, font: Font, size: f32) -> f32;

    /// Whether `word` is drawn by another renderer than the rest (the
    /// automatic mode sends emoji to DirectWrite). Such a word is kept in a
    /// run of its own, so that the two renderers' widths never mix in a run.
    fn wants_color(&mut self, _word: &str) -> bool {
        false
    }
}

impl Measure for Gdi {
    fn text_width(&mut self, text: &str, font: Font, size: f32) -> f32 {
        Gdi::text_width(self, text, font, size)
    }
}

/// The size of a picture, if it is one that can be shown.
pub trait Pictures {
    fn picture_size(&mut self, src: &str) -> Option<(u32, u32)>;
}

/// A part of a run's text and the source it came from. `src` is a byte
/// offset in the segment; `len` source bytes made the text from `at` up to
/// the next piece. When the two lengths agree the bytes map one to one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub at: u32,
    pub src: u32,
    pub len: u32,
}

/// What separates a run from the run before it in copied text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Join {
    #[default]
    Glue,
    Space,
    Cell,
    Line,
    Paragraph,
}

impl Join {
    pub fn text(self) -> &'static str {
        match self {
            Join::Glue => "",
            Join::Space => " ",
            Join::Cell => "\t",
            Join::Line => "\n",
            Join::Paragraph => "\n\n",
        }
    }
}

/// A run of text in one style on one line.
#[derive(Debug)]
pub struct TextRun {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
    pub font: Font,
    pub size: f32,
    pub color: Rgba,
    /// Empty for what the source does not say (a bullet, a list number).
    pub map: Vec<Piece>,
    pub join: Join,
    /// An index into [`Layout::links`].
    pub link: Option<usize>,
}

pub enum Item {
    Text(TextRun),
    Fill {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: Rgba,
    },
    Picture {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        src: String,
        link: Option<usize>,
    },
}

impl Item {
    pub fn bottom(&self) -> f32 {
        match self {
            Item::Text(run) => run.y + run.h,
            Item::Fill { y, h, .. } | Item::Picture { y, h, .. } => y + h,
        }
    }

    /// Moves it up by `dy`.
    fn lift(&mut self, dy: f32) {
        match self {
            Item::Text(run) => run.y -= dy,
            Item::Fill { y, .. } | Item::Picture { y, .. } => *y -= dy,
        }
    }

    /// Moves it right by `dx` (lines are centred once they are laid).
    fn shift(&mut self, dx: f32) {
        match self {
            Item::Text(run) => run.x += dx,
            Item::Fill { x, .. } | Item::Picture { x, .. } => *x += dx,
        }
    }
}

/// A top-level piece of the document: its extent and its items.
pub struct Block {
    pub top: f32,
    pub bottom: f32,
    pub first: usize,
    pub end: usize,
}

/// A marked element of the source: `open..close` is all of it, `inner` what
/// shows. Copying a selection as Markdown takes the marks in from these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub outer: Range<u32>,
    pub inner: Range<u32>,
}

pub struct Layout {
    pub items: Vec<Item>,
    pub blocks: Vec<Block>,
    pub height: f32,
    pub links: Vec<String>,
    pub spans: Vec<Span>,
}

/// What a layout is made for.
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub theme: &'a Theme,
    /// The width of the text column, in pixels.
    pub width: f32,
    pub scale: f32,
    /// The height of the view, which a picture is to fit in; 0 when there is
    /// none.
    pub height: f32,
}

/// The lay out of `text` for `page`.
pub fn build(
    measure: &mut dyn Measure,
    pictures: &mut dyn Pictures,
    text: &str,
    page: Page,
) -> Layout {
    let mut builder = Builder::new(measure, pictures, text, page);
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_GFM;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        builder.event(event, range);
    }
    builder.finish()
}

/// A quote being read: where its bar starts, and the alert it is, if any.
struct Quote {
    top: f32,
    color: Option<Rgba>,
}

/// An open element whose marks a copy may need.
struct Open {
    outer: Range<u32>,
    inner: Option<Range<u32>>,
}

/// The text of the code block being read.
struct Code {
    language: String,
    /// Each piece of its text, with where it starts in the source.
    parts: Vec<(String, u32)>,
}

struct Builder<'a> {
    measure: &'a mut dyn Measure,
    pictures: &'a mut dyn Pictures,
    source: &'a str,
    theme: &'a Theme,
    s: f32,
    width: f32,
    /// The highest a picture is shown.
    tallest: f32,
    items: Vec<Item>,
    blocks: Vec<Block>,
    links: Vec<String>,
    spans: Vec<Span>,
    open: Vec<Open>,
    y: f32,
    mark_y: f32,
    mark_first: usize,
    toks: Vec<Tok>,
    style: Style,
    link: Option<usize>,
    quotes: Vec<Quote>,
    /// Open lists: the next number of an ordered one.
    lists: Vec<Option<u64>>,
    /// The level of the heading being read, 0 outside one.
    heading: usize,
    /// The marker the next line of text carries (a list item's).
    marker: Option<blocks::Marker>,
    code: Option<Code>,
    cell: Option<Vec<Tok>>,
    table: Option<TableState>,
    /// The picture being read: its index in the tokens, to take its alt text.
    picture: Option<inline::Picture>,
    /// The HTML block being read, with where it starts.
    html: Option<(String, u32)>,
    /// How HTML's `align` asks the text to sit, innermost last.
    aligns: Vec<HAlign>,
    /// What separates the next run from the one before.
    join: Join,
}

impl<'a> Builder<'a> {
    fn new(
        measure: &'a mut dyn Measure,
        pictures: &'a mut dyn Pictures,
        source: &'a str,
        page: Page<'a>,
    ) -> Self {
        Self {
            measure,
            pictures,
            source,
            theme: page.theme,
            s: page.scale,
            width: page.width,
            tallest: inline::tallest(page.height, page.scale),
            items: Vec::new(),
            blocks: Vec::new(),
            links: Vec::new(),
            spans: Vec::new(),
            open: Vec::new(),
            y: 0.0,
            mark_y: 0.0,
            mark_first: 0,
            toks: Vec::new(),
            style: Style::default(),
            link: None,
            quotes: Vec::new(),
            lists: Vec::new(),
            heading: 0,
            marker: None,
            code: None,
            cell: None,
            table: None,
            picture: None,
            html: None,
            aligns: Vec::new(),
            join: Join::Paragraph,
        }
    }

    fn finish(mut self) -> Layout {
        self.flush(0.0);
        self.mark();
        Layout {
            height: self.y,
            items: self.items,
            blocks: self.blocks,
            links: self.links,
            spans: self.spans,
        }
    }

    fn event(&mut self, event: Event, range: Range<usize>) {
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.text(&text, range),
            Event::Code(text) => self.inline_code(&text, range),
            Event::Html(text) => match &mut self.html {
                Some((html, _)) => html.push_str(&text),
                None => self.html_fragment(&text, range.start as u32),
            },
            Event::InlineHtml(text) => self.html_fragment(&text, range.start as u32),
            Event::FootnoteReference(name) => self.footnote_reference(&name, range),
            Event::SoftBreak => self.tok(Tok::Space),
            Event::HardBreak => self.tok(Tok::Break),
            Event::TaskListMarker(done) => self.marker = Some(blocks::Marker::Task(done)),
            Event::Rule => self.rule(),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag, range: Range<usize>) {
        match tag {
            Tag::Paragraph => self.flush(0.0),
            Tag::Heading { level, .. } => self.start_heading(level as usize),
            Tag::BlockQuote(kind) => self.start_quote(kind),
            Tag::CodeBlock(kind) => self.start_code(kind, range),
            Tag::List(first) => {
                self.flush(0.0);
                self.lists.push(first);
                self.join = self.join.max(Join::Line);
            }
            Tag::Item => self.start_item(),
            Tag::Emphasis => self.start_span(range, |style| style.italic += 1),
            Tag::Strong => self.start_span(range, |style| style.bold += 1),
            Tag::Strikethrough => self.start_span(range, |style| style.strike += 1),
            Tag::Link { dest_url, .. } => {
                self.open_span(range);
                self.link = Some(self.add_link(&dest_url));
            }
            Tag::Image { dest_url, .. } => {
                self.open_span(range);
                self.picture = Some(inline::Picture::new(&dest_url));
            }
            Tag::Table(columns) => {
                self.flush(0.0);
                self.table = Some(TableState::new(
                    columns.iter().map(|&a| align_of(a)).collect(),
                ));
            }
            Tag::TableCell => self.cell = Some(Vec::new()),
            Tag::HtmlBlock => {
                self.flush(0.0);
                self.html = Some((String::new(), range.start as u32));
            }
            Tag::FootnoteDefinition(name) => self.start_footnote(&name),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        let gap = GAP * self.s;
        match tag {
            TagEnd::Paragraph => {
                let tight = if self.lists.is_empty() {
                    gap
                } else {
                    0.25 * gap
                };
                self.flush(tight);
                self.mark_if_top();
            }
            TagEnd::Heading(level) => self.end_heading(level as usize),
            TagEnd::BlockQuote(_) => self.end_quote(),
            TagEnd::CodeBlock => {
                self.code_block();
                self.close_span();
                self.mark_if_top();
            }
            TagEnd::List(_) => self.end_list(),
            TagEnd::Item => {
                self.flush(0.25 * gap);
                self.marker = None;
                self.join = Join::Line;
            }
            TagEnd::Emphasis => {
                self.end_span(|style| style.italic = style.italic.saturating_sub(1))
            }
            TagEnd::Strong => self.end_span(|style| style.bold = style.bold.saturating_sub(1)),
            TagEnd::Strikethrough => {
                self.end_span(|style| style.strike = style.strike.saturating_sub(1));
            }
            TagEnd::Link => {
                self.link = None;
                self.close_span();
            }
            TagEnd::Image => {
                if let Some(picture) = self.picture.take() {
                    self.push_picture(picture);
                }
                self.close_span();
            }
            TagEnd::TableCell => {
                if let (Some(cell), Some(table)) = (self.cell.take(), self.table.as_mut()) {
                    table.push_cell(cell);
                }
            }
            TagEnd::TableHead => {
                if let Some(table) = self.table.as_mut() {
                    table.end_head();
                }
            }
            TagEnd::TableRow => {
                if let Some(table) = self.table.as_mut() {
                    table.end_row();
                }
            }
            TagEnd::Table => {
                self.table_block();
                self.mark_if_top();
            }
            TagEnd::HtmlBlock => self.end_html_block(),
            TagEnd::FootnoteDefinition => {
                self.flush(0.0);
                self.lists.pop();
                self.mark_if_top();
            }
            _ => {}
        }
    }

    /// Text of the source: of a code block, of a picture's alt, or words.
    fn text(&mut self, text: &str, range: Range<usize>) {
        if self.code.is_some() {
            // Without the last line's break: a selection ends before it.
            let shown = text.trim_end_matches(['\n', '\r']).len();
            self.touch(range.start as u32..(range.start + shown) as u32);
            if let Some(code) = &mut self.code {
                code.parts.push((text.to_string(), range.start as u32));
            }
        } else if let Some(picture) = &mut self.picture {
            picture.alt.push_str(text);
        } else {
            self.words(text, range);
        }
    }

    fn inline_code(&mut self, text: &str, range: Range<usize>) {
        // The range covers the backticks: the text is inside them.
        let inside = self.source[range.clone()].find(text);
        let inner = match inside {
            Some(at) => range.start + at..range.start + at + text.len(),
            None => range.clone(),
        };
        self.open_span(range);
        let style = Style {
            code: self.style.code + 1,
            ..self.style
        };
        self.touch(inner.start as u32..inner.end as u32);
        self.tok(Tok::Word(Word {
            text: text.to_string(),
            src: inner.start as u32,
            len: inner.len() as u32,
            style,
            link: self.link,
        }));
        self.close_span();
    }

    fn footnote_reference(&mut self, name: &str, range: Range<usize>) {
        let style = Style {
            script: inline::Script::Sup,
            ..self.style
        };
        let link = self.add_link(&format!("#fn-{name}"));
        self.tok(Tok::Word(Word {
            text: format!("[{name}]"),
            src: range.start as u32,
            len: range.len() as u32,
            style,
            link: Some(link),
        }));
    }

    // --- Elements whose marks a copy needs -----------------------------------

    fn open_span(&mut self, range: Range<usize>) {
        self.open.push(Open {
            outer: range.start as u32..range.end as u32,
            inner: None,
        });
    }

    /// What shows of every open element now reaches `range`.
    fn touch(&mut self, range: Range<u32>) {
        for open in &mut self.open {
            match &mut open.inner {
                Some(inner) => {
                    inner.start = inner.start.min(range.start);
                    inner.end = inner.end.max(range.end);
                }
                None => open.inner = Some(range.clone()),
            }
        }
    }

    fn close_span(&mut self) {
        if let Some(Open {
            outer,
            inner: Some(inner),
        }) = self.open.pop()
        {
            self.spans.push(Span { outer, inner });
        }
    }

    fn start_span(&mut self, range: Range<usize>, style: impl FnOnce(&mut Style)) {
        self.open_span(range);
        style(&mut self.style);
    }

    fn end_span(&mut self, style: impl FnOnce(&mut Style)) {
        style(&mut self.style);
        self.close_span();
    }

    fn add_link(&mut self, url: &str) -> usize {
        self.links.push(url.to_string());
        self.links.len() - 1
    }

    // --- Where the text sits -------------------------------------------------

    fn indent(&self) -> f32 {
        (self.quotes.len() as f32 * QUOTE_INDENT + self.lists.len() as f32 * LIST_INDENT) * self.s
    }

    fn depth_is_top(&self) -> bool {
        self.quotes.is_empty() && self.lists.is_empty() && self.table.is_none()
    }

    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Rgba) {
        self.items.push(Item::Fill {
            x,
            y,
            w,
            h,
            radius,
            color,
        });
    }

    /// A line across the column from the indent, `h` high, at the current `y`.
    fn hline(&mut self, h: f32, color: Rgba) {
        let x = self.indent();
        self.fill(x, self.y, self.width - x, h, 0.0, color);
    }

    /// Closes the block that ended, when it is a top-level one.
    fn mark_if_top(&mut self) {
        if self.depth_is_top() {
            self.mark();
        }
    }

    fn mark(&mut self) {
        if self.items.len() == self.mark_first {
            return;
        }
        let bottom = self.items[self.mark_first..]
            .iter()
            .map(Item::bottom)
            .fold(self.y, f32::max);
        let top = self.items[self.mark_first..]
            .iter()
            .map(|item| match item {
                Item::Text(run) => run.y,
                Item::Fill { y, .. } | Item::Picture { y, .. } => *y,
            })
            .fold(self.mark_y, f32::min);
        self.blocks.push(Block {
            top,
            bottom,
            first: self.mark_first,
            end: self.items.len(),
        });
        self.mark_y = self.y;
        self.mark_first = self.items.len();
    }
}

fn align_of(alignment: Alignment) -> HAlign {
    match alignment {
        Alignment::None | Alignment::Left => HAlign::Left,
        Alignment::Center => HAlign::Center,
        Alignment::Right => HAlign::Right,
    }
}

/// The index of an alert in [`Theme::alert`], and its title and glyph.
fn alert(kind: BlockQuoteKind) -> (usize, &'static str, &'static str) {
    match kind {
        BlockQuoteKind::Note => (0, "Note", "\u{E946}"),
        BlockQuoteKind::Tip => (1, "Tip", "\u{EA80}"),
        BlockQuoteKind::Important => (2, "Important", "\u{E8BD}"),
        BlockQuoteKind::Warning => (3, "Warning", "\u{E7BA}"),
        BlockQuoteKind::Caution => (4, "Caution", "\u{EA39}"),
    }
}
