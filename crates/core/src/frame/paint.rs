//! Painting the strip: the tabs (sliding, dragged, paired, with their
//! icons and titles), the scroll arrows, the tools and the caption buttons,
//! through a [`StripPainter`].

use super::*;
use crate::resources::{IconSize, load_app_icon};

/// Segoe's "three lines": the app's button without an icon.
const MENU_GLYPH: &str = "\u{E700}";
/// Segoe's pin, after a pinned tab's name.
const PIN_GLYPH: &str = "\u{E718}";
/// The thickness of a pinned tab's top border.
const PINNED_BORDER: f32 = 1.5;

/// The title of a tab with a second pane: *a | b* in `room` as `width`
/// measures it, each half cut with "…" where needed; the two share the room
/// equally, a half that needs less giving the rest to the other.
pub fn pair_title(a: &str, b: &str, room: f32, mut width: impl FnMut(&str) -> f32) -> String {
    const BAR: &str = " | ";
    let room = (room - width(BAR)).max(0.0);
    let (wa, wb) = (width(a), width(b));
    let half = room / 2.0;
    let (ra, rb) = if wa + wb <= room {
        (wa, wb)
    } else if wa <= half {
        (wa, room - wa)
    } else if wb <= half {
        (room - wb, wb)
    } else {
        (half, half)
    };
    let a = cut(a, ra, &mut width);
    let b = cut(b, rb, &mut width);
    format!("{a}{BAR}{b}")
}

/// `text`, or as much of it as fits in `room` with "…" after it.
fn cut(text: &str, room: f32, width: &mut impl FnMut(&str) -> f32) -> String {
    if width(text) <= room {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut keep = chars.len();
    while keep > 0 {
        keep -= 1;
        let tried: String = chars[..keep].iter().collect::<String>() + "…";
        if width(&tried) <= room {
            return tried;
        }
    }
    "…".to_string()
}

impl Frame {
    /// Paints the strip into `hdc` (inside a `WM_PAINT`); returns how many
    /// rows it covered, from the top of the client area. The back buffer is
    /// the strip's size only (plus the tab's foot): the body, and the
    /// controls over it, cost no buffer.
    pub fn paint_strip(&mut self, hwnd: HWND, hdc: HDC, width: i32) -> i32 {
        // The layout counts the tabs, so it comes before they are taken out.
        let layout = self.layout_at(width as f32, self.labels.len(), self.pinned_count());
        let labels = std::mem::take(&mut self.labels);
        let colors = palette(self.dark);
        // A narrower window may leave the row scrolled too far.
        self.scroll = layout.scroll;
        let scale = layout.scale;
        let foot = (TAB_RADIUS * scale).ceil() as i32 + 1;
        let buffer_h = layout.strip_h.round() as i32 + foot;
        let places = self.tab_places(&layout, &labels);
        let hovered_tab = match self.hover {
            Hit::Tab(i) | Hit::TabClose(i) => Some(i),
            _ => None,
        };
        // SAFETY: our own window.
        let maximized = unsafe { IsZoomed(hwnd) }.as_bool();

        let mut named = vec![false; labels.len()];
        let mut strip = StripPainter {
            named: &mut named,
            p: &mut self.painter,
            layout: &layout,
            labels: &labels,
            colors,
            text: if self.active { colors.text } else { colors.dim },
            window_active: self.active,
            hover: self.hover,
            pressed: self.pressed,
            active_tab: self.active_tab,
            close_button: self.close_button,
            pinned_style: self.pinned_style,
            hovered_tab,
            hovered_path: hovered_tab
                .and_then(|i| labels.get(i))
                .map(|l| l.path.to_lowercase()),
            // A tab dragged out of the strip stays in its slot, dimmed.
            gone: self.drag.as_ref().filter(|d| d.out).map(|d| d.index),
        };
        strip.p.begin(width, buffer_h, colors.strip);
        strip.p.clear(colors.strip);
        // The rows below the strip: body colour, where the tab's foot goes.
        strip.p.fill(
            Rect::new(0.0, layout.strip_h, width as f32, foot as f32),
            0.0,
            colors.body,
        );
        strip.divider();
        for (index, tab, close) in places {
            strip.tab(index, tab, close);
        }
        if layout.scrollable {
            strip.scroll_edges(width);
        }
        if let Some((x, pinned)) = self.incoming {
            strip.incoming_marker(x, pinned);
        }
        strip.tools();
        strip.menu_button();
        strip.caption_buttons(maximized);
        strip.p.end(hdc);
        self.labels = labels;
        self.named = named;
        buffer_h
    }

    /// Where each tab is drawn, in drawing order: its slot, shifted while it
    /// slides after a reorder; the dragged one follows the pointer (within
    /// its group) and is drawn last, on top. With its close button's place.
    fn tab_places(&self, layout: &Layout, labels: &[TabLabel]) -> Vec<(usize, Rect, Rect)> {
        let dragged = self
            .drag
            .as_ref()
            .filter(|d| d.moved && !d.out)
            .map(|d| (d.index, d.pointer_x - d.grab_dx));
        let mut drawn: Vec<(usize, Rect, Rect)> = Vec::with_capacity(labels.len());
        for (index, (slot, close)) in layout.tabs.iter().zip(&layout.closes).enumerate() {
            let mut tab = *slot;
            if let Some((i, x)) = dragged
                && i == index
            {
                let pinned = labels[index].pinned;
                let group = |l: &&TabLabel| l.pinned == pinned;
                let first = labels.iter().position(|l| group(&l)).unwrap_or(index);
                let last = labels.iter().rposition(|l| group(&l)).unwrap_or(index);
                tab.x = x.clamp(
                    layout.tabs[first].x,
                    layout.tabs[last].x + layout.tabs[last].w - tab.w,
                );
            } else {
                tab.x += self.shifts.get(index).copied().unwrap_or(0.0);
            }
            let mut close = *close;
            close.x += tab.x - slot.x;
            drawn.push((index, tab, close));
        }
        if let Some((i, _)) = dragged {
            let at = drawn
                .iter()
                .position(|(index, ..)| *index == i)
                .unwrap_or(0);
            let last = drawn.remove(at);
            drawn.push(last);
        }
        drawn
    }
}

/// What is drawn at a tab's right end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mark {
    None,
    /// Not saved.
    Dot,
    /// The close button.
    Cross,
    /// Pinned.
    Pin,
}

/// What decides a tab's [`Mark`].
#[derive(Clone, Copy, Default)]
struct EndMark {
    pinned: bool,
    /// The settings ask for a pin on pinned tabs.
    pin_mark: bool,
    modified: bool,
    /// The setting shows a close button on this tab.
    close_shown: bool,
    hovered: bool,
}

impl EndMark {
    /// The dot of an unsaved tab gives way to the close button under the
    /// pointer only; it shows even on a tab whose button does not. A pinned
    /// tab has no button, so its dot stays, over its pin.
    fn mark(self) -> Mark {
        if self.modified && (self.pinned || !self.hovered) {
            Mark::Dot
        } else if self.pinned {
            if self.pin_mark { Mark::Pin } else { Mark::None }
        } else if self.close_shown {
            Mark::Cross
        } else {
            Mark::None
        }
    }
}

/// What painting the strip reads of the frame, borrowed field by field
/// beside the painter.
struct StripPainter<'a> {
    p: &'a mut Gdi,
    layout: &'a Layout,
    labels: &'a [TabLabel],
    colors: Palette,
    /// The tools' and the active tab's colour: dimmed when the window is not
    /// the active one.
    text: Rgba,
    window_active: bool,
    hover: Hit,
    pressed: Hit,
    active_tab: usize,
    close_button: CloseButton,
    pinned_style: PinnedStyle,
    /// The tab under the pointer, and its folder (lower case): the other
    /// tabs showing it are lit too.
    hovered_tab: Option<usize>,
    hovered_path: Option<String>,
    /// The tab dragged out of the strip.
    gone: Option<usize>,
    /// Set for each tab drawn with its whole name.
    named: &'a mut [bool],
}

impl<'a> StripPainter<'a> {
    fn scale(&self) -> f32 {
        self.layout.scale
    }

    /// Tab `index`, drawn at `tab` with its close button at `close`.
    fn tab(&mut self, index: usize, tab: Rect, close: Rect) {
        let area = self.layout.area;
        // Scrolled out of view altogether.
        if tab.x + tab.w <= area.x || tab.x >= area.x + area.w {
            return;
        }
        let labels: &'a [TabLabel] = self.labels;
        let label = &labels[index];
        let active = index == self.active_tab;
        self.tab_background(index, label, tab);
        let tab_text = if self.gone == Some(index) {
            self.colors.dim.with_alpha(self.colors.dim.3 / 2)
        } else if active {
            self.text
        } else {
            self.colors.dim
        };
        let shift = self.tab_icons(index, label, tab, tab_text);
        if !self.icon_only(label) {
            self.tab_title(index, label, tab, close, shift, tab_text);
        } else if label.modified {
            // No close button: the dot sits on the icon's corner.
            let scale = self.scale();
            let at = (
                tab.x + tab.w / 2.0 + 7.0 * scale,
                tab.y + tab.h / 2.0 - 7.0 * scale,
            );
            self.dot(at, 3.0 * scale, tab_text);
        }
    }

    /// A pinned tab with no room for its name.
    fn icon_only(&self, label: &TabLabel) -> bool {
        label.pinned && !label.full && self.pinned_style.show == PinnedShow::Icon
    }

    /// The border round the top edge that tells a pinned tab from the others:
    /// the same on the active tab and on another, greyed while the window is
    /// not the active one (as the pair's line at the bottom). `shape` is the
    /// tab as its background draws it.
    fn pinned_border(&mut self, label: &TabLabel, shape: Rect, radius: f32) {
        if !label.pinned || label.full || !self.pinned_style.mark.has_line() {
            return;
        }
        let color = if self.window_active {
            self.colors.accent
        } else {
            self.colors.dim
        };
        let thickness = PINNED_BORDER * self.scale();
        self.p.top_edge(shape, radius, thickness, color);
    }

    /// The line between the pinned tabs and the others.
    fn divider(&mut self) {
        let line = self.layout.divider;
        if line.w > 0.0 {
            self.p.fill(line, 0.0, self.colors.dim.with_alpha(100));
        }
    }

    /// A filled circle: "not saved".
    fn dot(&mut self, (x, y): (f32, f32), radius: f32, color: Rgba) {
        let side = radius * 2.0;
        self.p
            .fill(Rect::new(x - radius, y - radius, side, side), radius, color);
    }

    /// The tab's background: the active one merges into the body; another is
    /// tinted if it is of the pair, lit if hovered or if it shows the
    /// hovered tab's folder.
    fn tab_background(&mut self, index: usize, label: &TabLabel, tab: Rect) {
        let (colors, scale) = (self.colors, self.scale());
        let radius = TAB_RADIUS * scale;
        let inner = Rect::new(
            tab.x + 1.0,
            tab.y + 2.0 * scale,
            tab.w - 2.0,
            tab.h - 4.0 * scale,
        );
        if index == self.active_tab {
            // Drawn taller, its rounded bottom covered by a square of
            // body colour, so it merges into the body.
            self.p.fill(
                Rect::new(tab.x, tab.y, tab.w, tab.h + radius),
                radius,
                colors.body,
            );
            self.p.fill(
                Rect::new(tab.x, self.layout.strip_h, tab.w, radius + 1.0),
                0.0,
                colors.body,
            );
            let shape = Rect::new(tab.x, tab.y, tab.w, tab.h + radius);
            self.pinned_border(label, shape, radius);
            return;
        }
        // The pair's colour: a tint of the accent and a line along
        // the bottom, greyed while the window is not the active one.
        if label.paired {
            let tint = if self.window_active {
                colors.accent
            } else {
                colors.dim
            };
            self.p.fill(inner, 6.0 * scale, tint.with_alpha(45));
            self.p.fill(
                Rect::new(
                    inner.x + 6.0 * scale,
                    inner.y + inner.h - 2.0 * scale,
                    (inner.w - 12.0 * scale).max(0.0),
                    2.0 * scale,
                ),
                scale,
                tint,
            );
        }
        if self.hovered_tab == Some(index) {
            self.p.fill(inner, 6.0 * scale, colors.hover);
        } else if self
            .hovered_path
            .as_ref()
            .is_some_and(|path| label.path.to_lowercase() == *path)
        {
            // Another tab showing the folder under the pointer.
            self.p
                .fill(inner, 6.0 * scale, colors.selection.with_alpha(110));
        }
        self.pinned_border(label, inner, 6.0 * scale);
    }

    /// Where a tab's icon goes when it has a title: after the padding.
    fn glyph_box(&self, tab: Rect, shift: f32) -> Rect {
        let scale = self.scale();
        Rect::new(tab.x + 12.0 * scale + shift, tab.y, 16.0 * scale, tab.h)
    }

    /// The tab's icon: the folder's own glyph and colour if it was given a
    /// look; with a second pane, its icon too, a quarter down and right,
    /// behind the main one's, or in front while it is the focus pane. A
    /// pinned tab shows only that, in its middle. How far the icons are
    /// shifted apart.
    fn tab_icons(&mut self, index: usize, label: &TabLabel, tab: Rect, tab_text: Rgba) -> f32 {
        let (colors, scale) = (self.colors, self.scale());
        let icon = 10.0 * scale;
        let active = index == self.active_tab;
        // A colour keeps the tab's dimming: dimmer when the tab is idle.
        let image_size = (16.0 * scale).round() as i32;
        let drawn = (identity().tab_icon)(&label.path, label.icon_key, colors.dark, image_size);
        let glyph_color = match drawn.color {
            Some(color) if self.gone == Some(index) => color.with_alpha(color.3 / 2),
            Some(color) if active || self.hovered_tab == Some(index) => color,
            Some(color) => color.with_alpha(color.3 / 10 * 8),
            None => tab_text,
        };
        let (shift, back) = match &label.second {
            Some(second) => {
                let back =
                    (identity().tab_icon)(&second.path, second.icon_key, colors.dark, image_size);
                let color = back.color.unwrap_or(tab_text);
                (4.0 * scale, Some((back, color)))
            }
            None => (0.0, None),
        };
        let place = if self.icon_only(label) {
            tab
        } else {
            self.glyph_box(tab, shift)
        };
        let p = &mut *self.p;
        let main = Rect::new(place.x - shift, place.y - shift, place.w, place.h);
        let other = Rect::new(place.x + shift, place.y + shift, place.w, place.h);
        match &back {
            Some((second, color)) if label.second_front => {
                drawn.paint(
                    p,
                    main,
                    icon * 1.3,
                    image_size,
                    glyph_color.with_alpha(glyph_color.3 / 10 * 6),
                );
                second.paint(p, other, icon * 1.3, image_size, *color);
            }
            Some((second, color)) => {
                second.paint(
                    p,
                    other,
                    icon * 1.3,
                    image_size,
                    color.with_alpha(color.3 / 10 * 6),
                );
                drawn.paint(p, main, icon * 1.3, image_size, glyph_color);
            }
            None => drawn.paint(p, place, icon * 1.3, image_size, glyph_color),
        }
        shift
    }

    /// The tab's title (*a | b* with a second pane), and its close button
    /// when the setting shows one on this tab, or the unsaved dot there.
    fn tab_title(
        &mut self,
        index: usize,
        label: &TabLabel,
        tab: Rect,
        close: Rect,
        shift: f32,
        tab_text: Rgba,
    ) {
        let (colors, scale) = (self.colors, self.scale());
        let ui = 12.0 * scale;
        let active = index == self.active_tab;
        let glyph_box = self.glyph_box(tab, shift);
        let hovered = self.hovered_tab == Some(index);
        let mark = EndMark {
            pinned: label.pinned && !label.full,
            pin_mark: self.pinned_style.mark.has_pin(),
            modified: label.modified,
            close_shown: match self.close_button {
                CloseButton::All => true,
                CloseButton::Active => active || hovered,
            },
            hovered,
        }
        .mark();
        // A pinned tab's close button is empty: its mark goes where one
        // would be.
        let end = if label.pinned {
            layout::end_rect(tab, scale)
        } else {
            close
        };
        let text_x = glyph_box.x + glyph_box.w + shift + 8.0 * scale;
        let text_right = if mark != Mark::None {
            end.x
        } else {
            tab.x + tab.w - 12.0 * scale
        };
        let room = (text_right - 4.0 * scale - text_x).max(0.0);
        let p = &mut *self.p;
        let full = match &label.second {
            Some(second) => format!("{} | {}", label.title, second.title),
            None => label.title.clone(),
        };
        self.named[index] = p.text_width(&full, Font::Ui, ui) <= room;
        let title = match &label.second {
            Some(second) => pair_title(&label.title, &second.title, room, |t| {
                p.text_width(t, Font::Ui, ui)
            }),
            None => label.title.clone(),
        };
        p.text(
            Rect::new(text_x, tab.y, room, tab.h),
            &title,
            Font::Ui,
            ui,
            tab_text,
            Align::Left,
        );
        match mark {
            Mark::None => {}
            Mark::Dot => {
                let at = (end.x + end.w / 2.0, end.y + end.h / 2.0);
                self.dot(at, 4.0 * scale, tab_text);
            }
            Mark::Pin => p.text(
                end,
                PIN_GLYPH,
                Font::Icon,
                10.0 * scale,
                colors.dim,
                Align::Center,
            ),
            Mark::Cross => {
                if self.hover == Hit::TabClose(index) {
                    p.fill(
                        close,
                        4.0 * scale,
                        colors.hover.with_alpha(colors.hover.3 * 2),
                    );
                }
                p.text(
                    close,
                    glyph::CLOSE,
                    Font::Icon,
                    8.0 * scale,
                    tab_text,
                    Align::Center,
                );
            }
        }
    }

    /// A scrolled row: cut where its area ends, and its two arrows.
    fn scroll_edges(&mut self, width: i32) {
        let (colors, scale, layout) = (self.colors, self.scale(), self.layout);
        let icon = 10.0 * scale;
        // What a scrolled tab shows beyond the area goes under the strip's
        // colour again, up to the window's edge (a tab cut at the right may
        // reach past the tools and under the caption buttons, all drawn
        // after this).
        self.p.fill(
            Rect::new(0.0, 0.0, layout.area.x, layout.strip_h),
            0.0,
            colors.strip,
        );
        let right = layout.area.x + layout.area.w;
        self.p.fill(
            Rect::new(right, 0.0, width as f32 - right, layout.strip_h),
            0.0,
            colors.strip,
        );
        for (arrow, rect, glyph) in [
            (Arrow::Left, layout.arrows[0], glyph::CHEVRON_LEFT),
            (Arrow::Right, layout.arrows[1], glyph::CHEVRON_RIGHT),
        ] {
            let enabled = layout.arrow_enabled(arrow);
            if enabled && self.hover == Hit::Arrow(arrow) {
                self.p.fill(rect, 6.0 * scale, colors.hover);
            }
            let color = if enabled {
                self.text
            } else {
                colors.dim.with_alpha(colors.dim.3 / 2)
            };
            self.p
                .text(rect, glyph, Font::Icon, icon * 0.9, color, Align::Center);
        }
    }

    /// Where a tab of another window would land if dropped now, held at
    /// client `x`.
    fn incoming_marker(&mut self, x: f32, pinned: bool) {
        let (scale, layout) = (self.scale(), self.layout);
        let flags: Vec<bool> = self.labels.iter().map(|l| l.pinned).collect();
        let at = layout::insertion_index(&layout.tabs, &flags, x, pinned);
        let x = layout::gap_x(&layout.tabs, at, layout.area);
        let top = 10.0 * scale;
        self.p.fill(
            Rect::new(
                x - 1.5 * scale,
                top,
                3.0 * scale,
                layout.strip_h - top - 6.0 * scale,
            ),
            1.5 * scale,
            self.colors.accent,
        );
    }

    /// `+`, the tab list's chevron and quick jump's magnifier.
    /// The app's button: the program's own icon, or a menu glyph for a
    /// program that has none.
    fn menu_button(&mut self) {
        let (colors, scale, layout, text) = (self.colors, self.scale(), self.layout, self.text);
        if layout.menu.w == 0.0 {
            return;
        }
        if self.hover == Hit::Menu {
            self.p.fill(layout.menu, 0.0, colors.hover);
        }
        match load_app_icon(IconSize::Small) {
            Ok(icon) => self
                .p
                .icon(layout.menu, icon, (16.0 * scale).round() as i32),
            Err(_) => self.p.text(
                layout.menu,
                MENU_GLYPH,
                Font::Icon,
                14.0 * scale,
                text,
                Align::Center,
            ),
        }
    }

    fn tools(&mut self) {
        let (colors, scale, layout, text) = (self.colors, self.scale(), self.layout, self.text);
        let icon = 10.0 * scale;
        let p = &mut *self.p;
        if self.hover == Hit::NewTab {
            p.fill(layout.plus, 6.0 * scale, colors.hover);
        }
        if self.hover == Hit::Tool(Tool::TabList) {
            p.fill(layout.tool, 0.0, colors.hover);
        }
        if self.hover == Hit::Tool(Tool::QuickJump) {
            p.fill(layout.search, 0.0, colors.hover);
        }
        p.text(
            layout.search,
            glyph::SEARCH,
            Font::Icon,
            icon,
            text,
            Align::Center,
        );
        p.text(
            layout.tool,
            glyph::CHEVRON_DOWN,
            Font::Icon,
            icon,
            text,
            Align::Center,
        );
        p.text(
            layout.plus,
            glyph::ADD,
            Font::Icon,
            icon,
            text,
            Align::Center,
        );
    }

    /// Minimize, maximize (restore when `maximized`) and close.
    fn caption_buttons(&mut self, maximized: bool) {
        let colors = self.colors;
        let icon = 10.0 * self.scale();
        for (button, rect) in self.layout.buttons {
            let hovered = self.hover == Hit::Button(button);
            let pressed = self.pressed == Hit::Button(button);
            let mut glyph_color = self.text;
            if hovered || pressed {
                if button == Button::Close {
                    self.p.fill(
                        rect,
                        0.0,
                        colors
                            .close_hover
                            .with_alpha(if pressed { 200 } else { 255 }),
                    );
                    glyph_color = Rgba::rgb(0xFFFFFF);
                } else {
                    self.p.fill(
                        rect,
                        0.0,
                        colors
                            .hover
                            .with_alpha(colors.hover.3 * if pressed { 2 } else { 1 }),
                    );
                }
            }
            let glyph = match button {
                Button::Min => glyph::MINIMIZE,
                Button::Max if maximized => glyph::RESTORE,
                Button::Max => glyph::MAXIMIZE,
                Button::Close => glyph::CLOSE,
            };
            self.p
                .text(rect, glyph, Font::Icon, icon, glyph_color, Align::Center);
        }
    }
}

#[cfg(test)]
mod end_mark_tests {
    use super::{EndMark, Mark};

    #[test]
    fn an_unsaved_tab_shows_its_dot_until_the_pointer_is_over_it() {
        let unsaved = EndMark {
            modified: true,
            close_shown: true,
            ..EndMark::default()
        };
        assert_eq!(unsaved.mark(), Mark::Dot);
        let hovered = EndMark {
            hovered: true,
            ..unsaved
        };
        assert_eq!(hovered.mark(), Mark::Cross);
        let saved = EndMark {
            modified: false,
            ..unsaved
        };
        assert_eq!(saved.mark(), Mark::Cross);
    }

    #[test]
    fn a_pinned_tab_has_no_close_button_and_its_dot_hides_its_pin() {
        let pinned = EndMark {
            pinned: true,
            pin_mark: true,
            close_shown: true,
            hovered: true,
            ..EndMark::default()
        };
        assert_eq!(pinned.mark(), Mark::Pin);
        assert_eq!(
            EndMark {
                modified: true,
                ..pinned
            }
            .mark(),
            Mark::Dot
        );
        assert_eq!(
            EndMark {
                pin_mark: false,
                ..pinned
            }
            .mark(),
            Mark::None
        );
    }
}

#[cfg(test)]
mod pair_title_tests {
    use super::pair_title;

    fn width(text: &str) -> f32 {
        text.chars().count() as f32
    }

    #[test]
    fn the_halves_share_the_room_and_a_short_one_gives_the_rest() {
        // " | " is 3: 17 left for the names.
        assert_eq!(pair_title("src", "docs", 20.0, width), "src | docs");
        assert_eq!(
            pair_title("src", "documentation-long", 20.0, width),
            "src | documentation…"
        );
        // 15 left: "xyz" needs 3, the first half takes the other 12.
        assert_eq!(
            pair_title("abcdefghijklmn", "xyz", 18.0, width),
            "abcdefghijk… | xyz"
        );
        // Both too long: 8 each.
        assert_eq!(
            pair_title("abcdefghij", "klmnopqrst", 19.0, width),
            "abcdefg… | klmnopq…"
        );
    }
}
