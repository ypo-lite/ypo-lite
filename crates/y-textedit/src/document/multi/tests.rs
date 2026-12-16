use super::*;

fn view_with(text: &str) -> TextView {
    let mut view = TextView::empty();
    view.type_text(text);
    view.move_doc_start();
    view.rows(10);
    view
}

fn text(view: &mut TextView) -> String {
    let text = String::from_utf8_lossy(&view.buffer.read(0, 1000)).into_owned();
    view.rows(10);
    text
}

#[test]
fn typing_down_a_column_changes_every_line_as_one_step() {
    let mut view = view_with("one two\nab\nthree four");
    view.start_column(0, 4);
    view.drag_column(2, 4);
    assert!(view.is_column());
    view.type_text("X");
    view.type_text("Y");
    assert_eq!(
        text(&mut view),
        "one XYtwo\nabXY\nthreXYe four",
        "a short line at its end"
    );
    assert_eq!(view.caret_count(), 3);
    view.backspace();
    assert_eq!(text(&mut view), "one Xtwo\nabX\nthreXe four");
    view.undo();
    view.undo();
    assert_eq!(text(&mut view), "one two\nab\nthree four");
    assert!(!view.is_multi(), "an undo leaves one caret");
}

#[test]
fn a_rectangle_is_copied_cut_and_pasted_a_line_each() {
    let mut view = view_with("abcd\nefgh\nij");
    view.start_column(0, 1);
    view.drag_column(2, 3);
    assert_eq!(view.selected_text().as_deref(), Some("bc\r\nfg\r\nj"));
    assert_eq!(view.carets_on(1).selected, [(1, 3)]);
    assert!(view.delete_selection());
    assert_eq!(text(&mut view), "ad\neh\ni");
    view.type_pasted("1\n2\n3\n");
    assert_eq!(text(&mut view), "a1d\ne2h\ni3");
    view.type_pasted("-");
    assert_eq!(text(&mut view), "a1-d\ne2-h\ni3-");
}

#[test]
fn alt_shift_click_makes_a_column_from_the_caret() {
    let mut view = view_with("abcdef\nabcdef\nabcdef");
    view.place_caret(0, 1);
    view.extend_column(1, 5);
    // Again: the first corner stays.
    view.extend_column(2, 4);
    view.type_text("-");
    assert_eq!(text(&mut view), "a-ef\na-ef\na-ef");
}

#[test]
fn the_arrows_grow_a_column_from_the_caret() {
    let mut view = view_with("abc\ndef\nghi");
    view.moving(false, TextView::move_right);
    view.grow_column(Direction::Down);
    view.grow_column(Direction::Down);
    view.grow_column(Direction::Down);
    view.grow_column(Direction::Right);
    view.type_text("_");
    assert_eq!(text(&mut view), "a_c\nd_f\ng_i");
}

#[test]
fn the_next_occurrence_of_the_word_gets_a_caret() {
    let mut view = view_with("count = counter + count;\ncount");
    view.select_next();
    assert_eq!(view.selection(), Some((0, 5)));
    view.select_next();
    view.select_next();
    assert_eq!(view.caret_count(), 3);
    view.select_next();
    assert_eq!(view.caret_count(), 3, "no more: `counter` is another word");
    view.type_text("n");
    assert_eq!(text(&mut view), "n = counter + n;\nn");
}

#[test]
fn carets_move_together_and_meet() {
    let mut view = view_with("ab\ncd");
    view.add_caret(1, 0);
    assert_eq!(view.caret_count(), 2);
    view.moving(false, TextView::move_line_end);
    view.type_text("!");
    assert_eq!(text(&mut view), "ab!\ncd!");
    view.moving(true, TextView::move_left);
    assert_eq!(view.selected_text().as_deref(), Some("!\r\n!"));
    assert!(view.collapse(true));
    view.moving(false, TextView::move_line_start);
    view.moving(false, TextView::move_left);
    view.moving(false, TextView::move_doc_start);
    assert_eq!(view.caret_count(), 1, "two carets at one place are one");
}

#[test]
fn a_click_on_a_caret_takes_it_away_and_a_plain_one_all() {
    let mut view = view_with("abc\nabc");
    view.add_caret(1, 1);
    view.add_caret(1, 2);
    assert_eq!(view.caret_count(), 3);
    view.add_caret(1, 1);
    assert_eq!(view.caret_count(), 2);
    view.place_caret(0, 1);
    assert!(!view.is_multi());
}

#[test]
fn a_column_too_tall_is_refused() {
    let mut view = view_with(&"x\n".repeat(MAX_CARETS + 5));
    view.start_column(0, 0);
    let mut column = view.column().unwrap();
    column.head.line = view.buffer.len();
    view.take_column(column);
    view.type_text("y");
    assert!(view.take_refused().is_some());
    assert_eq!(
        view.buffer.len(),
        2 * (MAX_CARETS as u64 + 5),
        "nothing was typed"
    );
}
