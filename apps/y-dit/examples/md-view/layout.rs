//! S4 spike: Markdown events to positioned runs of text.
//!
//! One pass over `pulldown-cmark`'s events builds a flat list of [`Item`]s
//! (a run of text, a filled rectangle) at document coordinates, for a given
//! width. [`Block`]s cut the list in top-level pieces so the painter finds
//! the visible ones by a binary search. Text is measured and drawn with GDI
//! (`y_core::paint::Gdi`), as the rest of the suite does.
//!
//! Left out on purpose: syntax colours in code blocks (y-dit's lexer would
//! do), table column alignment, images (the alt text is shown), links
//! (drawn, not clickable), HTML (shown as plain text).

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use y_core::paint::{Font, Gdi, Rgba};

pub const BG: Rgba = Rgba::rgb(0xFF_FFFF);
pub const TEXT: Rgba = Rgba::rgb(0x24_292F);
const MUTED: Rgba = Rgba::rgb(0x57_606A);
const LINK: Rgba = Rgba::rgb(0x09_69DA);
const CODE_FG: Rgba = Rgba::rgb(0x0A_3069);
const CODE_BG: Rgba = Rgba::rgb(0xEF_F1F3);
const BLOCK_BG: Rgba = Rgba::rgb(0xF6_F8FA);
const LINE: Rgba = Rgba::rgb(0xD0_D7DE);

/// Sizes in pixels at 100% scale.
const BODY: f32 = 15.0;
const HEADINGS: [f32; 6] = [30.0, 24.0, 20.0, 17.0, 15.0, 14.0];

pub enum Item {
    Text {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: String,
        font: Font,
        size: f32,
        color: Rgba,
    },
    Fill {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: Rgba,
    },
}

impl Item {
    pub fn bottom(&self) -> f32 {
        match self {
            Item::Text { y, h, .. } | Item::Fill { y, h, .. } => y + h,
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

pub struct Layout {
    pub items: Vec<Item>,
    pub blocks: Vec<Block>,
    pub height: f32,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Style {
    bold: bool,
    italic: bool,
    code: bool,
    strike: bool,
    link: bool,
}

/// A stretch of one style on one line, before it becomes an [`Item`].
struct Run {
    x: f32,
    w: f32,
    text: String,
    style: Style,
}

enum Tok {
    Word(String, Style),
    Space,
    Break,
}

#[derive(Default)]
struct TableState {
    rows: Vec<Vec<Vec<Tok>>>,
    row: Vec<Vec<Tok>>,
    head_rows: usize,
}

fn font_of(style: Style, bold: bool, size: f32) -> (Font, f32) {
    if style.code {
        return (Font::Mono, size * 0.92);
    }
    let font = match (style.bold || bold, style.italic) {
        (true, true) => Font::UiBoldItalic,
        (true, false) => Font::UiBold,
        (false, true) => Font::UiItalic,
        (false, false) => Font::Ui,
    };
    (font, size)
}

/// The layout of `text` for a column `width` pixels wide at `scale`.
pub fn build(gdi: &mut Gdi, text: &str, width: f32, scale: f32) -> Layout {
    let mut b = Builder {
        gdi,
        s: scale,
        width,
        items: Vec::new(),
        blocks: Vec::new(),
        y: 0.0,
        mark_y: 0.0,
        mark_first: 0,
        toks: Vec::new(),
        style: Style::default(),
        quotes: Vec::new(),
        lists: Vec::new(),
        heading: 0,
        bullet: None,
        code: None,
        cell: None,
        table: None,
    };
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES;
    for event in Parser::new_ext(text, options) {
        b.event(event);
    }
    b.flush(0.0);
    b.mark();
    Layout {
        height: b.y,
        items: b.items,
        blocks: b.blocks,
    }
}

struct Builder<'a> {
    gdi: &'a mut Gdi,
    s: f32,
    width: f32,
    items: Vec<Item>,
    blocks: Vec<Block>,
    y: f32,
    mark_y: f32,
    mark_first: usize,
    toks: Vec<Tok>,
    style: Style,
    /// The `y` where each open quote began.
    quotes: Vec<f32>,
    /// Open lists: the next number of an ordered one.
    lists: Vec<Option<u64>>,
    /// The level of the heading being read, 0 outside one.
    heading: usize,
    /// The marker the next line of text carries (a list item's).
    bullet: Option<String>,
    /// The text of the code block being read.
    code: Option<String>,
    cell: Option<Vec<Tok>>,
    table: Option<TableState>,
}

impl Builder<'_> {
    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => match &mut self.code {
                Some(code) => code.push_str(&text),
                None => self.words(&text),
            },
            Event::Code(text) => {
                let style = Style {
                    code: true,
                    ..self.style
                };
                self.tok(Tok::Word(text.into_string(), style));
            }
            Event::Html(text) | Event::InlineHtml(text) => self.words(&text),
            Event::FootnoteReference(name) => {
                self.tok(Tok::Word(format!("[{name}]"), self.style));
            }
            Event::SoftBreak => self.tok(Tok::Space),
            Event::HardBreak => self.tok(Tok::Break),
            Event::TaskListMarker(done) => {
                let mark = if done { "[x]" } else { "[ ]" };
                self.tok(Tok::Word(mark.to_string(), Style::default()));
                self.tok(Tok::Space);
            }
            Event::Rule => {
                self.flush(0.0);
                let (x0, s) = (self.indent(), self.s);
                self.y += 6.0 * s;
                self.fill(x0, self.y, self.width - x0, s, 0.0, LINE);
                self.y += 14.0 * s;
                self.mark_if_top();
            }
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag) {
        let s = self.s;
        match tag {
            Tag::Paragraph => self.flush(3.0 * s),
            Tag::Heading { level, .. } => {
                self.flush(3.0 * s);
                self.y += 8.0 * s;
                self.heading = level as usize;
            }
            Tag::BlockQuote(_) => {
                self.flush(3.0 * s);
                self.quotes.push(self.y);
            }
            Tag::CodeBlock(_) => {
                self.flush(3.0 * s);
                self.code = Some(String::new());
            }
            Tag::List(first) => {
                self.flush(3.0 * s);
                self.lists.push(first);
            }
            Tag::Item => {
                self.flush(3.0 * s);
                let marker = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        let marker = format!("{n}.");
                        *n += 1;
                        marker
                    }
                    _ => "\u{2022}".to_string(),
                };
                self.bullet = Some(marker);
            }
            Tag::Emphasis | Tag::Image { .. } => self.style.italic = true,
            Tag::Strong => self.style.bold = true,
            Tag::Strikethrough => self.style.strike = true,
            Tag::Link { .. } => self.style.link = true,
            Tag::Table(_) => {
                self.flush(3.0 * s);
                self.table = Some(TableState::default());
            }
            Tag::TableCell => self.cell = Some(Vec::new()),
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        let s = self.s;
        match tag {
            TagEnd::Paragraph => {
                let gap = if self.lists.is_empty() { 10.0 } else { 4.0 };
                self.flush(gap * s);
                self.mark_if_top();
            }
            TagEnd::Heading(level) => {
                self.flush(4.0 * s);
                if (level as usize) <= 2 {
                    let x0 = self.indent();
                    self.fill(x0, self.y, self.width - x0, s, 0.0, LINE);
                    self.y += 4.0 * s;
                }
                self.heading = 0;
                self.y += 6.0 * s;
                self.mark_if_top();
            }
            TagEnd::BlockQuote(_) => {
                self.flush(3.0 * s);
                let top = self.quotes.pop().unwrap_or(self.y);
                let x = self.indent();
                self.fill(x - 16.0 * s, top, 3.0 * s, self.y - top, 0.0, LINE);
                self.y += 4.0 * s;
                self.mark_if_top();
            }
            TagEnd::CodeBlock => {
                self.code_block();
                self.mark_if_top();
            }
            TagEnd::List(_) => {
                self.flush(3.0 * s);
                self.lists.pop();
                self.y += 4.0 * s;
                self.mark_if_top();
            }
            TagEnd::Item => {
                self.flush(3.0 * s);
                self.bullet = None;
            }
            TagEnd::Emphasis | TagEnd::Image => self.style.italic = false,
            TagEnd::Strong => self.style.bold = false,
            TagEnd::Strikethrough => self.style.strike = false,
            TagEnd::Link => self.style.link = false,
            TagEnd::TableCell => {
                if let (Some(cell), Some(table)) = (self.cell.take(), self.table.as_mut()) {
                    table.row.push(cell);
                }
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                if let Some(table) = self.table.as_mut() {
                    let row = std::mem::take(&mut table.row);
                    table.rows.push(row);
                    if tag == TagEnd::TableHead {
                        table.head_rows = 1;
                    }
                }
            }
            TagEnd::Table => {
                self.table_block();
                self.mark_if_top();
            }
            _ => {}
        }
    }

    // --- Pieces --------------------------------------------------------------

    fn tok(&mut self, tok: Tok) {
        match &mut self.cell {
            Some(cell) => cell.push(tok),
            None => self.toks.push(tok),
        }
    }

    /// The words and spaces of `text`, in the current style.
    fn words(&mut self, text: &str) {
        if text.starts_with(char::is_whitespace) {
            self.tok(Tok::Space);
        }
        let mut first = true;
        for word in text.split_whitespace() {
            if !first {
                self.tok(Tok::Space);
            }
            first = false;
            self.tok(Tok::Word(word.to_string(), self.style));
        }
        if text.ends_with(char::is_whitespace) && !text.trim().is_empty() {
            self.tok(Tok::Space);
        }
    }

    fn indent(&self) -> f32 {
        (self.quotes.len() as f32 * 18.0 + self.lists.len() as f32 * 26.0) * self.s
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
        self.blocks.push(Block {
            top: self.mark_y,
            bottom: self.y.max(self.items.last().map_or(0.0, Item::bottom)),
            first: self.mark_first,
            end: self.items.len(),
        });
        self.mark_y = self.y;
        self.mark_first = self.items.len();
    }

    // --- Text ----------------------------------------------------------------

    /// Lays out the words collected so far as a paragraph at the current
    /// indent (a heading when inside one), then moves down by `gap`.
    fn flush(&mut self, gap: f32) {
        let toks = std::mem::take(&mut self.toks);
        if !toks.iter().any(|t| matches!(t, Tok::Word(..))) {
            return;
        }
        let (size, bold) = match self.heading {
            0 => (BODY * self.s, false),
            level => (HEADINGS[level - 1] * self.s, true),
        };
        let color = if !self.quotes.is_empty() { MUTED } else { TEXT };
        let x0 = self.indent();
        if let Some(marker) = self.bullet.take() {
            let w = self.gdi.text_width(&marker, Font::Ui, size);
            self.items.push(Item::Text {
                x: x0 - 6.0 * self.s - w,
                y: self.y,
                w: w + 2.0,
                h: (size * 1.45).round(),
                text: marker,
                font: Font::Ui,
                size,
                color: MUTED,
            });
        }
        let h = self.lay(&toks, x0, self.width - x0, self.y, size, color, bold, true);
        self.y += h + gap;
    }

    /// Wraps `toks` into lines `avail` wide from (`x0`, `y0`); returns the
    /// height. With `emit` false only the height is found.
    #[allow(clippy::too_many_arguments)]
    fn lay(
        &mut self,
        toks: &[Tok],
        x0: f32,
        avail: f32,
        y0: f32,
        size: f32,
        color: Rgba,
        bold: bool,
        emit: bool,
    ) -> f32 {
        let line_h = (size * 1.45).round();
        let space_w = self.gdi.text_width(" ", Font::Ui, size);
        let (mut x, mut y) = (0.0f32, y0);
        let (mut line_has, mut space) = (false, false);
        let mut run: Option<Run> = None;

        for tok in toks {
            match tok {
                Tok::Space => space = true,
                Tok::Break => {
                    self.emit_run(run.take(), x0, y, line_h, size, color, bold, emit);
                    y += line_h;
                    (x, line_has, space) = (0.0, false, false);
                }
                Tok::Word(word, style) => {
                    let (font, fsize) = font_of(*style, bold, size);
                    let w = self.gdi.text_width(word, font, fsize);
                    let mut gap = if space && line_has { space_w } else { 0.0 };
                    if line_has && x + gap + w > avail {
                        self.emit_run(run.take(), x0, y, line_h, size, color, bold, emit);
                        y += line_h;
                        (x, line_has, gap) = (0.0, false, 0.0);
                    }
                    match &mut run {
                        Some(r) if r.style == *style && line_has => {
                            if gap > 0.0 {
                                r.text.push(' ');
                            }
                            r.text.push_str(word);
                            r.w += gap + w;
                        }
                        _ => {
                            self.emit_run(run.take(), x0, y, line_h, size, color, bold, emit);
                            run = Some(Run {
                                x: x + gap,
                                w,
                                text: word.clone(),
                                style: *style,
                            });
                        }
                    }
                    x += gap + w;
                    (line_has, space) = (true, false);
                }
            }
        }
        self.emit_run(run.take(), x0, y, line_h, size, color, bold, emit);
        if line_has {
            y += line_h;
        }
        y - y0
    }

    /// Puts a finished run on the page (and its code background, strike and
    /// underline).
    #[allow(clippy::too_many_arguments)]
    fn emit_run(
        &mut self,
        run: Option<Run>,
        x0: f32,
        y: f32,
        line_h: f32,
        size: f32,
        color: Rgba,
        bold: bool,
        emit: bool,
    ) {
        let (true, Some(run)) = (emit, run) else {
            return;
        };
        let (font, fsize) = font_of(run.style, bold, size);
        let x = x0 + run.x;
        let color = if run.style.link {
            LINK
        } else if run.style.code {
            CODE_FG
        } else {
            color
        };
        let s = self.s;
        if run.style.code {
            self.fill(x - 2.0 * s, y + 1.0, run.w + 4.0 * s, line_h - 2.0, 3.0 * s, CODE_BG);
        }
        let middle = y + line_h / 2.0;
        if run.style.strike {
            self.fill(x, middle + size * 0.05, run.w, s, 0.0, color);
        }
        if run.style.link {
            self.fill(x, middle + size * 0.45, run.w, s, 0.0, color);
        }
        self.items.push(Item::Text {
            x,
            y,
            w: run.w + 2.0,
            h: line_h,
            text: run.text,
            font,
            size: fsize,
            color,
        });
    }

    /// The code block that just ended: a tinted box, one mono line a row
    /// (not wrapped: a long line is cut by the window).
    fn code_block(&mut self) {
        let Some(code) = self.code.take() else {
            return;
        };
        let s = self.s;
        let size = BODY * s * 0.92;
        let line_h = (size * 1.4).round();
        let lines: Vec<&str> = code.lines().collect();
        let (x0, pad) = (self.indent(), 8.0 * s);
        let w = self.width - x0;
        let h = lines.len() as f32 * line_h + 2.0 * pad;
        self.fill(x0, self.y, w, h, 6.0 * s, BLOCK_BG);
        for (i, line) in lines.iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            self.items.push(Item::Text {
                x: x0 + pad,
                y: self.y + pad + i as f32 * line_h,
                w: w - 2.0 * pad,
                h: line_h,
                text: line.replace('\t', "    "),
                font: Font::Mono,
                size,
                color: TEXT,
            });
        }
        self.y += h + 10.0 * s;
    }

    /// The natural width of a cell on one line, and its narrowest (its
    /// longest word).
    fn measure(&mut self, toks: &[Tok], size: f32, bold: bool) -> (f32, f32) {
        let space_w = self.gdi.text_width(" ", Font::Ui, size);
        let (mut natural, mut narrow) = (0.0f32, 0.0f32);
        let mut space = false;
        for tok in toks {
            match tok {
                Tok::Space => space = true,
                Tok::Break => {}
                Tok::Word(word, style) => {
                    let (font, fsize) = font_of(*style, bold, size);
                    let w = self.gdi.text_width(word, font, fsize);
                    if space && natural > 0.0 {
                        natural += space_w;
                    }
                    natural += w;
                    narrow = narrow.max(w);
                    space = false;
                }
            }
        }
        (natural, narrow)
    }

    /// The table that just ended. Each column is as wide as its widest cell
    /// when that fits; else the columns shrink toward their longest word, in
    /// proportion to what they can give up (leaf's approach, in pixels).
    fn table_block(&mut self) {
        let Some(table) = self.table.take() else {
            return;
        };
        let s = self.s;
        let size = BODY * s;
        let (pad_x, pad_y) = (8.0 * s, 5.0 * s);
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let mut natural = vec![0.0f32; columns];
        let mut narrow = vec![0.0f32; columns];
        for (r, row) in table.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let (n, m) = self.measure(cell, size, r < table.head_rows);
                natural[c] = natural[c].max(n + 2.0 * pad_x);
                narrow[c] = narrow[c].max(m + 2.0 * pad_x);
            }
        }
        let x0 = self.indent();
        let avail = self.width - x0;
        let total: f32 = natural.iter().sum();
        let mut widths = natural.clone();
        if total > avail {
            let give: f32 = natural.iter().zip(&narrow).map(|(n, m)| n - m).sum();
            let factor = if give > 0.0 {
                ((total - avail) / give).min(1.0)
            } else {
                0.0
            };
            for ((w, n), m) in widths.iter_mut().zip(&natural).zip(&narrow) {
                *w = n - factor * (n - m);
            }
        }
        let table_w: f32 = widths.iter().sum();
        let top = self.y;
        let empty: Vec<Tok> = Vec::new();
        for (r, row) in table.rows.iter().enumerate() {
            let bold = r < table.head_rows;
            let cell_at = |c: usize| row.get(c).unwrap_or(&empty);
            let mut row_h = 0.0f32;
            for (c, width) in widths.iter().enumerate() {
                let w = width - 2.0 * pad_x;
                let h = self.lay(cell_at(c), 0.0, w, 0.0, size, TEXT, bold, false);
                row_h = row_h.max(h);
            }
            row_h += 2.0 * pad_y;
            if bold {
                self.fill(x0, self.y, table_w, row_h, 0.0, BLOCK_BG);
            }
            let mut x = x0;
            for (c, width) in widths.iter().enumerate() {
                let w = width - 2.0 * pad_x;
                self.lay(cell_at(c), x + pad_x, w, self.y + pad_y, size, TEXT, bold, true);
                x += width;
            }
            self.y += row_h;
            self.fill(x0, self.y, table_w, s, 0.0, LINE);
            self.y += s;
        }
        // The frame: top rule and the column rules.
        let height = self.y - top;
        self.fill(x0, top, table_w, s, 0.0, LINE);
        let mut x = x0;
        self.fill(x, top, s, height, 0.0, LINE);
        for width in &widths {
            x += width;
            self.fill(x, top, s, height, 0.0, LINE);
        }
        self.y += 12.0 * s;
    }
}
