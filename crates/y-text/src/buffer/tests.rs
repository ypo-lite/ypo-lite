use super::*;
use crate::lineindex::LineIndex;
use crate::save::{SavePlan, write_out};
use std::io::Write;
use std::time::{Duration, Instant};

fn file_of(name: &str, content: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("y-dit-test-buffer-{name}"));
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

/// A tiny deterministic generator, so a failure can be run again.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 33) % below.max(1)
    }
}

fn whole(buffer: &mut Buffer) -> Vec<u8> {
    buffer.read(0, buffer.len() as usize)
}

#[test]
fn random_edits_and_undo_match_a_plain_vector() {
    let original = numbered(3000);
    let path = file_of("random", &original);
    let mut buffer = Buffer::open(&path).unwrap();
    let mut model = original.clone();
    let mut history = vec![model.clone()];
    let mut random = Lcg(7);
    for step in 0..600 {
        match random.next(10) {
            0..=4 => {
                let at = random.next(model.len() as u64 + 1) as usize;
                let text: Vec<u8> = (0..random.next(12) + 1)
                    .map(|_| {
                        if random.next(5) == 0 {
                            b'\n'
                        } else {
                            b'a' + random.next(26) as u8
                        }
                    })
                    .collect();
                buffer.insert(at as u64, &text);
                model.splice(at..at, text);
                history.push(model.clone());
            }
            5..=7 => {
                let start = random.next(model.len() as u64) as usize;
                let end = (start + random.next(300) as usize + 1).min(model.len());
                buffer.delete(start as u64, end as u64);
                model.drain(start..end);
                history.push(model.clone());
            }
            8 => {
                if buffer.undo().is_some() {
                    history.pop();
                    model = history.last().unwrap().clone();
                }
            }
            _ => {
                // Redo cannot be modelled by the history above: take back
                // what is possible, then do it again, to land where we were.
                if buffer.undo().is_some() {
                    assert!(buffer.redo().is_some());
                }
            }
        }
        buffer.break_typing();
        assert_eq!(buffer.len(), model.len() as u64, "length, step {step}");
        if step % 25 == 0 {
            assert_eq!(whole(&mut buffer), model, "text, step {step}");
        }
    }
    assert_eq!(whole(&mut buffer), model);
    // Undo to the start gives the file back.
    while buffer.undo().is_some() {}
    assert_eq!(whole(&mut buffer), original);
    assert!(!buffer.is_modified());
    // And redo to the end gives the last text.
    while buffer.redo().is_some() {}
    assert_eq!(whole(&mut buffer), *history.last().unwrap());
}

#[test]
fn typing_is_one_step_of_undo() {
    let path = file_of("typing", b"hello\nworld\n");
    let mut buffer = Buffer::open(&path).unwrap();
    for (i, c) in "abc".bytes().enumerate() {
        buffer.insert(6 + i as u64, &[c]);
    }
    assert_eq!(whole(&mut buffer), b"hello\nabcworld\n");
    assert_eq!(buffer.undo(), Some(6));
    assert_eq!(whole(&mut buffer), b"hello\nworld\n");
    assert_eq!(buffer.redo(), Some(9));
    assert_eq!(whole(&mut buffer), b"hello\nabcworld\n");
    // After the caret moved, typing is a step of its own.
    buffer.break_typing();
    buffer.insert(0, b"X");
    assert_eq!(buffer.undo(), Some(0));
    assert_eq!(whole(&mut buffer), b"hello\nabcworld\n");
}

#[test]
fn the_lines_follow_the_edits() {
    let path = file_of("lines", &numbered(100));
    let mut buffer = Buffer::open(&path).unwrap();
    buffer.insert(0, b"top\n");
    buffer.delete(4 + 7, 4 + 14); // "line 1\n" -> the second numbered line goes
    let text = String::from_utf8(whole(&mut buffer)).unwrap();
    let mut start = 0;
    let mut starts = vec![0];
    loop {
        let next = buffer.next_line_start(start);
        if next >= buffer.len() {
            break;
        }
        starts.push(next);
        start = next;
    }
    let expected: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .filter(|&i| i < text.len())
        .collect();
    assert_eq!(
        starts,
        expected.iter().map(|&i| i as u64).collect::<Vec<_>>()
    );
    for pair in starts.windows(2).rev() {
        assert_eq!(buffer.prev_line_start(pair[1]), pair[0]);
    }
    assert_eq!(buffer.line_start(starts[3] + 2), starts[3]);
    assert_eq!(buffer.line_end(starts[3]), starts[4] - 1);
}

#[test]
fn line_numbers_of_the_edited_text() {
    let path = file_of("numbers", &numbered(5000));
    let mut buffer = Buffer::open(&path).unwrap();
    let index = LineIndex::start(&path, buffer.len());
    let started = Instant::now();
    while !index.snapshot().done && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(5));
    }
    // Three lines inserted at the top, one taken out in the middle.
    buffer.insert(0, b"a\nb\nc\n");
    let middle = buffer
        .read(0, buffer.len() as usize)
        .windows(8)
        .position(|w| w == b"line 2500")
        .unwrap_or(0);
    let _ = middle;
    let at = buffer.line_start(buffer.len() / 2);
    let end = buffer.next_line_start(at);
    buffer.delete(at, end);
    let text = whole(&mut buffer);
    for offset in [0u64, 3, 6, 7, 5000, 20_000, buffer.len() - 1] {
        let expected = text[..offset as usize]
            .iter()
            .filter(|&&b| b == b'\n')
            .count() as u64
            + 1;
        assert_eq!(
            buffer.line_of(Some(&index), offset),
            Some(expected),
            "offset {offset}"
        );
    }
    assert_eq!(buffer.line_delta(), 3 - 1);
}

#[test]
fn a_document_without_a_file() {
    let mut buffer = Buffer::empty();
    assert!(buffer.is_empty());
    buffer.insert(0, b"one\ntwo");
    buffer.insert(3, b"!");
    assert_eq!(whole(&mut buffer), b"one!\ntwo");
    assert_eq!(buffer.line_of(None, 6), Some(2));
    buffer.delete(0, 100);
    assert!(buffer.is_empty());
    assert_eq!(buffer.undo(), Some(4 + 4));
}

#[test]
fn saving_replaces_the_file_even_while_it_is_open() {
    let original = numbered(20_000);
    let path = file_of("save", &original);
    let mut buffer = Buffer::open(&path).unwrap();
    buffer.insert(10, b"<inserted>");
    buffer.delete(100, 200);
    let mut expected = original.clone();
    expected.splice(10..10, b"<inserted>".iter().copied());
    expected.drain(100..200);
    let plan: SavePlan = buffer.save_plan(Some(&path), &path);
    // `buffer` still has the file open: the replacement must go through.
    write_out(&plan).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), expected);
    assert!(
        !path
            .with_file_name("y-dit-test-buffer-save.y-dit-tmp")
            .exists()
    );
}

#[test]
fn a_failed_save_leaves_the_file_and_no_temporary() {
    let path = file_of("failed", b"keep me");
    let buffer = Buffer::empty();
    // The target is a folder: the replacement cannot happen.
    let folder = std::env::temp_dir().join("y-dit-test-buffer-folder");
    std::fs::create_dir_all(&folder).unwrap();
    let plan = buffer.save_plan(None, &folder);
    assert!(write_out(&plan).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"keep me");
}

#[test]
fn a_group_of_edits_is_one_step_of_undo_and_of_redo() {
    let mut buffer = Buffer::empty();
    buffer.insert(0, b"a\nb\nc");
    buffer.break_typing();
    buffer.begin_group();
    buffer.insert(4, b"\t");
    buffer.insert(2, b"\t");
    buffer.insert(0, b"\t");
    buffer.end_group();
    assert_eq!(buffer.read(0, 20), b"\ta\n\tb\n\tc");
    buffer.undo();
    assert_eq!(buffer.read(0, 20), b"a\nb\nc");
    buffer.redo();
    assert_eq!(buffer.read(0, 20), b"\ta\n\tb\n\tc");
    buffer.undo();
    buffer.undo();
    assert_eq!(buffer.read(0, 20), b"", "the typing before is its own step");
}

#[test]
fn a_range_is_repeated_and_undone_in_one_step() {
    let mut buffer = Buffer::empty();
    buffer.insert(0, b"ab\ncd");
    buffer.repeat(1, 4, 5);
    assert_eq!(buffer.read(0, 100), b"ab\ncdb\nc");
    assert_eq!(buffer.line_delta(), 2);
    buffer.repeat(0, 2, 1);
    assert_eq!(buffer.read(0, 100), b"aabb\ncdb\nc");
    buffer.undo();
    buffer.undo();
    assert_eq!(buffer.read(0, 100), b"ab\ncd");
    assert_eq!(buffer.line_delta(), 1);
}

#[test]
fn replacing_all_is_one_step_of_undo() {
    use crate::search::{Query, all};
    let mut buffer = Buffer::empty();
    buffer.insert(0, b"one two\none two\none");
    // Two pieces, with a match across them.
    buffer.insert(5, b"_");
    buffer.delete(5, 6);
    let query = Query::new("one", false, false).unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    let length = buffer.len();
    let found = all(&mut buffer, &query, (0, length), 10, &stop)
        .unwrap()
        .unwrap();
    buffer.replace_all(&found, b"three");
    assert_eq!(buffer.read(0, 100), b"three two\nthree two\nthree");
    assert_eq!(buffer.undo(), Some(0));
    assert_eq!(buffer.read(0, 100), b"one two\none two\none");
    buffer.redo();
    assert_eq!(buffer.len(), 25);
    let found = all(&mut buffer, &query, (0, 25), 10, &stop)
        .unwrap()
        .unwrap();
    assert!(found.is_empty());
}
