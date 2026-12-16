//! Cutting a text into segments, keeping offsets only. A cut is made where
//! nothing is split: at a blank line, outside a fence, before a line at the
//! margin. A text that offers no such place for [`HARD`] targets is cut at a
//! line anyway, and the segment after is told which lines to read again before
//! its own: the opening of its code block, or the header of its table.

use y_text::TextSource;

/// A segment is cut anyway once it is this many targets long.
const HARD: u64 = 4;
/// The longest opening or header read again.
const MAX_AGAIN: u64 = 4 * 1024;
/// How much the scan reads at a time, and the longest line it keeps whole:
/// a longer one is treated as several (a minified file on one line).
const CHUNK: usize = 64 * 1024;
pub(super) const MAX_LINE: usize = 1 << 20;

/// Lines of the source read again before a segment cut in the middle of what
/// they open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Again {
    pub at: u64,
    pub len: u32,
    /// The opening of a code block; else the header of a table.
    pub code: bool,
}

pub(super) struct Seg {
    pub start: u64,
    pub end: u64,
    /// Known once laid out at the current width.
    pub height: Option<f32>,
    pub again: Option<Again>,
}

/// An open fence: its character, how many of them, and its line.
#[derive(Clone, Copy)]
struct Fence {
    mark: u8,
    count: usize,
    line: Again,
}

/// What the scan knows between two lines.
struct Scanner {
    target: u64,
    segs: Vec<Seg>,
    start: u64,
    at: u64,
    fence: Option<Fence>,
    /// The header of the table being read.
    table: Option<Again>,
    /// The line before, if it can be a table's header: where it starts.
    piped: Option<u64>,
    again: Option<Again>,
    prev_blank: bool,
}

/// The run of fence characters `rest` starts with, three at least.
fn fence_run(rest: &[u8]) -> Option<(u8, usize)> {
    let mark = *rest.first().filter(|&&b| b == b'`' || b == b'~')?;
    let count = rest.iter().take_while(|&&b| b == mark).count();
    (count >= 3).then_some((mark, count))
}

/// Made only of what rules a table or underlines a heading: it belongs to the
/// line above.
fn underlines(content: &[u8]) -> bool {
    !content.is_empty() && content.iter().all(|b| b"|-:= \t".contains(b))
}

impl Scanner {
    /// One line (or the piece of a very long one), line break included.
    fn line(&mut self, line: &[u8]) {
        let content = line.trim_ascii_end();
        let blank = content.is_empty();
        let at_margin = content.first().is_some_and(|b| !b.is_ascii_whitespace());
        let rest = content.trim_ascii_start();
        let indented = content.len() - rest.len() >= 4;
        let run = fence_run(rest).filter(|_| !indented);
        let closes = self.fence.is_some_and(|open| {
            run.is_some_and(|(mark, count)| {
                mark == open.mark && count >= open.count && count == rest.len()
            })
        });
        let piped = content.contains(&b'|');
        if !piped {
            self.table = None;
        }

        let long = self.at - self.start;
        if self.fence.is_none() && self.prev_blank && at_margin && long >= self.target {
            self.cut(None);
        } else if long >= self.target.saturating_mul(HARD) {
            if let Some(open) = self.fence {
                if !closes {
                    self.cut(Some(open.line));
                }
            } else if let Some(header) = self.table {
                self.cut(Some(header));
            } else if (at_margin && !underlines(content))
                || (!blank && long >= self.target.saturating_mul(2 * HARD))
            {
                self.cut(None);
            }
        }

        let here = |from: u64, code| {
            let len = self.at + line.len() as u64 - from;
            (len <= MAX_AGAIN).then_some(Again {
                at: from,
                len: len as u32,
                code,
            })
        };
        if closes {
            self.fence = None;
        } else if self.fence.is_none() {
            // A backtick in what follows makes it code in a line, no fence.
            if let Some((mark, count)) = run
                && !(mark == b'`' && rest[count..].contains(&b'`'))
                && let Some(line) = here(self.at, true)
            {
                self.fence = Some(Fence { mark, count, line });
            } else if piped
                && underlines(content)
                && content.contains(&b'-')
                && let Some(header) = self.piped
            {
                self.table = here(header, false);
            }
        }
        self.piped = (piped && self.fence.is_none() && !underlines(content)).then_some(self.at);
        self.prev_blank = blank;
        self.at += line.len() as u64;
    }

    /// Ends the segment before the line at hand.
    fn cut(&mut self, again: Option<Again>) {
        self.segs.push(Seg {
            start: self.start,
            end: self.at,
            height: None,
            again: std::mem::replace(&mut self.again, again),
        });
        self.start = self.at;
    }
}

/// Cuts the text into segments of about `target` bytes.
pub(super) fn scan(source: &mut dyn TextSource, target: u64) -> Vec<Seg> {
    let size = source.len();
    let mut scanner = Scanner {
        target,
        segs: Vec::new(),
        start: 0,
        at: 0,
        fence: None,
        table: None,
        piped: None,
        again: None,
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
        again: scanner.again,
    });
    scanner.segs
}
