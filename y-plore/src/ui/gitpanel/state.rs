//! The panel's state: its painting (the header, its buttons), the rows the
//! list asks for and their custom draw (the status marks), the path of a row.

use super::*;

impl State {
    /// Where the header's buttons are, in a panel `width` wide.
    pub(super) fn button(&self, button: Button, width: i32) -> RECT {
        let side = scale(BUTTON, self.dpi);
        let from_right = match button {
            Button::Close => 1,
            Button::Refresh => 2,
        };
        let left = width - from_right * side - scale(2, self.dpi);
        let top = (scale(HEADER, self.dpi) - side) / 2;
        RECT {
            left,
            top,
            right: left + side,
            bottom: top + side,
        }
    }

    pub(super) fn button_at(&self, (x, y): (i32, i32), width: i32) -> Option<Button> {
        [Button::Refresh, Button::Close]
            .into_iter()
            .find(|&button| {
                let area = self.button(button, width);
                (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
            })
    }

    pub(super) fn paint(&mut self, hwnd: HWND) {
        let (width, height) = client_size(hwnd);
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: paired with EndPaint below.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        let colors = self.colors;
        let (body, _) = list_colors(self.dark);
        let px = |value: i32| scale(value, self.dpi) as f32;
        let (header, edge, pad) = (px(HEADER), px(EDGE), px(6));
        let buttons: Vec<(Button, RECT)> = [Button::Refresh, Button::Close]
            .into_iter()
            .map(|button| (button, self.button(button, width)))
            .collect();
        let title_width = (buttons[0].1.left as f32 - edge - 2.0 * pad).max(0.0);
        let size = px(12);
        let p = &mut self.painter;
        p.begin(width, height, colors.strip);
        p.clear(body);
        p.fill(Rect::new(0.0, 0.0, width as f32, header), 0.0, colors.strip);
        p.text(
            Rect::new(edge + pad, 0.0, title_width, header),
            &self.title,
            Font::Ui,
            size,
            colors.text,
            Align::Left,
        );
        for (button, area) in buttons {
            let area = Rect::new(
                area.left as f32,
                area.top as f32,
                (area.right - area.left) as f32,
                (area.bottom - area.top) as f32,
            );
            if self.hover == Some(button) {
                p.fill(area, px(4), colors.hover);
            }
            let glyph = match button {
                Button::Refresh => GLYPH_REFRESH,
                Button::Close => GLYPH_CLOSE,
            };
            p.text(area, glyph, Font::Icon, px(11), colors.text, Align::Center);
        }
        if self.lines.is_empty() {
            let line = px(20);
            for (at, text) in (0u8..).zip(&self.empty) {
                p.text(
                    Rect::new(
                        edge + pad,
                        header + pad + f32::from(at) * line,
                        (width as f32 - edge - 2.0 * pad).max(0.0),
                        line,
                    ),
                    text,
                    Font::Ui,
                    size,
                    colors.dim.over(body),
                    Align::Left,
                );
            }
        }
        // A hairline at the left, between the list and the panel.
        p.fill(
            Rect::new(0.0, 0.0, 1.0, height as f32),
            0.0,
            colors.dim.with_alpha(60),
        );
        p.end(hdc);
        // SAFETY: paired with BeginPaint above.
        let _ = unsafe { EndPaint(hwnd, &ps) };
    }

    pub(super) fn on_dispinfo(&mut self, lparam: LPARAM) {
        // SAFETY: the control sends a valid NMLVDISPINFOW for this code.
        let info = unsafe { &mut *(lparam.0 as *mut NMLVDISPINFOW) };
        let item = &mut info.item;
        let Some(&line) = self.lines.get(item.iItem as usize) else {
            return;
        };
        if item.mask.contains(LVIF_IMAGE) {
            // There is no image: its room is where the symbol is drawn.
            item.iImage = 0;
        }
        if item.mask.contains(LVIF_INDENT) {
            item.iIndent = i32::from(matches!(line, Line::File { .. }));
        }
        if item.mask.contains(LVIF_TEXT) {
            self.text.clear();
            if let Some(model) = &self.model {
                self.text.extend(model.text(line).encode_utf16());
            }
            self.text.push(0);
            item.pszText = PWSTR(self.text.as_mut_ptr());
        }
    }

    pub(super) fn on_custom_draw(&self, lparam: LPARAM) -> LRESULT {
        // SAFETY: a list view sends an NMLVCUSTOMDRAW with this code.
        let draw = unsafe { &mut *(lparam.0 as *mut NMLVCUSTOMDRAW) };
        let stage = draw.nmcd.dwDrawStage;
        let at = draw.nmcd.dwItemSpec;
        let line = self.lines.get(at).copied();
        let answer = if stage == CDDS_PREPAINT {
            CDRF_NOTIFYITEMDRAW
        } else if stage == CDDS_ITEMPREPAINT {
            let header = matches!(line, Some(Line::Header { .. }));
            let font = if header { self.bold } else { self.font };
            // SAFETY: the DC the control draws with, our own font.
            unsafe { SelectObject(draw.nmcd.hdc, font.into()) };
            CDRF_NEWFONT | CDRF_NOTIFYPOSTPAINT
        } else if stage == CDDS_ITEMPOSTPAINT {
            if let Some(line) = line {
                self.draw_mark(draw, at, line);
            }
            CDRF_DODEFAULT
        } else {
            CDRF_DODEFAULT
        };
        LRESULT(answer as isize)
    }

    /// What goes in the room before a line's text: a header's chevron, a
    /// file's symbol.
    pub(super) fn draw_mark(&self, draw: &NMLVCUSTOMDRAW, at: usize, line: Line) {
        let mut area = RECT {
            left: LVIR_ICON as i32,
            ..Default::default()
        };
        if send(self.list, LVM_GETITEMRECT, at, &mut area as *mut _ as isize) == 0 {
            return;
        }
        area.right = area.left + scale(SLOT, self.dpi);
        let text = list_colors(self.dark).1;
        match line {
            Line::Header { folded, .. } => {
                let mut chevron: Vec<u16> = if folded { "▸" } else { "▾" }.encode_utf16().collect();
                // SAFETY: the DC the control draws with.
                unsafe {
                    SelectObject(draw.nmcd.hdc, self.font.into());
                    SetBkMode(draw.nmcd.hdc, TRANSPARENT);
                    SetTextColor(draw.nmcd.hdc, colorref(text));
                    DrawTextW(
                        draw.nmcd.hdc,
                        &mut chevron,
                        &mut area,
                        DT_SINGLELINE | DT_CENTER | DT_VCENTER | DT_NOPREFIX,
                    );
                }
            }
            Line::File { section, index } => {
                let state = self
                    .model
                    .as_ref()
                    .and_then(|model| model.file(section, index))
                    .map(|(_, state)| state);
                if let Some(state) = state {
                    let size = scale(SYMBOL, self.dpi);
                    gitcolumn::symbol(
                        draw.nmcd.hdc,
                        area.left + (area.right - area.left - size) / 2,
                        area.top + (area.bottom - area.top - size) / 2,
                        size,
                        state,
                        gitcolumn::Look {
                            dpi: self.dpi,
                            dark: self.dark,
                            text,
                        },
                    );
                }
            }
        }
    }

    /// A file line's full path.
    pub(super) fn path_of(&self, row: usize) -> Option<String> {
        let Line::File { section, index } = *self.lines.get(row)? else {
            return None;
        };
        let (change, _) = self.model.as_ref()?.file(section, index)?;
        Some(full_path(&self.root, &change.path))
    }

    /// The root and path of a file line.
    pub(super) fn target_of(&self, row: usize) -> Option<(String, String)> {
        let Line::File { section, index } = *self.lines.get(row)? else {
            return None;
        };
        let (change, _) = self.model.as_ref()?.file(section, index)?;
        Some((self.root.clone(), change.path.clone()))
    }
}
