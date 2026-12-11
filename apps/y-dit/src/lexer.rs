//! A line lexer for colouring: one pass over a line, with a small state that
//! goes from a line to the next (inside a block comment, inside a string).
//! It knows the shape of C-like text (Rust, C, JSON, ...): comments, strings,
//! numbers and a list of keywords. No tree, no memory beyond the state: the
//! state of the first line shown comes from a checkpoint kept every so many
//! lines, or from `State::Normal` where there is none.
//!
//! Spike S3 chose it over tree-sitter and syntect (see `docs/spikes.md`).

/// Whether text with this file extension is coloured at all: prose (`.txt`,
/// `.md`) is not, since its words and quotes would be taken for keywords and
/// strings.
pub fn handles(extension: &str) -> bool {
    const EXTENSIONS: &[&str] = &[
        "rs", "c", "h", "cc", "cpp", "hpp", "cs", "java", "js", "mjs", "ts", "tsx", "jsx", "json",
        "go", "py", "toml", "kt", "swift", "php",
    ];
    EXTENSIONS.iter().any(|e| e.eq_ignore_ascii_case(extension))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum State {
    #[default]
    Normal,
    /// Inside `/* ... */`, nested this deep (Rust nests them).
    Block(u32),
    /// Inside a string that goes over the end of the line.
    Str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Comment,
    Str,
    Number,
    Keyword,
}

/// A coloured run of a line: byte offsets in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

const KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe",
    "use", "where", "while", "class", "def", "import", "from", "function", "var", "null", "int",
    "char", "void", "switch", "case", "default", "do", "new", "this", "try", "catch", "throw",
];

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Colours `line` (no line break) from `state`; the spans are added to `out`
/// and the state at the end of the line is returned.
pub fn lex_line(mut state: State, line: &str, out: &mut Vec<Span>) -> State {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        match state {
            State::Block(depth) => {
                let start = i;
                let depth = scan_block(bytes, &mut i, depth);
                out.push(Span { start, end: i, kind: Kind::Comment });
                state = if depth == 0 { State::Normal } else { State::Block(depth) };
            }
            State::Str => {
                let start = i;
                let closed = scan_string(bytes, &mut i);
                out.push(Span { start, end: i, kind: Kind::Str });
                state = if closed { State::Normal } else { State::Str };
            }
            State::Normal => match bytes[i] {
                b'/' if bytes.get(i + 1) == Some(&b'/') => {
                    out.push(Span { start: i, end: bytes.len(), kind: Kind::Comment });
                    return State::Normal;
                }
                b'#' if i == 0 || bytes[..i].iter().all(u8::is_ascii_whitespace) => {
                    // A `#` line comment (Python, shell, TOML), or Rust's `#[..]`.
                    if bytes.get(i + 1) != Some(&b'[') && bytes.get(i + 1) != Some(&b'!') {
                        out.push(Span { start: i, end: bytes.len(), kind: Kind::Comment });
                        return State::Normal;
                    }
                    i += 1;
                }
                b'/' if bytes.get(i + 1) == Some(&b'*') => {
                    let start = i;
                    i += 2;
                    let depth = scan_block(bytes, &mut i, 1);
                    out.push(Span { start, end: i, kind: Kind::Comment });
                    state = if depth == 0 { State::Normal } else { State::Block(depth) };
                }
                b'"' => {
                    let start = i;
                    i += 1;
                    let closed = scan_string(bytes, &mut i);
                    out.push(Span { start, end: i, kind: Kind::Str });
                    state = if closed { State::Normal } else { State::Str };
                }
                b'\'' => {
                    // A character ('a', '\n') if it closes within a few
                    // bytes; else a lifetime or a quote: left alone.
                    let close = bytes[i + 1..].iter().take(6).position(|&b| b == b'\'');
                    let escaped = bytes.get(i + 1) == Some(&b'\\');
                    match close {
                        Some(n) if escaped || n <= 4 => {
                            out.push(Span { start: i, end: i + n + 2, kind: Kind::Str });
                            i += n + 2;
                        }
                        _ => i += 1,
                    }
                }
                b if b.is_ascii_digit() => {
                    let start = i;
                    while i < bytes.len() && (is_word(bytes[i]) || bytes[i] == b'.') {
                        i += 1;
                    }
                    out.push(Span { start, end: i, kind: Kind::Number });
                }
                b if is_word(b) => {
                    let start = i;
                    while i < bytes.len() && is_word(bytes[i]) {
                        i += 1;
                    }
                    if KEYWORDS.contains(&&line[start..i]) {
                        out.push(Span { start, end: i, kind: Kind::Keyword });
                    }
                }
                _ => i += 1,
            },
        }
    }
    state
}

/// Moves `i` past what is inside a block comment `depth` deep, to after its
/// end if it ends on this line; the depth left.
fn scan_block(bytes: &[u8], i: &mut usize, mut depth: u32) -> u32 {
    while *i < bytes.len() && depth > 0 {
        if bytes[*i] == b'*' && bytes.get(*i + 1) == Some(&b'/') {
            *i += 2;
            depth -= 1;
        } else if bytes[*i] == b'/' && bytes.get(*i + 1) == Some(&b'*') {
            *i += 2;
            depth += 1;
        } else {
            *i += 1;
        }
    }
    depth
}

/// Moves `i` to after the end of a string in `bytes` (past the closing
/// quote) and says whether it closed on this line.
fn scan_string(bytes: &[u8], i: &mut usize) -> bool {
    while *i < bytes.len() {
        match bytes[*i] {
            b'\\' => *i += 2,
            b'"' => {
                *i += 1;
                return true;
            }
            _ => *i += 1,
        }
    }
    *i = bytes.len();
    // A backslash at the end continues the string on the next line, as does
    // an open one (Rust's strings may span lines): both stay `Str`.
    false
}

#[cfg(test)]
mod tests;
