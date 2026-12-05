//! The strip's layout and hit-testing: where the tabs, the `+` button, the
//! tools and the caption buttons are for a width, a scale and a number of
//! tabs, and which part a point falls on. Pure, tested.
//!
//! The tabs share the room, each between a minimum and a maximum width; when
//! even the minimum does not fit they keep it and the row scrolls, with `+`
//! staying put at its right end and an arrow at each end of the row.

use y_plore::controls::paint::Rect;

/// The height of the strip, in device-independent pixels.
pub(super) const STRIP_H: f32 = 40.0;
/// How far the active tab's rounded foot reaches below the strip, so it
/// merges into the body.
pub(super) const TAB_RADIUS: f32 = 7.0;

const TAB_MAX: f32 = 220.0;
const TAB_MIN: f32 = 96.0;
/// A pinned tab shows just its icon.
const PIN_W: f32 = 44.0;
/// What a pinned tab with a second pane has more, for its two icons
/// (dual pane).
const PIN_WIDE: f32 = 8.0;
const CLOSE_W: f32 = 20.0;
const PLUS_W: f32 = 32.0;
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
    Tool(Tool),
    /// A scroll arrow (only on a row that scrolls).
    Arrow(Arrow),
    Button(Button),
}

/// What changes the layout besides the size.
#[derive(Clone, Copy, Debug, Default)]
pub struct Opts {
    /// How far the row of tabs is scrolled, in pixels.
    pub scroll: f32,
    /// Tabs keep this width (pixels) instead of sharing the room: after a
    /// close by mouse, until the pointer leaves, so the next close button is
    /// under the pointer.
    pub fixed_w: Option<f32>,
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
    /// The close button of each tab, inside it.
    pub closes: Vec<Rect>,
    /// Where tabs show: what lies outside is cut off.
    pub area: Rect,
    pub plus: Rect,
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

impl Layout {
    /// A strip of `count` tabs, none pinned.
    #[cfg(test)]
    pub fn new(width: f32, scale: f32, count: usize, opts: Opts) -> Self {
        Self::with_pins(width, scale, count, &[], opts)
    }

    /// A strip of `count` tabs of which the first are pinned, one per item of
    /// `pins`: small, icon only, no close button; a little wider where `pins`
    /// says `true` (a tab with a second pane: two icons).
    pub fn with_pins(width: f32, scale: f32, count: usize, pins: &[bool], opts: Opts) -> Self {
        let pinned = pins.len().min(count);
        let normal = count - pinned;
        let s = |value: f32| value * scale;
        let strip_h = s(STRIP_H);
        let button_w = s(46.0);
        let buttons = [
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
        ];
        let left = s(8.0);
        let top = s(6.0);
        let tab_h = strip_h - top;
        let tool_w = s(TOOL_W);
        let plus_w = s(PLUS_W);
        let tool = Rect::new(width - 3.0 * button_w - tool_w, 0.0, tool_w, strip_h);
        // The magnifier gives way in a very narrow window (Ctrl+P stays).
        let search_w = if width >= s(SEARCH_MIN_WIDTH) {
            tool_w
        } else {
            0.0
        };
        let search = Rect::new(tool.x - search_w, 0.0, search_w, strip_h);
        // Never into the tools or the caption buttons.
        let hard_right = search.x;
        let room = (hard_right - left - plus_w - s(2.0)).max(0.0);
        let pin_ws: Vec<f32> = pins[..pinned]
            .iter()
            .map(|&wide| s(PIN_W) + if wide { s(PIN_WIDE) } else { 0.0 })
            .collect();
        let pins_w: f32 = pin_ws.iter().sum();
        let after_pins = (room - pins_w).max(0.0);
        let each = match opts.fixed_w {
            Some(fixed) => fixed,
            None if normal == 0 => 0.0,
            None => ((after_pins - s(GRAB)).max(0.0) / normal as f32).clamp(s(TAB_MIN), s(TAB_MAX)),
        };
        let content = pins_w + each * normal as f32;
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
                    let x = start + pins_w + each * (i - pinned) as f32;
                    Rect::new(x - scroll, top, each, tab_h)
                }
            })
            .collect();
        let close = s(CLOSE_W);
        let closes = tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if i < pinned {
                    // No close button: an empty rectangle is never hit.
                    return Rect::new(t.x, t.y, 0.0, 0.0);
                }
                Rect::new(
                    t.x + t.w - close - s(6.0),
                    t.y + (t.h - close) / 2.0,
                    close,
                    close,
                )
            })
            .collect();
        Self {
            scale,
            strip_h,
            tabs,
            closes,
            area: Rect::new(start, 0.0, area_w, strip_h),
            plus: Rect::new(plus_x, top, plus_w, tab_h),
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
mod tests {
    use super::*;

    #[test]
    fn a_dropped_tab_goes_between_the_middles_and_in_its_group() {
        let layout = Layout::with_pins(1000.0, 1.0, 4, &[false; 1], Opts::default());
        let pinned = [true, false, false, false];
        let slots = &layout.tabs;
        let mid = |i: usize| slots[i].x + slots[i].w / 2.0;
        assert_eq!(insertion_index(slots, &pinned, mid(2) - 1.0, false), 2);
        assert_eq!(insertion_index(slots, &pinned, mid(2) + 1.0, false), 3);
        assert_eq!(
            insertion_index(slots, &pinned, 9999.0, false),
            4,
            "after the last"
        );
        assert_eq!(
            insertion_index(slots, &pinned, 0.0, false),
            1,
            "not among the pinned"
        );
        assert_eq!(
            insertion_index(slots, &pinned, mid(3), true),
            1,
            "a pinned one stays left"
        );
        assert_eq!(gap_x(slots, 2, layout.area), slots[2].x);
        assert_eq!(gap_x(slots, 4, layout.area), slots[3].x + slots[3].w);
    }

    fn layout(width: f32, count: usize) -> Layout {
        Layout::new(width, 1.0, count, Opts::default())
    }

    fn scrolled(width: f32, count: usize, scroll: f32) -> Layout {
        Layout::new(
            width,
            1.0,
            count,
            Opts {
                scroll,
                fixed_w: None,
            },
        )
    }

    #[test]
    fn the_buttons_are_at_the_right_edge_in_order() {
        let layout = layout(1000.0, 1);
        let at = |x: f32| layout.hit(x, 10.0);
        assert_eq!(at(999.0), Hit::Button(Button::Close));
        assert_eq!(at(1000.0 - 46.0 - 1.0), Hit::Button(Button::Max));
        assert_eq!(at(1000.0 - 2.0 * 46.0 - 1.0), Hit::Button(Button::Min));
        assert_eq!(at(1000.0 - 3.0 * 46.0 - 1.0), Hit::Tool(Tool::TabList));
    }

    #[test]
    fn tabs_are_side_by_side_from_the_left_then_the_plus_then_caption() {
        let layout = layout(1000.0, 3);
        assert_eq!(layout.tabs.len(), 3);
        assert_eq!(layout.hit(20.0, 20.0), Hit::Tab(0));
        let second = layout.tabs[1];
        assert_eq!(layout.hit(second.x + 5.0, 20.0), Hit::Tab(1));
        let plus = layout.plus;
        assert_eq!(layout.hit(plus.x + 5.0, 20.0), Hit::NewTab);
        assert!(plus.x >= layout.tabs[2].x + layout.tabs[2].w);
        assert_eq!(layout.hit(780.0, 20.0), Hit::Caption);
        assert_eq!(layout.hit(2.0, 20.0), Hit::Caption, "left of the first tab");
        assert_eq!(layout.hit(100.0, 2.0), Hit::Caption, "above the tabs");
    }

    #[test]
    fn a_close_button_sits_inside_its_tab_and_wins_over_it() {
        let layout = layout(1000.0, 2);
        for (tab, close) in layout.tabs.iter().zip(&layout.closes) {
            assert!(close.x >= tab.x && close.x + close.w <= tab.x + tab.w);
            assert!(close.y >= tab.y && close.y + close.h <= tab.y + tab.h);
        }
        let close = layout.closes[1];
        assert_eq!(layout.hit(close.x + 2.0, close.y + 2.0), Hit::TabClose(1));
        assert_eq!(layout.hit(layout.tabs[1].x + 4.0, 20.0), Hit::Tab(1));
    }

    #[test]
    fn a_lone_tab_is_as_wide_as_it_may_be() {
        assert_eq!(layout(1000.0, 1).tabs[0].w, TAB_MAX);
    }

    #[test]
    fn tabs_share_the_room_and_shrink_to_their_minimum() {
        let few = layout(1000.0, 3);
        let more = layout(1000.0, 5);
        assert!(more.tab_w < few.tab_w);
        assert!(more.tab_w >= TAB_MIN);
        assert!(!few.scrollable && !more.scrollable);
        let last = more.tabs.last().unwrap();
        assert!(last.x + last.w <= more.plus.x && more.plus.x + more.plus.w <= more.search.x);
    }

    #[test]
    fn more_tabs_than_room_scroll_and_the_plus_stays_put() {
        let layout = layout(700.0, 20);
        assert!(layout.scrollable);
        assert_eq!(layout.tab_w, TAB_MIN);
        assert_eq!(layout.tabs.len(), 20, "all of them exist, some out of view");
        assert!(layout.max_scroll > 0.0);
        assert!(layout.plus.x + layout.plus.w <= layout.search.x);
        assert!(layout.area.x + layout.area.w <= layout.plus.x);
        // What is beyond the area is not hit; the plus is.
        let beyond = layout.tabs[19];
        assert!(beyond.x > layout.area.x + layout.area.w);
        assert_eq!(layout.hit(layout.plus.x + 2.0, 20.0), Hit::NewTab);
    }

    #[test]
    fn scrolling_moves_the_tabs_and_is_kept_within_bounds() {
        let base = layout(700.0, 20);
        assert_eq!(scrolled(700.0, 20, 150.0).tabs[0].x, base.tabs[0].x - 150.0);
        let far = scrolled(700.0, 20, 1.0e6);
        assert_eq!(far.scroll, far.max_scroll);
        assert_eq!(scrolled(700.0, 20, -50.0).scroll, 0.0);
        // A row that fits does not scroll.
        assert_eq!(scrolled(1000.0, 3, 80.0).scroll, 0.0);
    }

    #[test]
    fn the_scroll_that_shows_a_tab_brings_it_inside_the_area() {
        let base = layout(700.0, 20);
        let shown = scrolled(700.0, 20, base.scroll_to_show(19));
        let tab = shown.tabs[19];
        assert!(tab.x + tab.w <= shown.area.x + shown.area.w + 0.5);
        assert!(tab.x >= shown.area.x);
        // Already visible: no move.
        assert_eq!(base.scroll_to_show(0), base.scroll);
        // And back to the first.
        assert_eq!(shown.scroll_to_show(0), 0.0);
    }

    #[test]
    fn a_scrolling_row_has_an_arrow_at_each_end_outside_its_area() {
        let wide = layout(700.0, 20);
        let [l, r] = wide.arrows;
        assert!(l.w > 0.0 && r.w > 0.0);
        assert!(l.x + l.w <= wide.area.x + 0.5);
        assert!(r.x >= wide.area.x + wide.area.w - 0.5);
        assert!(r.x + r.w <= wide.plus.x);
        assert_eq!(wide.hit(l.x + 2.0, 20.0), Hit::Arrow(Arrow::Left));
        assert_eq!(wide.hit(r.x + 2.0, 20.0), Hit::Arrow(Arrow::Right));
        // The first tab starts right of the left arrow.
        assert_eq!(wide.tabs[0].x, wide.area.x);
        // A row that fits has none.
        let fits = layout(1000.0, 3);
        assert_eq!(fits.arrows[0].w, 0.0);
        assert_eq!(fits.hit(fits.arrows[0].x + 2.0, 20.0), Hit::Tab(0));
    }

    #[test]
    fn an_arrow_brings_the_next_cut_tab_into_view() {
        let base = layout(700.0, 20);
        assert!(!base.arrow_enabled(Arrow::Left));
        assert!(base.arrow_enabled(Arrow::Right));
        let right = scrolled(700.0, 20, base.scroll_by_arrow(Arrow::Right));
        assert!(right.scroll > 0.0);
        // The tab that was cut at the right end is now whole.
        let cut = base
            .tabs
            .iter()
            .position(|t| t.x + t.w > base.area.x + base.area.w + 0.5)
            .unwrap();
        let tab = right.tabs[cut];
        assert!(tab.x + tab.w <= right.area.x + right.area.w + 0.5);
        assert!(right.arrow_enabled(Arrow::Left));
        // Back to the left: the first tab shows again after enough clicks.
        let mut at = right;
        for _ in 0..40 {
            at = scrolled(700.0, 20, at.scroll_by_arrow(Arrow::Left));
        }
        assert_eq!(at.scroll, 0.0);
        // At the far end the right arrow has nowhere to go.
        let far = scrolled(700.0, 20, 1.0e6);
        assert!(!far.arrow_enabled(Arrow::Right));
        assert_eq!(far.scroll_by_arrow(Arrow::Right), far.scroll);
    }

    #[test]
    fn a_frozen_width_keeps_the_tabs_as_wide_as_they_were() {
        let frozen = Layout::new(
            1000.0,
            1.0,
            2,
            Opts {
                scroll: 0.0,
                fixed_w: Some(150.0),
            },
        );
        assert_eq!(frozen.tab_w, 150.0);
        assert_eq!(frozen.tabs[1].x, frozen.tabs[0].x + 150.0);
        // Without it two tabs would be as wide as they may be.
        assert_eq!(layout(1000.0, 2).tab_w, TAB_MAX);
    }

    #[test]
    fn a_narrow_window_still_never_runs_into_the_tools_or_buttons() {
        for width in [250.0, 300.0, 500.0] {
            let layout = layout(width, 3);
            assert!(layout.plus.x + layout.plus.w <= layout.search.x, "{width}");
            assert!(layout.area.x + layout.area.w <= layout.plus.x, "{width}");
        }
        // Room to spare: some strip is left to grab the window by.
        let layout = layout(1000.0, 1);
        assert!(layout.search.x - (layout.plus.x + layout.plus.w) >= GRAB);
    }

    #[test]
    fn the_magnifier_sits_left_of_the_chevron_and_gives_way_when_narrow() {
        let wide = layout(1000.0, 2);
        assert_eq!(wide.search.x + wide.search.w, wide.tool.x);
        assert_eq!(
            wide.hit(wide.search.x + 1.0, 10.0),
            Hit::Tool(Tool::QuickJump)
        );
        assert_eq!(wide.hit(wide.tool.x + 1.0, 10.0), Hit::Tool(Tool::TabList));
        let narrow = layout(SEARCH_MIN_WIDTH - 1.0, 2);
        assert_eq!(narrow.search.w, 0.0);
        assert_ne!(
            narrow.hit(narrow.tool.x - 1.0, 10.0),
            Hit::Tool(Tool::QuickJump)
        );
    }

    #[test]
    fn no_tabs_leaves_just_the_plus() {
        let layout = layout(1000.0, 0);
        assert!(layout.tabs.is_empty());
        assert_eq!(layout.hit(layout.plus.x + 2.0, 20.0), Hit::NewTab);
    }

    #[test]
    fn below_the_strip_is_the_body() {
        let layout = layout(1000.0, 2);
        assert_eq!(layout.hit(100.0, 40.0), Hit::Body);
        assert_eq!(layout.hit(999.0, 300.0), Hit::Body);
    }

    #[test]
    fn everything_scales_with_the_dpi() {
        let one = layout(1000.0, 2);
        let two = Layout::new(2000.0, 2.0, 2, Opts::default());
        assert_eq!(two.strip_h, one.strip_h * 2.0);
        assert_eq!(two.tabs[0].w, one.tabs[0].w * 2.0);
        assert_eq!(two.closes[0].w, one.closes[0].w * 2.0);
        assert_eq!(two.tool.w, one.tool.w * 2.0);
        assert_eq!(two.search.w, one.search.w * 2.0);
        assert_eq!(two.buttons[2].1.w, one.buttons[2].1.w * 2.0);
    }

    #[test]
    fn pinned_tabs_are_small_first_and_have_no_close_button() {
        let layout = Layout::with_pins(1000.0, 1.0, 4, &[false; 2], Opts::default());
        assert_eq!(layout.tabs[0].w, PIN_W);
        assert_eq!(layout.tabs[1].x, layout.tabs[0].x + PIN_W);
        assert_eq!(layout.tabs[2].x, layout.tabs[1].x + PIN_W);
        assert!(layout.tabs[2].w > PIN_W, "the others share what is left");
        assert_eq!(layout.closes[0].w, 0.0);
        // A click on a pinned tab hits the tab, wherever it is on it.
        let right = layout.tabs[0].x + layout.tabs[0].w - 3.0;
        assert_eq!(layout.hit(right, 20.0), Hit::Tab(0));
        assert_eq!(layout.hit(layout.tabs[2].x + 4.0, 20.0), Hit::Tab(2));
        let close = layout.closes[3];
        assert_eq!(layout.hit(close.x + 2.0, close.y + 2.0), Hit::TabClose(3));
    }

    #[test]
    fn a_pinned_tab_with_a_second_pane_is_a_little_wider() {
        let layout = Layout::with_pins(1000.0, 1.0, 3, &[true, false], Opts::default());
        assert_eq!(layout.tabs[0].w, PIN_W + PIN_WIDE);
        assert_eq!(layout.tabs[1].x, layout.tabs[0].x + PIN_W + PIN_WIDE);
        assert_eq!(layout.tabs[2].x, layout.tabs[1].x + PIN_W);
    }

    #[test]
    fn all_pinned_tabs_leave_no_width_to_share() {
        let layout = Layout::with_pins(1000.0, 1.0, 3, &[false; 3], Opts::default());
        assert_eq!(layout.tab_w, 0.0);
        assert!(!layout.scrollable);
        assert_eq!(layout.plus.x, layout.tabs[2].x + layout.tabs[2].w + 2.0);
    }

    #[test]
    fn pinned_tabs_leave_the_rest_of_the_room_to_the_others() {
        // Five tabs just fit at their minimum; two of them pinned (smaller),
        // the other three have more room each.
        let plain = Layout::new(700.0, 1.0, 5, Opts::default());
        let pinned = Layout::with_pins(700.0, 1.0, 5, &[false; 2], Opts::default());
        assert!(pinned.tabs[2].w > plain.tabs[2].w);
        assert!(!pinned.scrollable);
        let last = pinned.tabs.last().unwrap();
        assert!(last.x + last.w <= pinned.plus.x + 0.5);
    }

    fn row(widths: &[f32]) -> Vec<Rect> {
        let mut x = 0.0;
        widths
            .iter()
            .map(|w| {
                let rect = Rect::new(x, 0.0, *w, 30.0);
                x += w;
                rect
            })
            .collect()
    }

    #[test]
    fn a_dragged_tab_moves_when_its_middle_passes_a_neighbours() {
        let slots = row(&[100.0; 4]);
        let free = [false; 4];
        // Tab 1 (100..200), its middle at 150: not past tab 2's (250) yet.
        assert_eq!(reorder_target(&slots, &free, 1, 240.0), 1);
        assert_eq!(reorder_target(&slots, &free, 1, 251.0), 2);
        // Far to the right: all the way.
        assert_eq!(reorder_target(&slots, &free, 1, 900.0), 3);
        // To the left, and back.
        assert_eq!(reorder_target(&slots, &free, 2, 140.0), 1);
        assert_eq!(reorder_target(&slots, &free, 2, 40.0), 0);
        assert_eq!(reorder_target(&slots, &free, 2, 250.0), 2);
    }

    #[test]
    fn a_dragged_tab_stays_in_its_group() {
        let slots = row(&[44.0, 44.0, 100.0, 100.0]);
        let pinned = [true, true, false, false];
        // A pinned tab pulled far right stops at the end of the pinned group.
        assert_eq!(reorder_target(&slots, &pinned, 0, 500.0), 1);
        // An ordinary tab pulled far left stops at the start of its group.
        assert_eq!(reorder_target(&slots, &pinned, 3, -50.0), 2);
    }
}
