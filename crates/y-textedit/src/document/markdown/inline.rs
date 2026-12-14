//! Markup within a line: emphasis, code, links. Pure.

/// What replaces a stretch of the line around the words.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Splice {
    /// Bytes taken before the words, and after them.
    pub cut_before: usize,
    pub cut_after: usize,
    pub new: String,
    /// The words in `new`.
    pub select: (usize, usize),
}

/// How many times `c` is repeated at the start of `text`.
fn leading(text: &str, c: char) -> usize {
    text.chars().take_while(|&x| x == c).count()
}

fn trailing(text: &str, c: char) -> usize {
    text.chars().rev().take_while(|&x| x == c).count()
}

/// Whether runs of `before` and `after` signs hold `mark`: one star is italic,
/// two bold, three both.
fn holds(before: usize, after: usize, mark: &str) -> bool {
    let run = before.min(after);
    match mark {
        "*" | "_" => run % 2 == 1,
        _ => run >= mark.len(),
    }
}

/// The signs `mark` may be written with already.
fn forms(mark: &str) -> &'static [&'static str] {
    match mark {
        "**" => &["**", "__"],
        "*" => &["*", "_"],
        "~~" => &["~~"],
        _ => &["`"],
    }
}

/// Puts `mark` around `words`, or takes it away if it is there, inside them or
/// around them. The spaces at their ends stay outside.
pub(super) fn toggle(before: &str, words: &str, after: &str, mark: &str) -> Splice {
    let length = mark.len();
    let start = words.len() - words.trim_start().len();
    let end = words.trim_end().len().max(start);
    let (head, core, tail) = (&words[..start], &words[start..end], &words[end..]);
    for form in forms(mark) {
        let sign = form.chars().next().unwrap_or('*');
        // Inside: the selection takes the signs with it.
        if core.len() >= 2 * length && holds(leading(core, sign), trailing(core, sign), form) {
            let inner = &core[length..core.len() - length];
            return Splice {
                cut_before: 0,
                cut_after: 0,
                new: format!("{head}{inner}{tail}"),
                select: (start, start + inner.len()),
            };
        }
        // Around.
        if head.is_empty()
            && tail.is_empty()
            && holds(trailing(before, sign), leading(after, sign), form)
        {
            return Splice {
                cut_before: length,
                cut_after: length,
                new: core.to_string(),
                select: (0, core.len()),
            };
        }
    }
    Splice {
        cut_before: 0,
        cut_after: 0,
        new: format!("{head}{mark}{core}{mark}{tail}"),
        select: (start + length, start + length + core.len()),
    }
}

/// Whether `text` is a web or mail address and nothing else.
pub(super) fn is_url(text: &str) -> bool {
    ["http://", "https://", "ftp://", "file://", "mailto:"]
        .iter()
        .any(|scheme| text.len() > scheme.len() && text.starts_with(scheme))
        && !text.contains(char::is_whitespace)
}

/// A link (or an image) being written around `words`, and where the caret
/// goes: where something is left to type.
pub(super) fn link(words: &str, image: bool) -> (String, usize) {
    let bang = if image { "!" } else { "" };
    let open = bang.len() + 1;
    if is_url(words) {
        (format!("{bang}[]({words})"), open)
    } else if words.is_empty() {
        (format!("{bang}[]()"), open)
    } else {
        (format!("{bang}[{words}]()"), open + words.len() + 2)
    }
}

/// An image of the file at `path`, as Markdown can read it.
pub(super) fn image(alt: &str, path: &str) -> String {
    let path = path.replace('\\', "/");
    if path.contains([' ', '(', ')']) {
        format!("![{alt}](<{path}>)")
    } else {
        format!("![{alt}]({path})")
    }
}

/// A link found in a line.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Found {
    pub start: usize,
    pub end: usize,
    pub words: String,
}

/// The link (or image) of `line` that holds `range`.
pub(super) fn link_at(line: &str, range: (usize, usize), image: bool) -> Option<Found> {
    let mut from = 0;
    while let Some(open) = line[from..].find('[').map(|at| from + at) {
        from = open + 1;
        let bang = open > 0 && line.as_bytes()[open - 1] == b'!';
        let start = if bang { open - 1 } else { open };
        let Some(middle) = line[from..].find("](").map(|at| from + at) else {
            break;
        };
        let Some(end) = line[middle + 2..].find(')').map(|at| middle + 3 + at) else {
            break;
        };
        if bang == image && range.0 >= start && range.1 <= end {
            return Some(Found {
                start,
                end,
                words: line[from..middle].to_string(),
            });
        }
    }
    None
}
