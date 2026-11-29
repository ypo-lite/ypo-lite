//! Painting: only the lines on screen, into a bitmap of the window's size.

use std::time::Instant;

use windows::Win32::Foundation::{COLORREF, HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_OVER, AlphaBlend, BLENDFUNCTION, BeginPaint, BitBlt, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateSolidBrush, DT_CENTER, DT_EDITCONTROL, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, DeleteDC, DeleteObject,
    DrawTextW, EndPaint, FillRect, FrameRect, GetTextExtentPoint32W, HDC, HFONT, PAINTSTRUCT,
    SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
};
use windows::Win32::UI::Controls::{ILD_TRANSPARENT, ImageList_Draw};
use y_plore::ui::{push_size, push_time, scale};

use crate::lines::Line;
use crate::look::{Colors, Metrics, colors};
use crate::rows::Row;
use crate::settings::Layout;

use super::{List, with};

const CHEVRON_OPEN: &str = "\u{E70D}";
const CHEVRON_FOLDED: &str = "\u{E76C}";

fn fill(hdc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: a brush made and freed here.
    unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(hdc, &area, brush);
        let _ = DeleteObject(brush.into());
    }
}

fn frame(hdc: HDC, area: RECT, color: COLORREF) {
    // SAFETY: a brush made and freed here.
    unsafe {
        let brush = CreateSolidBrush(color);
        FrameRect(hdc, &area, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// One line of text in `area`, cut with an ellipsis.
fn text(hdc: HDC, value: &str, area: RECT, font: HFONT, color: COLORREF, right: bool) {
    let mut units: Vec<u16> = value.encode_utf16().collect();
    // `DrawTextW` reads past an empty text when asked for an ellipsis.
    if units.is_empty() || area.right <= area.left {
        return;
    }
    let mut area = area;
    let align = if right { DT_RIGHT } else { DT_LEFT };
    // SAFETY: the DC we paint on, our own font, a text that is not empty.
    unsafe {
        SelectObject(hdc, font.into());
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            &mut units,
            &mut area,
            align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

/// Up to two lines, centred, broken inside a long word, cut with an ellipsis.
fn wrapped(hdc: HDC, value: &str, area: RECT, font: HFONT, color: COLORREF) {
    let mut units: Vec<u16> = value.encode_utf16().collect();
    if units.is_empty() || area.right <= area.left {
        return;
    }
    let mut area = area;
    // SAFETY: the DC we paint on, our own font, a text that is not empty.
    unsafe {
        SelectObject(hdc, font.into());
        SetTextColor(hdc, color);
        DrawTextW(
            hdc,
            &mut units,
            &mut area,
            DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
    }
}

/// How wide `value` is in `font`.
pub fn text_width(hdc: HDC, value: &str, font: HFONT) -> i32 {
    let units: Vec<u16> = value.encode_utf16().collect();
    let mut size = Default::default();
    // SAFETY: a DC and a font of ours; a valid out pointer.
    unsafe {
        SelectObject(hdc, font.into());
        let _ = GetTextExtentPoint32W(hdc, &units, &mut size);
    }
    size.cx
}

fn time_of(row: &Row) -> String {
    let mut units = Vec::new();
    push_time(&mut units, row.modified);
    String::from_utf16_lossy(&units)
}

fn size_of_row(row: &Row) -> String {
    let mut units = Vec::new();
    if !row.folder {
        push_size(&mut units, row.size);
    }
    String::from_utf16_lossy(&units)
}

pub fn type_of(row: &Row) -> String {
    match row.extension() {
        _ if row.folder => "File folder".to_string(),
        extension if extension.is_empty() => "File".to_string(),
        extension => format!("{} file", extension.to_uppercase()),
    }
}

/// Whether a line shows as selected. A heading does when its items are all
/// selected, and while it has the focus.
fn shows_selected(list: &List, line: Line) -> bool {
    match line {
        Line::Item(row) => list.selection.has(row),
        Line::Heading(section) => {
            let open = !list.lines.is_folded(section);
            list.selection.focus == Some(line)
                || (open
                    && list
                        .lines
                        .rows_of(section)
                        .iter()
                        .all(|&r| list.selection.has(r)))
        }
    }
}

struct Painter<'a> {
    hdc: HDC,
    metrics: Metrics,
    colors: Colors,
    active: bool,
    list: &'a mut List,
}

impl Painter<'_> {
    fn picture(&mut self, row: usize, x: i32, area: RECT) {
        let icon = self.list.rows[row].icon;
        let top = (area.top + area.bottom - self.metrics.picture) / 2;
        if let Some(images) = self.list.images.as_mut() {
            let slot = images.slot(icon);
            // SAFETY: our own image list and the DC we paint on.
            let _ = unsafe { ImageList_Draw(images.list, slot, self.hdc, x, top, ILD_TRANSPARENT) };
        }
    }

    fn heading(&mut self, section: usize, area: RECT) {
        let chevron = if self.list.lines.is_folded(section) {
            CHEVRON_FOLDED
        } else {
            CHEVRON_OPEN
        };
        let at = |left, right| RECT {
            left,
            right,
            ..area
        };
        // The list layout does not fold: no chevron, as in the screenshot.
        let title_at = if self.list.folds() {
            let left = area.left + self.metrics.chevron;
            text(
                self.hdc,
                chevron,
                at(left, area.left + self.metrics.title),
                self.list.fonts.symbols,
                self.colors.dimmed,
                false,
            );
            area.left + self.metrics.title
        } else {
            area.left + scale(8, self.list.dpi)
        };
        let title = &self.list.lines.sections().list[section].title;
        text(
            self.hdc,
            title,
            at(title_at, area.right),
            self.list.fonts.large,
            self.colors.text,
            false,
        );
    }

    /// A grid's cell: the picture, and the name under it on two lines.
    fn tile(&mut self, row: usize, area: RECT) {
        let name = self.list.rows[row].text();
        let pad = self.list.grid_picture_top();
        let side = self.metrics.picture;
        let (font, color) = (self.list.fonts.plain, self.colors.text);
        let x = (area.left + area.right - side) / 2;
        let picture = RECT {
            top: area.top + pad,
            bottom: area.top + pad + side,
            ..area
        };
        self.picture(row, x, picture);
        let label = self.list.name_box(area).area;
        wrapped(self.hdc, &name, label, font, color);
    }

    /// A list's cell: a small picture and the name.
    fn short(&mut self, row: usize, area: RECT) {
        let name = self.list.rows[row].text();
        self.picture(row, area.left + self.metrics.indent, area);
        let place = self.list.name_box(area);
        let color = self.colors.text;
        text(self.hdc, &name, place.area, place.font, color, false);
    }

    fn details(&mut self, row: usize, area: RECT) {
        let list = &*self.list;
        let data = &list.rows[row];
        let name = data.text();
        let others = [time_of(data), type_of(data), size_of_row(data)];
        let widths = list.widths;
        let font = list.fonts.plain;
        let pad = scale(6, list.dpi);
        self.picture(row, self.metrics.indent, area);
        let cell = |left, right| RECT {
            left,
            right,
            ..area
        };
        let place = self.list.name_box(area);
        text(
            self.hdc,
            &name,
            place.area,
            place.font,
            self.colors.text,
            false,
        );
        let mut x = widths[0];
        for (column, value) in others.iter().enumerate() {
            let width = widths[column + 1];
            // Sizes are against the right, as in the screenshots.
            let right = column == 2;
            let area = cell(x + pad, x + width - pad);
            text(self.hdc, value, area, font, self.colors.dimmed, right);
            x += width;
        }
    }

    /// Name and type on the left; date and size on the right, **at the same
    /// place in every row**, with their labels.
    fn content(&mut self, row: usize, area: RECT) {
        let data = &self.list.rows[row];
        let name = data.text();
        let folder = data.folder;
        let kind = format!("Type: {}", type_of(data));
        let date = format!("Date modified: {}", time_of(data));
        let size = format!("Size: {}", size_of_row(data));
        let pad = scale(8, self.list.dpi);
        let line = scale(17, self.list.dpi);
        let plain = self.list.fonts.plain;
        self.picture(row, self.metrics.indent, area);
        let place = self.list.name_box(area);
        let left = place.area.left;
        let column = self.list.right_column(area);
        let end = area.right - self.metrics.inset - pad;
        let middle = (area.top + area.bottom) / 2;
        let at = |left, right, top| RECT {
            left,
            right,
            top,
            bottom: top + line,
        };
        // A folder has one line, at the top of where a file has two.
        let (first, second) = (middle - line, middle);
        text(
            self.hdc,
            &name,
            place.area,
            place.font,
            self.colors.text,
            false,
        );
        text(
            self.hdc,
            &date,
            at(column, end, first),
            plain,
            self.colors.dimmed,
            false,
        );
        if !folder {
            text(
                self.hdc,
                &kind,
                at(left, column - pad, second),
                plain,
                self.colors.dimmed,
                false,
            );
            text(
                self.hdc,
                &size,
                at(column, end, second),
                plain,
                self.colors.dimmed,
                false,
            );
        }
    }

    fn line(&mut self, at: usize) {
        let Some(line) = self.list.lines.get(at) else {
            return;
        };
        let Some(cell) = self.list.plan.area(at) else {
            return;
        };
        let area = self.list.to_window(cell);
        let selected = shows_selected(self.list, line);
        let hovered = self.list.hover == Some(at);
        let highlight = self.list.to_window(self.list.highlight_of(line, cell));
        if selected {
            let color = if self.active {
                self.colors.selected
            } else {
                self.colors.selected_away
            };
            fill(self.hdc, highlight, color);
        } else if hovered {
            fill(self.hdc, highlight, self.colors.hover);
        }
        if self.list.selection.focus == Some(line) && self.active {
            frame(self.hdc, highlight, self.colors.focus);
        }
        match line {
            Line::Heading(section) => self.heading(section, area),
            Line::Item(row) => match self.list.settings.layout {
                Layout::Details => self.details(row, area),
                Layout::Grid => self.tile(row, area),
                Layout::List => self.short(row, area),
                Layout::Content => {
                    self.content(row, area);
                    if !selected && !hovered {
                        let rule = RECT {
                            left: self.metrics.inset,
                            right: self.list.highlight_right(),
                            top: area.bottom - 1,
                            ..area
                        };
                        // Only between two items.
                        if matches!(self.list.lines.get(at + 1), Some(Line::Item(_))) {
                            fill(self.hdc, rule, self.colors.separator);
                        }
                    }
                }
            },
        }
    }

    fn band(&mut self) {
        let Some(area) = self.list.band.as_ref().map(|band| band.rect(self.list)) else {
            return;
        };
        let (width, height) = (area.right - area.left, area.bottom - area.top);
        if width > 0 && height > 0 {
            // SAFETY: a 1 by 1 bitmap of the band's colour, stretched with a
            // constant alpha; all freed here.
            unsafe {
                let source = CreateCompatibleDC(Some(self.hdc));
                let dot = CreateCompatibleBitmap(self.hdc, 1, 1);
                let old = SelectObject(source, dot.into());
                let color = self.colors.band_fill;
                let swapped = (color & 0x00_FF00) | (color >> 16) | ((color & 0xFF) << 16);
                fill(
                    source,
                    RECT {
                        left: 0,
                        top: 0,
                        right: 1,
                        bottom: 1,
                    },
                    COLORREF(swapped),
                );
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    SourceConstantAlpha: 60,
                    ..Default::default()
                };
                let _ = AlphaBlend(
                    self.hdc, area.left, area.top, width, height, source, 0, 0, 1, 1, blend,
                );
                SelectObject(source, old);
                let _ = DeleteObject(dot.into());
                let _ = DeleteDC(source);
            }
        }
        frame(self.hdc, area, self.colors.band_edge);
    }
}

/// Paints the whole client area on `hdc`.
pub fn draw(list: &mut List, hdc: HDC, active: bool) {
    let (width, height) = list.client();
    let colors = colors(list.settings.dark);
    let metrics = list.metrics();
    let whole = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    fill(hdc, whole, colors.background);
    // SAFETY: the DC we paint on.
    unsafe { SetBkMode(hdc, TRANSPARENT) };
    let (shown, spanning) = list.plan.visible(list.scroll, list.view_length());
    let mut painter = Painter {
        hdc,
        metrics,
        colors,
        active,
        list,
    };
    for line in spanning.into_iter().chain(shown) {
        painter.line(line);
    }
    painter.band();
}

/// `WM_PAINT`.
pub fn on_paint(hwnd: HWND, active: bool) {
    let mut paint = PAINTSTRUCT::default();
    // SAFETY: our own window, in its WM_PAINT.
    let screen = unsafe { BeginPaint(hwnd, &mut paint) };
    with(|list| {
        let started = Instant::now();
        let (width, height) = list.client();
        // SAFETY: a bitmap and a DC of our own, freed here.
        unsafe {
            let memory = CreateCompatibleDC(Some(screen));
            let bitmap = CreateCompatibleBitmap(screen, width.max(1), height.max(1));
            let old = SelectObject(memory, bitmap.into());
            draw(list, memory, active);
            // The header is a child and paints itself: leave its place.
            let top = list.top_edge();
            let _ = BitBlt(
                screen,
                0,
                top,
                width,
                height - top,
                Some(memory),
                0,
                top,
                SRCCOPY,
            );
            SelectObject(memory, old);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
        }
        let took = started.elapsed();
        list.paints.last = took;
        list.paints.total += took;
        list.paints.count += 1;
    });
    // SAFETY: ends what BeginPaint started.
    let _ = unsafe { EndPaint(hwnd, &paint) };
}
