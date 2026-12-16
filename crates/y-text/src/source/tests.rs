use super::*;
use std::io::Write;

/// A file of `lines` lines, "line N\n", in the temp folder, named for the
/// test so they can run together.
fn file_of(name: &str, content: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("y-dit-test-{name}"));
    std::fs::File::create(&path)
        .unwrap()
        .write_all(content)
        .unwrap();
    path
}

fn numbered(lines: usize) -> Vec<u8> {
    (0..lines)
        .flat_map(|i| format!("line {i}\n").into_bytes())
        .collect()
}

#[test]
fn reads_across_pages() {
    let content = numbered(30_000);
    let path = file_of("across", &content);
    let mut source = Source::open(&path).unwrap();
    assert_eq!(source.size(), content.len() as u64);
    for offset in [
        0,
        1,
        PAGE as u64 - 3,
        PAGE as u64 * 3 + 5,
        content.len() as u64 - 4,
    ] {
        assert_eq!(
            source.read(offset, 100),
            content[offset as usize..(offset as usize + 100).min(content.len())]
        );
    }
    assert!(source.read(content.len() as u64 + 10, 10).is_empty());
}

#[test]
fn finds_the_next_and_the_previous_line() {
    let content = numbered(30_000);
    let path = file_of("lines", &content);
    let mut source = Source::open(&path).unwrap();
    let mut starts = vec![0u64];
    while let next = source.next_line_start(*starts.last().unwrap())
        && next < content.len() as u64
    {
        starts.push(next);
    }
    assert_eq!(starts.len(), 30_000);
    // Walking back gives the same starts, from the last to the first.
    for pair in starts.windows(2).rev() {
        assert_eq!(source.prev_line_start(pair[1]), pair[0]);
    }
    assert_eq!(source.prev_line_start(0), 0);
    // A byte in the middle of a line belongs to it.
    assert_eq!(source.line_start(starts[1000] + 3), starts[1000]);
    assert_eq!(source.line_start(starts[1000]), starts[1000]);
}

#[test]
fn a_file_without_a_final_newline_and_an_empty_file() {
    let path = file_of("nonl", b"one\ntwo");
    let mut source = Source::open(&path).unwrap();
    assert_eq!(source.next_line_start(0), 4);
    assert_eq!(source.next_line_start(4), 7);
    let path = file_of("empty", b"");
    let mut source = Source::open(&path).unwrap();
    assert_eq!(source.size(), 0);
    assert_eq!(source.next_line_start(0), 0);
    assert_eq!(source.line_start(0), 0);
    assert!(source.read(0, 10).is_empty());
}

#[test]
fn a_line_longer_than_the_limit_is_cut() {
    let content = vec![b'x'; MAX_SCAN as usize * 2 + 10];
    let path = file_of("long", &content);
    let mut source = Source::open(&path).unwrap();
    assert_eq!(source.next_line_start(0), MAX_SCAN);
    assert_eq!(source.line_start(MAX_SCAN * 2), MAX_SCAN);
}

#[test]
fn a_file_being_replaced_is_still_readable() {
    let path = file_of("shared", &numbered(100));
    let mut source = Source::open(&path).unwrap();
    // The share mode lets another program delete or rewrite it.
    std::fs::write(&path, b"short").unwrap();
    // Reading what is left does not fail, however much it is.
    let _ = source.read(0, 1000);
}
