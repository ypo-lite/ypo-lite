use super::*;

fn lex_as<'a>(extension: &str, state: State, line: &'a str) -> (Vec<(&'a str, Kind)>, State) {
    let mut spans = Vec::new();
    let end = lex_line(syntax_of(extension).unwrap(), state, line, &mut spans);
    (
        spans
            .iter()
            .map(|s| (&line[s.start..s.end], s.kind))
            .collect(),
        end,
    )
}

fn lex(state: State, line: &str) -> (Vec<(&str, Kind)>, State) {
    lex_as("rs", state, line)
}

use Kind::{Code, Comment, Emphasis, Heading, Keyword, Link, Number, Str, Strong, StrongEmphasis};

#[test]
fn keywords_numbers_strings_and_comments() {
    let (spans, end) = lex(State::Normal, r#"let x = 42; // answer "no""#);
    assert_eq!(
        spans,
        vec![
            ("let", Keyword),
            ("42", Number),
            (r#"// answer "no""#, Comment)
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
    assert_eq!(spans, vec![("/* b /* c", Comment)]);
    assert_eq!(end, State::Block(2));
    let (spans, end) = lex(end, "d */ e */ fn");
    assert_eq!(spans, vec![("d */ e */", Comment), ("fn", Keyword)]);
    assert_eq!(end, State::Normal);
}

#[test]
fn strings_with_escapes_and_over_lines() {
    let (spans, end) = lex(State::Normal, r#"s("a\"b", "open"#);
    assert_eq!(spans, vec![(r#""a\"b""#, Str), (r#""open"#, Str)]);
    assert_eq!(end, State::Str(b'"'));
    let (spans, end) = lex(end, r#"rest" if"#);
    assert_eq!(spans, vec![(r#"rest""#, Str), ("if", Keyword)]);
    assert_eq!(end, State::Normal);
    // Not in C: a string left open ends with its line.
    assert_eq!(lex_as("c", State::Normal, r#""open"#).1, State::Normal);
}

#[test]
fn characters_and_lifetimes() {
    let (spans, _) = lex(State::Normal, r"fn f<'a>(c: char) { 'x'; '\n'; }");
    let strings: Vec<_> = spans.iter().filter(|(_, k)| *k == Str).collect();
    assert_eq!(strings, vec![&("'x'", Str), &(r"'\n'", Str)]);
    assert_eq!(
        lex_as("js", State::Normal, "'a long one'").0,
        vec![("'a long one'", Str)]
    );
}

#[test]
fn a_hash_is_a_comment_only_where_the_language_says() {
    assert_eq!(
        lex_as("py", State::Normal, "# note").0,
        vec![("# note", Comment)]
    );
    assert_eq!(lex(State::Normal, "#[derive(Debug)]").0, vec![]);
    assert_eq!(
        lex_as("c", State::Normal, "#include <x.h>").0,
        vec![("#include", Keyword)]
    );
    assert_eq!(
        lex_as("sh", State::Normal, "echo $# # n").0,
        vec![("echo", Keyword), ("# n", Comment)]
    );
    assert_eq!(lex_as("py", State::Normal, "a // 2").0, vec![("2", Number)]);
}

#[test]
fn three_quotes_hold_lines() {
    let (spans, end) = lex_as("py", State::Normal, r#"x = """a "b""#);
    assert_eq!(spans, vec![(r#""""a "b""#, Str)]);
    let (spans, end) = lex_as("py", end, r#"c""" or"#);
    assert_eq!(
        (spans, end),
        (vec![(r#"c""""#, Str), ("or", Keyword)], State::Normal)
    );
}

#[test]
fn tags_values_and_comments_of_markup() {
    let (spans, end) = lex_as("xml", State::Normal, r#"<a href="x">it's</a> <!-- c"#);
    assert_eq!(
        spans,
        vec![
            ("a", Keyword),
            (r#""x""#, Str),
            ("a", Keyword),
            ("<!-- c", Comment)
        ]
    );
    let (spans, end) = lex_as("xml", end, "d --><key");
    assert_eq!(
        (spans, end),
        (vec![("d -->", Comment), ("key", Keyword)], State::Tag)
    );
    let (spans, end) = lex_as("html", end, r#" name="y"/>"#);
    assert_eq!((spans, end), (vec![(r#""y""#, Str)], State::Normal));
}

#[test]
fn keys_and_sections() {
    assert_eq!(
        lex_as("yml", State::Normal, "  - name: don't # no").0,
        vec![("name", Keyword), ("# no", Comment)]
    );
    assert_eq!(lex_as("yml", State::Normal, "http://x").0, vec![]);
    assert_eq!(
        lex_as("ini", State::Normal, "[main]").0,
        vec![("[main]", Keyword)]
    );
    assert_eq!(
        lex_as("ini", State::Normal, "path=C:\\a;b").0,
        vec![("path", Keyword)],
        "a semicolon in a value is not a comment"
    );
    assert_eq!(
        lex_as("toml", State::Normal, r#"opt-level = "z" # s"#).0,
        vec![("opt-level ", Keyword), (r#""z""#, Str), ("# s", Comment)]
    );
}

#[test]
fn the_scripts_of_windows_and_sql() {
    assert_eq!(
        lex_as("ps1", State::Normal, r#"If ($p -eq "C:\") <# a #>"#).0,
        vec![("If", Keyword), (r#""C:\""#, Str), ("<# a #>", Comment)]
    );
    assert_eq!(
        lex_as("bat", State::Normal, "  rem note").0,
        vec![("rem note", Comment)]
    );
    assert_eq!(lex_as("bat", State::Normal, "remove x").0, vec![]);
    assert_eq!(
        lex_as("sql", State::Normal, "SELECT 'it''s' -- n").0,
        vec![
            ("SELECT", Keyword),
            ("'it'", Str),
            ("'s'", Str),
            ("-- n", Comment)
        ]
    );
}

#[test]
fn markdown_colours_its_marks_and_leaves_the_text() {
    let md = |line| lex_as("md", State::Normal, line).0;
    assert_eq!(md("## A *title*"), vec![("## A *title*", Heading)]);
    assert_eq!(
        md("- [x] see [it](u) and `a*b`"),
        vec![
            ("-", Number),
            ("[x]", Number),
            ("[it]", Link),
            ("(u)", Str),
            ("`a*b`", Code)
        ]
    );
    assert_eq!(
        md("> **bold** a * b snake_case"),
        vec![
            (">", Number),
            ("**", Number),
            ("bold", Strong),
            ("**", Number)
        ]
    );
    assert_eq!(
        md("*a `c` **b***x"),
        vec![
            ("*", Number),
            ("a ", Emphasis),
            ("`c`", Code),
            (" ", Emphasis),
            ("**", Number),
            ("b", StrongEmphasis),
            ("***", Number)
        ]
    );
    assert_eq!(md("a **open"), vec![("**", Number)], "never closed: plain");
    assert_eq!(md(r"it's 12 \* fn"), vec![]);
    assert_eq!(md("---"), vec![("---", Number)]);
}

#[test]
fn a_fence_and_a_comment_go_over_lines() {
    let (spans, end) = lex_as("md", State::Normal, "``` text");
    assert_eq!(spans, vec![("``` text", Code)]);
    let (spans, end) = lex_as("md", end, "# not a title");
    assert!(matches!(end, State::Fence(_)));
    assert_eq!(
        spans,
        vec![("# not a title", Code)],
        "no language: one colour"
    );
    assert_eq!(lex_as("md", end, "```").1, State::Normal);
    // The code of a language it knows, and what it leaves open.
    let (_, end) = lex_as("md", State::Normal, "~~~~ rust");
    let (spans, end) = lex_as("md", end, "let x = 1; /* a");
    assert_eq!(
        spans,
        vec![("let", Keyword), ("1", Number), ("/* a", Comment)]
    );
    let (spans, end) = lex_as("md", end, "~~~ */ fn");
    assert_eq!(
        spans,
        vec![("~~~ */", Comment), ("fn", Keyword)],
        "too short to close"
    );
    assert_eq!(lex_as("md", end, "~~~~").1, State::Normal);
    let (_, end) = lex_as("md", State::Normal, "a <!-- b");
    assert_eq!(lex_as("md", end, "c --> d").0, vec![("c -->", Comment)]);
}

#[test]
fn css_colours_its_properties() {
    assert_eq!(
        lex_as("css", State::Normal, "a:hover { font-size: 12px; }").0,
        vec![("font-size", Keyword), ("12px", Number)]
    );
}
