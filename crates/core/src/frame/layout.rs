//! The strip's layout and hit-testing: where the tabs, the `+` button, the
//! tools and the caption buttons are for a width, a scale and a number of
//! tabs, and which part a point falls on. Pure, tested.
//!
//! The tabs share the room, each between a minimum and a maximum width; when
//! even the minimum does not fit they keep it and the row scrolls, with `+`
//! staying put at its right end and an arrow at each end of the row.

use super::pinned::{PinnedShow, PinnedStyle, PinnedWidth};
use crate::paint::Rect;

/// The height of the strip, in device-independent pixels.
pub(super) const STRIP_H: f32 = 40.0;
/// How far the active tab's rounded foot reaches below the strip, so it
/// merges into the body.
pub(super) const TAB_RADIUS: f32 = 7.0;

const TAB_MAX: f32 = 220.0;
const TAB_MIN: f32 = 96.0;
/// A pinned tab that shows just its icon.
const PIN_ICON_W: f32 = 44.0;
/// What it has more with a second pane, for its two icons (dual pane).
const PIN_ICON_WIDE: f32 = 8.0;
/// What it has more with a second pane (two names), and with a pin mark.
const PIN_NAME_WIDE: f32 = 24.0;
const PIN_MARK_W: f32 = 20.0;
/// The room of the divider between the pinned tabs and the others.
const DIVIDER_W: f32 = 11.0;
const CLOSE_W: f32 = 20.0;
const PLUS_W: f32 = 32.0;
/// The width of the app's button.
const MENU_W: f32 = 40.0;
const TOOL_W: f32 = 40.0;
/// Narrower than this (device-independent pixels) the strip has no magnifier.
const SEARCH_MIN_WIDTH: f32 = 300.0;
/// The scroll arrows at the ends of a row too long for the strip.
const ARROW_W: f32 = 24.0;
/// Room kept free to grab the window by the strip.
const GRAB: f32 = 40.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Min,
    Max,
    Close,
}

/// A button between the tabs and the caption buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    /// The chevron: lists every tab, what was closed, the previous sessions
    /// (the tab-list menu, `tabmenu`).
    TabList,
    /// The magnifier, left of the chevron: quick jump (`Ctrl+P`).
    QuickJump,
}

/// A scroll arrow at one end of a row too long for the strip.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arrow {
    Left,
    Right,
}

/// What is under a point of the client area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    None,
    /// Below the strip.
    Body,
    /// The empty part of the strip: drags the window.
    Caption,
    /// A tab (its index).
    Tab(usize),
    /// The close button of a tab.
    TabClose(usize),
    /// The `+` after the last tab.
    NewTab,
    /// The app's button at the strip's left end.
    Menu,
    Tool(Tool),
    /// A scroll arrow (only on a row that scrolls).
    Arrow(Arrow),
    Button(Button),
}

/// What changes the layout besides the size.
#[derive(Clone, Copy, Debug)]
pub struct Opts {
    /// How far the row of tabs is scrolled, in pixels.
    pub scroll: f32,
    /// Tabs keep this width (pixels) instead of sharing the room: after a
    /// close by mouse, until the pointer leaves, so the next close button is
    /// under the pointer.
    pub fixed_w: Option<f32>,
    /// The strip has the magnifier (quick jump); `false` leaves it out.
    pub quick_jump: bool,
    /// The strip starts with the app's button, which opens its menu.
    pub menu_button: bool,
    /// How pinned tabs look, which decides their width.
    pub pinned: PinnedStyle,
    /// The first pinned tab is as wide as an unpinned one.
    pub full_first: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            scroll: 0.0,
            fixed_w: None,
            quick_jump: true,
            menu_button: false,
            pinned: PinnedStyle::default(),
            full_first: false,
        }
    }
}

/// The geometry of the strip at one width and scale (physical pixels). No
/// window handle: this is what the tests check.
#[derive(Clone, Debug)]
pub struct Layout {
    pub scale: f32,
    pub strip_h: f32,
    /// Every tab, left to right; with a scrolled row some are partly or
    /// wholly outside `area`.
    pub tabs: Vec<Rect>,
    /// The line between the pinned tabs and the others; empty without one.
    pub divider: Rect,
    /// The close button of each tab, inside it.
    pub closes: Vec<Rect>,
    /// Where tabs show: what lies outside is cut off.
    pub area: Rect,
    pub plus: Rect,
    /// The app's button; empty without one.
    pub menu: Rect,
    pub tool: Rect,
    /// The magnifier button, just left of `tool`.
    pub search: Rect,
    /// The scroll arrows, left and right of `area`; empty rectangles when
    /// the row fits.
    pub arrows: [Rect; 2],
    pub buttons: [(Button, Rect); 3],
    /// The row is wider than `area` and scrolls.
    pub scrollable: bool,
    pub scroll: f32,
    pub max_scroll: f32,
    /// The width one tab has.
    pub tab_w: f32,
}

/// The minimize, maximize and close buttons at the strip's right end.
fn caption_buttons(width: f32, button_w: f32, strip_h: f32) -> [(Button, Rect); 3] {
    [
        (
            Button::Min,
            Rect::new(width - 3.0 * button_w, 0.0, button_w, strip_h),
        ),
        (
            Button::Max,
            Rect::new(width - 2.0 * button_w, 0.0, button_w, strip_h),
        ),
        (
            Button::Close,
            Rect::new(width - button_w, 0.0, button_w, strip_h),
        ),
    ]
}

/// The place at a tab's right end: its close button, or a mark.
pub(super) fn end_rect(tab: Rect, scale: f32) -> Rect {
    let side = CLOSE_W * scale;
    Rect::new(
        tab.x + tab.w - side - 6.0 * scale,
        tab.y + (tab.h - side) / 2.0,
        side,
        side,
    )
}

/// The close button of each tab, at its right; none on a pinned tab.
fn close_rects(tabs: &[Rect], pinned: usize, scale: f32) -> Vec<Rect> {
    tabs.iter()
        .enumerate()
        .map(|(i, &tab)| {
            if i < pinned {
                // No close button: an empty rectangle is never hit.
                Rect::new(tab.x, tab.y, 0.0, 0.0)
            } else {
                end_rect(tab, scale)
            }
        })
        .collect()
}

impl Layout {
    /// A strip of `count` tabs, none pinned.
    #[cfg(test)]
    pub fn new(width: f32, scale: f32, count: usize, opts: Opts) -> Self {
        Self::with_pins(width, scale, count, &[], opts)
    }

    /// A strip of `count` tabs of which the first are pinned, one per item of
    /// `pins`: narrower, no close button; a little wider where `pins` says
    /// `true` (a tab with a second pane).
    pub fn with_pins(width: f32, scale: f32, count: usize, pins: &[bool], opts: Opts) -> Self {
        let pinned = pins.len().min(count);
        let normal = count - pinned;
        let s = |value: f32| value * scale;
        let strip_h = s(STRIP_H);
        let button_w = s(46.0);
        let buttons = caption_buttons(width, button_w, strip_h);
        let menu = Rect::new(
            0.0,
            0.0,
            if opts.menu_button { s(MENU_W) } else { 0.0 },
            strip_h,
        );
        let left = menu.w + s(8.0);
        let top = s(6.0);
        let tab_h = strip_h - top;
        let tool_w = s(TOOL_W);
        let plus_w = s(PLUS_W);
        let tool = Rect::new(width - 3.0 * button_w - tool_w, 0.0, tool_w, strip_h);
        // The magnifier gives way in a very narrow window (Ctrl+P stays).
        let search_w = if opts.quick_jump && width >= s(SEARCH_MIN_WIDTH) {
            tool_w
        } else {
            0.0
        };
        let search = Rect::new(tool.x - search_w, 0.0, search_w, strip_h);
        // Never into the tools or the caption buttons.
        let hard_right = search.x;
        let room = (hard_right - left - plus_w - s(2.0)).max(0.0);
        let named = opts.pinned.show == PinnedShow::Name;
        // A share of another tab's width, or a size of its own.
        let (share, base) = match opts.pinned.width {
            PinnedWidth::Pixels(pixels) => (0.0, s(f32::from(pixels))),
            PinnedWidth::Share(percent) if named => (f32::from(percent) / 100.0, 0.0),
            PinnedWidth::Share(_) => (0.0, s(PIN_ICON_W)),
        };
        // What each pinned tab has whatever the others' width is.
        let fixed_part = |wide: bool| {
            let extra = if named {
                let pin = if opts.pinned.mark.has_pin() {
                    PIN_MARK_W
                } else {
                    0.0
                };
                pin + if wide { PIN_NAME_WIDE } else { 0.0 }
            } else if wide {
                PIN_ICON_WIDE
            } else {
                0.0
            };
            base + s(extra)
        };
        // The pinned tabs that are narrow: all but a full first one.
        let full = usize::from(opts.full_first && pinned > 0);
        let fixed_parts: f32 = pins[full..pinned]
            .iter()
            .map(|&wide| fixed_part(wide))
            .sum();
        // Between the two groups only: none with one of them alone.
        let gap = if opts.pinned.divider && pinned > 0 && normal > 0 {
            s(DIVIDER_W)
        } else {
            0.0
        };
        // How many widths of a tab the room left is divided into.
        let shares = (normal + full) as f32 + share * (pinned - full) as f32;
        let each = match opts.fixed_w {
            Some(fixed) => fixed,
            None if shares == 0.0 => 0.0,
            None => ((room - fixed_parts - gap - s(GRAB)).max(0.0) / shares)
                .clamp(s(TAB_MIN), s(TAB_MAX)),
        };
        let pin_ws: Vec<f32> = pins[..pinned]
            .iter()
            .enumerate()
            .map(|(i, &wide)| {
                if i < full {
                    each
                } else {
                    // Never narrower than its icon.
                    (share * each + fixed_part(wide)).max(s(PIN_ICON_W))
                }
            })
            .collect();
        let pins_w: f32 = pin_ws.iter().sum();
        let content = pins_w + gap + each * normal as f32;
        let scrollable = content > room + 0.5;
        // A row that scrolls has an arrow at each end, inside the room.
        let arrow_w = if scrollable { s(ARROW_W) } else { 0.0 };
        let start = left + arrow_w;
        let (area_w, plus_x) = if scrollable {
            ((room - 2.0 * arrow_w).max(0.0), hard_right - plus_w)
        } else {
            (content, left + content + s(2.0))
        };
        let arrows = [
            Rect::new(left, top, arrow_w, tab_h),
            Rect::new(start + area_w, top, arrow_w, tab_h),
        ];
        let max_scroll = if scrollable { content - area_w } else { 0.0 };
        let scroll = if scrollable {
            opts.scroll.clamp(0.0, max_scroll)
        } else {
            0.0
        };
        let tabs: Vec<Rect> = (0..count)
            .map(|i| {
                if i < pinned {
                    let x = start + pin_ws[..i].iter().sum::<f32>();
                    Rect::new(x - scroll, top, pin_ws[i], tab_h)
                } else {
                    let x = start + pins_w + gap + each * (i - pinned) as f32;
                    Rect::new(x - scroll, top, each, tab_h)
                }
            })
            .collect();
        let closes = close_rects(&tabs, pinned, scale);
        let divider = if gap > 0.0 {
            let x = start + pins_w - scroll + (gap - s(1.0)) / 2.0;
            Rect::new(x, top + s(8.0), s(1.0), tab_h - s(16.0))
        } else {
            Rect::new(0.0, 0.0, 0.0, 0.0)
        };
        Self {
            scale,
            strip_h,
            tabs,
            divider,
            closes,
            area: Rect::new(start, 0.0, area_w, strip_h),
            plus: Rect::new(plus_x, top, plus_w, tab_h),
            menu,
            tool,
            search,
            arrows,
            buttons,
            scrollable,
            scroll,
            max_scroll,
            tab_w: each,
        }
    }

    /// The scroll offset that brings tab `index` fully into the area (the
    /// current one if it is already there).
    pub fn scroll_to_show(&self, index: usize) -> f32 {
        let Some(tab) = self.tabs.get(index) else {
            return self.scroll;
        };
        let left = self.area.x;
        let right = self.area.x + self.area.w;
        let shift = if tab.x < left {
            tab.x - left
        } else if tab.x + tab.w > right {
            tab.x + tab.w - right
        } else {
            0.0
        };
        (self.scroll + shift).clamp(0.0, self.max_scroll)
    }

    /// The scroll offset an arrow goes to: the next tab cut by (or beyond)
    /// that end of the area is brought fully into view.
    pub fn scroll_by_arrow(&self, arrow: Arrow) -> f32 {
        let left = self.area.x;
        let right = self.area.x + self.area.w;
        let next = match arrow {
            Arrow::Left => self.tabs.iter().rposition(|t| t.x < left - 0.5),
            Arrow::Right => self.tabs.iter().position(|t| t.x + t.w > right + 0.5),
        };
        next.map_or(self.scroll, |index| self.scroll_to_show(index))
    }

    /// Whether an arrow has somewhere to go.
    pub fn arrow_enabled(&self, arrow: Arrow) -> bool {
        match arrow {
            Arrow::Left => self.scrollable && self.scroll > 0.5,
            Arrow::Right => self.scrollable && self.scroll < self.max_scroll - 0.5,
        }
    }

    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if y >= self.strip_h {
            return Hit::Body;
        }
        for (button, rect) in self.buttons {
            if rect.contains(x, y) {
                return Hit::Button(button);
            }
        }
        if self.menu.contains(x, y) {
            return Hit::Menu;
        }
        if self.tool.contains(x, y) {
            return Hit::Tool(Tool::TabList);
        }
        if self.search.contains(x, y) {
            return Hit::Tool(Tool::QuickJump);
        }
        if self.plus.contains(x, y) {
            return Hit::NewTab;
        }
        if self.scrollable {
            if self.arrows[0].contains(x, y) {
                return Hit::Arrow(Arrow::Left);
            }
            if self.arrows[1].contains(x, y) {
                return Hit::Arrow(Arrow::Right);
            }
        }
        // The part of a scrolled tab outside the area is not there.
        if x >= self.area.x && x < self.area.x + self.area.w {
            for (index, rect) in self.closes.iter().enumerate() {
                if rect.contains(x, y) {
                    return Hit::TabClose(index);
                }
            }
            for (index, rect) in self.tabs.iter().enumerate() {
                if rect.contains(x, y) {
                    return Hit::Tab(index);
                }
            }
        }
        Hit::Caption
    }
}

/// Where a dragged tab goes: it moves past a neighbour once its middle (the
/// pointer's x less where it was grabbed, plus half its width) passes that
/// neighbour's middle, and never out of its group (`pinned` says which tabs
/// are pinned). `slots` are the places of the tabs now, `index` the dragged
/// one.
pub fn reorder_target(slots: &[Rect], pinned: &[bool], index: usize, middle: f32) -> usize {
    let mid = |i: usize| slots[i].x + slots[i].w / 2.0;
    let mut to = index;
    while to + 1 < slots.len() && pinned[to + 1] == pinned[index] && middle > mid(to + 1) {
        to += 1;
    }
    while to > 0 && pinned[to - 1] == pinned[index] && middle < mid(to - 1) {
        to -= 1;
    }
    to
}

/// Where a tab from another window dropped at client `x` goes: before the
/// first tab whose middle is right of `x`, kept in its group (`pinned` says
/// which tabs are pinned, `incoming_pinned` whether the dropped one is).
pub fn insertion_index(slots: &[Rect], pinned: &[bool], x: f32, incoming_pinned: bool) -> usize {
    let before = slots.iter().filter(|r| r.x + r.w / 2.0 < x).count();
    let pinned_count = pinned.iter().take_while(|p| **p).count();
    if incoming_pinned {
        before.min(pinned_count)
    } else {
        before.max(pinned_count)
    }
}

/// The x of the gap in front of tab `index` (after the last one if `index`
/// is the count): where the marker of a drop is drawn.
pub fn gap_x(slots: &[Rect], index: usize, area: Rect) -> f32 {
    match (slots.get(index), slots.last()) {
        (Some(rect), _) => rect.x,
        (None, Some(last)) => last.x + last.w,
        (None, None) => area.x,
    }
}

#[cfg(test)]
mod tests;
