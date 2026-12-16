//! A document's unsaved changes, written down to come back at another run.
//! The record holds the changes and what a save would write; the file they
//! are over is the host's to keep a copy of ([`TextView::original`]), for the
//! day the file is no longer what it was.

use std::path::{Path, PathBuf};

use y_text::buffer::{Buffer, Changes};
use y_text::encoding::{self, Encoding, Format, LineEnding, Scratch};
use y_text::lineindex::LineIndex;
use y_text::save::Stamp;

use super::{Nature, TextView};

/// What [`TextView::restore`] made of a record.
pub enum Restored {
    /// The text as it was. `file_changed`: it is over the copy of the file,
    /// which is no longer what it was.
    Text {
        view: Box<TextView>,
        file_changed: bool,
    },
    /// The file is no longer what the changes were made on and there is no
    /// copy of it: what was typed, to be kept aside.
    Lost { typed: Vec<u8> },
    /// The record cannot be read.
    Bad,
}

const ENCODINGS: [Encoding; 4] = [
    Encoding::Utf8,
    Encoding::Utf16Le,
    Encoding::Utf16Be,
    Encoding::Ansi,
];
const ENDINGS: [LineEnding; 3] = [LineEnding::Lf, LineEnding::CrLf, LineEnding::Cr];
/// A format is written in three bytes.
const FORMAT: usize = 3;

fn write_format(format: Format, out: &mut Vec<u8>) {
    let encoding = ENCODINGS
        .iter()
        .position(|&e| e == format.encoding)
        .unwrap_or(0);
    let ending = ENDINGS
        .iter()
        .position(|&e| e == format.line_ending)
        .unwrap_or(0);
    out.extend_from_slice(&[
        encoding as u8,
        ending as u8,
        u8::from(format.bom) | u8::from(format.mixed) << 1,
    ]);
}

fn read_format(bytes: &[u8]) -> Option<Format> {
    Some(Format {
        encoding: *ENCODINGS.get(usize::from(*bytes.first()?))?,
        line_ending: *ENDINGS.get(usize::from(*bytes.get(1)?))?,
        bom: bytes.get(2)? & 1 != 0,
        mixed: bytes.get(2)? & 2 != 0,
    })
}

impl TextView {
    /// The record of the unsaved changes.
    pub fn backup(&self) -> Vec<u8> {
        let mut out = Vec::new();
        write_format(self.format, &mut out);
        write_format(self.target, &mut out);
        let (len, time) = self.stamp.map_or((0, None), Stamp::parts);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&time.map_or(u64::MAX, |t| t).to_le_bytes());
        self.buffer.changes().write(&mut out);
        out
    }

    /// The bytes the text is read over, while they are what they were: the
    /// file, or its UTF-8 copy. With its size and time, to name a copy.
    pub fn original(&self) -> Option<(PathBuf, u64, u64)> {
        let path = self.path.as_deref()?;
        let content = self.content.clone()?;
        let stamp = self.stamp?;
        // The file itself must not have changed since it was read.
        if content == path && Stamp::of(path).ok()? != stamp {
            return None;
        }
        let (len, time) = stamp.parts();
        Some((content, len, time.unwrap_or(0)))
    }

    /// The name [`TextView::original`] gives, for a record.
    pub fn original_of(record: &[u8]) -> Option<(u64, u64)> {
        let number = |at: usize| Some(u64::from_le_bytes(record.get(at..at + 8)?.try_into().ok()?));
        let time = number(2 * FORMAT + 8)?;
        Some((number(2 * FORMAT)?, if time == u64::MAX { 0 } else { time }))
    }

    /// The document `record` was written from: of the file at `path`, or with
    /// none. `copy` gives the file the host kept of its original bytes,
    /// asked only if it is needed, with what deletes it if it is temporary.
    pub fn restore(
        path: Option<&Path>,
        record: &[u8],
        copy: impl FnOnce() -> Option<(PathBuf, Option<Scratch>)>,
    ) -> Restored {
        let header = 2 * FORMAT + 16;
        let (Some(format), Some(target), Some((len, time)), Some(changes)) = (
            read_format(record),
            record.get(FORMAT..).and_then(read_format),
            Self::original_of(record),
            record.get(header..).and_then(Changes::read),
        ) else {
            return Restored::Bad;
        };
        let lost = || Restored::Lost {
            typed: changes.typed().to_vec(),
        };
        let Some(path) = path else {
            let mut view = TextView::empty_as(format);
            view.target = target;
            return match view.buffer.apply_changes(&changes) {
                true => Restored::Text {
                    view: Box::new(view),
                    file_changed: false,
                },
                false => Restored::Bad,
            };
        };
        let then = Stamp::from_parts(len, (time != 0).then_some(time));
        let same = Stamp::of(path).is_ok_and(|now| now == then);
        // Only a text has changes: a binary one was read in an encoding.
        let opened = if same {
            encoding::open_as(path, Some(format.encoding))
                .map(|opened| (opened.buffer, opened.content, opened.binary))
        } else if let Some((copy, scratch)) = copy() {
            Buffer::open_skipping(&copy, changes.skip, scratch).map(|buffer| (buffer, copy, false))
        } else {
            return lost();
        };
        let Ok((mut buffer, content, binary)) = opened else {
            return lost();
        };
        let index = LineIndex::start(&content, buffer.len());
        if !buffer.apply_changes(&changes) {
            return lost();
        }
        let mut view = Self::with(
            buffer,
            Some(index),
            Some(path.to_path_buf()),
            Some(content),
            format,
        );
        view.target = target;
        view.nature = Nature::of(binary, true);
        view.stamp = Some(then);
        view.detected = view.detect_indent();
        Restored::Text {
            view: Box::new(view),
            file_changed: !same,
        }
    }

    /// The language chosen by hand, if one was.
    pub fn chosen_language(&self) -> Option<crate::Language> {
        self.language
    }

    /// Where the caret and the first row shown are, as [`TextView::go_back`]
    /// takes them.
    pub fn place(&self) -> (u64, u64) {
        (self.caret, self.top)
    }

    /// Puts the caret and the first row shown back where they were.
    pub fn go_back(&mut self, caret: u64, top: u64) {
        self.single();
        self.caret = caret.min(self.buffer.len());
        self.anchor = None;
        self.want_col = None;
        let top = self.top_for(top);
        self.set_top(top, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, bytes: &[u8]) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("y-textedit-backup-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn text(view: &mut TextView) -> String {
        String::from_utf8(view.buffer.read(0, view.buffer.len() as usize)).unwrap()
    }

    /// A file opened, typed in at its start, then recorded and copied.
    fn edited(name: &str, bytes: &[u8]) -> (PathBuf, PathBuf, Vec<u8>) {
        let path = file(name, bytes);
        let mut view = TextView::open(&path).unwrap();
        view.type_text("new ");
        let (content, ..) = view.original().unwrap();
        let copy = file(&format!("{name}.orig"), &std::fs::read(content).unwrap());
        (path, copy, view.backup())
    }

    fn given(copy: Option<&Path>) -> impl FnOnce() -> Option<(PathBuf, Option<Scratch>)> {
        move || copy.map(|copy| (copy.to_path_buf(), None))
    }

    fn restored(path: &Path, record: &[u8], copy: Option<&Path>) -> (TextView, bool) {
        match TextView::restore(Some(path), record, given(copy)) {
            Restored::Text { view, file_changed } => (*view, file_changed),
            Restored::Lost { .. } => panic!("lost {path:?} {copy:?}"),
            Restored::Bad => panic!("bad {path:?}"),
        }
    }

    #[test]
    fn the_changes_come_back_over_the_file_or_over_its_copy() {
        for (name, bytes) in [
            ("plain", b"old text\r\n".to_vec()),
            ("mark", b"\xEF\xBB\xBFold text\r\n".to_vec()),
            (
                "wide",
                [0xFF, 0xFE]
                    .into_iter()
                    .chain("old text\r\n".bytes().flat_map(|b| [b, 0]))
                    .collect(),
            ),
        ] {
            let (path, copy, record) = edited(name, &bytes);
            let (mut view, changed) = restored(&path, &record, Some(&copy));
            assert_eq!(
                (text(&mut view).as_str(), changed),
                ("new old text\r\n", false),
                "{name}"
            );
            assert!(view.is_modified());

            std::fs::write(&path, b"something else entirely\n").unwrap();
            let (mut view, changed) = restored(&path, &record, Some(&copy));
            assert_eq!(
                (text(&mut view).as_str(), changed),
                ("new old text\r\n", true),
                "{name}"
            );
            assert!(view.begin_save().is_err(), "the file changed");

            let Restored::Lost { typed } = TextView::restore(Some(&path), &record, || None) else {
                panic!("no copy, and another file");
            };
            assert_eq!(typed, b"new ");
            std::fs::remove_file(path).ok();
            std::fs::remove_file(copy).ok();
        }
    }

    #[test]
    fn a_document_with_no_file_comes_back() {
        let mut view = TextView::empty();
        view.type_text("notes");
        let record = view.backup();
        let Restored::Text {
            view: mut again, ..
        } = TextView::restore(None, &record, || None)
        else {
            panic!("no text");
        };
        assert_eq!(text(&mut again), "notes");
        assert!(matches!(
            TextView::restore(None, b"junk", || None),
            Restored::Bad
        ));
    }
}
