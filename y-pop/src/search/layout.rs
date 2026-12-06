//! Where everything of the search window goes: pure geometry, no Win32.
//!
//! The window is a stack, top to bottom: the **input row** (it never moves),
//! then — if there is anything to list — a **list** of rows (section headers,
//! results, the line of prefixes) that grows downwards up to a maximum height
//! and scrolls past it, then an optional **footer** of key hints. Spec §2.3.
//!
//! Sizes are written in logical pixels (100 % scale) and multiplied by the
//! monitor's scale here, so a caller only supplies the scale and the width.
//! Everything is half-open, `[left, right) × [top, bottom)`, like `RECT`.

use std::ops::Range;

/// A rectangle in window pixels, `left`/`top` inclusive, `right`/`bottom`
/// exclusive.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    /// The width.
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    /// The height.
    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    /// Whether the point `(x, y)` is inside; the right and bottom edges are not.
    pub fn contains(&self, x: i32, y: i32) -> bool {
        (self.left..self.right).contains(&x) && (self.top..self.bottom).contains(&y)
    }

    /// Shrunk by `horizontal` on the left and right, `vertical` top and bottom.
    pub fn inset(&self, horizontal: i32, vertical: i32) -> Self {
        Self::new(
            self.left + horizontal,
            self.top + vertical,
            self.right - horizontal,
            self.bottom - vertical,
        )
    }
}

/// What a row of the list is, for its height. (What it shows is the
/// renderer's business.)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowKind {
    /// A small caption: `RECENT`, `BROWSE`, `APPS`…
    Header,
    /// A result, a recent launch or a section: icon, name, second line.
    Item,
    /// The line of clickable prefixes under the sections.
    Prefixes,
    /// A row of a column of the tray menus: small icon, name.
    Compact,
}

// Logical pixels, at 100 % scale.
const MIN_WIDTH: i32 = 560;
const MAX_WIDTH: i32 = 720;
/// The share of the monitor's (logical) width the window takes, in between.
const WIDTH_SHARE: f32 = 0.4;
const INPUT_HEIGHT: i32 = 56;
const HEADER_HEIGHT: i32 = 28;
const ITEM_HEIGHT: i32 = 52;
const PREFIXES_HEIGHT: i32 = 34;
const FOOTER_HEIGHT: i32 = 34;
/// Above the first row and below the last, inside the list.
const LIST_PADDING: i32 = 6;
const PADDING: i32 = 16;
const ICON: i32 = 32;
const GAP: i32 = 12;
/// The input row's search glyph.
const INPUT_ICON: i32 = 22;
// The action menu.
const MENU_WIDTH: i32 = 300;
const MENU_ITEM_HEIGHT: i32 = 34;
const MENU_PADDING: i32 = 6;
/// From the window's right edge.
const MENU_MARGIN: i32 = 14;
/// How far the menu tucks under (or over) the row it belongs to.
const MENU_OVERLAP: i32 = 6;

// The buttons on the selected row.
const BUTTON_HEIGHT: i32 = 26;
const BUTTON_GAP: i32 = 4;
/// Either side of a button's label.
const BUTTON_PADDING: i32 = 10;
/// The buttons may take this share of the row's width, no more.
const BUTTONS_SHARE: f32 = 0.5;
// The chips of the line of prefixes.
const CHIP_HEIGHT: i32 = 22;
const CHIP_GAP: i32 = 6;
// The index of an A–Z list.
const BAND_HEIGHT: i32 = 32;
const LETTER_WIDTH: i32 = 24;
const LETTER_GAP: i32 = 2;
// The Miller columns. Fixed, so that the window does not jump while walking.
const COLUMNS_HEIGHT: i32 = 320;
const CRUMB_HEIGHT: i32 = 26;
const COMPACT_HEIGHT: i32 = 30;
const COMPACT_ICON: i32 = 20;
/// Three at most: the column before, the focused one, the preview.
const COLUMNS_SHOWN: usize = 3;
/// Inside a column, and around what the details pane holds.
const PANE_PADDING: i32 = 6;
const DETAILS_PADDING: i32 = 12;
/// The icon of the details pane, for the window to load it at that size.
pub const DETAILS_ICON: i32 = 48;

/// What a layout is made from.
#[derive(Clone, Copy, Debug)]
pub struct Spec {
    /// The window's width in physical pixels; see [`width_for`].
    pub width: i32,
    /// The monitor's scale, `1.0` at 100 %.
    pub scale: f32,
    /// The tallest the list may be, in physical pixels; more rows scroll.
    pub max_list_height: i32,
    /// Whether the footer of key hints is shown (not while collapsed).
    pub footer: bool,
    /// Whether the band of an A–Z list's letters tops the list. It stays put
    /// while the rows scroll under it, and comes out of `max_list_height`.
    pub band: bool,
}

/// The window's width on a monitor `monitor_width` physical pixels wide at
/// `scale`: 40 % of its logical width, kept between 560 and 720 logical
/// pixels, then scaled back to physical.
pub fn width_for(monitor_width: i32, scale: f32) -> i32 {
    let logical = monitor_width as f32 / scale;
    let width = (logical * WIDTH_SHARE).clamp(MIN_WIDTH as f32, MAX_WIDTH as f32);
    (width * scale).round() as i32
}

/// The tallest a window made from `spec` can get: the input row, a full list
/// and the footer. The size to create the overlay at, since its surface
/// cannot grow later.
pub fn max_height(spec: &Spec) -> i32 {
    let footer = if spec.footer {
        scaled(FOOTER_HEIGHT, spec.scale)
    } else {
        0
    };
    scaled(INPUT_HEIGHT, spec.scale)
        + spec.max_list_height.max(scaled(ITEM_HEIGHT, spec.scale))
        + footer
}

/// One visible row and where it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Placed {
    /// Index into the rows the layout was made from.
    pub index: usize,
    pub kind: RowKind,
    pub rect: Rect,
}

/// What is under a point of the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Input,
    /// A visible row, by index. Any kind: a caller that only acts on items
    /// checks [`Layout::kind_of`].
    Row(usize),
    Footer,
    /// The **⌄** of a folded box.
    Chevron,
    /// A chip of the line of prefixes, by index.
    Prefix(usize),
    /// An action button of the selected row, by index into its buttons.
    Button(usize),
    /// The **⋯** that ends the selected row.
    More,
    /// An item of the action menu, by index.
    Menu(usize),
    /// The action menu, between its items.
    MenuPanel,
    /// A letter of an A–Z list's index, by index.
    Letter(usize),
    /// A row of a column other than the focused one: the column, the row.
    Pane(usize, usize),
    /// A button of the details pane, by index.
    Details(usize),
    /// The window, but nothing in particular (padding, the list's margins).
    Nothing,
}

/// Where the parts of the window are, in physical pixels: the input row, the
/// list and its rows, the footer, the action menu.
#[derive(Clone, Debug)]
pub struct Layout {
    /// The window, in physical pixels.
    pub size: (i32, i32),
    pub input: Rect,
    /// The area the rows sit in, margins included. `None` with no rows.
    pub list: Option<Rect>,
    pub rows: Vec<Placed>,
    pub footer: Option<Rect>,
    /// The visible rows are `first..end` of the whole list.
    pub first: usize,
    pub end: usize,
    /// Rows exist above and below what is visible, for scroll hints.
    pub more_above: bool,
    pub more_below: bool,
    /// The action menu, when one is open ([`Layout::with_menu`]).
    pub menu: Option<MenuLayout>,
    /// The selected row's buttons ([`Layout::with_row_buttons`]).
    pub buttons: Option<RowButtons>,
    /// The **⌄** that unfolds a folded box, at the input row's right end
    /// ([`Layout::with_chevron`]).
    pub chevron: Option<Rect>,
    /// The chips of the line of prefixes, if it is visible
    /// ([`Layout::with_prefix_chips`]).
    pub prefix_chips: Vec<Rect>,
    /// The band of an A–Z list's letters ([`Spec::band`]).
    pub band: Option<Rect>,
    /// The letters in it ([`Layout::with_letters`]).
    pub letters: Vec<Rect>,
    /// The Miller columns, when they are shown ([`Layout::columns`]).
    pub columns: Option<ColumnsLayout>,
    scale: f32,
}

/// One column as far as the layout cares.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PaneSpec {
    pub rows: usize,
    pub selected: Option<usize>,
}

/// Where the Miller columns go. [`Layout::rows`] holds the focused column's rows
/// too, so what hangs from a row works as in a list.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ColumnsLayout {
    pub crumb: Rect,
    /// The panes on screen, left to right.
    pub panes: Vec<PaneLayout>,
    /// Which pane the keys are in, by index among all of them.
    pub focus: usize,
    /// The details pane's buttons ([`Layout::with_details_buttons`]).
    pub buttons: Vec<Rect>,
}

/// One pane on screen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PaneLayout {
    /// Index among all the panes: it may have scrolled off to the left.
    pub pane: usize,
    pub rect: Rect,
    /// The first row shown, then where each row shown goes.
    pub first: usize,
    pub rows: Vec<Rect>,
    /// How many rows it has in all.
    pub total: usize,
}

/// Where the pieces of a [`RowKind::Compact`] row go; `trailing` is as in
/// [`ItemParts`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CompactParts {
    pub icon: Rect,
    pub title: Rect,
    pub trailing: Rect,
}

/// Where the pieces of the details pane go. The lines of text follow `title`,
/// one `line` apart, up to the buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DetailsParts {
    pub icon: Rect,
    pub title: Rect,
    pub first_line: Rect,
    pub line: i32,
    /// Where the text must end.
    pub bottom: i32,
}

/// Where the selected row's buttons are: its action buttons in order, then
/// the **⋯**, flush with the row's right padding.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RowButtons {
    pub row: usize,
    /// As many of the action buttons as fit, in order.
    pub items: Vec<Rect>,
    pub more: Rect,
    /// Where the strip starts: the row's texts end a gap before it.
    pub left: i32,
}

/// Where the action menu and its items are.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct MenuLayout {
    pub rect: Rect,
    pub items: Vec<Rect>,
}

impl Layout {
    /// Lays out `rows`, starting with row `first` (the list's scroll
    /// position). At least one row is always placed, however low
    /// `max_list_height`.
    pub fn new(spec: &Spec, rows: &[RowKind], first: usize) -> Self {
        let scale = spec.scale;
        let px = |logical: i32| scaled(logical, scale);
        let width = spec.width;

        let input = Rect::new(0, 0, width, px(INPUT_HEIGHT));
        let mut bottom = input.bottom;

        let first = first.min(rows.len().saturating_sub(1));
        let mut placed = Vec::new();
        let mut list = None;
        let mut band = None;
        let mut end = first;
        if !rows.is_empty() {
            let top = bottom;
            let padding = px(LIST_PADDING);
            let rows_top = if spec.band {
                let rect = Rect::new(0, top, width, top + px(BAND_HEIGHT));
                band = Some(rect);
                rect.bottom
            } else {
                top
            };
            let mut y = rows_top + padding;
            let limit = top + spec.max_list_height.max(0) - padding;
            for (index, &kind) in rows.iter().enumerate().skip(first) {
                let height = px(row_height(kind));
                if y + height > limit && !placed.is_empty() {
                    break;
                }
                placed.push(Placed {
                    index,
                    kind,
                    rect: Rect::new(0, y, width, y + height),
                });
                y += height;
                end = index + 1;
            }
            bottom = y + padding;
            list = Some(Rect::new(0, top, width, bottom));
        }

        let footer = spec.footer.then(|| {
            let rect = Rect::new(0, bottom, width, bottom + px(FOOTER_HEIGHT));
            bottom = rect.bottom;
            rect
        });

        Self {
            size: (width, bottom),
            input,
            list,
            rows: placed,
            footer,
            first,
            end,
            more_above: first > 0,
            more_below: end < rows.len(),
            menu: None,
            buttons: None,
            chevron: None,
            prefix_chips: Vec::new(),
            band,
            letters: Vec::new(),
            columns: None,
            scale,
        }
    }

    /// The Miller columns: a breadcrumb over the last three of `panes`, of which
    /// `focus` is where the keys are and `scroll` the first row it shows. Each
    /// other pane shows its selection. The height does not depend on the rows.
    pub fn columns(spec: &Spec, panes: &[PaneSpec], focus: usize, scroll: usize) -> Self {
        let scale = spec.scale;
        let px = |logical: i32| scaled(logical, scale);
        let mut layout = Self::new(
            &Spec {
                band: false,
                ..*spec
            },
            &[],
            0,
        );
        let width = spec.width;
        let top = layout.input.bottom;
        let list = Rect::new(0, top, width, top + columns_height(spec));
        let crumb = Rect::new(0, top, width, top + px(CRUMB_HEIGHT));
        let fit = column_fit(spec);

        let hidden = panes.len().saturating_sub(COLUMNS_SHOWN);
        let third = width / COLUMNS_SHOWN as i32;
        let mut placed = Vec::new();
        for (slot, (pane, spec)) in panes.iter().enumerate().skip(hidden).enumerate() {
            let slot = slot as i32;
            let right = if slot == COLUMNS_SHOWN as i32 - 1 {
                width
            } else {
                third * (slot + 1)
            };
            let rect = Rect::new(third * slot, crumb.bottom, right, list.bottom);
            let wanted = if pane == focus {
                scroll
            } else {
                spec.selected.map_or(0, |row| (row + 1).saturating_sub(fit))
            };
            let first = wanted.min(spec.rows.saturating_sub(fit));
            let (inset, height) = (px(PANE_PADDING), px(COMPACT_HEIGHT));
            let shown = fit.min(spec.rows - first) as i32;
            let rows = (0..shown)
                .map(|n| {
                    let row_top = rect.top + inset + n * height;
                    Rect::new(rect.left, row_top, rect.right, row_top + height)
                })
                .collect();
            placed.push(PaneLayout {
                pane,
                rect,
                first,
                rows,
                total: spec.rows,
            });
        }

        if let Some(pane) = placed.iter().find(|pane| pane.pane == focus) {
            layout.rows = pane
                .rows
                .iter()
                .enumerate()
                .map(|(n, &rect)| Placed {
                    index: pane.first + n,
                    kind: RowKind::Compact,
                    rect,
                })
                .collect();
            layout.first = pane.first;
            layout.end = pane.first + pane.rows.len();
            layout.more_above = pane.first > 0;
            layout.more_below = layout.end < pane.total;
        }
        layout.columns = Some(ColumnsLayout {
            crumb,
            panes: placed,
            focus,
            buttons: Vec::new(),
        });
        layout.list = Some(list);
        let mut bottom = list.bottom;
        layout.footer = spec.footer.then(|| {
            let rect = Rect::new(0, bottom, width, bottom + px(FOOTER_HEIGHT));
            bottom = rect.bottom;
            rect
        });
        layout.size = (width, bottom);
        layout
    }

    /// This layout with the buttons of the details pane, the last pane: one for
    /// each of `widths` — the width of each label, in physical pixels — along its
    /// bottom, as many as fit.
    pub fn with_details_buttons(mut self, widths: &[i32]) -> Self {
        let px = |logical: i32| scaled(logical, self.scale);
        let Some(columns) = self.columns.as_mut() else {
            return self;
        };
        let Some(pane) = columns.panes.last().map(|pane| pane.rect) else {
            return self;
        };
        let (height, gap, inner) = (px(BUTTON_HEIGHT), px(BUTTON_GAP), px(BUTTON_PADDING));
        let inset = px(DETAILS_PADDING);
        let top = pane.bottom - inset - height;
        let mut x = pane.left + inset;
        for &label in widths {
            let width = label + 2 * inner;
            if x + width > pane.right - inset {
                break;
            }
            columns
                .buttons
                .push(Rect::new(x, top, x + width, top + height));
            x += width + gap;
        }
        self
    }

    /// The parts of a row of a column.
    pub fn compact_parts(&self, row: Rect) -> CompactParts {
        let px = |logical: i32| scaled(logical, self.scale);
        let (inset, icon) = (px(PANE_PADDING) + px(8), px(COMPACT_ICON));
        let top = row.top + (row.height() - icon) / 2;
        let icon = Rect::new(row.left + inset, top, row.left + inset + icon, top + icon);
        let right = row.right - inset;
        CompactParts {
            icon,
            title: Rect::new(icon.right + px(8), row.top, right, row.bottom),
            trailing: Rect::new(right, row.top, right, row.bottom),
        }
    }

    /// The parts of the details pane `pane`.
    pub fn details_parts(&self, pane: Rect) -> DetailsParts {
        let px = |logical: i32| scaled(logical, self.scale);
        let inset = px(DETAILS_PADDING);
        let (left, right) = (pane.left + inset, pane.right - inset);
        let icon = Rect::new(
            left,
            pane.top + inset,
            left + px(DETAILS_ICON),
            pane.top + inset + px(DETAILS_ICON),
        );
        let title = Rect::new(left, icon.bottom + px(6), right, icon.bottom + px(30));
        let line = px(20);
        DetailsParts {
            icon,
            title,
            first_line: Rect::new(left, title.bottom, right, title.bottom + line),
            line,
            bottom: pane.bottom - inset - px(BUTTON_HEIGHT) - px(6),
        }
    }

    /// This layout with the `count` letters of an A–Z list's index across its
    /// band, narrower if they would not otherwise fit.
    pub fn with_letters(mut self, count: usize) -> Self {
        let Some(band) = self.band.filter(|_| count > 0) else {
            return self;
        };
        let px = |logical: i32| scaled(logical, self.scale);
        let (height, gap) = (px(CHIP_HEIGHT), px(LETTER_GAP));
        let left = band.left + px(PADDING);
        let room = band.right - px(PADDING) - left;
        let width = px(LETTER_WIDTH).min((room + gap) / count as i32 - gap);
        let top = band.top + (band.height() - height) / 2;
        self.letters = (0..count as i32)
            .map(|n| {
                let x = left + n * (width + gap);
                Rect::new(x, top, x + width, top + height)
            })
            .collect();
        self
    }

    /// This layout with the chips of the line of prefixes, if that row is on
    /// screen: one for each of `widths` — the width of each label, in physical
    /// pixels — from the left padding on, as many as fit.
    pub fn with_prefix_chips(mut self, widths: &[i32]) -> Self {
        let Some(row) = self
            .rows
            .iter()
            .find(|placed| placed.kind == RowKind::Prefixes)
            .map(|placed| placed.rect)
        else {
            return self;
        };
        let px = |logical: i32| scaled(logical, self.scale);
        let (height, gap, inner) = (px(CHIP_HEIGHT), px(CHIP_GAP), px(BUTTON_PADDING));
        let top = row.top + (row.height() - height) / 2;
        let limit = row.right - px(PADDING);
        let mut x = row.left + px(PADDING);
        for &label in widths {
            let width = label + 2 * inner;
            if x + width > limit {
                break;
            }
            self.prefix_chips
                .push(Rect::new(x, top, x + width, top + height));
            x += width + gap;
        }
        self
    }

    /// This layout with the **⌄** that unfolds a folded box, ending the input
    /// row; the text field stops before it.
    pub fn with_chevron(mut self) -> Self {
        let px = |logical: i32| scaled(logical, self.scale);
        let size = px(BUTTON_HEIGHT);
        let right = self.input.right - px(PADDING);
        let top = self.input.top + (self.input.height() - size) / 2;
        self.chevron = Some(Rect::new(right - size, top, right, top + size));
        self
    }

    /// This layout with buttons on the row at `row` (an index into the whole
    /// list, which must be visible): one for each of `widths` — the width of
    /// each label, in physical pixels — then the **⋯**. When they would take
    /// more than half the row, the last labelled ones are left out; they stay
    /// in the action menu.
    pub fn with_row_buttons(mut self, row: usize, widths: &[i32]) -> Self {
        let Some(rect) = self.rect_of(row) else {
            return self;
        };
        let px = |logical: i32| scaled(logical, self.scale);
        let (height, gap) = (px(BUTTON_HEIGHT), px(BUTTON_GAP));
        let more = height;
        let budget = (rect.width() as f32 * BUTTONS_SHARE) as i32;
        let widths: Vec<i32> = widths
            .iter()
            .map(|&label| label + 2 * px(BUTTON_PADDING))
            .collect();

        let mut taken = 0;
        let mut total = more;
        for &width in &widths {
            if total + gap + width > budget {
                break;
            }
            total += gap + width;
            taken += 1;
        }

        let right = rect.right - px(PADDING);
        let top = rect.top + (rect.height() - height) / 2;
        let left = right - total;
        let mut x = left;
        let items = widths[..taken]
            .iter()
            .map(|&width| {
                let button = Rect::new(x, top, x + width, top + height);
                x += width + gap;
                button
            })
            .collect();
        self.buttons = Some(RowButtons {
            row,
            items,
            more: Rect::new(x, top, x + more, top + height),
            left,
        });
        self
    }

    /// The visible rows' range of the whole list.
    pub fn visible(&self) -> Range<usize> {
        self.first..self.end
    }

    /// The kind of row number `index`, if it is placed.
    pub fn kind_of(&self, index: usize) -> Option<RowKind> {
        self.rows
            .iter()
            .find(|placed| placed.index == index)
            .map(|placed| placed.kind)
    }

    /// Where row number `index` is, if it is placed.
    pub fn rect_of(&self, index: usize) -> Option<Rect> {
        self.rows
            .iter()
            .find(|placed| placed.index == index)
            .map(|placed| placed.rect)
    }

    /// What is at `(x, y)`, or `None` outside the window.
    pub fn hit_test(&self, x: i32, y: i32) -> Option<Hit> {
        if !Rect::new(0, 0, self.size.0, self.size.1).contains(x, y) {
            return None;
        }
        if let Some(menu) = &self.menu
            && menu.rect.contains(x, y)
        {
            return Some(
                menu.items
                    .iter()
                    .position(|item| item.contains(x, y))
                    .map_or(Hit::MenuPanel, Hit::Menu),
            );
        }
        if self.chevron.is_some_and(|chevron| chevron.contains(x, y)) {
            return Some(Hit::Chevron);
        }
        if self.input.contains(x, y) {
            return Some(Hit::Input);
        }
        if self.footer.is_some_and(|footer| footer.contains(x, y)) {
            return Some(Hit::Footer);
        }
        if let Some(n) = self
            .prefix_chips
            .iter()
            .position(|chip| chip.contains(x, y))
        {
            return Some(Hit::Prefix(n));
        }
        if let Some(n) = self.letters.iter().position(|letter| letter.contains(x, y)) {
            return Some(Hit::Letter(n));
        }
        if let Some(columns) = &self.columns {
            if let Some(n) = columns.buttons.iter().position(|b| b.contains(x, y)) {
                return Some(Hit::Details(n));
            }
            for pane in columns.panes.iter().filter(|p| p.pane != columns.focus) {
                if let Some(n) = pane.rows.iter().position(|row| row.contains(x, y)) {
                    return Some(Hit::Pane(pane.pane, pane.first + n));
                }
            }
        }
        if let Some(buttons) = &self.buttons {
            if buttons.more.contains(x, y) {
                return Some(Hit::More);
            }
            if let Some(n) = buttons.items.iter().position(|b| b.contains(x, y)) {
                return Some(Hit::Button(n));
            }
        }
        Some(
            self.rows
                .iter()
                .find(|placed| placed.rect.contains(x, y))
                .map_or(Hit::Nothing, |placed| Hit::Row(placed.index)),
        )
    }

    /// This layout with the action menu of `count` items open on the row at
    /// `anchor`: a panel at the window's right edge, tucked under the row, or
    /// over it if it would pass `limit` (the tallest the window can be). The
    /// window grows to hold it, and the footer, if the menu reaches it, goes
    /// down to the new bottom so that it stays the last thing in the window.
    pub fn with_menu(mut self, anchor: Rect, count: usize, limit: i32) -> Self {
        let px = |logical: i32| scaled(logical, self.scale);
        let footer_height = self.footer.map_or(0, |footer| footer.height());
        let limit = limit - footer_height;
        let width = px(MENU_WIDTH).min(self.size.0 - 2 * px(MENU_MARGIN));
        let height = px(MENU_ITEM_HEIGHT) * count as i32 + 2 * px(MENU_PADDING);
        let right = self.size.0 - px(MENU_MARGIN);

        let mut top = anchor.bottom - px(MENU_OVERLAP);
        if top + height > limit {
            top = anchor.top + px(MENU_OVERLAP) - height;
        }
        top = top.min(limit - height).max(self.input.bottom);

        let rect = Rect::new(right - width, top, right, top + height);
        let items = (0..count as i32)
            .map(|n| {
                let item_top = rect.top + px(MENU_PADDING) + n * px(MENU_ITEM_HEIGHT);
                Rect::new(
                    rect.left + px(MENU_PADDING),
                    item_top,
                    rect.right - px(MENU_PADDING),
                    item_top + px(MENU_ITEM_HEIGHT),
                )
            })
            .collect();
        match self.footer {
            Some(footer) if rect.bottom > footer.top => {
                self.size.1 = self.size.1.max(rect.bottom + footer_height);
                self.footer = Some(Rect::new(
                    0,
                    self.size.1 - footer_height,
                    self.size.0,
                    self.size.1,
                ));
            }
            _ => self.size.1 = self.size.1.max(rect.bottom),
        }
        self.menu = Some(MenuLayout { rect, items });
        self
    }

    /// The parts of an item row.
    pub fn item_parts(&self, row: Rect) -> ItemParts {
        let px = |logical: i32| scaled(logical, self.scale);
        let (padding, gap, icon) = (px(PADDING), px(GAP), px(ICON));

        let icon_top = row.top + (row.height() - icon) / 2;
        let icon = Rect::new(
            row.left + padding,
            icon_top,
            row.left + padding + icon,
            icon_top + icon,
        );
        let text_left = icon.right + gap;
        let middle = row.top + row.height() / 2;
        // Title above the middle, the second line below it.
        ItemParts {
            icon,
            title: Rect::new(text_left, row.top + px(6), row.right - padding, middle),
            subtitle: Rect::new(text_left, middle, row.right - padding, row.bottom - px(6)),
            trailing: Rect::new(
                row.right - padding,
                row.top,
                row.right - padding,
                row.bottom,
            ),
        }
    }

    /// The parts of the input row: the search glyph, then the text field.
    pub fn input_parts(&self) -> InputParts {
        let px = |logical: i32| scaled(logical, self.scale);
        let (padding, gap, glyph) = (px(PADDING), px(GAP), px(INPUT_ICON));

        let top = self.input.top + (self.input.height() - glyph) / 2;
        let icon = Rect::new(
            self.input.left + padding,
            top,
            self.input.left + padding + glyph,
            top + glyph,
        );
        InputParts {
            icon,
            field: Rect::new(
                icon.right + gap,
                self.input.top,
                self.chevron
                    .map_or(self.input.right - padding, |chevron| chevron.left - gap),
                self.input.bottom,
            ),
        }
    }
}

/// Where the pieces of an item row go. `trailing` starts out empty at the
/// right padding; the renderer widens it leftwards to whatever it draws there
/// (a hotkey, a time, a ›), and ends the title and subtitle before it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ItemParts {
    pub icon: Rect,
    pub title: Rect,
    pub subtitle: Rect,
    pub trailing: Rect,
}

/// The parts of the input row: the search glyph and the text field.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InputParts {
    pub icon: Rect,
    pub field: Rect,
}

/// The first row to show so that row `selected` is visible, changing
/// `first` as little as possible. Scrolling up to a row that has a header
/// directly above it shows the header too.
pub fn scroll_to_show(spec: &Spec, rows: &[RowKind], first: usize, selected: usize) -> usize {
    let selected = selected.min(rows.len().saturating_sub(1));
    if selected < first {
        return if selected > 0 && rows[selected - 1] == RowKind::Header {
            selected - 1
        } else {
            selected
        };
    }
    let mut first = first;
    while first < selected && Layout::new(spec, rows, first).end <= selected {
        first += 1;
    }
    first
}

/// The first row to show so that the list starts at row `row`, or as near as it
/// can with the window still full: a jump to the last letter should not leave a
/// few rows in a window that has shrunk around them.
pub fn scroll_to_top(spec: &Spec, rows: &[RowKind], row: usize) -> usize {
    let mut first = row.min(rows.len().saturating_sub(1));
    while first > 0 && Layout::new(spec, rows, first - 1).end == rows.len() {
        first -= 1;
    }
    first
}

/// The first row of the focused column so that row `selected` shows, changing
/// `first` as little as possible.
pub fn scroll_column(spec: &Spec, first: usize, selected: usize) -> usize {
    let fit = column_fit(spec);
    first.min(selected).max((selected + 1).saturating_sub(fit))
}

/// The height of the columns and their breadcrumb: fixed, less on a monitor too
/// small for it.
fn columns_height(spec: &Spec) -> i32 {
    let px = |logical: i32| scaled(logical, spec.scale);
    px(CRUMB_HEIGHT + COLUMNS_HEIGHT)
        .min(spec.max_list_height)
        .max(px(CRUMB_HEIGHT + COMPACT_HEIGHT + 2 * PANE_PADDING))
}

/// How many rows a column shows.
fn column_fit(spec: &Spec) -> usize {
    let px = |logical: i32| scaled(logical, spec.scale);
    let room = columns_height(spec) - px(CRUMB_HEIGHT) - 2 * px(PANE_PADDING);
    (room / px(COMPACT_HEIGHT)).max(1) as usize
}

fn row_height(kind: RowKind) -> i32 {
    match kind {
        RowKind::Header => HEADER_HEIGHT,
        RowKind::Item => ITEM_HEIGHT,
        RowKind::Prefixes => PREFIXES_HEIGHT,
        RowKind::Compact => COMPACT_HEIGHT,
    }
}

fn scaled(logical: i32, scale: f32) -> i32 {
    (logical as f32 * scale).round() as i32
}

#[cfg(test)]
mod tests;
