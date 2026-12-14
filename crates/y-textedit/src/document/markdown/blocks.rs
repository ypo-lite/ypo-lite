//! Markup of whole lines: headings, lists, quotes, fences, and what Enter
//! adds in them. Pure.

/// What a command makes of the lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Block {
    /// Level 1 to 6; 0: plain text.
    Heading(u8),
    Bullet,
    Number,
    Task,
    Quote,
}

/// What a line starts with, after its indent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Text,
    Heading(u8),
    Bullet(char),
    Task(char),
    Number(u64, char),
}

/// The blanks at the start of `line`.
fn indent(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t']).len()
}

/// What `text` (a line without its indent) starts with, and the bytes of that
/// mark.
fn start(text: &str) -> (Start, usize) {
    let hashes = text.len() - text.trim_start_matches('#').len();
    if (1..=6).contains(&hashes) && text[hashes..].starts_with(' ') {
        return (Start::Heading(hashes as u8), hashes + 1);
    }
    if let Some(sign) = text.chars().next().filter(|c| matches!(c, '-' | '*' | '+'))
        && text[1..].starts_with(' ')
    {
        let rest = &text[2..];
        let boxed = ["[ ] ", "[x] ", "[X] "].iter().any(|b| rest.starts_with(b));
        return match boxed {
            true => (Start::Task(sign), 6),
            false => (Start::Bullet(sign), 2),
        };
    }
    let digits = text.len() - text.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if (1..=9).contains(&digits)
        && let Some(dot) = text[digits..]
            .chars()
            .next()
            .filter(|c| matches!(c, '.' | ')'))
        && text[digits + 1..].starts_with(' ')
    {
        let number = text[..digits].parse().unwrap_or(1);
        return (Start::Number(number, dot), digits + 2);
    }
    (Start::Text, 0)
}

/// Whether a line that starts so is already what `block` makes.
fn is(block: Block, found: Start) -> bool {
    match (block, found) {
        (Block::Heading(level), Start::Heading(n)) => level == n,
        (Block::Heading(level), Start::Text) => level == 0,
        (Block::Bullet, Start::Bullet(_)) => true,
        (Block::Number, Start::Number(..)) => true,
        (Block::Task, Start::Task(_)) => true,
        _ => false,
    }
}

/// A line and its break.
fn parts(line: &str) -> (&str, &str) {
    let body = line.trim_end_matches(['\n', '\r']);
    (body, &line[body.len()..])
}

/// The lines of `text`, at least one.
fn lines(text: &str) -> Vec<(&str, &str)> {
    let mut lines: Vec<_> = text.split_inclusive('\n').map(parts).collect();
    if lines.is_empty() {
        lines.push(("", ""));
    }
    lines
}

/// Makes every line what `block` says, or plain text again if they all are.
/// Blank lines are left, unless there is nothing else.
pub(super) fn toggle(text: &str, block: Block) -> String {
    let lines = lines(text);
    let blank = lines.iter().all(|(body, _)| body.trim().is_empty());
    let written = |body: &str| blank || !body.trim().is_empty();
    if block == Block::Quote {
        let quoted = |body: &str| body.trim_start().starts_with('>');
        let out = lines
            .iter()
            .filter(|(b, _)| written(b))
            .all(|(b, _)| quoted(b));
        return lines
            .iter()
            .map(|(body, end)| {
                let text = if out {
                    let rest = body.trim_start().strip_prefix('>').unwrap_or(body);
                    rest.strip_prefix(' ').unwrap_or(rest).to_string()
                } else if body.is_empty() && !blank {
                    ">".to_string()
                } else {
                    format!("> {body}")
                };
                format!("{text}{end}")
            })
            .collect();
    }
    let out = lines
        .iter()
        .filter(|(b, _)| written(b))
        .all(|(b, _)| is(block, start(&b[indent(b)..]).0));
    // One count for each indent: a sublist starts at 1 again.
    let mut counts: Vec<(usize, u64)> = Vec::new();
    lines
        .iter()
        .map(|(body, end)| {
            if !written(body) {
                return format!("{body}{end}");
            }
            let blanks = indent(body);
            let mark = start(&body[blanks..]).1;
            let rest = &body[blanks + mark..];
            let lead = &body[..blanks];
            let new = match block {
                Block::Heading(level) if level == 0 || out => format!("{lead}{rest}"),
                Block::Heading(level) => format!("{} {rest}", "#".repeat(level.into())),
                _ if out => format!("{lead}{rest}"),
                Block::Bullet => format!("{lead}- {rest}"),
                Block::Task => format!("{lead}- [ ] {rest}"),
                Block::Number => {
                    counts.retain(|&(at, _)| at <= blanks);
                    if counts.last().is_none_or(|&(at, _)| at < blanks) {
                        counts.push((blanks, 0));
                    }
                    let count = counts.last_mut().map_or(1, |(_, n)| {
                        *n += 1;
                        *n
                    });
                    format!("{lead}{count}. {rest}")
                }
                Block::Quote => body.to_string(),
            };
            format!("{new}{end}")
        })
        .collect()
}

/// Puts `mark` around the words of each line, after its list, heading or
/// quote mark, or takes it from all of them if they all have it.
pub(super) fn each_line(text: &str, mark: &str) -> String {
    let lines = lines(text);
    let split = |body: &str| {
        let quote = body.len() - body.trim_start_matches([' ', '\t', '>']).len();
        quote + start(&body[quote..]).1
    };
    let has = |body: &str| {
        let words = body[split(body)..].trim_end();
        words.len() >= 2 * mark.len() && words.starts_with(mark) && words.ends_with(mark)
    };
    let written = |body: &str| !body[split(body)..].trim().is_empty();
    let out = lines
        .iter()
        .filter(|(b, _)| written(b))
        .all(|(b, _)| has(b));
    lines
        .iter()
        .map(|&(body, end)| {
            if !written(body) || (!out && has(body)) {
                return format!("{body}{end}");
            }
            let at = split(body);
            let words = body[at..].trim_end();
            let tail = &body[at + words.len()..];
            let words = match out {
                true => words[mark.len()..words.len() - mark.len()].to_string(),
                false => format!("{mark}{words}{mark}"),
            };
            format!("{}{words}{tail}{end}", &body[..at])
        })
        .collect()
}

/// The lines between two ```` ``` ````, or out of them if they start and end
/// with one.
pub(super) fn fence(text: &str, breaks: &str) -> String {
    let all: Vec<&str> = text.split_inclusive('\n').collect();
    let fenced = |line: &&str| line.trim_start().starts_with("```");
    if all.len() >= 2 && all.first().is_some_and(fenced) && all.last().is_some_and(fenced) {
        return all[1..all.len() - 1].concat();
    }
    match text.ends_with('\n') {
        true => format!("```{breaks}{text}```{breaks}"),
        false => format!("```{breaks}{text}{breaks}```"),
    }
}

/// What Enter adds after its break.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// The mark of the next item.
    Item(String),
    /// The item was empty: its mark goes, and no break is written.
    Done,
}

/// For Enter after `head`, with `tail` left on the line; `None` if the line is
/// no list and no quote.
pub(super) fn after_enter(head: &str, tail: &str) -> Option<Next> {
    let quote = head.len() - head.trim_start_matches([' ', '\t', '>']).len();
    let lead = &head[..quote];
    let (found, mark) = start(&head[quote..]);
    let next = match found {
        Start::Bullet(sign) => format!("{sign} "),
        Start::Task(sign) => format!("{sign} [ ] "),
        Start::Number(n, dot) => format!("{}{dot} ", n + 1),
        Start::Text if lead.contains('>') => String::new(),
        Start::Text | Start::Heading(_) => return None,
    };
    if head[quote + mark..].trim().is_empty() && tail.trim().is_empty() {
        return Some(Next::Done);
    }
    Some(Next::Item(format!("{lead}{next}")))
}
