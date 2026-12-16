use std::sync::atomic::AtomicBool;

use super::super::{all, count, find_next, find_previous, replacements};
use super::*;
use crate::buffer::Buffer;

fn text(of: &str) -> Buffer {
    let mut buffer = Buffer::empty();
    buffer.insert(0, of.as_bytes());
    buffer
}

fn query(pattern: &str) -> Query {
    Query::regex(pattern, false, false).unwrap().unwrap()
}

fn found(of: &str, query: &Query) -> Vec<(u64, u64)> {
    let mut buffer = text(of);
    let whole = (0, buffer.len());
    let all = all(&mut buffer, query, whole, 1000, &AtomicBool::new(false));
    all.unwrap()
        .unwrap()
        .iter()
        .map(|m| (m.start, m.end))
        .collect()
}

fn replaced(of: &str, query: &Query, with: &str) -> String {
    let mut buffer = text(of);
    let whole = (0, buffer.len());
    let edits = replacements(
        &mut buffer,
        query,
        whole,
        (with, "\r\n"),
        1000,
        &AtomicBool::new(false),
    );
    buffer.replace_each(&edits.unwrap().unwrap(), (0, 0), false);
    String::from_utf8(buffer.read(0, 1 << 20)).unwrap()
}

#[test]
fn line_ends_and_breaks_are_those_of_either_kind() {
    assert_eq!(
        found("ab\r\nab\nab", &query("^ab$")),
        [(0, 2), (4, 6), (7, 9)]
    );
    assert_eq!(found("{\r\n}\n{\n}", &query(r"\{\n\}")), [(0, 4), (5, 8)]);
    // In a class it stays one byte: the `\r` is not one.
    assert_eq!(found("a\r\nb", &query(r"[^\n]+")), [(0, 2), (3, 4)]);
    assert_eq!(found("Été ÉTÉ", &query("été")), [(0, 5), (6, 11)]);
}

#[test]
fn empty_matches_are_found_once_each() {
    assert_eq!(found("a\nb\n", &query("^")), [(0, 0), (2, 2), (4, 4)]);
    assert_eq!(found("a\nb", &query("$")), [(1, 1), (3, 3)]);
    assert_eq!(found("xxa", &query("x*")), [(0, 2), (3, 3)]);
    assert_eq!(
        replaced("a\r\n\r\nb", &query("^"), "// "),
        "// a\r\n// \r\n// b"
    );
}

#[test]
fn a_replacement_takes_the_groups() {
    let pairs = query(r"(?<key>\w+)=(\w+)");
    assert_eq!(replaced("a=1;b=2", &pairs, "$2=${key}"), "1=a;2=b");
    assert_eq!(
        replaced("a=1", &pairs, r"$0\n$$\t$10\q$"),
        "a=1\r\n$\ta0\\q$"
    );
}

#[test]
fn whole_words_and_a_broken_pattern() {
    let word = Query::regex("ca.", false, true).unwrap().unwrap();
    assert_eq!(found("cat scat cats (car)", &word), [(0, 3), (15, 18)]);
    assert!(Query::regex("a)(b", false, true).is_err());
    assert_eq!(
        Query::regex("(", false, false).unwrap_err(),
        "unclosed group"
    );
    assert_eq!(Query::regex("", false, false), Ok(None));
}

#[test]
fn matches_are_found_round_the_chunks_and_backwards() {
    let long = format!(
        "{}needle 42\n{}needle 7\n",
        "x\n".repeat(200_000),
        "y\n".repeat(200_000)
    );
    let mut buffer = text(&long);
    let whole = (0, buffer.len());
    let cancel = AtomicBool::new(false);
    let query = query(r"needle \d+$");
    let first = find_next(&mut buffer, &query, whole, 0, &cancel)
        .unwrap()
        .unwrap();
    let last = find_previous(&mut buffer, &query, whole, whole.1, &cancel)
        .unwrap()
        .unwrap();
    assert_eq!((first.0, first.1 - first.0), (400_000, 9));
    assert_eq!(last.1 - last.0, 8);
    let round = find_previous(&mut buffer, &query, whole, first.0, &cancel).unwrap();
    assert_eq!(round, Some(last));
    assert_eq!(
        count(&mut buffer, &query, whole, last.0, &cancel),
        Some((2, 2))
    );
}

#[test]
fn a_match_too_long_is_passed_over() {
    let long = format!("{}\nend\n", "a".repeat(200_000));
    assert_eq!(found(&long, &query("^a+$|^end$")), [(200_001, 200_004)]);
}

#[test]
fn a_selection_is_not_left() {
    let mut buffer = text("one two\nthree");
    let cancel = AtomicBool::new(false);
    let found = all(&mut buffer, &query(r"\w+"), (0, 6), 10, &cancel)
        .unwrap()
        .unwrap();
    assert_eq!(found.len(), 1, "a word the selection cuts is not one");
    let starts = all(&mut buffer, &query("^"), (0, 8), 10, &cancel)
        .unwrap()
        .unwrap();
    assert_eq!(starts.len(), 1, "the line after the selection is not in it");
}
