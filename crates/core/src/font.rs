//! Fonts: [`Font`], a GDI font to draw and measure text with (what an
//! overlay's canvas uses), and [`has_glyphs`].
//!
//! Which characters an installed font draws, asked of GDI. For a picker that
//! offers the glyphs of an icon font (Segoe Fluent Icons) without a list of
//! them written by hand: the font says which of its private-use characters
//! it has.
//!
//! ```ignore
//! let codes: Vec<char> = ('\u{E700}'..='\u{E7FF}').collect();
//! if let Some(has) = y_core::font::has_glyphs("Segoe Fluent Icons", &codes) {
//!     let drawn: Vec<char> = codes.iter().zip(has).filter(|(_, h)| *h).map(|(c, _)| *c).collect();
//! }
//! ```

use windows::Win32::Foundation::{LPARAM, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateFontIndirectW, CreateFontW, DEFAULT_CHARSET, DeleteObject, EnumFontFamiliesExW,
    FF_DONTCARE, FIXED_PITCH, FW_BOLD, FW_NORMAL, GGI_MARK_NONEXISTING_GLYPHS, GetDC,
    GetGlyphIndicesW, GetTextExtentExPointW, GetTextExtentPoint32W, GetTextFaceW, HFONT, LOGFONTW,
    ReleaseDC, SelectObject, TEXTMETRICW,
};
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::WindowsAndMessaging::{NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS};
use windows::core::{Error, HSTRING, PCWSTR, Result};

use crate::gdi::{MemoryDc, Owned};

/// `value` device-independent pixels at `dpi`.
pub fn scale(value: i32, dpi: u32) -> i32 {
    (value as i64 * dpi as i64 / 96) as i32
}

/// The system's message font (what dialogs and Explorer's list use) at `dpi`.
/// The caller owns it and deletes it with `DeleteObject`.
pub fn message_font(dpi: u32) -> HFONT {
    // SAFETY: a valid LOGFONTW.
    unsafe { CreateFontIndirectW(&message_logfont(dpi)) }
}

/// The height of the message font at `dpi`, in pixels: the size to ask the
/// painter ([`Gdi`](crate::paint::Gdi)) for text as large as the system's.
pub fn message_font_height(dpi: u32) -> f32 {
    message_logfont(dpi).lfHeight.unsigned_abs().max(1) as f32
}

fn message_logfont(dpi: u32) -> LOGFONTW {
    let mut metrics = NONCLIENTMETRICSW {
        cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
        ..Default::default()
    };
    // SAFETY: `metrics` is a valid buffer of the announced size.
    let _ = unsafe {
        SystemParametersInfoForDpi(
            SPI_GETNONCLIENTMETRICS.0,
            metrics.cbSize,
            Some(&mut metrics as *mut _ as *mut _),
            0,
            dpi,
        )
    };
    metrics.lfMessageFont
}

/// For each of `chars`, whether the font `face` has a glyph for it. `None`
/// when no font of that name is installed (GDI would answer for another
/// one). Only characters of the Basic Multilingual Plane are asked; the others
/// count as missing.
pub fn has_glyphs(face: &str, chars: &[char]) -> Option<Vec<bool>> {
    let wide: Vec<u16> = face.encode_utf16().collect();
    let mut font = LOGFONTW::default();
    if wide.len() >= font.lfFaceName.len() {
        return None;
    }
    font.lfFaceName[..wide.len()].copy_from_slice(&wide);
    font.lfHeight = -32;

    // A memory DC: nothing is drawn, the font is only asked.
    let memory = MemoryDc::new(None)?;
    let handle = unsafe { CreateFontIndirectW(&font) };
    if handle.is_invalid() {
        return None;
    }
    // SAFETY: just created, owned by nothing else.
    let handle = unsafe { Owned::new(handle) };
    let _selected = memory.select(*handle);
    let dc = memory.handle();

    let mut chosen = [0u16; 32];
    let length = unsafe { GetTextFaceW(dc, Some(&mut chosen)) };
    let chosen = String::from_utf16_lossy(&chosen[..(length.max(1) as usize - 1).min(32)]);
    chosen.eq_ignore_ascii_case(face).then(|| {
        let units: Vec<u16> = chars
            .iter()
            .map(|c| u16::try_from(*c as u32).unwrap_or(0xFFFF))
            .collect();
        let mut indices = vec![0u16; units.len()];
        let done = unsafe {
            GetGlyphIndicesW(
                dc,
                PCWSTR(units.as_ptr()),
                units.len() as i32,
                indices.as_mut_ptr(),
                GGI_MARK_NONEXISTING_GLYPHS,
            )
        };
        if done == u32::MAX {
            return vec![false; chars.len()];
        }
        // A missing glyph is 0xFFFF; a character outside the plane was sent
        // as 0xFFFF too, which no font has.
        units
            .iter()
            .zip(indices)
            .map(|(unit, index)| *unit != 0xFFFF && index != 0xFFFF)
            .collect()
    })
}

/// The installed families whose characters all have one width, by name: what
/// a picker of an editor's face offers. The `@` twins for vertical text are
/// left out.
pub fn monospaced_faces() -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let Some(memory) = MemoryDc::new(None) else {
        return found;
    };
    let every_family = LOGFONTW {
        lfCharSet: DEFAULT_CHARSET,
        ..Default::default()
    };
    // SAFETY: `keep_fixed` runs only during the call, which is when `found`
    // is reached through the pointer and by nothing else.
    unsafe {
        EnumFontFamiliesExW(
            memory.handle(),
            &every_family,
            Some(keep_fixed),
            LPARAM(&raw mut found as isize),
            0,
        );
    }
    // A family comes once for each of its character sets.
    found.sort_by_key(|name| name.to_lowercase());
    found.dedup();
    found
}

unsafe extern "system" fn keep_fixed(
    font: *const LOGFONTW,
    _: *const TEXTMETRICW,
    _: u32,
    found: LPARAM,
) -> i32 {
    // SAFETY: GDI hands a valid font, and `found` is the list of the caller.
    let (font, found) = unsafe { (&*font, &mut *(found.0 as *mut Vec<String>)) };
    if font.lfPitchAndFamily & 3 == FIXED_PITCH.0 {
        let length = font.lfFaceName.iter().position(|&c| c == 0);
        let name = String::from_utf16_lossy(&font.lfFaceName[..length.unwrap_or(32)]);
        if !name.starts_with('@') {
            found.push(name);
        }
    }
    1
}

/// RAII wrapper around a GDI font.
pub struct Font {
    pub(crate) handle: HFONT,
}

impl Font {
    /// A font by family name and height in pixels — physical pixels, so scale
    /// the value with [`crate::monitor::Monitor::scaled`] on a high-DPI
    /// screen.
    pub fn new(family: &str, height: i32, bold: bool) -> Result<Self> {
        let family = HSTRING::from(family);
        let handle = unsafe {
            CreateFontW(
                -height, // negative: character height rather than cell height
                0,
                0,
                0,
                if bold {
                    FW_BOLD.0 as i32
                } else {
                    FW_NORMAL.0 as i32
                },
                0,
                0,
                0,
                DEFAULT_CHARSET,
                Default::default(),
                Default::default(),
                Default::default(),
                FF_DONTCARE.0 as u32,
                PCWSTR(family.as_ptr()),
            )
        };

        if handle.is_invalid() {
            return Err(Error::from_thread());
        }

        Ok(Self { handle })
    }

    /// The width and height `text` takes on one line in this font, in pixels
    /// — what an overlay sized to its content needs before it can be created.
    pub fn measure(&self, text: &str) -> (i32, i32) {
        let text: Vec<u16> = text.encode_utf16().collect();
        let mut size = SIZE::default();
        unsafe {
            let dc = GetDC(None);
            let previous = SelectObject(dc, self.handle.into());
            let _ = GetTextExtentPoint32W(dc, &text, &mut size);
            SelectObject(dc, previous);
            ReleaseDC(None, dc);
        }
        (size.cx, size.cy)
    }

    /// Where each caret position of `text` falls, in pixels from the left of
    /// the text: entry `n` is the width of the first `n` UTF-16 units, so
    /// there are one more entries than units, the first `0` and the last the
    /// whole width. What a caret or a selection highlight needs, from the
    /// positions `y-pop`'s text input keeps in the same unit. The two halves
    /// of a surrogate pair share an offset (a caret never sits between them).
    pub fn caret_offsets(&self, text: &str) -> Vec<i32> {
        let units: Vec<u16> = text.encode_utf16().collect();
        let mut offsets = vec![0; units.len() + 1];
        if units.is_empty() {
            return offsets;
        }

        let mut size = SIZE::default();
        unsafe {
            let dc = GetDC(None);
            let previous = SelectObject(dc, self.handle.into());
            let _ = GetTextExtentExPointW(
                dc,
                PCWSTR(units.as_ptr()),
                units.len() as i32,
                i32::MAX,
                None,
                Some(offsets[1..].as_mut_ptr()),
                &mut size,
            );
            SelectObject(dc, previous);
            ReleaseDC(None, dc);
        }

        // Never go backwards, whatever the font does with combining marks.
        for at in 1..offsets.len() {
            offsets[at] = offsets[at].max(offsets[at - 1]);
        }
        offsets
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.handle.into()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_monospaced_faces_are_listed_once_each() {
        let faces = monospaced_faces();
        assert!(faces.iter().any(|face| face == "Consolas"), "{faces:?}");
        assert!(
            !faces
                .iter()
                .any(|face| face == "Arial" || face.starts_with('@'))
        );
        assert!(faces.windows(2).all(|pair| pair[0] != pair[1]));
    }

    #[test]
    fn a_font_that_is_not_installed_answers_nothing() {
        assert_eq!(has_glyphs("No Such Font Anywhere", &['a']), None);
    }

    #[test]
    fn a_system_font_has_latin_letters_and_no_private_use_glyphs() {
        // Arial ships with every Windows.
        let has = has_glyphs("Arial", &['a', 'Z', '\u{E734}', '😀']).expect("Arial");
        assert_eq!(has, [true, true, false, false]);
    }
}
