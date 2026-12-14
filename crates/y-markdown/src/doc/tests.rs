use std::io::Write;

use y_text::buffer::Buffer;
use y_text::source::Source;

use super::*;

/// The text of each segment `scan` cuts `source` into.
fn pieces(source: &mut dyn TextSource, target: u64) -> Vec<String> {
    scan(source, target)
        .iter()
        .map(|s| {
            let bytes = source.read(s.start, (s.end - s.start) as usize);
            String::from_utf8(bytes).unwrap()
        })
        .collect()
}

fn buffer_with(text: &str) -> Buffer {
    let mut buffer = Buffer::empty();
    buffer.insert(0, text.as_bytes());
    buffer
}

const SAMPLE: &str =
    "# a\n\npara one\n\n```\ncode\n\nnot a cut\n```\n\n- item\n\n  continued\n\nlast\n";

#[test]
fn segments_cover_the_text_and_cut_only_at_safe_places() {
    let parts = pieces(&mut buffer_with(SAMPLE), 1);
    assert_eq!(parts.concat(), SAMPLE);
    // Never inside the fence, never before the indented continuation.
    assert!(parts.iter().all(|p| p.matches("```").count() % 2 == 0));
    assert!(parts.iter().any(|p| p.starts_with("- item")));
    assert!(!parts.iter().any(|p| p.starts_with("  continued")));
    assert!(!parts.iter().any(|p| p.starts_with("not a cut")));
}

#[test]
fn a_file_and_a_buffer_are_cut_alike() {
    let path = std::env::temp_dir().join(format!("y-markdown-{}.md", std::process::id()));
    std::fs::File::create(&path)
        .unwrap()
        .write_all(SAMPLE.as_bytes())
        .unwrap();
    let mut source = Source::open(&path).unwrap();
    let from_file = pieces(&mut source, 1);
    std::fs::remove_file(path).unwrap();
    assert_eq!(from_file, pieces(&mut buffer_with(SAMPLE), 1));
}

#[test]
fn a_small_text_is_one_segment_and_an_empty_one_too() {
    assert_eq!(pieces(&mut buffer_with("a\n\nb\n"), TARGET).len(), 1);
    assert_eq!(pieces(&mut Buffer::empty(), TARGET).len(), 1);
}

#[test]
fn a_line_longer_than_the_scan_keeps_is_still_one_segment() {
    let line = "x".repeat(3 * MAX_LINE + 17);
    let mut buffer = buffer_with(&line);
    let doc = Doc::new(&mut buffer);
    assert_eq!(doc.segments(), 1);
    assert_eq!(doc.size(), line.len() as u64);
}

fn paragraphs(n: usize) -> String {
    (0..n)
        .map(|i| format!("paragraph number {i} of the text\n\n"))
        .collect()
}

#[test]
fn sync_does_nothing_until_the_source_changes() {
    let mut buffer = buffer_with(&paragraphs(2000));
    let mut doc = Doc::new(&mut buffer);
    assert!(!doc.sync(&mut buffer));
    buffer.insert(0, b"new\n\n");
    assert!(doc.sync(&mut buffer));
    assert!(!doc.sync(&mut buffer));
}

#[test]
fn sync_keeps_the_place_by_byte_when_the_text_before_it_changes() {
    let mut buffer = buffer_with(&paragraphs(2000));
    let mut doc = Doc::new(&mut buffer);
    assert!(doc.segments() > 3);
    // The view's anchor on the third segment.
    doc.seg = 2;
    doc.off = 40.0;
    let top = doc.top_byte();
    // An edit after it moves nothing: same segment, same offset.
    let end = buffer.len();
    buffer.insert(end, b"tail\n\n");
    assert!(doc.sync(&mut buffer));
    assert_eq!(doc.top_byte(), top);
    assert_eq!(doc.anchor(), (2, 40.0));
    // An edit before it shifts the segments: the view stays on the same text.
    buffer.insert(0, b"a new first paragraph\n\n");
    assert!(doc.sync(&mut buffer));
    let after = doc.top_byte();
    assert!(after <= top + 23, "the segment starts near the same text");
    let seg_text = buffer.read(after, 40);
    assert!(String::from_utf8_lossy(&seg_text).starts_with("paragraph number"));
}

struct Fixed;

impl Measure for Fixed {
    fn text_width(&mut self, text: &str, _font: y_core::paint::Font, size: f32) -> f32 {
        text.chars().count() as f32 * size * 0.5
    }

    fn wants_color(&mut self, _word: &str) -> bool {
        false
    }
}

#[test]
fn seeking_a_byte_puts_the_view_in_the_segment_that_holds_it() {
    let mut buffer = buffer_with(&paragraphs(2000));
    let mut doc = Doc::new(&mut buffer);
    doc.set_width(600.0, 1.0);
    let target = buffer.len() / 2;
    doc.seek_byte(&mut Fixed, &mut buffer, target, 400.0);
    let at = doc.top_byte();
    assert!(
        at <= target && target - at < 2 * TARGET,
        "{at} for {target}"
    );
    doc.seek_byte(&mut Fixed, &mut buffer, 0, 400.0);
    assert_eq!(doc.anchor(), (0, 0.0));
}

#[test]
fn seeking_past_the_end_stops_at_the_last_page() {
    let mut buffer = buffer_with(&paragraphs(2000));
    let mut doc = Doc::new(&mut buffer);
    doc.set_width(600.0, 1.0);
    doc.seek_byte(&mut Fixed, &mut buffer, u64::MAX, 400.0);
    assert_eq!(doc.anchor().0, doc.segments() - 1);
}
