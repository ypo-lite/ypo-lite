//! Tables: column widths, rows, alignment.

use y_core::paint::Font;

use super::inline::{Frame, HAlign, Tok, scaled};
use super::{BODY, Builder, GAP, Join};

/// The narrowest a picture makes its column, at 100%.
const PICTURE_NARROW: f32 = 48.0;

const PAD_X: f32 = 13.0;
const PAD_Y: f32 = 6.0;

/// The table being read.
pub(super) struct TableState {
    aligns: Vec<HAlign>,
    rows: Vec<Vec<Vec<Tok>>>,
    row: Vec<Vec<Tok>>,
    head_rows: usize,
}

impl TableState {
    pub fn new(aligns: Vec<HAlign>) -> Self {
        Self {
            aligns,
            rows: Vec::new(),
            row: Vec::new(),
            head_rows: 0,
        }
    }

    pub fn push_cell(&mut self, cell: Vec<Tok>) {
        self.row.push(cell);
    }

    pub fn end_row(&mut self) {
        let row = std::mem::take(&mut self.row);
        self.rows.push(row);
    }

    pub fn end_head(&mut self) {
        self.end_row();
        self.head_rows = 1;
    }
}

impl Builder<'_> {
    /// The natural width of a cell on one line, and its narrowest (its
    /// longest word).
    fn measure_cell(&mut self, toks: &[Tok], size: f32, bold: bool) -> (f32, f32) {
        let space_w = self.measure.text_width(" ", Font::Ui, size);
        let font = if bold { Font::UiBold } else { Font::Ui };
        let (mut natural, mut narrow) = (0.0f32, 0.0f32);
        let mut space = false;
        for tok in toks {
            let w = match tok {
                Tok::Space => {
                    space = true;
                    continue;
                }
                Tok::Break => continue,
                Tok::Picture(picture) => {
                    self.pictures
                        .picture_size(&picture.src)
                        .map_or(120.0 * self.s, |(w, h)| {
                            let room = (f32::INFINITY, self.tallest);
                            scaled(picture, (w as f32, h as f32), self.s, room).0
                        })
                }
                Tok::Word(word) => {
                    let code = word.style.code > 0 || word.style.key > 0;
                    if code {
                        self.measure.text_width(&word.text, Font::Mono, size * 0.85) + 10.0 * self.s
                    } else {
                        self.measure.text_width(&word.text, font, size)
                    }
                }
            };
            if space && natural > 0.0 {
                natural += space_w;
            }
            natural += w;
            // A picture shrinks with its column; a word does not.
            narrow = narrow.max(match tok {
                Tok::Picture(_) => w.min(PICTURE_NARROW * self.s),
                _ => w,
            });
            space = false;
        }
        // A little slack: the words are measured apart, and drawn in runs.
        (natural + 2.0, narrow + 2.0)
    }

    /// The table that just ended. Each column is as wide as its widest cell
    /// when that fits; else the columns shrink toward their longest word, in
    /// proportion to what they can give up (leaf's approach, in pixels).
    pub(super) fn table_block(&mut self) {
        let Some(table) = self.table.take() else {
            return;
        };
        let s = self.s;
        let size = BODY * s;
        let (pad_x, pad_y) = (PAD_X * s, PAD_Y * s);
        let columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let mut natural = vec![0.0f32; columns];
        let mut narrow = vec![0.0f32; columns];
        for (r, row) in table.rows.iter().enumerate() {
            for (c, cell) in row.iter().enumerate() {
                let (n, m) = self.measure_cell(cell, size, r < table.head_rows);
                natural[c] = natural[c].max(n + 2.0 * pad_x);
                narrow[c] = narrow[c].max(m + 2.0 * pad_x);
            }
        }
        let x0 = self.indent();
        let widths = column_widths(&natural, &narrow, self.width - x0);
        let table_w: f32 = widths.iter().sum();
        let top = self.y;
        let line = s.max(1.0);
        // The first cell is parted from what is above the table.
        self.join = self.join.max(Join::Paragraph);
        for (r, row) in table.rows.iter().enumerate() {
            let head = r < table.head_rows;
            let frames = widths
                .iter()
                .enumerate()
                .scan(x0, |x, (c, width)| {
                    let left = *x;
                    *x += width;
                    Some(Frame {
                        x: left + pad_x,
                        y: self.y + pad_y,
                        avail: width - 2.0 * pad_x,
                        size,
                        bold: head,
                        color: self.theme.text,
                        align: table.aligns.get(c).copied().unwrap_or_default(),
                        emit: true,
                    })
                })
                .collect::<Vec<_>>();
            // The header and every other row are tinted.
            let tinted = head || (r > 0 && r % 2 == 0);
            self.table_row(row, frames, (x0, table_w), tinted);
            self.fill(x0, self.y, table_w, line, 0.0, self.theme.border);
            self.y += line;
        }
        // The frame: top rule and the column rules.
        let height = self.y - top;
        self.fill(x0, top, table_w, line, 0.0, self.theme.border);
        let mut x = x0;
        self.fill(x, top, line, height, 0.0, self.theme.border);
        for width in &widths {
            x += width;
            self.fill(x, top, line, height, 0.0, self.theme.border);
        }
        self.y += GAP * s;
        self.join = Join::Paragraph;
    }

    /// One row: its height is that of its highest cell, then its tint, then
    /// the cells.
    fn table_row(
        &mut self,
        cells: &[Vec<Tok>],
        frames: Vec<Frame>,
        (x, width): (f32, f32),
        tinted: bool,
    ) {
        let empty: Vec<Tok> = Vec::new();
        let cell = |c: usize| cells.get(c).unwrap_or(&empty);
        let mut row_h = frames.first().map_or(0.0, |f| (f.size * 1.5).round());
        for (c, frame) in frames.iter().enumerate() {
            row_h = row_h.max(self.lay(
                cell(c),
                Frame {
                    emit: false,
                    ..*frame
                },
            ));
        }
        row_h += 2.0 * PAD_Y * self.s;
        if tinted {
            self.fill(x, self.y, width, row_h, 0.0, self.theme.block_bg);
        }
        for (c, frame) in frames.into_iter().enumerate() {
            let join = if c == 0 { Join::Line } else { Join::Cell };
            self.join = self.join.max(join);
            self.lay(cell(c), frame);
        }
        self.y += row_h;
    }
}

fn column_widths(natural: &[f32], narrow: &[f32], avail: f32) -> Vec<f32> {
    let total: f32 = natural.iter().sum();
    if total <= avail {
        return natural.to_vec();
    }
    let give: f32 = natural.iter().zip(narrow).map(|(n, m)| n - m).sum();
    let factor = if give > 0.0 {
        ((total - avail) / give).min(1.0)
    } else {
        0.0
    };
    natural
        .iter()
        .zip(narrow)
        .map(|(n, m)| n - factor * (n - m))
        .collect()
}
