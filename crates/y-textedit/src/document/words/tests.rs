use super::*;

fn view_with(text: &str) -> TextView {
    let mut view = TextView::empty();
    view.type_text(text);
    view.move_doc_start();
    view.rows(20);
    view
}

fn text(view: &mut TextView) -> String {
    String::from_utf8(view.buffer.read(0, 1000)).unwrap()
}

#[test]
fn ctrl_arrows_go_by_word() {
    let mut view = view_with("foo bar_baz, (qux)");
    let mut stops = Vec::new();
    for _ in 0..5 {
        view.move_word_right();
        stops.push(view.caret);
    }
    // After "foo ", at the "," after bar_baz, at "(" after ", ", at "qux",
    // at the ")" after the word.
    assert_eq!(stops, [4, 11, 13, 14, 17]);
    view.move_word_left();
    assert_eq!(view.caret, 14);
    view.move_doc_end();
    view.move_word_left();
    assert_eq!(
        view.caret, 17,
        "the sign after the word is a run of its own"
    );
}

#[test]
fn ctrl_backspace_and_delete_take_a_word() {
    let mut view = view_with("one two three");
    view.move_doc_end();
    view.delete_word_left();
    assert_eq!(text(&mut view), "one two ");
    view.move_doc_start();
    view.delete_word_right();
    assert_eq!(text(&mut view), "two ");
}

#[test]
fn a_double_click_selects_the_word_and_a_triple_click_the_line() {
    let mut view = view_with("alpha beta\ngamma");
    view.select_word_at(0, 7);
    assert_eq!(view.selected_text().as_deref(), Some("beta"));
    view.select_word_at(0, 5);
    assert_eq!(
        view.selected_text().as_deref(),
        Some(" "),
        "a run of spaces"
    );
    view.select_line_at(0);
    assert_eq!(view.selected_text().as_deref(), Some("alpha beta\n"));
}

#[test]
fn shift_click_grows_the_selection_from_the_caret() {
    let mut view = view_with("abcdef");
    view.place_caret(0, 2);
    view.extend_selection_to(0, 5);
    assert_eq!(view.selected_text().as_deref(), Some("cde"));
}

#[test]
fn tab_indents_the_lines_touched_in_one_step_and_shift_tab_takes_it_back() {
    let mut view = view_with("a\nb\nc");
    view.moving(false, TextView::move_right);
    view.moving(true, TextView::move_down);
    assert!(view.indent(false));
    assert_eq!(text(&mut view), "\ta\n\tb\nc");
    assert!(view.selection().is_some(), "the block stays selected");
    assert!(view.indent(true));
    assert_eq!(text(&mut view), "a\nb\nc");
    view.undo();
    assert_eq!(
        text(&mut view),
        "\ta\n\tb\nc",
        "one step undoes the outdent"
    );
    view.undo();
    assert_eq!(text(&mut view), "a\nb\nc", "and one the indent");
}

#[test]
fn an_outdent_takes_a_tab_or_up_to_four_spaces() {
    let mut view = view_with("\ta\n      b\n  c\nd");
    view.select_all();
    assert!(view.indent(true));
    assert_eq!(text(&mut view), "a\n  b\nc\nd");
    view.select_all();
    assert!(view.indent(true));
    assert!(!view.indent(true), "nothing left to take out");
}

#[test]
fn a_tall_block_is_indented_whole_or_not_at_all() {
    let mut view = TextView::empty();
    view.buffer.insert(0, "a\n".repeat(150_000).as_bytes());
    let all = view.buffer.len();
    (view.anchor, view.caret) = (Some(0), all);
    assert!(view.indent(false));
    assert_eq!(view.buffer.len(), all + 150_000);
    assert!(view.indent(true));
    assert_eq!(
        (view.buffer.len(), view.buffer.line_delta()),
        (all, 150_000)
    );

    view.buffer.insert(0, "a\n".repeat(60_000).as_bytes());
    let all = view.buffer.len();
    (view.anchor, view.caret) = (Some(0), all);
    assert!(!view.indent(false));
    assert!(view.take_refused().is_some());
    assert_eq!(view.buffer.len(), all);
}
