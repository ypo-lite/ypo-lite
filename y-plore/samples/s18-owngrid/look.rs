//! Sizes, colours and fonts, after the user's screenshots of Explorer
//! (measured on them by eye, at what looks like 100 %).

use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::{
    CLEARTYPE_QUALITY, CreateFontIndirectW, CreateFontW, DeleteObject, FONT_CHARSET,
    FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, GetObjectW, HFONT, LOGFONTW,
};
use windows::Win32::Graphics::Gdi::{GetDC, GetTextMetricsW, ReleaseDC, SelectObject, TEXTMETRICW};
use windows::core::w;
use y_plore::ui::{message_font, scale};

use crate::settings::{Layout, Settings};

/// The pixels of a layout at a size, a density and a scaling.
#[derive(Clone, Copy, Debug)]
pub struct Metrics {
    /// A cell; a width of 0 is the whole list's.
    pub cell: (i32, i32),
    /// A heading's height.
    pub heading: i32,
    /// The picture's side.
    pub picture: i32,
    /// Where a heading's chevron starts.
    pub chevron: i32,
    /// Rows: where an item's highlight starts, after the chevron's place.
    /// Grid: where the first cell starts. List: from a cell's left.
    pub highlight: i32,
    /// Where an item's picture starts: rows, in the list; list, in its cell.
    pub indent: i32,
    /// Where a heading's title starts.
    pub title: i32,
    /// Content and grid: what is left free at the right.
    pub inset: i32,
}

pub fn metrics(settings: &Settings, dpi: u32, grouped: bool) -> Metrics {
    let px = |value| scale(value, dpi);
    let picture = px(settings.size());
    let roomy = |tight, wide| px(if settings.compact { tight } else { wide });
    // Not grouped, there is no chevron to make room for.
    let step = if grouped { px(10) } else { 0 };
    let list_heading = roomy(24, 30);
    let (cell, heading) = match settings.layout {
        // A heading is as high as a row.
        Layout::Details => {
            let row = picture.max(px(16)) + roomy(4, 12);
            ((0, row), row)
        }
        Layout::Content => ((0, picture.max(px(34)) + roomy(6, 16)), list_heading),
        // Two lines of name under the picture.
        Layout::Grid => {
            let width = (picture + roomy(16, 28)).max(roomy(72, 76));
            ((width, picture + px(34) + roomy(6, 14)), list_heading)
        }
        // Every column is as wide: the real list would fit its names.
        Layout::List => (
            (picture + px(210), picture.max(px(16)) + roomy(4, 16)),
            list_heading,
        ),
    };
    let (highlight, indent) = match settings.layout {
        Layout::Details => (px(5) + step, px(9) + step),
        Layout::Content => (px(5) + step, px(30) + step),
        Layout::Grid => (px(5) + step, 0),
        Layout::List => (px(5) + step, px(11) + step),
    };
    Metrics {
        cell,
        heading,
        picture,
        chevron: px(6),
        highlight,
        indent,
        title: px(22),
        inset: px(18),
    }
}

#[derive(Clone, Copy)]
pub struct Colors {
    pub background: COLORREF,
    pub text: COLORREF,
    pub dimmed: COLORREF,
    pub separator: COLORREF,
    pub hover: COLORREF,
    /// Selected, with the keyboard in the list and not.
    pub selected: COLORREF,
    pub selected_away: COLORREF,
    pub focus: COLORREF,
    pub band_edge: COLORREF,
    pub band_fill: u32,
}

/// `0x00BBGGRR`, from `0xRRGGBB`.
const fn rgb(value: u32) -> COLORREF {
    COLORREF((value & 0x00_FF00) | (value >> 16) | ((value & 0xFF) << 16))
}

pub fn colors(dark: bool) -> Colors {
    if dark {
        Colors {
            background: rgb(0x19_1919),
            text: rgb(0xF0_F0F0),
            dimmed: rgb(0xC4_C4C4),
            separator: rgb(0x33_3333),
            hover: rgb(0x2D_2D2D),
            selected: rgb(0x4D_4D4D),
            selected_away: rgb(0x38_3838),
            focus: rgb(0x8A_8A8A),
            band_edge: rgb(0x3A_96DD),
            band_fill: 0x3A_96DD,
        }
    } else {
        Colors {
            background: rgb(0xFF_FFFF),
            text: rgb(0x1A_1A1A),
            dimmed: rgb(0x5C_5C5C),
            separator: rgb(0xE5_E5E5),
            hover: rgb(0xE5_F3FF),
            selected: rgb(0xCC_E8FF),
            selected_away: rgb(0xD9_D9D9),
            focus: rgb(0x7A_9CC0),
            band_edge: rgb(0x00_78D7),
            band_fill: 0x00_78D7,
        }
    }
}

pub struct Fonts {
    /// Rows, and content's second line.
    pub plain: HFONT,
    /// Headings and content's names.
    pub large: HFONT,
    /// The chevrons.
    pub symbols: HFONT,
    /// The height of a line of each.
    pub plain_height: i32,
    pub large_height: i32,
}

fn line_height(font: HFONT) -> i32 {
    let mut metrics = TEXTMETRICW::default();
    // SAFETY: the screen's DC, given back at once, with the font put back.
    unsafe {
        let dc = GetDC(None);
        let old = SelectObject(dc, font.into());
        let _ = GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(None, dc);
    }
    metrics.tmHeight.max(1)
}

impl Fonts {
    pub fn new(dpi: u32) -> Self {
        let plain = message_font(dpi);
        let mut log = LOGFONTW::default();
        // SAFETY: a font, and a buffer of the size given; fonts of our own,
        // deleted by `Drop`.
        unsafe {
            GetObjectW(
                plain.into(),
                size_of::<LOGFONTW>() as i32,
                Some((&raw mut log).cast()),
            );
            log.lfHeight = log.lfHeight * 6 / 5;
            let large = CreateFontIndirectW(&log);
            let symbols = CreateFontW(
                -scale(9, dpi),
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                FONT_CHARSET(1),
                FONT_OUTPUT_PRECISION(0),
                FONT_CLIP_PRECISION(0),
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe Fluent Icons"),
            );
            Self {
                plain,
                large,
                symbols,
                plain_height: line_height(plain),
                large_height: line_height(large),
            }
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for font in [self.plain, self.large, self.symbols] {
            // SAFETY: our own fonts, no longer selected anywhere.
            let _ = unsafe { DeleteObject(font.into()) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_turned_round_for_gdi() {
        assert_eq!(rgb(0x11_2233).0, 0x0033_2211);
    }
}
