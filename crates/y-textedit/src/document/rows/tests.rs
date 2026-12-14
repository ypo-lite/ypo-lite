use super::*;
use crate::control::{Options, WrapIndent};

/// A view of `text` in a window of `width` cells, wrapped or not, painted
/// once, the caret at the start.
fn view(text: &str, width: usize, wrap: bool) -> TextView {
    let mut view = TextView::empty();
    view.set_layout(&Options {
        wrap,
        wrap_indent: WrapIndent::Indent,
        ..Options::default()
    });
    view.set_width(width);
    view.type_text(text);
    view.move_doc_start();
    view.rows(5);
    view
}

fn shown(view: &mut TextView) -> Vec<String> {
    view.rows(5).into_iter().map(|row| row.text).collect()
}

#[test]
fn a_wrapped_line_is_several_rows() {
    let mut view = view("one two three\nfour", 9, true);
    assert_eq!(shown(&mut view), ["one two ", "three", "four"]);
    assert_eq!(view.row_numbers(), [Some(1), None, Some(2)]);
}

#[test]
fn up_and_down_go_by_row() {
    let mut view = view("one two three\nfour", 9, true);
    view.move_right();
    view.move_down();
    assert_eq!(view.caret_offset(), 9, "the second row of the first line");
    view.move_down();
    assert_eq!(view.caret_offset(), 15);
    view.move_up();
    view.move_up();
    assert_eq!(view.caret_offset(), 1);
}

#[test]
fn home_and_end_stop_at_the_row_first() {
    let mut view = view("one two three", 9, true);
    view.move_line_end();
    assert_eq!(view.caret_offset(), 8);
    assert_eq!(
        view.caret_cell(),
        Some((0, 8)),
        "at the end of the first row"
    );
    view.move_line_end();
    assert_eq!(view.caret_offset(), 13, "then the end of the line");
    view.move_line_start();
    assert_eq!(view.caret_offset(), 8);
    assert_eq!(
        view.caret_cell(),
        Some((1, 0)),
        "the start of the second row"
    );
    view.move_line_start();
    assert_eq!(view.caret_offset(), 0);
}

#[test]
fn a_click_and_a_selection_follow_the_rows_and_the_indent() {
    let mut view = view("  one two three", 10, true);
    assert_eq!(shown(&mut view), ["  one two ", "three"]);
    view.start_selection(1, 4);
    assert_eq!(view.caret_offset(), 12, "two cells of indent, then two in");
    assert_eq!(view.caret_cell(), Some((1, 4)));
    view.drag_caret(0, 6);
    assert_eq!(view.selection(), Some((6, 12)));
    assert_eq!(view.selection_columns(0), Some((6, 10)));
    assert_eq!(view.selection_columns(1), Some((2, 4)));
    view.place_caret(0, 99);
    assert_eq!(
        view.caret_cell(),
        Some((0, 10)),
        "past a row's end stays on it"
    );
}

#[test]
fn the_caret_stays_in_view_in_a_line_taller_than_the_window() {
    let mut view = view(&"word ".repeat(30), 6, true);
    view.move_doc_end();
    let rows = shown(&mut view);
    assert_eq!(view.caret_cell().map(|c| c.0), Some(rows.len() - 1));
    assert!(view.top_byte() > 0, "the top is inside the line");
    view.scroll_lines(-99);
    assert_eq!(view.top_byte(), 0);
}

#[test]
fn without_wrapping_the_text_scrolls_across_to_the_caret() {
    let long: String = ('a'..='z').collect();
    let mut view = view(&format!("{long}\nab"), 10, false);
    assert!(view.wider_than_shown());
    view.move_line_end();
    let rows = view.rows(5);
    assert!(rows[0].text.ends_with('z') && rows[0].x == 0);
    let (row, cell) = view.caret_cell().expect("in view");
    assert!(row == 0 && cell < 10);
    assert_eq!(rows[1].text, "", "the short line is off to the left");
    view.move_line_start();
    assert_eq!(view.rows(5)[0].text, long[..11]);
    view.scroll_columns(100);
    assert_eq!(view.rows(5)[0].text, long[17..], "not past the widest line");
}

#[test]
fn a_tab_cut_by_the_left_edge_starts_before_it() {
    let mut view = view("\tx0123456789", 8, false);
    view.scroll_columns(3);
    let rows = view.rows(5);
    assert_eq!(rows[0].x, -3);
    view.place_caret(0, 0);
    assert_eq!(view.caret_offset(), 1, "the second half of the tab");
    view.move_line_start();
    assert_eq!(view.rows(5)[0].x, 0, "back to the start");
}
