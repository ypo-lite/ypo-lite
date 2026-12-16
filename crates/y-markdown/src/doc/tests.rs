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
    // Small, but no construct of the sample is past the hard limit.
    let parts = pieces(&mut buffer_with(SAMPLE), 8);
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
fn a_line_longer_than_the_scan_keeps_is_cut_between_its_pieces() {
    let line = "x".repeat(3 * MAX_LINE + 17);
    let mut buffer = buffer_with(&line);
    let doc = Doc::new(&mut buffer);
    assert!(doc.segments() > 1 && doc.segments() <= 4);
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

/// The segments of `text` cut for a target of 16 bytes, with what each reads
/// again.
fn cuts(text: &str) -> Vec<(String, String)> {
    let mut source = buffer_with(text);
    let part = |at: u64, len: u64| text[at as usize..(at + len) as usize].to_string();
    scan(&mut source, 16)
        .iter()
        .map(|seg| {
            let again = seg.again.map(|a| part(a.at, u64::from(a.len)));
            (
                again.unwrap_or_default(),
                part(seg.start, seg.end - seg.start),
            )
        })
        .collect()
}

#[test]
fn a_long_code_block_is_cut_and_opened_again() {
    let text = format!("~~~~rust\n```\n{}~~~~\ntail\n", "let x;\n".repeat(20));
    let segments = cuts(&text);
    assert!(segments.len() > 2);
    assert!(segments[1..].iter().all(|(again, own)| {
        (again == "~~~~rust\n" || again.is_empty()) && !own.starts_with("~~~~\n")
    }));
    let whole: String = segments.iter().map(|(_, own)| own.as_str()).collect();
    assert_eq!(whole, text);
}

#[test]
fn a_long_table_keeps_its_header_and_a_list_is_cut_at_an_item() {
    let text = format!("| a | b |\n|---|---|\n{}", "| 1 | 2 |\n".repeat(20));
    let segments = cuts(&text);
    assert!(segments.len() > 2);
    assert!(
        segments[1..]
            .iter()
            .all(|(again, _)| again == "| a | b |\n|---|---|\n")
    );

    let text = "- item\n      more of it\n".repeat(20);
    let segments = cuts(&text);
    assert!(segments.len() > 2);
    assert!(
        segments
            .iter()
            .all(|(again, own)| again.is_empty() && own.starts_with("- item"))
    );
}

#[test]
fn what_is_read_again_is_not_of_the_segment_and_a_code_box_is_one() {
    let laid = |text: &str, i: usize| {
        let mut source = buffer_with(text);
        let mut doc = Doc::new(&mut source);
        assert!(doc.segments() > 1);
        doc.set_width(800.0, 1.0);
        doc.ensure(&mut Fixed, &mut source, i);
        let length = doc.segs[i].end - doc.segs[i].start;
        let layout = doc.layout_of(i).unwrap();
        let mapped: Vec<(String, u32)> = layout
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Text(run) => Some((
                    run.text.clone(),
                    run.map.first().map_or(u32::MAX, |p| p.src),
                )),
                _ => None,
            })
            .collect();
        assert!(
            mapped
                .iter()
                .all(|(_, src)| *src == u32::MAX || u64::from(*src) < length)
        );
        let last = layout.items.iter().map(Item::bottom).fold(0.0, f32::max);
        (mapped, last, layout.height)
    };

    let table = format!("| head | b |\n|---|---|\n{}", "| 1 | 2 |\n".repeat(9000));
    let (runs, ..) = laid(&table, 1);
    assert_eq!(runs[0], ("head".to_string(), u32::MAX));
    assert!(runs.iter().any(|(text, src)| text == "1" && *src == 2));

    let code = format!("```\n{}```\n", "let x = 1;\n".repeat(9000));
    // The cut box has no gap under it; the last part keeps the usual one.
    for (i, gap) in [(0, 0.0), (1, 16.0)] {
        let (_, bottom, height) = laid(&code, i);
        assert!(
            (height - bottom - gap).abs() < 0.5,
            "segment {i}: {bottom} {height}"
        );
    }
}

#[test]
fn a_heading_inside_a_code_block_is_no_anchor() {
    let text = "```\n# Title\n```\n~~~~\n~~~\n# Title\n~~~~\n# Title\n";
    assert_eq!(find_anchor(text, "title"), Some(text.len() - 8));
}
