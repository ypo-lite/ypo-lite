use super::*;
use crate::document::BinaryView;
use y_text::search::Query;

/// A binary file of `size` bytes, each the low byte of its offset, with ten
/// rows shown.
fn view_of(name: &str, size: usize) -> TextView {
    let path = std::env::temp_dir().join(format!("y-textedit-hex-{}-{name}", std::process::id()));
    let bytes: Vec<u8> = (0..size).map(|i| i as u8).collect();
    std::fs::write(&path, bytes).unwrap();
    let mut view = TextView::open(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    view.hex_rows(10);
    view
}

#[test]
fn a_row_is_the_offset_the_digits_and_the_characters() {
    assert_eq!(hex_text(&[0x4D, 0x5A, 0, 0xFF]), "4D 5A 00 FF");
    let full: Vec<u8> = (0..16).collect();
    assert_eq!(
        hex_text(&full),
        "00 01 02 03 04 05 06 07  08 09 0A 0B 0C 0D 0E 0F"
    );
    assert_eq!(ascii_text(b"MZ\0\x90 ~\x7F"), "MZ\u{B7}\u{B7} ~\u{B7}");

    let layout = Layout {
        digits: 8,
        plain: false,
    };
    assert_eq!((layout.hex_cell(0), layout.hex_cell(8)), (10, 35));
    assert_eq!(
        layout.hex_cell(8) - layout.hex_cell(0),
        hex_text(&full).find("08").unwrap()
    );
    assert_eq!((layout.ascii_cell(0), layout.cells()), (60, 76));
    for col in 0..16 {
        assert_eq!(layout.column_at(layout.hex_cell(col)), col);
        assert_eq!(layout.column_at(layout.hex_cell(col) + 1), col);
        assert_eq!(layout.column_at(layout.ascii_cell(col)), col);
    }
    assert_eq!((layout.column_at(0), layout.column_at(200)), (0, 15));
}

#[test]
fn rows_scroll_by_arithmetic_and_the_thumb_reaches_both_ends() {
    // 101 rows, the last of one byte.
    let mut view = view_of("scroll.bin", 1601);
    assert!(view.shows_bytes());
    assert_eq!(view.hex_rows(10)[0].bytes.len(), 16);
    view.scroll_lines(3);
    assert_eq!(view.top_byte(), 48);
    view.scroll_to_fraction(1.0);
    let rows = view.hex_rows(10);
    assert_eq!((rows.len(), rows[9].at, rows[9].bytes.len()), (10, 1600, 1));
    assert_eq!(view.fraction(), 1.0);
    view.scroll_lines(1000);
    assert_eq!(view.top_byte(), 1600, "the last row at the top at most");
    view.scroll_lines(-1000);
    assert_eq!((view.top_byte(), view.fraction()), (0, 0.0));
    view.scroll_to_byte(100);
    assert_eq!(view.top_byte(), 96);
}

#[test]
fn the_caret_stays_in_sight() {
    let mut view = view_of("caret.bin", 1600);
    view.move_doc_end();
    assert_eq!(view.top_byte(), 1440, "the last row at the bottom");
    assert_eq!(
        view.hex_row_of(view.caret_offset()),
        99,
        "after the last byte, on its row"
    );
    view.hex_to(17);
    assert_eq!(view.top_byte(), 16);
    view.go_back(40, 33);
    assert_eq!(
        (view.caret_offset(), view.top_byte()),
        (40, 32),
        "a row's start"
    );
}

#[test]
fn a_drag_selects_both_bytes_it_goes_between() {
    let mut view = view_of("select.bin", 64);
    let from = view.hex_press(5, false, false);
    view.hex_drag(from, 5);
    assert_eq!(view.selection(), None, "a click");
    view.hex_drag(from, 7);
    assert_eq!(view.selection(), Some((5, 8)));
    view.hex_drag(from, 2);
    assert_eq!(view.selection(), Some((2, 6)));
    assert_eq!(
        view.hex_press(9, false, true),
        5,
        "Shift+click grows from where it was"
    );
    assert_eq!(view.selection(), Some((5, 10)));
    assert_eq!(view.hex_selected(0), Some((5, 10)));
    assert_eq!(view.hex_selected(16), None);
}

#[test]
fn a_match_is_marked_over_two_rows_and_shown() {
    let mut view = view_of("find.bin", 1600);
    view.set_highlight(Query::new("ABCDEFGHIJKLMNOPQ", true, false));
    let rows = view.hex_rows(10);
    // 'A' is byte 65: from column 1 of the fifth row into the sixth.
    assert_eq!(
        (rows[4].found.clone(), rows[5].found.clone()),
        (vec![(1, 16)], vec![(0, 2)])
    );
    view.show_match(800, 802, 0);
    assert_eq!((view.selection(), view.top_byte()), (Some((800, 802)), 752));
}

#[test]
fn the_toggle_keeps_the_byte_at_the_top() {
    let mut view = view_of("toggle.bin", 1600);
    // In the middle of what is not UTF-8: the caret stays where it was.
    view.hex_to(200);
    view.scroll_to_byte(96);
    assert!(view.set_binary_view(BinaryView::Plain));
    assert!(!view.shows_bytes() && view.is_read_only());
    assert_eq!(view.caret_offset(), 200);
    assert!(view.top_byte() <= 96, "the line that holds it");
    view.move_right();
    view.move_left();
    assert!(view.set_binary_view(BinaryView::Hex));
    assert!(view.shows_bytes() && view.top_byte().is_multiple_of(16));
    let mut text = TextView::empty();
    assert!(
        !text.set_binary_view(BinaryView::Hex),
        "text has no other view"
    );
    assert_eq!(text.binary_view(), None);
}

#[test]
fn a_copy_is_the_column_of_the_caret() {
    let mut view = view_of("copy.bin", 128);
    let from = view.hex_press(63, false, false);
    view.hex_drag(from, 66);
    assert_eq!(view.selected_text().as_deref(), Some("3F 40 41 42"));
    view.hex_switch_column();
    assert_eq!(view.selected_text().as_deref(), Some("?@AB"));
    let from = view.hex_press(0, true, false);
    view.hex_drag(from, 2);
    assert_eq!(view.selected_text().as_deref(), Some("..."));
    view.hex_click_for_menu(1, false);
    assert_eq!(
        view.selected_text().as_deref(),
        Some("00 01 02"),
        "what was clicked"
    );
}

#[test]
fn an_offset_is_gone_to_and_one_past_the_end_is_not() {
    let mut view = view_of("offset.bin", 1600);
    assert!(view.go_to_byte(800, 0));
    assert_eq!((view.caret_offset(), view.selection()), (800, None));
    assert!(view.hex_row_of(view.top_byte()) <= 50);
    assert!(!view.go_to_byte(1600, 0));
    assert_eq!(view.caret_offset(), 800);
}

#[test]
fn plain_characters_are_rows_of_64_bytes() {
    let mut view = view_of("plain.bin", 1600);
    view.scroll_to_byte(96);
    assert!(view.set_binary_view(BinaryView::Binary));
    assert_eq!(view.binary_view(), Some(BinaryView::Binary));
    assert_eq!(view.top_byte(), 64);
    let rows = view.hex_rows(10);
    assert_eq!((rows[0].at, rows[0].bytes.len()), (64, 64));
    let layout = view.hex_layout();
    assert_eq!((layout.ascii_cell(0), layout.cells()), (10, 74));
    assert_eq!(
        (
            layout.column_at(0),
            layout.column_at(15),
            layout.column_at(200)
        ),
        (0, 5, 63)
    );
    // A copy is of the characters: there is no other column.
    let from = view.hex_press(65, true, false);
    view.hex_drag(from, 67);
    view.hex_switch_column();
    assert_eq!(view.selected_text().as_deref(), Some("ABC"));
    // Lines of text, the same bytes still at the top.
    view.set_binary_view(BinaryView::Plain);
    assert!(!view.shows_bytes() && view.top_byte() <= 64);
}
