use super::*;

/// A view of `text` with the caret at `caret`.
fn view(text: &str, caret: u64) -> TextView {
    let mut view = TextView::empty();
    view.type_text(text);
    view.caret = caret;
    view.buffer.break_typing();
    view.rows(10);
    view
}

fn text(view: &mut TextView) -> String {
    let bytes = view.buffer.read(0, view.buffer.len() as usize);
    String::from_utf8(bytes).expect("UTF-8")
}

/// `command` gives `expected`, and one undo gives the text and the caret back.
fn check(from: &str, caret: u64, command: impl Fn(&mut TextView), expected: &str, at: u64) {
    let mut view = view(from, caret);
    command(&mut view);
    assert_eq!(
        (text(&mut view).as_str(), view.caret),
        (expected, at),
        "{from:?}"
    );
    view.undo();
    assert_eq!(
        (text(&mut view).as_str(), view.caret),
        (from, caret),
        "undone"
    );
    view.redo();
    assert_eq!(
        (text(&mut view).as_str(), view.caret),
        (expected, at),
        "redone"
    );
}

#[test]
fn a_line_moves_up_and_down_with_its_break() {
    let up = |v: &mut TextView| assert!(v.move_lines(true));
    let down = |v: &mut TextView| assert!(v.move_lines(false));
    check("a\nbb\nc\n", 3, up, "bb\na\nc\n", 1);
    check("a\nbb\nc\n", 3, down, "a\nc\nbb\n", 5);
    // The last line has no break, before and after.
    // (A new document types CRLF.)
    check("a\nbb", 3, up, "bb\r\na", 1);
    check("a\r\nbb\r\nc", 4, down, "a\r\nc\r\nbb", 7);
    let mut first = view("a\nb", 0);
    assert!(!first.move_lines(true));
    let mut last = view("a\nb", 2);
    assert!(!last.move_lines(false));
}

#[test]
fn a_selection_of_lines_moves_as_one() {
    let mut view = view("a\nb\nc\nd\n", 0);
    view.anchor = Some(2);
    view.caret = 6;
    assert!(view.move_lines(true));
    assert_eq!(text(&mut view), "b\nc\na\nd\n");
    assert_eq!(view.selection(), Some((0, 4)));
}

#[test]
fn deleting_a_line_keeps_the_column() {
    let delete = |v: &mut TextView| assert!(v.delete_lines());
    check("abc\ndef\nghi", 6, delete, "abc\nghi", 6);
    check("abc\ndef", 5, delete, "abc", 1);
    check("abc", 2, delete, "", 0);
}

#[test]
fn joining_takes_the_next_line() {
    let join = |v: &mut TextView| assert_eq!(v.join_lines(), Edited::Changed);
    check("one \n  two\nthree", 1, join, "one two\nthree", 3);
    let mut last = view("a\nb", 2);
    assert_eq!(last.join_lines(), Edited::Same);
}

#[test]
fn a_rewrite_takes_the_whole_text_or_the_lines_selected() {
    let sort = |v: &mut TextView| assert_eq!(v.rewrite_lines(Rewrite::Sort), Edited::Changed);
    check("c\nbb\na\n", 3, sort, "a\nbb\nc\n", 3);
    let mut some = view("z\ny\nx\n", 0);
    some.anchor = Some(2);
    some.caret = 5;
    assert_eq!(some.rewrite_lines(Rewrite::Sort), Edited::Changed);
    assert_eq!(text(&mut some), "z\nx\ny\n");
    assert_eq!(some.selection(), Some((2, 6)));
    assert_eq!(
        some.rewrite_lines(Rewrite::Sort),
        Edited::Same,
        "sorted already"
    );
}

#[test]
fn the_case_is_of_the_selection_or_the_word() {
    let upper = |v: &mut TextView| assert_eq!(v.change_case(true), Edited::Changed);
    check("one two", 5, upper, "one TWO", 5);
    check("one two", 7, upper, "one TWO", 7);
}

#[test]
fn enter_keeps_the_indent_as_far_as_the_caret() {
    let enter = |v: &mut TextView| v.type_break(true);
    check("\t  ab", 5, enter, "\t  ab\r\n\t  ", 10);
    check("    ab", 2, enter, "  \r\n    ab", 6);
    check("  ab", 4, |v| v.type_break(false), "  ab\r\n", 6);
}

#[test]
fn a_selection_is_moved_or_copied_where_it_is_dropped() {
    let mut view = view("one two three", 0);
    view.anchor = Some(0);
    view.caret = 4;
    assert!(!view.drop_selection(2, false), "onto itself");
    assert!(view.drop_selection(8, false));
    assert_eq!(text(&mut view), "two one three");
    assert_eq!(view.selection(), Some((4, 8)));
    assert!(view.drop_selection(0, false));
    assert_eq!(text(&mut view), "one two three");
    assert!(view.drop_selection(13, true));
    assert_eq!(text(&mut view), "one two threeone ");
    view.undo();
    assert_eq!(text(&mut view), "one two three");
}
