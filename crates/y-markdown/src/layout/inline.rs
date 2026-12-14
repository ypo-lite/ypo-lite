//! Styled words and pictures broken into lines.

use std::ops::Range;

use y_core::paint::Font;

use super::{BODY, Builder, HEADINGS, Item, Join, Piece, TextRun};

/// Inline code and keys are this much of the text around them.
const CODE_SIZE: f32 = 0.85;
const SCRIPT_SIZE: f32 = 0.75;
/// Text lines are this many times their size high.
const LINE_HEIGHT: f32 = 1.5;
/// The room code and keys keep inside their tint, at 100%.
const CODE_PAD: f32 = 5.0;
/// A placeholder's smallest width and its padding, at 100%.
const PLACEHOLDER_PAD: f32 = 10.0;
const PICTURE_GLYPH: &str = "\u{EB9F}";
/// A picture is shown no higher than this, in pixels: it is decoded at the
/// size shown, and a document may ask for any size.
const MAX_PICTURE_H: f32 = 4096.0;
/// Left of the view above and below a picture that fills it, and the height a
/// picture keeps in a view smaller than that, at 100%.
const PICTURE_ROOM: f32 = 32.0;
const PICTURE_LEAST: f32 = 120.0;

/// The highest a picture is shown in a view `view` pixels high (0: no view).
pub(super) fn tallest(view: f32, scale: f32) -> f32 {
    if view <= 0.0 {
        return MAX_PICTURE_H;
    }
    (view - PICTURE_ROOM * scale)
        .max(PICTURE_LEAST * scale)
        .min(MAX_PICTURE_H)
}

/// How a word looks. The counts follow nesting.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) struct Style {
    pub bold: u8,
    pub italic: u8,
    pub code: u8,
    pub key: u8,
    pub strike: u8,
    pub underline: u8,
    pub script: Script,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum Script {
    #[default]
    None,
    Sup,
    Sub,
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(super) enum HAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug)]
pub(super) struct Word {
    pub text: String,
    /// Where it starts in the source, and how many bytes made it.
    pub src: u32,
    pub len: u32,
    pub style: Style,
    pub link: Option<usize>,
}

#[derive(Debug)]
pub(super) struct Picture {
    pub src: String,
    pub alt: String,
    /// The size HTML asked for, in pixels at 100%.
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub link: Option<usize>,
}

impl Picture {
    pub fn new(src: &str) -> Self {
        Self {
            src: src.to_string(),
            alt: String::new(),
            width: None,
            height: None,
            link: None,
        }
    }
}

#[derive(Debug)]
pub(super) enum Tok {
    Word(Word),
    Picture(Picture),
    Space,
    Break,
}

/// Where and how some tokens are laid out.
#[derive(Clone, Copy)]
pub(super) struct Frame {
    pub x: f32,
    pub y: f32,
    pub avail: f32,
    pub size: f32,
    pub bold: bool,
    pub color: y_core::paint::Rgba,
    pub align: HAlign,
    /// With `false` only the height is found.
    pub emit: bool,
}

/// A stretch of one style on one line, before it becomes an item.
struct Run {
    x: f32,
    w: f32,
    text: String,
    map: Vec<Piece>,
    style: Style,
    link: Option<usize>,
    special: bool,
    join: Join,
}

/// The line being filled.
struct Line {
    /// How far it is filled, and how high it is.
    x: f32,
    y: f32,
    h: f32,
    used: bool,
    /// A space waits to separate the next word.
    space: bool,
    run: Option<Run>,
    /// The first item of the line, to align it once it is full.
    first: usize,
}

fn font_of(style: Style, bold: bool, size: f32) -> (Font, f32) {
    let size = match style.script {
        Script::None => size,
        Script::Sup | Script::Sub => size * SCRIPT_SIZE,
    };
    if style.code > 0 || style.key > 0 {
        return (Font::Mono, size * CODE_SIZE);
    }
    let font = match (style.bold > 0 || bold, style.italic > 0) {
        (true, true) => Font::UiBoldItalic,
        (true, false) => Font::UiBold,
        (false, true) => Font::UiItalic,
        (false, false) => Font::Ui,
    };
    (font, size)
}

fn boxed(style: Style) -> bool {
    style.code > 0 || style.key > 0
}

/// The address at the start of a bare word, without the punctuation that
/// ends a sentence or closes a bracket around it.
pub(super) fn bare_url(word: &str) -> Option<Range<usize>> {
    let start = word.len() - word.trim_start_matches(['(', '[', '<', '"']).len();
    let rest = &word[start..];
    let prefix = ["https://", "http://", "www."]
        .iter()
        .find(|p| rest.starts_with(**p))?;
    let end = rest
        .trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '>', '"', '\''])
        .len();
    (end > prefix.len()).then_some(start..start + end)
}

impl Builder<'_> {
    pub(super) fn tok(&mut self, tok: Tok) {
        match &mut self.cell {
            Some(cell) => cell.push(tok),
            None => self.toks.push(tok),
        }
    }

    /// The words and spaces of `text`, which `range` of the source made.
    pub(super) fn words(&mut self, text: &str, range: Range<usize>) {
        // Entities and escapes make text that is not the source's bytes: the
        // words of such a piece all stand for the whole of it.
        let exact = self.source.get(range.clone()) == Some(text);
        self.touch(range.start as u32..range.end as u32);
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            let spaces = rest.len() - rest.trim_start().len();
            if spaces > 0 {
                self.tok(Tok::Space);
                at += spaces;
                continue;
            }
            let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
            let (src, src_len) = if exact {
                (range.start + at, len)
            } else {
                (range.start, range.len())
            };
            self.word(&rest[..len], src as u32, src_len as u32);
            at += len;
        }
    }

    /// One word, made a link if it is a bare address.
    fn word(&mut self, text: &str, src: u32, len: u32) {
        let style = self.style;
        let url = (self.link.is_none() && style.code == 0 && len as usize == text.len())
            .then(|| bare_url(text))
            .flatten();
        let Some(url) = url else {
            self.tok(Tok::Word(Word {
                text: text.to_string(),
                src,
                len,
                style,
                link: self.link,
            }));
            return;
        };
        let target = &text[url.clone()];
        let target = if target.starts_with("www.") {
            format!("https://{target}")
        } else {
            target.to_string()
        };
        let link = Some(self.add_link(&target));
        for (part, link) in [
            (0..url.start, None),
            (url.clone(), link),
            (url.end..text.len(), None),
        ] {
            if !part.is_empty() {
                self.tok(Tok::Word(Word {
                    text: text[part.clone()].to_string(),
                    src: src + part.start as u32,
                    len: part.len() as u32,
                    style,
                    link,
                }));
            }
        }
    }

    pub(super) fn push_picture(&mut self, mut picture: Picture) {
        picture.link = self.link;
        self.tok(Tok::Picture(picture));
    }

    /// Lays out the tokens collected so far as a paragraph at the current
    /// indent (a heading when inside one), then moves down by `gap`.
    pub(super) fn flush(&mut self, gap: f32) {
        let toks = std::mem::take(&mut self.toks);
        if !toks
            .iter()
            .any(|t| matches!(t, Tok::Word(_) | Tok::Picture(_)))
        {
            return;
        }
        let (size, bold) = match self.heading {
            0 => (BODY * self.s, false),
            level => (HEADINGS[level - 1] * self.s, true),
        };
        let muted = self.heading == 6 || self.quotes.last().is_some_and(|q| q.color.is_none());
        let x = self.indent();
        if let Some(marker) = self.marker.take() {
            self.draw_marker(marker, x, size);
        }
        let frame = Frame {
            x,
            y: self.y,
            avail: self.width - x,
            size,
            bold,
            color: if muted {
                self.theme.muted
            } else {
                self.theme.text
            },
            align: self.aligns.last().copied().unwrap_or_default(),
            emit: true,
        };
        let height = self.lay(&toks, frame);
        self.y += height + gap;
    }

    /// Wraps `toks` into lines inside `frame`; returns the height.
    pub(super) fn lay(&mut self, toks: &[Tok], frame: Frame) -> f32 {
        let text_h = (frame.size * LINE_HEIGHT).round();
        let mut line = Line {
            x: 0.0,
            y: frame.y,
            h: text_h,
            used: false,
            space: false,
            run: None,
            first: self.items.len(),
        };
        for tok in toks {
            match tok {
                Tok::Space => line.space = true,
                Tok::Break => {
                    self.end_line(&mut line, frame, text_h);
                    if frame.emit {
                        self.join = Join::Line;
                    }
                }
                Tok::Word(word) => self.place_word(&mut line, word, frame, text_h),
                Tok::Picture(picture) => self.place_picture(&mut line, picture, frame, text_h),
            }
        }
        let height = line.y - frame.y + if line.used { line.h } else { 0.0 };
        if line.used {
            self.end_line(&mut line, frame, text_h);
        }
        height
    }

    /// Emits what is left of the line, aligns it and starts the next.
    fn end_line(&mut self, line: &mut Line, frame: Frame, text_h: f32) {
        self.emit_run(line, frame);
        if frame.emit && frame.align != HAlign::Left {
            let room = (frame.avail - line.x).max(0.0);
            let dx = if frame.align == HAlign::Center {
                room / 2.0
            } else {
                room
            };
            for item in &mut self.items[line.first..] {
                item.shift(dx.round());
            }
        }
        line.y += line.h;
        (line.x, line.h, line.used, line.space) = (0.0, text_h, false, false);
        line.first = self.items.len();
    }

    fn place_word(&mut self, line: &mut Line, word: &Word, frame: Frame, text_h: f32) {
        let style = word.style;
        let (font, size) = font_of(style, frame.bold, frame.size);
        let mut w = self.measure.text_width(&word.text, font, size);
        let special = self.measure.wants_color(&word.text);
        let spaced = line.space && line.used;
        let joins = line
            .run
            .as_ref()
            .is_some_and(|r| r.style == style && r.special == special && r.link == word.link);
        let pad = if boxed(style) && !joins {
            2.0 * CODE_PAD * self.s
        } else {
            0.0
        };
        // A space inside a run is as wide as the run's font makes it.
        let (space_font, space_size) = if joins {
            (font, size)
        } else {
            (Font::Ui, frame.size)
        };
        let mut gap = if spaced {
            self.measure.text_width(" ", space_font, space_size)
        } else {
            0.0
        };
        if line.used && line.x + gap + w + pad > frame.avail {
            self.end_line(line, frame, text_h);
            gap = 0.0;
        }
        let join = if spaced { Join::Space } else { Join::Glue };
        match &mut line.run {
            Some(run) if joins && line.used => {
                if gap > 0.0 {
                    let from = run.map.last().map_or(word.src, |p| p.src + p.len);
                    run.map.push(Piece {
                        at: run.text.len() as u32,
                        src: from,
                        len: u32::from(word.src > from),
                    });
                    run.text.push(' ');
                }
                run.map.push(Piece {
                    at: run.text.len() as u32,
                    src: word.src,
                    len: word.len,
                });
                run.text.push_str(&word.text);
                run.w += gap + w;
                line.x += gap + w;
            }
            _ => {
                self.emit_run(line, frame);
                if boxed(style) {
                    w += 2.0 * CODE_PAD * self.s;
                }
                // A run too wide for a whole line is still shown, cut.
                line.run = Some(Run {
                    x: line.x + gap,
                    w,
                    text: word.text.clone(),
                    map: vec![Piece {
                        at: 0,
                        src: word.src,
                        len: word.len,
                    }],
                    style,
                    link: word.link,
                    special,
                    join,
                });
                line.x += gap + w;
            }
        }
        (line.used, line.space) = (true, false);
    }

    /// Puts the line's finished run on the page (and what decorates it).
    fn emit_run(&mut self, line: &mut Line, frame: Frame) {
        let (Some(run), true) = (line.run.take(), frame.emit) else {
            return;
        };
        let (font, size) = font_of(run.style, frame.bold, frame.size);
        let s = self.s;
        let x = frame.x + run.x;
        let text_h = (frame.size * LINE_HEIGHT).round();
        // Lines holding a picture are higher: text sits at their bottom.
        let y = line.y + line.h - text_h;
        let color = if run.link.is_some() {
            self.theme.link
        } else {
            frame.color
        };
        let middle = y + text_h / 2.0;
        let mut inset = 0.0;
        if boxed(run.style) {
            let box_h = (size * 1.55).round();
            let top = (middle - box_h / 2.0).round();
            if run.style.key > 0 {
                let (edge, bg) = (self.theme.border, self.theme.block_bg);
                self.fill(x, top, run.w, box_h + 1.0, 5.0 * s, edge);
                self.fill(x + 1.0, top + 1.0, run.w - 2.0, box_h - 2.0, 4.0 * s, bg);
            } else {
                self.fill(x, top, run.w, box_h, 5.0 * s, self.theme.code_bg);
            }
            inset = CODE_PAD * s;
        }
        // The lines through and under the text, put after it: the selection is
        // painted behind the run and must not hide them.
        let strike = (run.style.strike > 0).then_some(middle + size * 0.05);
        let under = (run.link.is_some() || run.style.underline > 0).then_some(middle + size * 0.52);
        let width = run.w;
        let shift = match run.style.script {
            Script::None => 0.0,
            Script::Sup => -frame.size * 0.3,
            Script::Sub => frame.size * 0.2,
        };
        let join = run.join.max(std::mem::take(&mut self.join));
        self.items.push(Item::Text(TextRun {
            x: x + inset,
            y: y + shift,
            w: run.w - 2.0 * inset + 2.0,
            h: text_h,
            text: run.text,
            font,
            size,
            color,
            map: run.map,
            join,
            link: run.link,
        }));
        for line_y in [strike, under].into_iter().flatten() {
            self.fill(x, line_y, width, s.max(1.0), 0.0, color);
        }
    }

    /// A picture at its own size, never wider than the column; one that
    /// cannot be shown is a frame with its alt text.
    fn place_picture(&mut self, line: &mut Line, picture: &Picture, frame: Frame, text_h: f32) {
        let known = self.pictures.picture_size(&picture.src);
        let s = self.s;
        let (w, h) = match known {
            Some((nw, nh)) => {
                let room = (frame.avail, self.tallest);
                scaled(picture, (nw as f32, nh as f32), s, room)
            }
            None => {
                let alt = self
                    .measure
                    .text_width(&picture.alt, Font::Ui, frame.size * 0.85);
                let w = alt + (3.0 * PLACEHOLDER_PAD + 16.0) * s;
                (w.min(frame.avail), text_h + PLACEHOLDER_PAD * s)
            }
        };
        let mut gap = if line.space && line.used {
            self.measure.text_width(" ", Font::Ui, frame.size)
        } else {
            0.0
        };
        self.emit_run(line, frame);
        if line.used && line.x + gap + w > frame.avail {
            self.end_line(line, frame, text_h);
            gap = 0.0;
        }
        line.h = line.h.max(h + 4.0 * s);
        if frame.emit {
            let (x, y) = (frame.x + line.x + gap, line.y);
            if known.is_some() {
                self.items.push(Item::Picture {
                    x,
                    y,
                    w,
                    h,
                    src: picture.src.clone(),
                    link: picture.link,
                });
            } else {
                self.placeholder(picture, (x, y, w, h), frame.size);
            }
        }
        line.x += gap + w;
        (line.used, line.space) = (true, false);
    }

    fn placeholder(&mut self, picture: &Picture, (x, y, w, h): (f32, f32, f32, f32), size: f32) {
        let (s, edge, bg) = (self.s, self.theme.border, self.theme.block_bg);
        self.fill(x, y, w, h, 6.0 * s, edge);
        self.fill(x + 1.0, y + 1.0, w - 2.0, h - 2.0, 5.0 * s, bg);
        let color = if picture.link.is_some() {
            self.theme.link
        } else {
            self.theme.muted
        };
        let glyph_w = 16.0 * s;
        let parts = [
            (
                x + PLACEHOLDER_PAD * s,
                glyph_w,
                PICTURE_GLYPH,
                Font::Icon,
                size,
            ),
            (
                x + 2.0 * PLACEHOLDER_PAD * s + glyph_w,
                w - 3.0 * PLACEHOLDER_PAD * s - glyph_w,
                picture.alt.as_str(),
                Font::Ui,
                size * 0.85,
            ),
        ];
        for (x, w, text, font, size) in parts {
            if text.is_empty() {
                continue;
            }
            self.items.push(Item::Text(TextRun {
                x,
                y,
                w: w + 2.0,
                h,
                text: text.to_string(),
                font,
                size,
                color,
                map: Vec::new(),
                join: Join::Glue,
                link: picture.link,
            }));
        }
    }
}

/// The size a picture is shown at: what HTML asked, else its own, at the
/// screen's scale, and shrunk to fit in `room` (a width and a height).
pub(super) fn scaled(
    picture: &Picture,
    (nw, nh): (f32, f32),
    scale: f32,
    (avail, tallest): (f32, f32),
) -> (f32, f32) {
    let (w, h) = match (picture.width, picture.height) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * nh / nw.max(1.0)),
        (None, Some(h)) => (h * nw / nh.max(1.0), h),
        (None, None) => (nw, nh),
    };
    let (w, h) = (w * scale, h * scale);
    let fit = (avail / w.max(1.0)).min(tallest / h.max(1.0)).min(1.0);
    ((w * fit).round().max(1.0), (h * fit).round().max(1.0))
}
