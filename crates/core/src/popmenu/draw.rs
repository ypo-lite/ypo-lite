//! Painting one level of the menu.

use windows::Win32::Graphics::Gdi::HDC;

use super::levels::{Kind, Level};
use crate::font::{message_font_height, scale};
use crate::paint::{Align, Font, Gdi, Rect, Rgba};

pub(super) struct Palette {
    pub background: Rgba,
    text: Rgba,
    dim: Rgba,
    disabled: Rgba,
    hover: Rgba,
    separator: Rgba,
}

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba(r, g, b, 255)
}

pub(super) fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            background: rgb(44, 44, 44),
            text: rgb(255, 255, 255),
            dim: rgb(170, 170, 170),
            disabled: rgb(112, 112, 112),
            hover: rgb(66, 66, 66),
            separator: rgb(68, 68, 68),
        }
    } else {
        Palette {
            background: rgb(249, 249, 249),
            text: rgb(27, 27, 27),
            dim: rgb(105, 105, 105),
            disabled: rgb(165, 165, 165),
            hover: rgb(232, 232, 232),
            separator: rgb(224, 224, 224),
        }
    }
}

pub(super) fn draw(hdc: HDC, p: &mut Gdi, level: &Level, dpi: u32, dark: bool) {
    let colors = palette(dark);
    let (width, height) = level.size;
    let s = |value: i32| scale(value, dpi) as f32;
    let text_size = message_font_height(dpi);
    let icon_size = s(16);
    p.begin(width, height, colors.background);
    p.clear(colors.background);
    for (index, cell) in level.cells.iter().enumerate() {
        let color = |normal: Rgba| {
            if cell.enabled {
                normal
            } else {
                colors.disabled
            }
        };
        let r = cell.rect;
        let r = Rect::new(
            r.left as f32,
            r.top as f32,
            (r.right - r.left) as f32,
            (r.bottom - r.top) as f32,
        );
        if cell.selectable && level.hot == Some(index) && cell.enabled {
            p.fill(r, s(4), colors.hover);
        }
        match &cell.kind {
            Kind::Separator => {
                let middle = (r.y + r.h / 2.0).floor();
                let inset = s(6);
                p.fill(
                    Rect::new(r.x + inset, middle, r.w - 2.0 * inset, 1.0),
                    0.0,
                    colors.separator,
                );
            }
            Kind::Button { glyph } => {
                let glyph = glyph.to_string();
                p.text(
                    r,
                    &glyph,
                    Font::Icon,
                    icon_size,
                    color(colors.text),
                    Align::Center,
                );
            }
            Kind::Entry {
                label,
                hint,
                glyph,
                chevron,
            } => {
                let inner = s(12);
                if let Some(glyph) = glyph {
                    let slot = Rect::new(r.x + inner, r.y, s(24), r.h);
                    let glyph = glyph.to_string();
                    p.text(
                        slot,
                        &glyph,
                        Font::Icon,
                        icon_size,
                        color(colors.text),
                        Align::Left,
                    );
                }
                let mut right = r.x + r.w - inner;
                if *chevron {
                    let slot = Rect::new(right - s(12), r.y, s(12), r.h);
                    p.text(
                        slot,
                        "\u{203A}",
                        Font::Ui,
                        text_size,
                        colors.dim,
                        Align::Right,
                    );
                    right -= s(18);
                }
                if !hint.is_empty() {
                    let left = r.x + s(150);
                    let slot = Rect::new(left, r.y, right - left, r.h);
                    p.text(slot, hint, Font::Ui, text_size, colors.dim, Align::Right);
                }
                let left = r.x + inner + s(34);
                let end = right - if hint.is_empty() { 0.0 } else { s(60) };
                let slot = Rect::new(left, r.y, end - left, r.h);
                p.text(
                    slot,
                    label,
                    Font::Ui,
                    text_size,
                    color(colors.text),
                    Align::Left,
                );
            }
        }
    }
    p.end(hdc);
}

#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::{GdiFlush, HMONITOR};

    use super::*;
    use crate::gdi::{Dib, MemoryDc, Rows};
    use crate::monitor::Monitor;
    use crate::popmenu::levels::Stack;
    use crate::popmenu::{Button, Entry, Item};

    fn items() -> Vec<Item> {
        let button = |id, glyph, enabled| Button {
            id,
            glyph,
            tip: "",
            enabled,
        };
        let entry = |id, label: &str, hint: &str, glyph, chevron| {
            Item::Entry(Entry {
                id,
                label: label.into(),
                hint: hint.into(),
                glyph,
                enabled: id != 4,
                chevron,
            })
        };
        vec![
            Item::Icons(vec![
                button(1, '\u{E8C6}', true),
                button(2, '\u{E8C8}', false),
            ]),
            entry(3, "Open", "Enter", Some('\u{E8E5}'), false),
            Item::Separator,
            entry(4, "Disabled", "", None, false),
            entry(5, "More options…", "", Some('\u{E712}'), true),
        ]
    }

    /// The menu's pixels, drawn off screen with `hot` highlighted.
    fn painted(dark: bool, hot: Option<usize>) -> Vec<u32> {
        let area = RECT {
            left: 0,
            top: 0,
            right: 1000,
            bottom: 800,
        };
        let monitor = Monitor {
            handle: HMONITOR::default(),
            bounds: area,
            work_area: area,
            dpi: 96,
        };
        let mut stack = Stack::new(&items(), POINT::default(), monitor);
        stack.levels[0].hot = hot;
        let level = &stack.levels[0];
        let image = Dib::new(level.size.0, level.size.1, Rows::TopDown).expect("a DIB section");
        let dc = MemoryDc::new(None).expect("a memory DC");
        {
            let _selected = dc.select(image.handle());
            draw(dc.handle(), &mut Gdi::new(), level, 96, dark);
            // SAFETY: no argument; the pixels are read after it.
            let _ = unsafe { GdiFlush() };
        }
        image
            .bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect()
    }

    #[test]
    fn the_menu_paints_off_screen_and_the_hover_shows() {
        for dark in [false, true] {
            let plain = painted(dark, None);
            let background = palette(dark).background.packed();
            assert_eq!(plain[0], background, "the corner is the background");
            assert!(plain.iter().any(|&p| p != background), "something is drawn");
            // The first entry highlighted: its pixels change.
            assert_ne!(painted(dark, Some(2)), plain);
        }
    }
}
