use super::*;

fn lex(state: State, line: &str) -> (Vec<(&str, Kind)>, State) {
    let mut spans = Vec::new();
    let end = lex_line(state, line, &mut spans);
    (spans.iter().map(|s| (&line[s.start..s.end], s.kind)).collect(), end)
}

#[test]
fn keywords_numbers_strings_and_comments() {
    let (spans, end) = lex(State::Normal, r#"let x = 42; // answer "no""#);
    assert_eq!(
        spans,
        vec![
            ("let", Kind::Keyword),
            ("42", Kind::Number),
            (r#"// answer "no""#, Kind::Comment)
        ]
    );
    assert_eq!(end, State::Normal);
}

#[test]
fn a_word_that_holds_a_keyword_is_not_one() {
    assert_eq!(lex(State::Normal, "letter fnord").0, vec![]);
}

#[test]
fn block_comments_nest_and_go_over_lines() {
    let (spans, end) = lex(State::Normal, "a /* b /* c");
    assert_eq!(spans, vec![("/* b /* c", Kind::Comment)]);
    assert_eq!(end, State::Block(2));
    let (spans, end) = lex(end, "d */ e */ fn");
    assert_eq!(spans, vec![("d */ e */", Kind::Comment), ("fn", Kind::Keyword)]);
    assert_eq!(end, State::Normal);
}

#[test]
fn strings_with_escapes_and_over_lines() {
    let (spans, end) = lex(State::Normal, r#"s("a\"b", "open"#);
    assert_eq!(spans, vec![(r#""a\"b""#, Kind::Str), (r#""open"#, Kind::Str)]);
    assert_eq!(end, State::Str);
    let (spans, end) = lex(end, r#"rest" if"#);
    assert_eq!(spans, vec![(r#"rest""#, Kind::Str), ("if", Kind::Keyword)]);
    assert_eq!(end, State::Normal);
}

#[test]
fn characters_and_lifetimes() {
    let (spans, _) = lex(State::Normal, r"fn f<'a>(c: char) { 'x'; '\n'; }");
    let kinds: Vec<_> = spans.iter().filter(|(_, k)| *k == Kind::Str).collect();
    assert_eq!(kinds, vec![&("'x'", Kind::Str), &(r"'\n'", Kind::Str)]);
}

#[test]
fn a_hash_comment_but_not_a_rust_attribute() {
    assert_eq!(lex(State::Normal, "# note").0, vec![("# note", Kind::Comment)]);
    assert_eq!(lex(State::Normal, "#[derive(Debug)]").0, vec![]);
}
