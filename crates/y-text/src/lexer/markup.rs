//! XML and HTML: the names of the tags, the values of the attributes, the
//! comments. Text and attributes' names are left plain.

use super::{Kind, Span, State};

const OPEN: &[u8] = b"<!--";
const CLOSE: &[u8] = b"-->";

pub(super) fn lex_line(mut state: State, line: &str, out: &mut Vec<Span>) -> State {
    let bytes = line.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let start = at;
        let (kind, next) = match state {
            State::Block(_) => (Some(Kind::Comment), comment(bytes, &mut at)),
            State::TagStr(quote) => (Some(Kind::Str), value(bytes, &mut at, quote)),
            State::Tag => match bytes[at] {
                b'>' => {
                    at += 1;
                    (None, State::Normal)
                }
                quote @ (b'"' | b'\'') => {
                    at += 1;
                    (Some(Kind::Str), value(bytes, &mut at, quote))
                }
                _ => {
                    at += 1;
                    (None, State::Tag)
                }
            },
            _ if bytes[at..].starts_with(OPEN) => {
                at += OPEN.len();
                (Some(Kind::Comment), comment(bytes, &mut at))
            }
            _ if bytes[at] == b'<' => {
                // The mark, and what follows it as a name.
                at += 1;
                while bytes
                    .get(at)
                    .is_some_and(|b| matches!(b, b'/' | b'?' | b'!'))
                {
                    at += 1;
                }
                let named = at;
                while bytes
                    .get(at)
                    .is_some_and(|&b| b.is_ascii_alphanumeric() || b"-_:.".contains(&b))
                {
                    at += 1;
                }
                if at > named {
                    out.push(Span {
                        start: named,
                        end: at,
                        kind: Kind::Keyword,
                    });
                    (None, State::Tag)
                } else {
                    (None, State::Normal)
                }
            }
            _ => {
                at += 1;
                (None, State::Normal)
            }
        };
        if let Some(kind) = kind {
            out.push(Span {
                start,
                end: at,
                kind,
            });
        }
        state = next;
    }
    state
}

fn comment(bytes: &[u8], at: &mut usize) -> State {
    while *at < bytes.len() {
        if bytes[*at..].starts_with(CLOSE) {
            *at += CLOSE.len();
            return State::Normal;
        }
        *at += 1;
    }
    State::Block(1)
}

fn value(bytes: &[u8], at: &mut usize, quote: u8) -> State {
    while *at < bytes.len() {
        *at += 1;
        if bytes[*at - 1] == quote {
            return State::Tag;
        }
    }
    State::TagStr(quote)
}
