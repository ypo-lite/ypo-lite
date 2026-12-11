use y_core::paint::Font;
use y_text::buffer::Buffer;

use super::*;
use crate::Doc;
use crate::layout::Measure;

struct Fixed;

impl Measure for Fixed {
    fn text_width(&mut self, text: &str, _font: Font, size: f32) -> f32 {
        text.chars().count() as f32 * size * 0.5
    }
}

/// The shown text and the Markdown of the selection that goes from the start
/// of `from` to the end of `to`, both found in `text`.
fn copied(text: &str, from: &str, to: &str) -> (String, String) {
    let mut buffer = Buffer::empty();
    buffer.insert(0, text.as_bytes());
    let mut doc = Doc::new(&mut buffer);
    doc.set_width(600.0, 1.0);
    let start = text.find(from).unwrap();
    let end = text[start..].find(to).unwrap() + start + to.len();
    doc.select(start as u64, end as u64);
    (
        doc.selected_text(&mut Fixed, &mut buffer).unwrap(),
        doc.selected_source(&mut Fixed, &mut buffer).unwrap(),
    )
}

#[test]
fn a_copy_is_the_text_shown_or_the_markdown() {
    let text = "Some **bold** and a [link](https://x.y) here.\n";
    let (shown, source) = copied(text, "bold", "link");
    assert_eq!(shown, "bold and a link");
    assert_eq!(source, "**bold** and a [link](https://x.y)");
}

#[test]
fn a_part_of_a_marked_word_is_copied_bare() {
    let (shown, source) = copied("a **bold** word\n", "ol", "ol");
    assert_eq!((shown.as_str(), source.as_str()), ("ol", "ol"));
}

#[test]
fn leaving_a_marked_element_takes_it_whole_in_the_markdown() {
    let (shown, source) = copied("a **bold** word\n", "ld", "word");
    assert_eq!(shown, "ld word");
    assert_eq!(source, "**bold** word");
}

#[test]
fn blocks_are_parted_and_their_marks_kept() {
    let text = "## Title\n\n- one\n- two\n";
    let (shown, source) = copied(text, "Title", "two");
    assert_eq!(shown, "Title\n\none\ntwo");
    assert_eq!(source, "## Title\n\n- one\n- two");
}

#[test]
fn code_keeps_its_lines_and_takes_its_fences_when_whole() {
    let text = "```sh\ncargo test\n\ncargo run\n```\n";
    let (shown, source) = copied(text, "cargo test", "run");
    assert_eq!(shown, "cargo test\n\ncargo run");
    assert_eq!(source, text.trim_end());
    let (shown, source) = copied(text, "test", "test");
    assert_eq!((shown.as_str(), source.as_str()), ("test", "test"));
}

#[test]
fn table_cells_are_parted_by_tabs() {
    let (shown, _) = copied("| a | b |\n|---|---|\n| c | d |\n", "a", "d");
    assert_eq!(shown, "a\tb\nc\td");
}

#[test]
fn only_marks_before_a_word_are_taken_with_it() {
    for marks in ["", "## ", "> - ", "  1. ", "- [x] ", "| "] {
        assert!(is_block_marks(marks), "{marks:?}");
    }
    for text in ["2024 ", "a - ", "-", "word "] {
        assert!(!is_block_marks(text), "{text:?}");
    }
}
