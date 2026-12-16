//! Markdown, lightly: the text stays plain, what shapes it is coloured.
//! Headings, links' texts and code each have their kind; links' targets are
//! strings;
//! the marks of lists, quotes, rules and emphasis as numbers. The code of a
//! fenced block is coloured as its language, one colour if it has none.

use super::{Fence, Inside, Kind, Span, State, lex_line as lex_code, syntax};

pub(super) fn lex_line(state: State, line: &str, out: &mut Vec<Span>) -> State {
    let bytes = line.as_bytes();
    let indent = bytes.iter().take_while(|b| b.is_ascii_whitespace()).count();
    let rest = &bytes[indent..];
    match state {
        State::Fence(fence) => {
            let marks = run(rest, fence.mark);
            if marks >= usize::from(fence.length)
                && rest[marks..].iter().all(u8::is_ascii_whitespace)
            {
                push(out, 0, bytes.len(), Kind::Code);
                return State::Normal;
            }
            let Some(code) = fence.language.and_then(syntax::at) else {
                push(out, 0, bytes.len(), Kind::Code);
                return state;
            };
            let inside = lex_code(code, fence.inside.into(), line, out).into();
            State::Fence(Fence { inside, ..fence })
        }
        State::Block(_) => inline(bytes, 0, true, out),
        _ => {
            if let Some(&mark @ (b'`' | b'~')) = rest.first()
                && run(rest, mark) >= 3
            {
                push(out, indent, bytes.len(), Kind::Code);
                let length = run(rest, mark);
                // The first word after the marks: `rust`, `{.rust}`.
                let name = line[indent + length..]
                    .split(|c: char| c.is_whitespace() || matches!(c, '{' | '}' | ',' | '.'))
                    .find(|word| !word.is_empty());
                return State::Fence(Fence {
                    mark,
                    length: length.min(255) as u8,
                    language: name.and_then(syntax::fenced),
                    inside: Inside::default(),
                });
            }
            let hashes = run(rest, b'#');
            if (1..=6).contains(&hashes) && rest.get(hashes).is_none_or(u8::is_ascii_whitespace) {
                push(out, indent, bytes.len(), Kind::Heading);
                return State::Normal;
            }
            if is_rule(rest) {
                push(out, indent, bytes.len(), Kind::Number);
                return State::Normal;
            }
            let at = marks(bytes, indent, out);
            inline(bytes, at, false, out)
        }
    }
}

fn push(out: &mut Vec<Span>, start: usize, end: usize, kind: Kind) {
    if end > start {
        out.push(Span { start, end, kind });
    }
}

/// How many `b` start `bytes`.
fn run(bytes: &[u8], b: u8) -> usize {
    bytes.iter().take_while(|&&c| c == b).count()
}

/// `---`, `***`, `___` (a rule) or `===` (under a heading).
fn is_rule(rest: &[u8]) -> bool {
    let Some(&mark @ (b'-' | b'*' | b'_' | b'=')) = rest.first() else {
        return false;
    };
    rest.iter().all(|&b| b == mark || b == b' ') && rest.iter().filter(|&&b| b == mark).count() >= 3
}

/// The quote and list marks that start a line; where its text is.
fn marks(bytes: &[u8], mut at: usize, out: &mut Vec<Span>) -> usize {
    let blank = |at: usize| bytes.get(at).is_none_or(u8::is_ascii_whitespace);
    let spaces = |at: usize| at + run(&bytes[at.min(bytes.len())..], b' ');
    while bytes.get(at) == Some(&b'>') {
        push(out, at, at + 1, Kind::Number);
        at = spaces(at + 1);
    }
    let digits = bytes[at..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    let end = match bytes.get(at + digits) {
        Some(b'-' | b'*' | b'+') if digits == 0 => at + 1,
        Some(b'.' | b')') if digits > 0 => at + digits + 1,
        _ => return at,
    };
    if !blank(end) {
        return at;
    }
    push(out, at, end, Kind::Number);
    at = spaces(end);
    // A task's box.
    if matches!(bytes.get(at..at + 3), Some(b"[ ]" | b"[x]" | b"[X]")) && blank(at + 3) {
        push(out, at, at + 3, Kind::Number);
        at = spaces(at + 3);
    }
    at
}

/// Where `token` is next, from `from`.
fn find(bytes: &[u8], from: usize, token: &[u8]) -> Option<usize> {
    bytes
        .get(from..)?
        .windows(token.len())
        .position(|w| w == token)
        .map(|n| from + n)
}

/// Emphasised text, between its marks.
struct Emphasised {
    start: usize,
    end: usize,
    strong: bool,
    italic: bool,
}

/// What is inside a line, from `at`; `comment`: in one already.
fn inline(bytes: &[u8], mut at: usize, mut comment: bool, out: &mut Vec<Span>) -> State {
    // The marks not yet closed: where they end, and what they are.
    let mut open: Vec<(usize, u8, usize)> = Vec::new();
    let mut emphasised = Vec::new();
    while at < bytes.len() {
        let start = at;
        if comment || bytes[at..].starts_with(b"<!--") {
            let from = if comment { at } else { at + 4 };
            let end = find(bytes, from, b"-->");
            at = end.map_or(bytes.len(), |n| n + 3);
            push(out, start, at, Kind::Comment);
            if end.is_none() {
                emphasise(&emphasised, out);
                return State::Block(1);
            }
            comment = false;
            continue;
        }
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => {
                let ticks = run(&bytes[at..], b'`');
                at += ticks;
                // It ends at as many ticks, else the ticks are text.
                let mut from = at;
                while let Some(found) = find(bytes, from, b"`") {
                    let length = run(&bytes[found..], b'`');
                    from = found + length;
                    if length == ticks {
                        push(out, start, from, Kind::Code);
                        at = from;
                        break;
                    }
                }
            }
            b'[' => at = link(bytes, at, out),
            b'<' if bytes[at + 1..].starts_with(b"http")
                || bytes[at + 1..].starts_with(b"mailto:") =>
            {
                at = find(bytes, at, b">").map_or(bytes.len(), |n| n + 1);
                push(out, start, at, Kind::Link);
            }
            mark @ (b'*' | b'_' | b'~') => {
                at += run(&bytes[at..], mark);
                if !emphasises(bytes, start, at) {
                    continue;
                }
                push(out, start, at, Kind::Number);
                let length = at - start;
                if mark == b'~' || length > 3 {
                    continue;
                }
                let text = |b: Option<&u8>| b.is_some_and(|b| !b.is_ascii_whitespace());
                // It closes what was opened before, else it opens.
                let mut left = length;
                if text(start.checked_sub(1).map(|b| &bytes[b])) {
                    // One run may close several: `**b***`.
                    while let Some(n) = open.iter().rposition(|&(_, m, l)| m == mark && l <= left) {
                        let (from, _, length) = open[n];
                        emphasised.push(Emphasised {
                            start: from,
                            end: start,
                            strong: length >= 2,
                            italic: length != 2,
                        });
                        left -= length;
                        open.truncate(n);
                    }
                }
                if left == length && text(bytes.get(at)) {
                    open.push((at, mark, length));
                }
            }
            _ => at += 1,
        }
    }
    emphasise(&emphasised, out);
    State::Normal
}

/// Gives the emphasised text a kind where it has none: code and links inside
/// keep theirs.
fn emphasise(all: &[Emphasised], out: &mut Vec<Span>) {
    if all.is_empty() {
        return;
    }
    // Where what a piece of text is can change.
    let mut edges: Vec<usize> = all.iter().flat_map(|e| [e.start, e.end]).collect();
    edges.extend(out.iter().flat_map(|s| [s.start, s.end]));
    edges.sort_unstable();
    edges.dedup();
    let mut more = Vec::new();
    for piece in edges.windows(2) {
        let (start, end) = (piece[0], piece[1]);
        if out.iter().any(|s| s.start <= start && end <= s.end) {
            continue;
        }
        let around = all.iter().filter(|e| e.start <= start && end <= e.end);
        let (strong, italic) =
            around.fold((false, false), |(s, i), e| (s || e.strong, i || e.italic));
        let kind = match (strong, italic) {
            (true, true) => Kind::StrongEmphasis,
            (true, false) => Kind::Strong,
            (false, true) => Kind::Emphasis,
            (false, false) => continue,
        };
        more.push(Span { start, end, kind });
    }
    out.extend(more);
    out.sort_unstable_by_key(|s| s.start);
}

/// `[text](target)` or `[text][name]` at `at`; else the `[` alone.
fn link(bytes: &[u8], at: usize, out: &mut Vec<Span>) -> usize {
    let Some(close) = find(bytes, at + 1, b"]") else {
        return at + 1;
    };
    let end = match bytes.get(close + 1) {
        Some(b'(') => find(bytes, close + 2, b")"),
        Some(b'[') => find(bytes, close + 2, b"]"),
        _ => None,
    };
    let Some(end) = end else {
        return at + 1;
    };
    push(out, at, close + 1, Kind::Link);
    push(out, close + 1, end + 1, Kind::Str);
    end + 1
}

/// Whether the run of marks `[start, end)` leans on a word: `a * b` and
/// `snake_case` do not.
fn emphasises(bytes: &[u8], start: usize, end: usize) -> bool {
    let before = start.checked_sub(1).map(|n| bytes[n]);
    let after = bytes.get(end).copied();
    let text = |b: Option<u8>| b.is_some_and(|b| !b.is_ascii_whitespace());
    let word = |b: Option<u8>| b.is_some_and(|b| b.is_ascii_alphanumeric() || b >= 0x80);
    (text(before) || text(after)) && !(bytes[start] == b'_' && word(before) && word(after))
}
