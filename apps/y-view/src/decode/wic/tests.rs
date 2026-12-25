//! Against the real codecs, on files written here.

use std::path::PathBuf;

use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::{GUID_WICPixelFormat24bppBGR, WICBitmapEncoderNoCache};

use super::*;
use crate::backdrop::Backdrop;

const SMALL: Setting = Setting {
    room: (16, 16),
    backdrop: Backdrop::Plain(0),
    depth: Depth::Bits24,
    turn: Orientation::RIGHT,
    part: None,
};

fn scratch(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("y-view-{}-{name}", std::process::id()))
}

/// A plain JPEG `w` by `h` that states `orientation`.
fn jpeg(path: &Path, (w, h): (u32, u32), orientation: u8) {
    let factory = factory().expect("WIC");
    let pixels = vec![128; (w * h * 3) as usize];
    let name = HSTRING::from(path);
    // SAFETY: a stream, an encoder and one frame, in the order WIC asks.
    unsafe {
        let stream = factory.CreateStream().expect("stream");
        stream
            .InitializeFromFilename(&name, GENERIC_WRITE.0)
            .expect("file");
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())
            .expect("encoder");
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .expect("initialize");
        let (mut frame, mut options) = (None, None);
        encoder
            .CreateNewFrame(&mut frame, &mut options)
            .expect("frame");
        let frame = frame.expect("frame");
        frame.Initialize(options.as_ref()).expect("options");
        frame.SetSize(w, h).expect("size");
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format).expect("format");
        frame.WritePixels(h, w * 3, &pixels).expect("pixels");
        frame.Commit().expect("commit frame");
        encoder.Commit().expect("commit");
    }
    // The EXIF block, put right after the start marker: one entry, 0x0112.
    let mut bytes = std::fs::read(path).expect("read");
    let mut exif = vec![0xFF, 0xE1, 0, 34];
    exif.extend_from_slice(b"Exif\0\0II*\0\x08\0\0\0\x01\0");
    exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, orientation, 0, 0, 0]);
    exif.extend_from_slice(&[0; 4]);
    bytes.splice(2..2, exif);
    std::fs::write(path, bytes).expect("write");
}

#[test]
fn a_photo_is_turned_as_it_says_and_fitted() {
    let file = scratch("turned.jpg");
    jpeg(&file, (64, 32), 6);
    let factory = factory().expect("WIC");
    let upright = Setting {
        turn: Orientation::default(),
        ..SMALL
    };
    let decoded = decode(&factory, &file, upright).expect("decode");
    let full = Setting {
        depth: Depth::Bits32,
        ..upright
    };
    let full = decode(&factory, &file, full).expect("decode");
    let _ = std::fs::remove_file(&file);
    assert_eq!(decoded.natural, (32, 64));
    assert_eq!(decoded.size, (8, 16));
    assert_eq!(decoded.pixels.len(), 8 * 3 * 16);
    assert_eq!(full.pixels.len(), 8 * 4 * 16);
}

#[test]
fn a_file_that_is_no_picture_is_refused() {
    let file = scratch("text.jpg");
    std::fs::write(&file, "not a picture").expect("write");
    let factory = factory().expect("WIC");
    let refused = decode(&factory, &file, SMALL);
    let _ = std::fs::remove_file(&file);
    assert!(refused.is_err());
}

#[test]
fn a_part_of_a_turned_photo_is_read_alone() {
    let file = scratch("part.jpg");
    jpeg(&file, (64, 32), 6);
    let factory = factory().expect("WIC");
    let rect = Rect {
        x: 8,
        y: 4,
        w: 40,
        h: 20,
    };
    let setting = Setting {
        part: Some(view::Part {
            rect,
            out: (20, 10),
        }),
        ..SMALL
    };
    let decoded = decode(&factory, &file, setting).expect("decode");
    let _ = std::fs::remove_file(&file);
    // Turned upright by the file, then right by the user: as stored again.
    assert_eq!(decoded.natural, (64, 32));
    assert_eq!(decoded.rect, rect);
    assert_eq!(decoded.size, (20, 10));
    assert_eq!(decoded.pixels.len(), 20 * 3 * 10);
}

#[test]
fn a_picture_over_the_limit_is_refused_with_its_size() {
    assert_eq!(length((1000, 1000), 4).expect("small"), 4_000_000);
    for (size, pixel) in [((8000, 7000), 4), ((u32::MAX, u32::MAX), 4)] {
        let why = length(size, pixel).expect_err("too large").message();
        assert!(why.starts_with(failure::TOO_LARGE), "{why}");
    }
    assert!(length((8000, 7000), 3).is_ok(), "24 bits take more pixels");
}
