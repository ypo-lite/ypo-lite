use super::*;
use std::io::Write;
use std::time::{Duration, Instant};

fn file_of(name: &str, content: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("y-dit-test-index-{name}"));
    std::fs::File::create(&path)
        .unwrap()
        .write_all(content)
        .unwrap();
    path
}

fn wait(index: &LineIndex) -> Snapshot {
    let started = Instant::now();
    loop {
        let seen = index.snapshot();
        if seen.done || started.elapsed() > Duration::from_secs(20) {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn counts_the_lines_and_numbers_them() {
    let content: Vec<u8> = (0..50_000)
        .flat_map(|i| format!("line {i}\n").into_bytes())
        .collect();
    let path = file_of("count", &content);
    let mut source = Source::open(&path).unwrap();
    let index = LineIndex::start(&path, source.size());
    let seen = wait(&index);
    assert!(seen.done);
    assert_eq!(seen.lines, 50_000);
    assert_eq!(seen.scanned, content.len() as u64);
    // The number of the line at some offsets, found by walking.
    let mut start = 0;
    for expected in 1..=50_000u64 {
        if [1, 2, 1023, 1024, 1025, 2048, 2049, 49_999, 50_000].contains(&expected) {
            assert_eq!(index.line_number(&mut source, start), Some(expected));
        }
        start = source.next_line_start(start);
    }
}

#[test]
fn a_last_line_without_a_break_counts_and_an_empty_file_has_one_line() {
    let path = file_of("nonl", b"a\nb\nc");
    let index = LineIndex::start(&path, 5);
    assert_eq!(wait(&index).lines, 3);
    let path = file_of("empty", b"");
    let index = LineIndex::start(&path, 0);
    assert_eq!(wait(&index).lines, 1);
}

#[test]
fn a_line_past_what_was_scanned_has_no_number_yet() {
    let path = file_of("far", b"a\nb\n");
    let mut source = Source::open(&path).unwrap();
    let index = LineIndex::start(&path, 4);
    wait(&index);
    assert_eq!(index.line_number(&mut source, 4), Some(3));
    assert_eq!(index.line_number(&mut source, 99), None);
}
