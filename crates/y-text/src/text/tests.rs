use std::io::Write;

use super::*;

/// What a reader of any text does: the whole of it, in pieces of `step`.
fn read_all(text: &mut dyn TextSource, step: usize) -> Vec<u8> {
    let mut out = Vec::new();
    while (out.len() as u64) < text.len() {
        let chunk = text.read(out.len() as u64, step);
        assert!(!chunk.is_empty(), "a read inside the text gave nothing");
        out.extend(chunk);
    }
    out
}

fn temp_file(name: &str, content: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("y-text-{}-{name}", std::process::id()));
    std::fs::File::create(&path)
        .unwrap()
        .write_all(content)
        .unwrap();
    path
}

#[test]
fn a_file_and_a_buffer_over_it_read_the_same_text() {
    let content: Vec<u8> = (0..200_000u32)
        .flat_map(|i| format!("line {i}\n").into_bytes())
        .collect();
    let path = temp_file("same.txt", &content);
    let mut source = Source::open(&path).unwrap();
    let mut buffer = Buffer::open(&path).unwrap();
    assert_eq!(TextSource::len(&source), content.len() as u64);
    assert_eq!(TextSource::len(&buffer), content.len() as u64);
    assert_eq!(read_all(&mut source, 10_007), content);
    assert_eq!(read_all(&mut buffer, 70_001), content);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn reads_stop_at_the_end_and_past_it_give_nothing() {
    let path = temp_file("end.txt", b"hello");
    let mut source = Source::open(&path).unwrap();
    assert_eq!(TextSource::read(&mut source, 3, 100), b"lo");
    assert!(TextSource::read(&mut source, 5, 10).is_empty());
    assert!(TextSource::read(&mut source, 99, 10).is_empty());
    assert!(!TextSource::is_empty(&source));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn an_edited_buffer_shows_its_edits_and_a_file_does_not() {
    let path = temp_file("edit.txt", b"one two three");
    let mut source = Source::open(&path).unwrap();
    let mut buffer = Buffer::open(&path).unwrap();
    buffer.insert(4, b"and a half ");
    buffer.delete(0, 4);
    assert_eq!(read_all(&mut buffer, 4), b"and a half two three");
    assert_eq!(read_all(&mut source, 4), b"one two three");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn the_revision_changes_with_every_change_of_the_text() {
    let mut buffer = Buffer::empty();
    let mut seen = vec![TextSource::revision(&buffer)];
    buffer.insert(0, b"a");
    seen.push(TextSource::revision(&buffer));
    buffer.insert(1, b"b"); // typing goes on: still a change
    seen.push(TextSource::revision(&buffer));
    buffer.delete(0, 1);
    seen.push(TextSource::revision(&buffer));
    buffer.undo();
    seen.push(TextSource::revision(&buffer));
    buffer.redo();
    seen.push(TextSource::revision(&buffer));
    assert!(seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
    // Nothing happened: nothing changed.
    buffer.insert(0, b"");
    buffer.delete(5, 5);
    assert_eq!(TextSource::revision(&buffer), *seen.last().unwrap());
}

#[test]
fn a_file_has_revision_zero() {
    let path = temp_file("rev.txt", b"x");
    let source = Source::open(&path).unwrap();
    assert_eq!(TextSource::revision(&source), 0);
    std::fs::remove_file(path).unwrap();
}
