//! The blocks that draw something of their own: headings, quotes and alerts,
//! lists and their markers, code, rules, footnotes.

use std::ops::Range;

use pulldown_cmark::{BlockQuoteKind, CodeBlockKind};
use y_core::paint::{Font, Rgba};
use y_text::lexer::{self, Span, State, lex_line};

use super::{BODY, Builder, Code, GAP, Item, Join, Piece, Quote, TextRun, alert};

/// The text of code blocks, and its line height as a factor.
const CODE_SIZE: f32 = 0.85;
const CODE_LINE: f32 = 1.45;
pub(super) const CODE_PADDING: f32 = 16.0;
const TAB: &str = "    ";

/// What a list item carries in front of its first line.
pub(super) enum Marker {
    /// Unordered, at this depth (1 is the outermost).
    Bullet(usize),
    Number(String),
    Task(bool),
}

/// A stretch of a code line in one colour: bytes of the line.
type Coloured = (Range<usize>, Rgba);

impl Builder<'_> {
    pub(super) fn start_heading(&mut self, level: usize) {
        self.flush(0.0);
        // Space above, but not at the very top of a segment.
        if self.y > 0.0 {
            self.y += 8.0 * self.s;
        }
        self.heading = level;
        self.join = Join::Paragraph;
    }

    pub(super) fn end_heading(&mut self, level: usize) {
        self.flush(0.0);
        if level <= 2 {
            self.y += 7.0 * self.s;
            self.hline(self.s.max(1.0), self.theme.rule);
        }
        self.heading = 0;
        self.y += GAP * self.s;
        self.join = Join::Paragraph;
        self.mark_if_top();
    }

    pub(super) fn start_quote(&mut self, kind: Option<BlockQuoteKind>) {
        self.flush(0.0);
        let color = kind.map(|k| self.theme.alert[alert(k).0]);
        self.quotes.push(Quote { top: self.y, color });
        self.join = self.join.max(Join::Line);
        let Some(kind) = kind else {
            return;
        };
        // The alert's title, its glyph in front.
        let (index, title, glyph) = alert(kind);
        let color = self.theme.alert[index];
        let (x, size) = (self.indent(), BODY * self.s);
        let height = (size * 1.5).round();
        let parts = [
            (x, glyph, Font::Icon, 18.0),
            (x + 24.0 * self.s, title, Font::UiBold, 200.0),
        ];
        for (x, text, font, w) in parts {
            self.items.push(Item::Text(TextRun {
                x,
                y: self.y,
                w: w * self.s,
                h: height,
                text: text.to_string(),
                font,
                size,
                color,
                map: Vec::new(),
                join: Join::Glue,
                link: None,
            }));
        }
        self.y += height + 6.0 * self.s;
    }

    pub(super) fn end_quote(&mut self) {
        self.flush(0.0);
        let x = self.indent();
        let Some(quote) = self.quotes.pop() else {
            return;
        };
        // The last paragraph's gap is not part of the bar.
        let bottom = (self.y - GAP * self.s).max(quote.top);
        let color = quote.color.unwrap_or(self.theme.border);
        self.fill(
            x - 20.0 * self.s,
            quote.top,
            4.0 * self.s,
            bottom - quote.top,
            0.0,
            color,
        );
        self.join = Join::Paragraph;
        self.mark_if_top();
    }

    pub(super) fn start_item(&mut self) {
        self.flush(0.0);
        let depth = self.lists.len();
        self.marker = Some(match self.lists.last_mut() {
            Some(Some(n)) => {
                let marker = format!("{n}.");
                *n += 1;
                Marker::Number(marker)
            }
            _ => Marker::Bullet(depth),
        });
    }

    pub(super) fn end_list(&mut self) {
        self.flush(0.0);
        self.lists.pop();
        if self.lists.is_empty() {
            self.y += (GAP - 4.0) * self.s;
            self.join = Join::Paragraph;
        }
        self.mark_if_top();
    }

    /// The marker, left of the text that starts at `x`, on the first line of
    /// text of `size`.
    pub(super) fn draw_marker(&mut self, marker: Marker, x: f32, size: f32) {
        let s = self.s;
        let line_h = (size * 1.5).round();
        let color = self.theme.text;
        let dot = (6.0 * s).round();
        let (dot_x, dot_y) = (x - 16.0 * s, self.y + ((line_h - dot) / 2.0).round() + 1.0);
        match marker {
            Marker::Bullet(1) => self.fill(dot_x, dot_y, dot, dot, dot / 2.0, color),
            Marker::Bullet(2) => {
                let bg = self.theme.bg;
                let edge = (1.2 * s).max(1.0);
                self.fill(dot_x, dot_y, dot, dot, dot / 2.0, color);
                let inner = dot - 2.0 * edge;
                self.fill(dot_x + edge, dot_y + edge, inner, inner, inner / 2.0, bg);
            }
            Marker::Bullet(_) => self.fill(dot_x, dot_y, dot - 1.0, dot - 1.0, 0.0, color),
            Marker::Number(text) => {
                let w = self.measure.text_width(&text, Font::Ui, size);
                self.items.push(Item::Text(TextRun {
                    x: x - 8.0 * s - w,
                    y: self.y,
                    w: w + 2.0,
                    h: line_h,
                    text,
                    font: Font::Ui,
                    size,
                    color,
                    map: Vec::new(),
                    join: Join::Glue,
                    link: None,
                }));
            }
            Marker::Task(done) => self.checkbox(x, size, done),
        }
    }

    /// A task box in the bullet's place, drawn from rectangles so that no
    /// font is involved: an outline, or a filled box with a tick.
    fn checkbox(&mut self, x: f32, size: f32, done: bool) {
        let s = self.s;
        let line_h = (size * 1.5).round();
        let side = (size * 0.85).round();
        let (x, y) = (
            x - 8.0 * s - side,
            self.y + ((line_h - side) / 2.0).round() + 1.0,
        );
        if done {
            let (link, bg) = (self.theme.link, self.theme.bg);
            self.fill(x, y, side, side, 3.0 * s, link);
            let at = |fx: f32, fy: f32| (x + side * fx, y + side * fy);
            self.stroke(at(0.22, 0.52), at(0.42, 0.72), 1.6 * s, bg);
            self.stroke(at(0.42, 0.72), at(0.78, 0.30), 1.6 * s, bg);
        } else {
            let (edge_color, bg) = (self.theme.muted, self.theme.bg);
            self.fill(x, y, side, side, 3.0 * s, edge_color);
            let edge = (1.3 * s).round().max(1.0);
            self.fill(
                x + edge,
                y + edge,
                side - 2.0 * edge,
                side - 2.0 * edge,
                2.0 * s,
                bg,
            );
        }
    }

    /// A line of small squares from `a` to `b`.
    fn stroke(&mut self, a: (f32, f32), b: (f32, f32), thick: f32, color: Rgba) {
        let steps = ((b.0 - a.0).hypot(b.1 - a.1)).ceil().max(1.0) as usize;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let (x, y) = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            self.fill(
                x - thick / 2.0,
                y - thick / 2.0,
                thick,
                thick,
                thick / 2.0,
                color,
            );
        }
    }

    pub(super) fn rule(&mut self) {
        self.flush(0.0);
        self.y += 8.0 * self.s;
        self.hline(4.0 * self.s, self.theme.rule);
        self.y += (4.0 + 24.0) * self.s;
        self.join = Join::Paragraph;
        self.mark_if_top();
    }

    pub(super) fn start_footnote(&mut self, name: &str) {
        self.flush(0.0);
        // Indented like an item, its name as the marker.
        self.lists.push(None);
        self.marker = Some(Marker::Number(format!("{name}.")));
    }

    pub(super) fn start_code(&mut self, kind: CodeBlockKind, range: Range<usize>) {
        self.flush(0.0);
        let language = match kind {
            CodeBlockKind::Fenced(info) => info
                .split(|c: char| c.is_whitespace() || c == ',')
                .next()
                .unwrap_or("")
                .to_string(),
            CodeBlockKind::Indented => String::new(),
        };
        self.open_span(range);
        self.code = Some(Code {
            language,
            parts: Vec::new(),
        });
    }

    /// The code block that just ended: a tinted box, coloured by the line
    /// lexer when it knows the language. A line too long for the box wraps.
    pub(super) fn code_block(&mut self) {
        let Some(code) = self.code.take() else {
            return;
        };
        let s = self.s;
        let size = BODY * s * CODE_SIZE;
        let pad = CODE_PADDING * s;
        let x = self.indent();
        let w = self.width - x;
        let char_w = self.measure.text_width("0", Font::Mono, size).max(1.0);
        let grid = CodeGrid {
            x: x + pad,
            char_w,
            columns: (((w - 2.0 * pad) / char_w) as usize).max(8),
            size,
            line_h: (size * CODE_LINE).round(),
        };
        // The box's height is known once the lines are laid.
        let background = self.items.len();
        self.fill(x, self.y, w, 0.0, 6.0 * s, self.theme.block_bg);
        let syntax = lexer::syntax_named(&code.language);
        let mut state = State::Normal;
        let mut row = Row {
            y: self.y + pad,
            join: Join::Paragraph,
        };
        for (line, src) in lines(&code.parts) {
            let mut spans = Vec::new();
            if let Some(syntax) = syntax {
                state = lex_line(syntax, state, &line, &mut spans);
            }
            let runs = self.colour_runs(&line, &spans);
            self.code_line(&grid, &mut row, (&line, src), runs);
        }
        let height = row.y - self.y + pad;
        if let Some(Item::Fill { h, .. }) = self.items.get_mut(background) {
            *h = height;
        }
        self.y += height + GAP * s;
        self.join = Join::Paragraph;
    }

    /// `line` cut where the colour changes.
    fn colour_runs(&self, line: &str, spans: &[Span]) -> Vec<Coloured> {
        let mut runs: Vec<Coloured> = Vec::new();
        let mut at = 0;
        for span in spans {
            runs.push((at..span.start, self.theme.text));
            let end = span.end.min(line.len());
            runs.push((span.start.min(end)..end, self.theme.code_color(span.kind)));
            at = end.max(at);
        }
        runs.push((at..line.len(), self.theme.text));
        runs
    }

    /// Puts a line of code, which starts at `src` of the source, on the rows
    /// it needs.
    fn code_line(
        &mut self,
        grid: &CodeGrid,
        row: &mut Row,
        (line, src): (&str, u32),
        runs: Vec<Coloured>,
    ) {
        let mut col = 0;
        for (run, color) in runs {
            if line.get(run.clone()).is_none_or(str::is_empty) {
                continue;
            }
            for piece in wrap(&line[run.clone()], &mut col, grid.columns) {
                if piece.wrapped {
                    row.y += grid.line_h;
                    row.join = Join::Glue;
                }
                let from = run.start + piece.range.start;
                let text = &line[from..run.start + piece.range.end];
                let (shown, map) = expand(text, src + from as u32);
                let cells = shown.chars().count() as f32;
                let x = grid.x + piece.col as f32 * grid.char_w;
                self.code_run(
                    grid,
                    row,
                    (x, cells * grid.char_w + 2.0),
                    (shown, map),
                    color,
                );
            }
        }
        if line.is_empty() {
            // An empty run, so that a copy keeps the empty line.
            let map = vec![Piece { at: 0, src, len: 1 }];
            self.code_run(
                grid,
                row,
                (grid.x, 0.0),
                (String::new(), map),
                self.theme.text,
            );
        }
        row.y += grid.line_h;
        row.join = Join::Line;
    }

    fn code_run(
        &mut self,
        grid: &CodeGrid,
        row: &mut Row,
        (x, w): (f32, f32),
        (text, map): (String, Vec<Piece>),
        color: Rgba,
    ) {
        self.items.push(Item::Text(TextRun {
            x,
            y: row.y,
            w,
            h: grid.line_h,
            text,
            font: Font::Mono,
            size: grid.size,
            color,
            map,
            join: std::mem::take(&mut row.join),
            link: None,
        }));
    }
}

/// Where a code block's text goes.
struct CodeGrid {
    x: f32,
    char_w: f32,
    columns: usize,
    size: f32,
    line_h: f32,
}

/// The row being filled: where it is, and how its first run joins.
struct Row {
    y: f32,
    join: Join,
}

/// The lines of a block's text, each with where it starts in the source. The
/// parser gives the text in pieces that do not include the block's indent or
/// quote marks, so a line's place is its own piece's.
fn lines(parts: &[(String, u32)]) -> Vec<(String, u32)> {
    let mut out = Vec::new();
    let mut current: Option<(String, u32)> = None;
    for (text, start) in parts {
        let mut at = 0;
        for piece in text.split_inclusive('\n') {
            let line = current.get_or_insert_with(|| (String::new(), start + at));
            line.0.push_str(piece.trim_end_matches(['\n', '\r']));
            if piece.ends_with('\n') {
                out.extend(current.take());
            }
            at += piece.len() as u32;
        }
    }
    out.extend(current);
    out
}

struct Wrapped {
    range: Range<usize>,
    col: usize,
    /// It starts a new row.
    wrapped: bool,
}

/// Cuts `text`, which starts at column `col`, where rows of `columns` end.
fn wrap(text: &str, col: &mut usize, columns: usize) -> Vec<Wrapped> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut start_col = *col;
    let mut wrapped = false;
    for (at, c) in text.char_indices() {
        let cells = if c == '\t' { TAB.len() } else { 1 };
        if *col + cells > columns && *col > 0 {
            if at > start {
                out.push(Wrapped {
                    range: start..at,
                    col: start_col,
                    wrapped,
                });
            }
            (start, start_col, wrapped, *col) = (at, 0, true, 0);
        }
        *col += cells;
    }
    out.push(Wrapped {
        range: start..text.len(),
        col: start_col,
        wrapped,
    });
    out
}

/// `text` with tabs as spaces, and the map back to the source from `src`.
fn expand(text: &str, src: u32) -> (String, Vec<Piece>) {
    let mut shown = String::with_capacity(text.len());
    let mut map = Vec::new();
    let mut at = 0;
    for (i, part) in text.split('\t').enumerate() {
        if i > 0 {
            map.push(Piece {
                at: shown.len() as u32,
                src: src + at - 1,
                len: 1,
            });
            shown.push_str(TAB);
        }
        if !part.is_empty() {
            map.push(Piece {
                at: shown.len() as u32,
                src: src + at,
                len: part.len() as u32,
            });
            shown.push_str(part);
        }
        at += part.len() as u32 + 1;
    }
    (shown, map)
}
