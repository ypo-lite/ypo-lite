//! Streaming conversion between a file's encoding and the UTF-8 the editor
//! uses, one block at a time: a character cut by the end of a block waits in
//! `carry` for the next.

use std::io::{self, Write};

use windows::Win32::Globalization::{
    CP_ACP, CP_UTF8, CPINFO, GetACP, GetCPInfo, IsDBCSLeadByteEx, MULTI_BYTE_TO_WIDE_CHAR_FLAGS,
    MultiByteToWideChar, WC_NO_BEST_FIT_CHARS, WideCharToMultiByte,
};
use windows::core::{BOOL, PCSTR};

use super::{Encoding, LineEnding};

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.to_string())
}

/// The system's ANSI code page uses two bytes for some characters.
fn ansi_is_double_byte() -> bool {
    let mut info = CPINFO::default();
    // SAFETY: a valid out pointer.
    unsafe { GetCPInfo(CP_ACP, &mut info) }.is_ok() && info.MaxCharSize > 1
}

fn ansi_to_utf16(bytes: &[u8]) -> io::Result<Vec<u16>> {
    if bytes.is_empty() {
        return Ok(Vec::new());
    }
    let flags = MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0);
    // SAFETY: the slices are valid for the calls.
    let needed = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, None) };
    if needed <= 0 {
        return Err(invalid("text that the ANSI code page cannot read"));
    }
    let mut out = vec![0u16; needed as usize];
    // SAFETY: `out` has the room the first call asked for.
    let done = unsafe { MultiByteToWideChar(CP_ACP, flags, bytes, Some(&mut out)) };
    out.truncate(done.max(0) as usize);
    Ok(out)
}

fn utf16_to_ansi(units: &[u16]) -> io::Result<Vec<u8>> {
    // SAFETY: it only reads a setting of the system.
    encode(unsafe { GetACP() }, units)
}

/// `units` in the system's ANSI code page, which is `code_page`.
fn encode(code_page: u32, units: &[u16]) -> io::Result<Vec<u8>> {
    let refused = || invalid("text with characters that the ANSI code page does not have");
    // Windows' "Use Unicode UTF-8": every character has its bytes, and the
    // call below does not take this code page.
    if code_page == CP_UTF8 {
        return String::from_utf16(units)
            .map(String::into_bytes)
            .map_err(|_| refused());
    }
    if units.is_empty() {
        return Ok(Vec::new());
    }
    let mut replaced = BOOL(0);
    // SAFETY: the slices and the out pointer are valid for the calls.
    let needed = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            WC_NO_BEST_FIT_CHARS,
            units,
            None,
            PCSTR::null(),
            Some(&mut replaced),
        )
    };
    if needed <= 0 || replaced.as_bool() {
        return Err(refused());
    }
    let mut out = vec![0u8; needed as usize];
    // SAFETY: `out` has the room the first call asked for.
    let done = unsafe {
        WideCharToMultiByte(
            CP_ACP,
            WC_NO_BEST_FIT_CHARS,
            units,
            Some(&mut out),
            PCSTR::null(),
            Some(&mut replaced),
        )
    };
    if done <= 0 || replaced.as_bool() {
        return Err(refused());
    }
    out.truncate(done as usize);
    Ok(out)
}

/// A file's bytes to UTF-8.
pub struct Decoder {
    encoding: Encoding,
    carry: Vec<u8>,
    /// Lone `\r` (and `\r\n`) become `\n`.
    cr_to_lf: bool,
    pending_cr: bool,
    double_byte: bool,
}

impl Decoder {
    /// A decoder of `encoding`; with `cr_to_lf` a lone `\r` (and `\r\n`)
    /// becomes `\n`.
    pub fn new(encoding: Encoding, cr_to_lf: bool) -> Self {
        Self {
            encoding,
            carry: Vec::new(),
            cr_to_lf,
            pending_cr: false,
            double_byte: encoding == Encoding::Ansi && ansi_is_double_byte(),
        }
    }

    /// Adds the UTF-8 of `input` to `out`.
    ///
    /// # Errors
    ///
    /// The ANSI code page cannot read the bytes.
    pub fn push(&mut self, input: &[u8], out: &mut Vec<u8>) -> io::Result<()> {
        match self.encoding {
            Encoding::Utf8 => self.breaks(input, out),
            Encoding::Utf16Le | Encoding::Utf16Be => {
                let mut data = std::mem::take(&mut self.carry);
                data.extend_from_slice(input);
                let mut whole = data.len() & !1;
                // A high surrogate waits for its other half.
                if whole >= 2 && (0xD800..0xDC00).contains(&self.unit(&data[whole - 2..whole])) {
                    whole -= 2;
                }
                let units = data[..whole]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| self.unit(pair));
                let text: String = char::decode_utf16(units)
                    .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
                    .collect();
                self.carry = data[whole..].to_vec();
                self.breaks(text.as_bytes(), out);
            }
            Encoding::Ansi => {
                let mut data = std::mem::take(&mut self.carry);
                data.extend_from_slice(input);
                let whole = if self.double_byte {
                    self.complete_len(&data)
                } else {
                    data.len()
                };
                let text = String::from_utf16_lossy(&ansi_to_utf16(&data[..whole])?);
                self.carry = data[whole..].to_vec();
                self.breaks(text.as_bytes(), out);
            }
        }
        Ok(())
    }

    /// The end of the input: what was held back is given.
    pub fn finish(&mut self, out: &mut Vec<u8>) {
        if !self.carry.is_empty() {
            out.extend_from_slice("\u{FFFD}".as_bytes());
            self.carry.clear();
        }
        if self.pending_cr {
            self.pending_cr = false;
            out.push(b'\n');
        }
    }

    fn unit(&self, pair: &[u8]) -> u16 {
        if self.encoding == Encoding::Utf16Le {
            u16::from_le_bytes([pair[0], pair[1]])
        } else {
            u16::from_be_bytes([pair[0], pair[1]])
        }
    }

    /// How much of `data` is whole characters of a double-byte code page: a
    /// lead byte at the very end waits for its second byte.
    fn complete_len(&self, data: &[u8]) -> usize {
        let mut i = 0;
        while i < data.len() {
            // SAFETY: a plain query.
            let lead = unsafe { IsDBCSLeadByteEx(CP_ACP, data[i]) }.is_ok();
            if lead && i + 1 == data.len() {
                return i;
            }
            i += if lead { 2 } else { 1 };
        }
        data.len()
    }

    fn breaks(&mut self, bytes: &[u8], out: &mut Vec<u8>) {
        if !self.cr_to_lf {
            out.extend_from_slice(bytes);
            return;
        }
        for &b in bytes {
            if self.pending_cr {
                self.pending_cr = false;
                out.push(b'\n');
                if b == b'\n' {
                    continue;
                }
            }
            if b == b'\r' {
                self.pending_cr = true;
            } else {
                out.push(b);
            }
        }
    }
}

/// UTF-8 text to a file's bytes: its encoding, its mark, and (if asked) one
/// kind of line break for all.
pub struct Encoder<W: Write> {
    inner: W,
    encoding: Encoding,
    breaks: Option<LineEnding>,
    carry: Vec<u8>,
    pending_cr: bool,
}

impl<W: Write> Encoder<W> {
    /// Writes the byte-order mark (if `bom`) to `inner` at once.
    ///
    /// # Errors
    ///
    /// The mark cannot be written.
    pub fn new(
        mut inner: W,
        encoding: Encoding,
        bom: bool,
        breaks: Option<LineEnding>,
    ) -> io::Result<Self> {
        if bom {
            inner.write_all(match encoding {
                Encoding::Utf8 => &[0xEF, 0xBB, 0xBF],
                Encoding::Utf16Le => &[0xFF, 0xFE],
                Encoding::Utf16Be => &[0xFE, 0xFF],
                Encoding::Ansi => &[],
            })?;
        }
        Ok(Self {
            inner,
            encoding,
            breaks,
            carry: Vec::new(),
            pending_cr: false,
        })
    }

    /// The end of the text. Gives the writer back.
    ///
    /// # Errors
    ///
    /// The text ends in the middle of a character, or the last break cannot
    /// be written.
    pub fn finish(mut self) -> io::Result<W> {
        if self.pending_cr
            && let Some(le) = self.breaks
        {
            self.pending_cr = false;
            self.encode(le.as_bytes())?;
        }
        if !self.carry.is_empty() {
            return Err(invalid("text that ends in the middle of a character"));
        }
        Ok(self.inner)
    }

    fn encode(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.encoding == Encoding::Utf8 {
            return self.inner.write_all(bytes);
        }
        let mut data = std::mem::take(&mut self.carry);
        data.extend_from_slice(bytes);
        let whole = match std::str::from_utf8(&data) {
            Ok(_) => data.len(),
            // A character cut by the end of the block waits for the next.
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => {
                return Err(invalid(
                    "text that is not valid UTF-8, which this encoding needs",
                ));
            }
        };
        let text =
            std::str::from_utf8(&data[..whole]).map_err(|_| invalid("text that is not UTF-8"))?;
        let units: Vec<u16> = text.encode_utf16().collect();
        let written = match self.encoding {
            Encoding::Utf16Le => units.iter().flat_map(|u| u.to_le_bytes()).collect(),
            Encoding::Utf16Be => units.iter().flat_map(|u| u.to_be_bytes()).collect(),
            _ => utf16_to_ansi(&units)?,
        };
        self.carry = data[whole..].to_vec();
        self.inner.write_all(&written)
    }
}

impl<W: Write> Write for Encoder<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let Some(le) = self.breaks else {
            self.encode(buf)?;
            return Ok(buf.len());
        };
        let mut same = Vec::with_capacity(buf.len() + buf.len() / 16);
        for &b in buf {
            if self.pending_cr {
                self.pending_cr = false;
                same.extend_from_slice(le.as_bytes());
                if b == b'\n' {
                    continue;
                }
            }
            match b {
                b'\r' => self.pending_cr = true,
                b'\n' => same.extend_from_slice(le.as_bytes()),
                _ => same.push(b),
            }
        }
        self.encode(&same)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_utf8_system_code_page_writes_the_text_as_utf8() {
        let units: Vec<u16> = "é €".encode_utf16().collect();
        assert_eq!(encode(CP_UTF8, &units).unwrap(), "é €".as_bytes());
        assert!(encode(CP_UTF8, &[0xD800]).is_err(), "half a pair");
    }
}
