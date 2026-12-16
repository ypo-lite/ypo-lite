use std::io::Write;

use super::*;
use crate::save::{SavePlan, write_out};

fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("y-text-encoding-{name}"))
}

fn utf16le(text: &str, bom: bool) -> Vec<u8> {
    let mut out = if bom { vec![0xFF, 0xFE] } else { Vec::new() };
    out.extend(text.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

#[test]
fn the_encoding_comes_from_the_mark_or_the_bytes() {
    assert_eq!(
        detect_encoding(b"\xEF\xBB\xBFabc", 6),
        (Encoding::Utf8, true)
    );
    assert_eq!(
        detect_encoding(&utf16le("hi", true), 6),
        (Encoding::Utf16Le, true)
    );
    assert_eq!(
        detect_encoding(b"\xFE\xFF\0h\0i", 6),
        (Encoding::Utf16Be, true)
    );
    assert_eq!(detect_encoding("é€".as_bytes(), 5), (Encoding::Utf8, false));
    assert_eq!(
        detect_encoding(b"caf\xE9 au lait", 12),
        (Encoding::Ansi, false)
    );
    let plain = utf16le("hello world", false);
    assert_eq!(
        detect_encoding(&plain, plain.len() as u64),
        (Encoding::Utf16Le, false)
    );
    // A character cut by the end of the window is still UTF-8.
    assert_eq!(
        detect_encoding(&"é".as_bytes()[..1], 2),
        (Encoding::Utf8, false)
    );
}

#[test]
fn the_first_line_break_gives_the_line_ending() {
    assert_eq!(detect_line_ending(b"a\nb\n"), Some((LineEnding::Lf, false)));
    assert_eq!(
        detect_line_ending(b"a\r\nb\r\n"),
        Some((LineEnding::CrLf, false))
    );
    assert_eq!(
        detect_line_ending(b"a\rb\rc"),
        Some((LineEnding::Cr, false))
    );
    assert_eq!(
        detect_line_ending(b"a\r\nb\nc"),
        Some((LineEnding::CrLf, true))
    );
    assert_eq!(detect_line_ending(b"no break"), None);
    assert_eq!(
        detect_line_ending(b"cut\r"),
        None,
        "a CR at the end may start a CRLF"
    );
}

#[test]
fn a_lone_cr_before_other_breaks_does_not_make_a_cr_file() {
    assert_eq!(detect_line_ending(b"a\rb\nc"), Some((LineEnding::Lf, true)));
    assert_eq!(
        detect_line_ending(b"a\rb\r\nc"),
        Some((LineEnding::CrLf, true))
    );
    assert_eq!(detect_line_ending(b"a\nb\rc"), Some((LineEnding::Lf, true)));
}

#[test]
fn a_nul_makes_a_file_binary_unless_it_is_utf16() {
    assert!(looks_binary(b"MZ\x90\0\x03\0\0\0\x04\0", 10));
    assert!(looks_binary(b"text then \0", 11));
    assert!(!looks_binary(b"plain text", 10));
    assert!(!looks_binary(b"caf\xE9 au lait", 12));
    for bom in [true, false] {
        let wide = utf16le("hello world", bom);
        assert!(!looks_binary(&wide, wide.len() as u64));
    }
    // Small numbers in 16 bits look like UTF-16, but for the pair of zeros.
    let table = [1, 0, 2, 0, 3, 0, 0, 0, 4, 0];
    assert!(looks_binary(&table, 10));
}

#[test]
fn a_binary_file_is_read_byte_for_byte() {
    let path = temp("binary.bin");
    // A lone CR first, bytes that are not UTF-8, a mark: all left as they are.
    let bytes = b"\xEF\xBB\xBF\0\x01\r\x80\xFF\n\r\n\0".to_vec();
    std::fs::write(&path, &bytes).unwrap();
    let mut opened = open_text(&path).unwrap();
    assert!(opened.binary);
    assert_eq!(opened.content, path, "no converted copy");
    assert_eq!(opened.buffer.read(0, 100), bytes);
    let copy = temp("binary-copy.bin");
    let mut plan = opened.buffer.save_plan(Some(&path), &copy);
    plan.format = SaveFormat {
        encoding: opened.format.encoding,
        bom: opened.format.bom,
        line_ending: None,
    };
    write_out(&plan).unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), bytes);
    // Asked for as text, it is.
    let as_text = open_as(&path, Some(Encoding::Ansi)).unwrap();
    assert!(as_text.binary);
    assert_ne!(as_text.content, path);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(&copy);
}

#[test]
fn utf16_is_decoded_across_blocks() {
    let bytes = utf16le("a😀b", false);
    for cut in 0..bytes.len() {
        let mut decoder = Decoder::new(Encoding::Utf16Le, false);
        let mut out = Vec::new();
        decoder.push(&bytes[..cut], &mut out).unwrap();
        decoder.push(&bytes[cut..], &mut out).unwrap();
        decoder.finish(&mut out);
        assert_eq!(String::from_utf8(out).unwrap(), "a😀b", "cut at {cut}");
    }
}

#[test]
fn lone_cr_breaks_become_lf_and_back() {
    let mut decoder = Decoder::new(Encoding::Utf8, true);
    let mut out = Vec::new();
    decoder.push(b"a\rb\r", &mut out).unwrap();
    decoder.push(b"\nc\r", &mut out).unwrap();
    decoder.finish(&mut out);
    assert_eq!(out, b"a\nb\nc\n");

    let mut encoder =
        Encoder::new(Vec::new(), Encoding::Utf8, false, Some(LineEnding::CrLf)).unwrap();
    encoder.write_all(b"a\nb\r").unwrap();
    encoder.write_all(b"\nc\rd").unwrap();
    assert_eq!(encoder.finish().unwrap(), b"a\r\nb\r\nc\r\nd");
}

#[test]
fn the_encoder_writes_the_mark_and_the_encoding() {
    let mut encoder = Encoder::new(Vec::new(), Encoding::Utf16Be, true, None).unwrap();
    // The two halves of "é" arrive in different blocks.
    let bytes = "é!".as_bytes();
    encoder.write_all(&bytes[..1]).unwrap();
    encoder.write_all(&bytes[1..]).unwrap();
    assert_eq!(
        encoder.finish().unwrap(),
        [0xFE, 0xFF, 0x00, 0xE9, 0x00, 0x21]
    );
}

#[test]
fn invalid_utf8_is_refused_by_a_target_that_needs_valid_text() {
    let mut encoder = Encoder::new(Vec::new(), Encoding::Utf16Le, false, None).unwrap();
    assert!(encoder.write_all(b"a\xFFb").is_err());
    // UTF-8 keeps any bytes as they are.
    let mut keep = Encoder::new(Vec::new(), Encoding::Utf8, false, None).unwrap();
    keep.write_all(b"a\xFFb").unwrap();
    assert_eq!(keep.finish().unwrap(), b"a\xFFb");
}

#[test]
fn a_utf16_file_is_opened_edited_and_saved_as_utf16() {
    let path = temp("utf16.txt");
    std::fs::write(&path, utf16le("one\r\ntwo é\r\n", true)).unwrap();
    let mut opened = open_text(&path).unwrap();
    assert_eq!(opened.format.encoding, Encoding::Utf16Le);
    assert!(opened.format.bom);
    assert_eq!(opened.format.line_ending, LineEnding::CrLf);
    assert_eq!(opened.buffer.read(0, 100), "one\r\ntwo é\r\n".as_bytes());

    opened.buffer.insert(3, b"!");
    let mut plan = opened.buffer.save_plan(Some(&opened.content), &path);
    plan.format = SaveFormat {
        encoding: Encoding::Utf16Le,
        bom: true,
        line_ending: None,
    };
    write_out(&plan).unwrap();
    assert_eq!(
        std::fs::read(&path).unwrap(),
        utf16le("one!\r\ntwo é\r\n", true)
    );
    let _ = std::fs::remove_file(&path);
}

#[test]
fn the_scratch_copy_goes_with_the_buffer() {
    let path = temp("scratch.txt");
    std::fs::write(&path, utf16le("abc", true)).unwrap();
    let opened = open_text(&path).unwrap();
    let scratch = opened.content.clone();
    assert!(scratch.exists());
    drop(opened);
    assert!(!scratch.exists());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_utf8_mark_is_skipped_and_kept() {
    let path = temp("bom.txt");
    std::fs::write(&path, b"\xEF\xBB\xBFhello\n").unwrap();
    let mut opened = open_text(&path).unwrap();
    assert_eq!(opened.content, path, "read in place");
    assert!(opened.format.bom);
    assert_eq!(opened.buffer.read(0, 100), b"hello\n");
    let mut plan: SavePlan = opened.buffer.save_plan(Some(&path), &path);
    plan.format = SaveFormat {
        encoding: Encoding::Utf8,
        bom: true,
        line_ending: None,
    };
    write_out(&plan).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"\xEF\xBB\xBFhello\n");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_file_with_lone_cr_breaks_is_read_with_lf_and_saved_with_cr() {
    let path = temp("cr.txt");
    std::fs::write(&path, b"a\rb\rc").unwrap();
    let mut opened = open_text(&path).unwrap();
    assert_eq!(opened.format.line_ending, LineEnding::Cr);
    assert_eq!(opened.buffer.read(0, 100), b"a\nb\nc");
    let mut plan = opened.buffer.save_plan(Some(&opened.content), &path);
    plan.format = SaveFormat {
        encoding: Encoding::Utf8,
        bom: false,
        line_ending: Some(LineEnding::Cr),
    };
    write_out(&plan).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"a\rb\rc");
    let _ = std::fs::remove_file(&path);
}
