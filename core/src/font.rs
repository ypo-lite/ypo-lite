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

use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateFontIndirectW, DeleteDC, DeleteObject, GGI_MARK_NONEXISTING_GLYPHS,
    GetGlyphIndicesW, GetTextFaceW, HGDIOBJ, LOGFONTW, SelectObject,
};
use windows::core::PCWSTR;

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
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return None;
    }
    let handle = unsafe { CreateFontIndirectW(&font) };
    if handle.is_invalid() {
        unsafe {
            let _ = DeleteDC(dc);
        }
        return None;
    }
    let previous = unsafe { SelectObject(dc, HGDIOBJ(handle.0)) };

    let mut chosen = [0u16; 32];
    let length = unsafe { GetTextFaceW(dc, Some(&mut chosen)) };
    let chosen = String::from_utf16_lossy(&chosen[..(length.max(1) as usize - 1).min(32)]);
    let answer = chosen.eq_ignore_ascii_case(face).then(|| {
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
    });

    unsafe {
        SelectObject(dc, previous);
        let _ = DeleteObject(HGDIOBJ(handle.0));
        let _ = DeleteDC(dc);
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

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
