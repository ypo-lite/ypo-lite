//! The special characters shown: what stands for a space, a tab, a line
//! break, a control character, or a character that is invisible or misleads.
//!
//! A mark takes cells like any text, so the painter, the caret and the mouse
//! count it the same way: all go through [`step`].

use crate::document::width::cluster_of_bytes;

/// What of the text is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Shown {
    pub whitespace: bool,
    pub eol: bool,
    pub control: bool,
}

/// Something drawn in the place of a character, or after a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    /// The cell it starts at.
    pub col: usize,
    pub label: &'static str,
    /// Set off with a box: it names a character, it is not a sign of space.
    pub boxed: bool,
}

/// The name of a control or invisible character, one cell a letter.
fn name_of(c: char) -> Option<&'static str> {
    const C0: [&str; 32] = [
        "NUL", "SOH", "STX", "ETX", "EOT", "ENQ", "ACK", "BEL", "BS", "TAB", "LF", "VT", "FF",
        "CR", "SO", "SI", "DLE", "DC1", "DC2", "DC3", "DC4", "NAK", "SYN", "ETB", "CAN", "EM",
        "SUB", "ESC", "FS", "GS", "RS", "US",
    ];
    Some(match c {
        // A tab has its own mark.
        '\t' => return None,
        '\0'..='\u{1F}' => C0[c as usize],
        '\u{7F}' => "DEL",
        '\u{80}'..='\u{84}' | '\u{86}'..='\u{9F}' => "C1",
        '\u{85}' => "NEL",
        '\u{A0}' => "NBSP",
        '\u{AD}' => "SHY",
        '\u{200B}' => "ZWSP",
        '\u{200C}' => "ZWNJ",
        // The joiner is part of the emoji it joins: named only on its own.
        '\u{200D}' => "ZWJ",
        '\u{200E}' => "LRM",
        '\u{200F}' => "RLM",
        '\u{2028}' => "LS",
        '\u{2029}' => "PS",
        '\u{202A}' => "LRE",
        '\u{202B}' => "RLE",
        '\u{202C}' => "PDF",
        '\u{202D}' => "LRO",
        '\u{202E}' => "RLO",
        '\u{2060}' => "WJ",
        '\u{2066}' => "LRI",
        '\u{2067}' => "RLI",
        '\u{2068}' => "FSI",
        '\u{2069}' => "PDI",
        '\u{FEFF}' => "BOM",
        _ => return None,
    })
}

/// The first character of `bytes`, if they start with one.
fn first_char(bytes: &[u8]) -> Option<char> {
    let head = &bytes[..bytes.len().min(4)];
    let valid = match std::str::from_utf8(head) {
        Ok(text) => text,
        Err(e) => std::str::from_utf8(&head[..e.valid_up_to()]).ok()?,
    };
    valid.chars().next()
}

/// The bytes and the cells of what starts `bytes`: a tab of `tab` cells, a
/// named character when controls are shown, else a cluster.
pub(crate) fn step(bytes: &[u8], tab: usize, shown: Shown) -> (usize, usize) {
    if bytes[0] == b'\t' {
        return (1, tab);
    }
    // Printable ASCII with nothing that could attach to it: the common case,
    // made cheap for the walk of a long line.
    if matches!(bytes[0], b' '..=b'~') && bytes.get(1).is_none_or(u8::is_ascii) {
        return (1, 1);
    }
    if !shown.control {
        return cluster_of_bytes(bytes);
    }
    if let Some(c) = first_char(bytes)
        && let Some(name) = name_of(c)
    {
        return (c.len_utf8(), name.len());
    }
    let (len, cells) = cluster_of_bytes(bytes);
    // What is to be named does not hide in the character before it.
    let hidden = std::str::from_utf8(&bytes[..len]).ok().and_then(|cluster| {
        cluster
            .char_indices()
            .skip(1)
            .find(|&(_, c)| c != '\u{200D}' && name_of(c).is_some())
    });
    (hidden.map_or(len, |(at, _)| at), cells)
}

/// A line without its break, as it is drawn.
pub(crate) struct Shaped {
    /// The text on the grid: tabs and marked characters are blank.
    pub text: String,
    pub marks: Vec<Mark>,
    /// Where each byte of the line is in `text`, and its end.
    at: Vec<usize>,
}

impl Shaped {
    /// The place in `text` of the byte `offset` of the line.
    pub(crate) fn place(&self, offset: usize) -> usize {
        self.at.get(offset).copied().unwrap_or(self.text.len())
    }
}

/// `line` (without its break, `ending` naming the break it had) as drawn.
pub(crate) fn shape(line: &str, ending: Option<&'static str>, tab: usize, shown: Shown) -> Shaped {
    let mut out = Shaped {
        text: String::with_capacity(line.len()),
        marks: Vec::new(),
        at: Vec::with_capacity(line.len() + 1),
    };
    let (mut i, mut col) = (0, 0);
    while i < line.len() {
        let (mut len, cells) = step(&line.as_bytes()[i..], tab, shown);
        while !line.is_char_boundary(i + len) {
            len += 1;
        }
        let piece = &line[i..i + len];
        let start = out.text.len();
        out.at.extend(std::iter::repeat_n(start, len));
        let named = piece
            .chars()
            .next()
            .and_then(name_of)
            .filter(|_| shown.control);
        let sign = match piece.as_bytes()[0] {
            b'\t' if shown.whitespace => Some(("\u{2192}", false)),
            b' ' if shown.whitespace => Some(("\u{B7}", false)),
            _ => named.map(|name| (name, true)),
        };
        if let Some((label, boxed)) = sign {
            out.marks.push(Mark { col, label, boxed });
        }
        if piece == "\t" || named.is_some() {
            out.text.extend(std::iter::repeat_n(' ', cells));
        } else {
            out.text.push_str(piece);
        }
        col += cells;
        i += len;
    }
    out.at.push(out.text.len());
    if let Some(label) = ending.filter(|_| shown.eol) {
        out.marks.push(Mark {
            col,
            label,
            boxed: true,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::width::cells;

    const ALL: Shown = Shown {
        whitespace: true,
        eol: true,
        control: true,
    };

    fn labels(shaped: &Shaped) -> Vec<(usize, &str)> {
        shaped.marks.iter().map(|m| (m.col, m.label)).collect()
    }

    #[test]
    fn nothing_shown_leaves_the_text_with_its_tabs_as_blanks() {
        let shaped = shape("a\tb \u{200B}c", Some("LF"), 4, Shown::default());
        assert_eq!(shaped.text, "a    b \u{200B}c");
        assert!(shaped.marks.is_empty());
    }

    #[test]
    fn marks_take_their_cells_and_the_text_stays_on_the_grid() {
        let line = "a\t b\u{1}\u{A0}x\u{200B}y";
        let shaped = shape(line, Some("CRLF"), 4, ALL);
        assert_eq!(
            labels(&shaped),
            [
                (1, "\u{2192}"),
                (5, "\u{B7}"),
                (7, "SOH"),
                (10, "NBSP"),
                (15, "ZWSP"),
                (20, "CRLF"),
            ]
        );
        assert_eq!(cells(&shaped.text), 20);
        // The caret counts the same cells.
        let (mut i, mut col) = (0, 0);
        while i < line.len() {
            let (len, width) = step(&line.as_bytes()[i..], 4, ALL);
            i += len;
            col += width;
        }
        assert_eq!(col, 20);
        assert_eq!(shaped.place(line.find('x').expect("x")), 14);
    }

    #[test]
    fn an_emoji_keeps_its_joiners() {
        let family = "\u{1F468}\u{200D}\u{1F469}";
        let shaped = shape(family, None, 4, ALL);
        assert_eq!(shaped.text, family);
        assert!(shaped.marks.is_empty());
    }
}
