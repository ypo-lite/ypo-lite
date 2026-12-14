use super::*;
use crate::buffer::Buffer;

fn text(content: &str) -> Buffer {
    let mut buffer = Buffer::empty();
    buffer.insert(0, content.as_bytes());
    buffer
}

fn query(needle: &str) -> Query {
    Query::new(needle, false, false).unwrap()
}

fn go() -> AtomicBool {
    AtomicBool::new(false)
}

fn whole(buffer: &Buffer) -> (u64, u64) {
    (0, buffer.len())
}

#[test]
fn case_matters_only_when_asked() {
    let line = "Été ETE été".as_bytes();
    assert_eq!(query("été").matches_in(line).len(), 2);
    let exact = Query::new("été", true, false).unwrap();
    assert_eq!(exact.matches_in(line), [(10, 15)]);
    assert_eq!(Query::new("", false, false), None);
}

#[test]
fn a_whole_word_has_no_letter_on_either_side() {
    let word = Query::new("cat", false, true).unwrap();
    let line = "cat concat cat_ écat (Cat)".as_bytes();
    assert_eq!(word.matches_in(line).len(), 2);
}

#[test]
fn next_and_previous_go_round_the_range() {
    let mut buffer = text("ab ab ab");
    let (q, range) = (query("ab"), whole(&buffer));
    let next = |b: &mut Buffer, from| find_next(b, &q, range, from, &go()).unwrap();
    assert_eq!(next(&mut buffer, 1), Some((3, 5)));
    assert_eq!(next(&mut buffer, 7), Some((0, 2)), "round again");
    let previous = |b: &mut Buffer, from| find_previous(b, &q, range, from, &go()).unwrap();
    assert_eq!(previous(&mut buffer, 6), Some((3, 5)));
    assert_eq!(previous(&mut buffer, 0), Some((6, 8)), "round again");
    assert_eq!(count(&mut buffer, &q, range, 3, &go()), Some((2, 3)));
    let none = find_next(&mut buffer, &query("z"), range, 0, &go()).unwrap();
    assert_eq!(none, None);
}

#[test]
fn a_range_keeps_the_matches_inside_it() {
    let mut buffer = text("ab ab ab");
    let found = count(&mut buffer, &query("ab"), (1, 7), 3, &go());
    assert_eq!(found, Some((1, 1)));
}

#[test]
fn a_match_across_two_windows_is_found_once() {
    let mut content = "x".repeat(CHUNK as usize - 2);
    content.push_str("needle");
    content.push_str(&"x".repeat(100));
    let mut buffer = text(&content);
    let (q, range) = (query("needle"), whole(&buffer));
    let at = CHUNK - 2;
    assert_eq!(count(&mut buffer, &q, range, 0, &go()), Some((1, 1)));
    let back = find_previous(&mut buffer, &q, range, range.1, &go()).unwrap();
    assert_eq!(back, Some((at, at + 6)));
}

#[test]
fn all_matches_come_with_the_breaks_between_them() {
    let mut buffer = text("a\n\na\na");
    let range = whole(&buffer);
    let found = all(&mut buffer, &query("a"), range, 10, &go())
        .unwrap()
        .unwrap();
    let breaks: Vec<u64> = found.iter().map(|m| m.breaks_before).collect();
    assert_eq!(breaks, [0, 2, 1]);
    assert_eq!(all(&mut buffer, &query("a"), range, 2, &go()), Some(None));
}

#[test]
fn a_line_is_found_by_its_number() {
    let mut buffer = text("one\ntwo\nthree");
    let at = |b: &mut Buffer, n| line_start(b, n, &go()).unwrap();
    assert_eq!(at(&mut buffer, 1), 0);
    assert_eq!(at(&mut buffer, 3), 8);
    assert_eq!(at(&mut buffer, 99), 8, "the last one");
}

#[test]
fn a_cancelled_search_answers_nothing() {
    let mut buffer = text("ab");
    let range = whole(&buffer);
    let stop = AtomicBool::new(true);
    assert_eq!(find_next(&mut buffer, &query("a"), range, 0, &stop), None);
}
