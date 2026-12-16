use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LEFT, VK_TAB};

use windows::Win32::Foundation::HWND;

use super::*;

fn editor() -> TextEdit {
    TextEdit::new(TextView::empty())
}

const AREA: Area = Area {
    left: 0,
    top: 0,
    right: 400,
    bottom: 200,
};

#[test]
fn typed_characters_reach_the_text() {
    let mut e = editor();
    assert!(e.character(u16::from(b'a'), false));
    assert!(e.character(13, false), "Enter is a line break");
    assert!(e.view().is_modified());
}

#[test]
fn control_codes_and_ctrl_letters_are_not_text() {
    let mut e = editor();
    assert!(!e.character(1, false));
    assert!(!e.character(u16::from(b'a'), true));
    assert!(!e.view().is_modified());
}

#[test]
fn a_character_in_two_units_is_one_character() {
    let mut e = editor();
    let mut units = [0u16; 2];
    '😀'.encode_utf16(&mut units);
    assert!(!e.character(units[0], false), "the first half waits");
    assert!(e.character(units[1], false));
}

#[test]
fn an_unknown_key_is_left_to_the_host() {
    let mut e = editor();
    assert!(!e.key(u16::from(b'S'), true, false));
    assert!(e.key(VK_LEFT.0, false, false));
}

#[test]
fn a_click_on_the_scrollbar_holds_the_thumb_and_one_in_the_text_a_selection() {
    let mut e = editor();
    assert!(e.mouse_down(AREA, 1.0, 395, 50, false));
    assert!(e.holding_thumb());
    e.let_go();
    assert!(
        e.mouse_down(AREA, 1.0, 50, 50, false),
        "the mouse is held to select"
    );
    assert!(!e.holding_thumb());
    assert!(e.dragging());
    e.let_go();
    assert!(!e.dragging());
}

#[test]
fn a_click_outside_the_area_does_nothing() {
    let mut e = editor();
    assert!(!e.mouse_down(AREA, 1.0, 395, 250, false));
    assert!(!e.holding_thumb());
}

#[test]
fn tab_indents_a_block_and_types_a_tab_otherwise() {
    let mut e = editor();
    for unit in "a\nb".encode_utf16() {
        e.character(if unit == 10 { 13 } else { unit }, false);
    }
    assert!(
        !e.key(VK_TAB.0, false, false),
        "no selection: Tab is a character"
    );
    assert!(e.character(9, false));
    e.run(Command::SelectAll, HWND::default());
    assert!(e.key(VK_TAB.0, false, false), "a block is indented");
    assert!(!e.character(9, false), "and its character is not typed");
    assert!(e.character(u16::from(b'x'), false), "the next character is");
}

#[test]
fn the_pointer_is_the_arrow_over_the_selection_and_the_ibeam_elsewhere_in_the_text() {
    let mut e = editor();
    for unit in "hello world".encode_utf16() {
        e.character(unit, false);
    }
    e.view_mut().move_doc_start();
    e.view_mut().moving(true, |v| {
        for _ in 0..5 {
            v.move_right();
        }
    });
    e.view_mut().rows(5);
    let line = e.line_height(1.0);
    // The cell of a character: the margin, then 8 pixels each (the default width).
    let margin = e.gutter(1.0) + MARGIN as i32;
    let x_of = |col: i32| margin + col * 8 + 4;
    assert!(
        !e.wants_text_cursor(AREA, 1.0, x_of(2), line / 2),
        "over `hello`"
    );
    assert!(
        e.wants_text_cursor(AREA, 1.0, x_of(8), line / 2),
        "after it"
    );
    assert!(
        e.wants_text_cursor(AREA, 1.0, x_of(2), line * 3),
        "below the lines"
    );
    assert!(
        !e.wants_text_cursor(AREA, 1.0, 395, 50),
        "the scrollbar is not text"
    );
    e.drag = Drag::Selecting;
    assert!(
        e.wants_text_cursor(AREA, 1.0, x_of(2), line / 2),
        "dragging a selection"
    );
}

#[test]
fn indent_and_tab_write_spaces_when_the_settings_say_so() {
    let mut e = editor();
    e.set_options(&Options {
        indent_spaces: true,
        tab_width: 3,
        ..Options::default()
    });
    e.character(u16::from(b'a'), false);
    e.character(9, false);
    assert_eq!(text(&mut e), "a  ", "up to the next indent");
    e.run(Command::SelectAll, HWND::default());
    e.character(13, false);
    for unit in "x\ry".encode_utf16() {
        e.character(unit, false);
    }
    e.run(Command::SelectAll, HWND::default());
    assert!(e.key(VK_TAB.0, false, false));
    assert_eq!(text(&mut e), "   \r\n   x\r\n   y");
    assert!(e.key(VK_TAB.0, false, true));
    assert_eq!(text(&mut e), "\r\nx\r\ny");
}

fn text(e: &mut TextEdit) -> String {
    let buffer = e.view_mut().buffer_mut();
    let all = buffer.read(0, buffer.len() as usize);
    String::from_utf8_lossy(&all).into_owned()
}

#[test]
fn rows_are_numbered_and_a_press_on_a_number_selects_its_line() {
    let mut e = editor();
    for unit in "one\rtwo\rthree".encode_utf16() {
        e.character(unit, false);
    }
    e.view_mut().move_doc_start();
    e.view_mut().rows(5);
    assert_eq!(e.view_mut().row_numbers(), [Some(1), Some(2), Some(3)]);
    let line = e.line_height(1.0);
    // In the margin, on the second row, then dragged up to the first.
    assert!(e.mouse_down(AREA, 1.0, 5, line + 1, false));
    assert_eq!(e.view_mut().selected_text().as_deref(), Some("two\r\n"));
    e.drag_to(AREA, 1.0, 5, 1);
    assert_eq!(
        e.view_mut().selected_text().as_deref(),
        Some("one\r\ntwo\r\n")
    );
    e.let_go();
    assert!(
        !e.wants_text_cursor(AREA, 1.0, 5, line * 3),
        "the arrow over the margin"
    );
}

#[test]
fn duplicate_copies_the_line_or_the_selection_and_moves_nothing() {
    let mut e = editor();
    for unit in "one\rtwo".encode_utf16() {
        e.character(unit, false);
    }
    let end = e.view_mut().buffer_mut().len();
    assert_eq!(e.run(Command::Duplicate, HWND::default()), Ran::Changed);
    assert_eq!(
        text(&mut e),
        "one\r\ntwo\r\ntwo",
        "the last line gets its break"
    );
    assert_eq!(e.view().caret(), end, "still on the first of the two");
    e.run(Command::Undo, HWND::default());
    assert_eq!(text(&mut e), "one\r\ntwo");
    assert_eq!(e.view().caret(), end);
    e.view_mut().move_doc_start();
    e.run(Command::Duplicate, HWND::default());
    assert_eq!(text(&mut e), "one\r\none\r\ntwo");
    assert_eq!(e.view().caret(), 0);
    assert_eq!(e.view().selection(), None, "nothing gets selected");
    e.run(Command::Undo, HWND::default());
    e.run(Command::SelectAll, HWND::default());
    let selected = e.view().selection();
    e.run(Command::Duplicate, HWND::default());
    assert_eq!(text(&mut e), "one\r\ntwoone\r\ntwo");
    assert_eq!(e.view().selection(), selected, "the selection as it was");
}

#[cfg(feature = "hex")]
#[test]
fn bytes_are_painted_then_clicked_selected_and_walked() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_END, VK_RIGHT};
    use y_core::paint::{Gdi, Rgba};

    let path =
        std::env::temp_dir().join(format!("y-textedit-hex-mouse-{}.bin", std::process::id()));
    std::fs::write(&path, [0u8; 100]).unwrap();
    let mut e = TextEdit::new(TextView::open(&path).unwrap());
    let _ = std::fs::remove_file(&path);
    let area = Area {
        left: 0,
        top: 0,
        right: 900,
        bottom: 200,
    };
    let mut frame = Gdi::new();
    frame.begin(900, 200, Rgba::rgb(0));
    let ink = Rgba::rgb(0);
    let theme = Theme {
        body: ink,
        text: ink,
        caret: ink,
        track: ink,
        thumb: ink,
        line_numbers: ink,
        bookmark: ink,
        unsaved: ink,
        whitespace: ink,
        line: ink,
        selection: ink,
        found: ink,
        bracket: ink,
        syntax: SyntaxStyles::of(false),
    };
    e.paint(frame.dc(), area, 1.0, &theme);
    let (_, _, line) = e.caret_point().expect("the caret is painted");

    // The middle of the pair of a byte of a row, then of its character.
    let layout = e.view.hex_layout();
    let (char_w, left) = (e.char_w, e.text_left(area, 1.0));
    let x = |cell: usize| (left + cell as f32 * char_w) as i32 + 1;
    assert!(e.mouse_down(area, 1.0, x(layout.hex_cell(3)), line + 1, false));
    e.mouse_up(area, 1.0, x(layout.hex_cell(3)), line + 1, false);
    assert_eq!((e.view.caret_offset(), e.view.selection()), (19, None));
    e.mouse_down(area, 1.0, x(layout.hex_cell(3)), line + 1, false);
    e.drag_to(area, 1.0, x(layout.ascii_cell(9)), 2 * line + 1);
    e.mouse_up(area, 1.0, x(layout.ascii_cell(9)), 2 * line + 1, false);
    assert_eq!(e.view.selection(), Some((19, 42)));

    assert!(e.key(VK_RIGHT.0, false, false));
    assert_eq!(
        (e.view.caret_offset(), e.view.selection()),
        (42, None),
        "collapsed to its end"
    );
    assert!(e.key(VK_END.0, false, false));
    assert_eq!(e.view.caret_offset(), 47);
    assert!(e.key(VK_END.0, false, true));
    assert_eq!(e.view.selection(), Some((47, 48)), "with the last byte");
    // Tab goes to the characters, where the next paint puts the caret.
    assert!(e.key(VK_TAB.0, false, false));
    assert!(e.view.hex_in_ascii());
    e.paint(frame.dc(), area, 1.0, &theme);
    let (caret_x, _, _) = e.caret_point().expect("the caret is painted");
    assert!(caret_x as f32 >= left + layout.ascii_cell(0) as f32 * char_w - 1.0);

    // As characters only: longer rows, clicked and walked the same.
    assert!(e.view.set_binary_view(crate::document::BinaryView::Binary));
    e.paint(frame.dc(), area, 1.0, &theme);
    let plain = e.view.hex_layout();
    let (char_w, left) = (e.char_w, e.text_left(area, 1.0));
    let x = (left + plain.ascii_cell(2) as f32 * char_w) as i32 + 1;
    e.mouse_down(area, 1.0, x, line + 1, false);
    e.mouse_up(area, 1.0, x, line + 1, false);
    assert_eq!(e.view.caret_offset(), 66);
    assert!(!e.key(VK_TAB.0, false, false), "there is one column");
    assert!(e.key(
        windows::Win32::UI::Input::KeyboardAndMouse::VK_UP.0,
        false,
        false
    ));
    assert_eq!(e.view.caret_offset(), 2);
    e.paint(frame.dc(), area, 1.0, &theme);
}
