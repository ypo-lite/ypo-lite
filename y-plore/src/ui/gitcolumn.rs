//! Draws git's symbols (`docs/design/git-plan.md`, G1 and G4): a state's
//! picture, as the settings give it, and a cell of the status column: two
//! places, staged then not staged, each empty or holding its state's symbol
//! (its place says staged or not, the symbol what happened), or the same in
//! words.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::rc::Rc;

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, AlphaBlend, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX,
    DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, HDC, HFONT, SelectObject,
    SetBkMode, SetTextColor, TRANSPARENT,
};
use y_plore::controls::text::scale;
use y_plore::look::{Catalog, Source};
use y_plore::vcs::marks::{self, coverage};
use y_plore::vcs::status::State;
use y_plore::vcs::style::{Symbol, words};

use crate::ui::{gitstyle, listimages, looks};
use y_plore::controls::paint::Rgba;

/// A symbol's side, the room of each of the two places, and the room before
/// the words.
const SYMBOL: i32 = 10;
const PLACE: i32 = 16;
const PAD: i32 = 6;

/// What the list's look says of the drawing.
#[derive(Clone, Copy)]
pub struct Look {
    pub dpi: u32,
    pub dark: bool,
    /// For a colour `<colors>` no longer has.
    pub text: Rgba,
}

/// A square picture of straight-alpha `0xAARRGGBB` words, top row first, of
/// `state`'s symbol, `size` pixels a side. `None`: nothing to draw, for good
/// (`shape="none"`) or until a file's icon is read. An icon the catalog does
/// not have leaves the state's own shape.
pub fn picture(
    state: State,
    size: i32,
    dark: bool,
    text: Rgba,
    catalog: &Catalog,
) -> Option<Vec<u32>> {
    let side = usize::try_from(size).ok().filter(|&side| side > 0)?;
    let style = gitstyle::current();
    let rgb = style.rgb(state, catalog, dark, text.packed());
    let painted = |alpha: Vec<u8>| -> Vec<u32> {
        alpha
            .into_iter()
            .map(|alpha| u32::from(alpha) << 24 | rgb)
            .collect()
    };
    match style.symbol(state) {
        Symbol::Nothing => None,
        Symbol::Shape(shape) => Some(painted(coverage(shape, side))),
        Symbol::Icon(name) => match catalog.icon(&name) {
            Some(Source::Glyph(glyph)) => listimages::glyph_alpha(*glyph, size).map(painted),
            Some(Source::File { path, index }) => {
                looks::image(path, *index, size)?.to_straight_pixels(size)
            }
            None => Some(painted(coverage(marks::mark(state).0, side))),
        },
    }
}

/// The pictures drawn, ready for `AlphaBlend`, and what they were made from:
/// a cell is painted again and again.
#[derive(Default)]
struct Drawn {
    from: (u64, u64, u64),
    pictures: HashMap<(State, i32, bool, u32), Rc<Vec<u32>>>,
}

thread_local! {
    static DRAWN: RefCell<Drawn> = RefCell::default();
}

/// [`picture`] with its colours multiplied by the alpha, kept.
fn ready(state: State, size: i32, look: Look) -> Option<Rc<Vec<u32>>> {
    let from = (
        gitstyle::generation(),
        looks::generation(),
        looks::arrivals(),
    );
    let key = (state, size, look.dark, look.text.packed());
    let kept = DRAWN.with_borrow_mut(|drawn| {
        if drawn.from != from {
            drawn.from = from;
            drawn.pictures.clear();
        }
        drawn.pictures.get(&key).cloned()
    });
    if kept.is_some() {
        return kept;
    }
    let straight = picture(state, size, look.dark, look.text, &looks::catalog())?;
    let ready = Rc::new(multiplied(&straight));
    DRAWN.with_borrow_mut(|drawn| drawn.pictures.insert(key, ready.clone()));
    Some(ready)
}

/// Straight alpha to colours already multiplied by it.
fn multiplied(pixels: &[u32]) -> Vec<u32> {
    pixels
        .iter()
        .map(|&pixel| {
            let alpha = pixel >> 24;
            let part = |shift: u32| (((pixel >> shift) & 0xFF) * alpha / 255) << shift;
            alpha << 24 | part(16) | part(8) | part(0)
        })
        .collect()
}

/// Draws `states` in `cell`, over what the list drew there; nothing goes
/// past the cell.
pub fn draw(hdc: HDC, cell: RECT, states: [Option<State>; 2], look: Look) {
    if states == [None, None] {
        return;
    }
    let (size, place) = (scale(SYMBOL, look.dpi), scale(PLACE, look.dpi));
    // The two places together are in the middle of the cell.
    let first = cell.left + (cell.right - cell.left - 2 * place) / 2;
    let first = first.max(cell.left);
    let top = cell.top + (cell.bottom - cell.top - size) / 2;
    for (side, state) in (0i32..).zip(states) {
        let Some(state) = state else { continue };
        let left = first + side * place + (place - size) / 2;
        if left + size > cell.right {
            continue;
        }
        symbol(hdc, left, top, size, state, look);
    }
}

/// Writes `states` in words in `cell`, with `font`.
pub fn draw_words(
    hdc: HDC,
    cell: RECT,
    states: [Option<State>; 2],
    font: HFONT,
    color: Rgba,
    dpi: u32,
) {
    let mut text: Vec<u16> = words(states).encode_utf16().collect();
    let mut area = RECT {
        left: cell.left + scale(PAD, dpi),
        ..cell
    };
    // An empty `Vec` points nowhere, where `DrawTextW` would read to add its
    // ellipsis.
    if text.is_empty() || area.right <= area.left {
        return;
    }
    let Rgba(red, green, blue, _) = color;
    // SAFETY: the DC the list paints with, our own font.
    unsafe {
        let old = SelectObject(hdc, font.into());
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(u32::from_le_bytes([red, green, blue, 0])));
        DrawTextW(
            hdc,
            &mut text,
            &mut area,
            DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(hdc, old);
    }
}

/// Draws `state`'s symbol, `size` pixels a side, at (`left`, `top`).
pub fn symbol(hdc: HDC, left: i32, top: i32, size: i32, state: State, look: Look) {
    if let Some(pixels) = ready(state, size, look) {
        blend(hdc, left, top, size, &pixels);
    }
}

/// Puts a `size`×`size` picture with its alpha at (`x`, `y`).
fn blend(hdc: HDC, x: i32, y: i32, size: i32, pixels: &[u32]) {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a DIB section of `size`² words, filled with as many, and a DC
    // of ours; both freed here.
    unsafe {
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return;
        };
        if !bits.is_null() && pixels.len() == (size * size) as usize {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
            let source = CreateCompatibleDC(Some(hdc));
            let old = SelectObject(source, bitmap.into());
            let function = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = AlphaBlend(hdc, x, y, size, size, source, 0, 0, size, size, function);
            SelectObject(source, old);
            let _ = DeleteDC(source);
        }
        let _ = DeleteObject(bitmap.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use y_plore::vcs::style::GitStyle;

    const WHITE: Rgba = Rgba(255, 255, 255, 255);

    #[test]
    fn the_colour_is_multiplied_by_the_alpha() {
        assert_eq!(
            multiplied(&[0, 0xFFFF_8000, 0x33FF_8000]),
            [0, 0xFFFF_8000, 0x3333_1900]
        );
    }

    #[test]
    fn a_picture_follows_the_style_a_shape_a_glyph_or_nothing() {
        let catalog = Catalog::default();
        let of = |symbol: Option<Symbol>| {
            let mut style = GitStyle::default();
            style.of_mut(State::Modified).symbol = symbol;
            gitstyle::set(&style);
            picture(State::Modified, 16, false, WHITE, &catalog)
        };
        let default = of(None).expect("a dot");
        assert_eq!(default.len(), 256);
        let diamond = of(Symbol::of_shape("diamond")).expect("a diamond");
        assert_ne!(diamond, default);
        let glyph = of(Some(Symbol::Icon("star".into()))).expect("a glyph");
        assert!(glyph.iter().any(|pixel| pixel >> 24 > 100));
        assert_ne!(glyph, default);
        // An icon that is not in the catalog: the state's own shape.
        assert_eq!(of(Some(Symbol::Icon("no such".into()))), Some(default));
        assert_eq!(of(Some(Symbol::Nothing)), None);
        gitstyle::set(&GitStyle::default());
    }

    /// Painted for real, off screen: an empty text must not reach
    /// `DrawTextW`.
    #[test]
    fn the_words_are_written_off_screen_even_when_there_are_none() {
        // SAFETY: a memory DC of ours, freed below.
        let dc = unsafe { CreateCompatibleDC(None) };
        let cell = RECT {
            left: 0,
            top: 0,
            right: 150,
            bottom: 20,
        };
        let font = HFONT::default();
        draw_words(dc, cell, [None, None], font, WHITE, 96);
        draw_words(dc, cell, [Some(State::Staged), None], font, WHITE, 96);
        draw_words(
            dc,
            RECT::default(),
            [None, Some(State::Modified)],
            font,
            WHITE,
            96,
        );
        // SAFETY: ours.
        let _ = unsafe { DeleteDC(dc) };
    }
}
