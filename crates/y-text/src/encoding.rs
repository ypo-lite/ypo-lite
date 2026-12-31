//! How a file is written: its encoding, its byte-order mark, its line
//! endings, found in the first window of the file.
//!
//! The editor works on UTF-8 with `\n` or `\r\n` breaks. A file that is UTF-8
//! is read in place (a byte-order mark is skipped, not copied). A file that
//! is UTF-16, ANSI, or breaks its lines with a lone `\r` is **streamed** to a
//! scratch file in UTF-8, block by block ([`open_text`]), so the file is never
//! held whole in memory and the original is untouched until a save, which
//! streams the text back in the encoding and the line endings it had
//! ([`Encoder`]). A save that cannot say a character in the target encoding
//! fails; it never replaces it.
//!
//! A file with a `NUL` byte in its first window that is not UTF-16 is
//! **binary** ([`looks_binary`]): it is read in place, byte for byte, never
//! converted.

mod convert;
mod open;
mod scratch;

pub use convert::{Decoder, Encoder};
pub use open::{Opened, open_as, open_text};
pub use scratch::{Scratch, set_scratch_folder};

/// How much of the file's start the detection looks at.
pub const HEAD: usize = 64 * 1024;

/// How the characters of a file are written as bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Encoding {
    /// One to four bytes a character; what the editor works in.
    Utf8,
    /// Two bytes a unit, low byte first (what Windows calls "Unicode").
    Utf16Le,
    /// Two bytes a unit, high byte first.
    Utf16Be,
    /// The system's ANSI code page.
    Ansi,
}

/// How a file breaks its lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnding {
    /// `\n` (Unix).
    Lf,
    /// `\r\n` (Windows).
    CrLf,
    /// `\r` alone (old Mac).
    Cr,
}

impl LineEnding {
    /// The bytes of one break.
    pub fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::Lf => b"\n",
            Self::CrLf => b"\r\n",
            Self::Cr => b"\r",
        }
    }

    /// "LF", "CRLF" or "CR", for the status bar.
    pub fn label(self) -> &'static str {
        match self {
            Self::Lf => "LF",
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
        }
    }
}

/// What a file is, to be kept when it is saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Format {
    /// How the characters are written.
    pub encoding: Encoding,
    /// A byte-order mark starts the file.
    pub bom: bool,
    /// The kind of the first break found (the default for a file with none).
    pub line_ending: LineEnding,
    /// The first window holds other line endings than `line_ending`.
    pub mixed: bool,
}

impl Format {
    /// A document that has no file yet: Windows' habits.
    pub const NEW: Format = Format {
        encoding: Encoding::Utf8,
        bom: false,
        line_ending: LineEnding::CrLf,
        mixed: false,
    };

    /// "UTF-8", "UTF-16 LE BOM"..., for the status bar.
    pub fn encoding_label(&self) -> &'static str {
        match (self.encoding, self.bom) {
            (Encoding::Utf8, false) => "UTF-8",
            (Encoding::Utf8, true) => "UTF-8 BOM",
            (Encoding::Utf16Le, false) => "UTF-16 LE",
            (Encoding::Utf16Le, true) => "UTF-16 LE BOM",
            (Encoding::Utf16Be, false) => "UTF-16 BE",
            (Encoding::Utf16Be, true) => "UTF-16 BE BOM",
            (Encoding::Ansi, _) => "ANSI",
        }
    }
}

/// What a save writes: the encoding, and whether every line break is made the
/// same (`None`: the text's own breaks are kept as they are).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveFormat {
    /// How the characters are written.
    pub encoding: Encoding,
    /// Write the encoding's byte-order mark first.
    pub bom: bool,
    /// `Some`: every break is made this kind; `None`: they are kept.
    pub line_ending: Option<LineEnding>,
}

impl Default for SaveFormat {
    fn default() -> Self {
        Self {
            encoding: Encoding::Utf8,
            bom: false,
            line_ending: None,
        }
    }
}

/// The length of the byte-order mark of an encoding.
pub fn bom_len(encoding: Encoding, bom: bool) -> u64 {
    match (encoding, bom) {
        (Encoding::Utf8, true) => 3,
        (Encoding::Utf16Le | Encoding::Utf16Be, true) => 2,
        _ => 0,
    }
}

/// The encoding of a file of `size` bytes that starts with `head`, and
/// whether it has a byte-order mark.
pub fn detect_encoding(head: &[u8], size: u64) -> (Encoding, bool) {
    // UTF-16 is made of pairs: a file of an odd size is not.
    let even = size.is_multiple_of(2);
    if head.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (Encoding::Utf8, true);
    }
    if even && head.starts_with(&[0xFF, 0xFE]) {
        return (Encoding::Utf16Le, true);
    }
    if even && head.starts_with(&[0xFE, 0xFF]) {
        return (Encoding::Utf16Be, true);
    }
    if even && let Some(encoding) = utf16_without_mark(head) {
        return (encoding, false);
    }
    match std::str::from_utf8(head) {
        Ok(_) => (Encoding::Utf8, false),
        // A character cut by the end of the window is not an error.
        Err(e) if e.error_len().is_none() => (Encoding::Utf8, false),
        Err(_) => (Encoding::Ansi, false),
    }
}

/// Whether a file of `size` bytes that starts with `head` is not text: it has
/// a `NUL`, which text only has in UTF-16.
pub fn looks_binary(head: &[u8], size: u64) -> bool {
    let (encoding, _) = detect_encoding(head, size);
    matches!(encoding, Encoding::Utf8 | Encoding::Ansi) && head.contains(&0)
}

/// Text in UTF-16 without a mark is mostly ASCII: a zero in every other byte.
/// Two zeros together would be a `NUL` character: that is binary data.
fn utf16_without_mark(head: &[u8]) -> Option<Encoding> {
    let pairs = head.len() / 2;
    if pairs < 4 {
        return None;
    }
    let (mut even, mut odd) = (0, 0);
    for pair in head.as_chunks::<2>().0 {
        if *pair == [0, 0] {
            return None;
        }
        even += usize::from(pair[0] == 0);
        odd += usize::from(pair[1] == 0);
    }
    if odd * 3 > pairs && even * 10 < pairs {
        Some(Encoding::Utf16Le)
    } else if even * 3 > pairs && odd * 10 < pairs {
        Some(Encoding::Utf16Be)
    } else {
        None
    }
}

/// The line ending of the first break in `text` (UTF-8), and whether other
/// kinds come after it. `None` if there is no break.
///
/// A lone `\r` first is not enough to say [`LineEnding::Cr`] when there are
/// `\n` further on: reading such a file with its `\r` made `\n` would write
/// those `\n` back as `\r`. The kind is then the one of the first `\n`.
pub fn detect_line_ending(text: &[u8]) -> Option<(LineEnding, bool)> {
    let (mut first, mut mixed) = (None, false);
    let mut i = 0;
    while i < text.len() {
        let kind = match text[i] {
            b'\n' => LineEnding::Lf,
            b'\r' if text.get(i + 1) == Some(&b'\n') => {
                i += 1;
                LineEnding::CrLf
            }
            // A `\r` that ends the window may start a `\r\n`: unknown.
            b'\r' if i + 1 == text.len() => break,
            b'\r' => LineEnding::Cr,
            _ => {
                i += 1;
                continue;
            }
        };
        match first {
            None => first = Some(kind),
            Some(LineEnding::Cr) if kind != LineEnding::Cr => (first, mixed) = (Some(kind), true),
            Some(f) if f != kind => mixed = true,
            Some(_) => {}
        }
        i += 1;
    }
    first.map(|f| (f, mixed))
}

#[cfg(test)]
mod tests;
