use super::*;
use crate::frame::{PinnedMark, PinnedShow, PinnedStyle, PinnedWidth};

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
            ..Opts::default()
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
            ..Opts::default()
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
fn pinned_tabs_showing_their_icon_are_small_first_and_have_no_close_button() {
    let layout = Layout::with_pins(1000.0, 1.0, 4, &[false; 2], icons_only());
    assert_eq!(layout.tabs[0].w, PIN_ICON_W);
    assert_eq!(layout.tabs[1].x, layout.tabs[0].x + PIN_ICON_W);
    assert_eq!(layout.tabs[2].x, layout.tabs[1].x + PIN_ICON_W + DIVIDER_W);
    assert!(
        layout.tabs[2].w > PIN_ICON_W,
        "the others share what is left"
    );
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
    let layout = Layout::with_pins(1000.0, 1.0, 3, &[true, false], icons_only());
    assert_eq!(layout.tabs[0].w, PIN_ICON_W + PIN_ICON_WIDE);
    assert_eq!(
        layout.tabs[1].x,
        layout.tabs[0].x + PIN_ICON_W + PIN_ICON_WIDE
    );
    assert_eq!(layout.tabs[2].x, layout.tabs[1].x + PIN_ICON_W + DIVIDER_W);
}

#[test]
fn all_pinned_tabs_leave_no_width_to_share() {
    let layout = Layout::with_pins(1000.0, 1.0, 3, &[false; 3], icons_only());
    assert_eq!(layout.tab_w, 0.0);
    assert!(!layout.scrollable);
    assert_eq!(layout.plus.x, layout.tabs[2].x + layout.tabs[2].w + 2.0);
}

#[test]
fn pinned_tabs_leave_the_rest_of_the_room_to_the_others() {
    // Five tabs just fit at their minimum; two of them pinned (smaller),
    // the other three have more room each.
    let plain = Layout::new(700.0, 1.0, 5, Opts::default());
    let pinned = Layout::with_pins(700.0, 1.0, 5, &[false; 2], icons_only());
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

#[test]
fn the_app_button_takes_the_left_end_and_the_tabs_start_after_it() {
    let opts = Opts {
        menu_button: true,
        ..Opts::default()
    };
    let with = Layout::new(1000.0, 1.0, 2, opts);
    let without = Layout::new(1000.0, 1.0, 2, Opts::default());
    assert_eq!(with.hit(10.0, 10.0), Hit::Menu);
    assert_eq!(with.tabs[0].x, without.tabs[0].x + with.menu.w);
    assert_ne!(without.hit(10.0, 10.0), Hit::Menu);
}

/// Pinned tabs that show their icon only, as they were first.
fn icons_only() -> Opts {
    let pinned = PinnedStyle {
        show: PinnedShow::Icon,
        ..PinnedStyle::default()
    };
    Opts {
        pinned,
        ..Opts::default()
    }
}

#[test]
fn a_pinned_tab_that_shows_its_name_is_narrower_than_the_others() {
    for width in [1000.0, 600.0] {
        let layout = Layout::with_pins(width, 1.0, 3, &[false], Opts::default());
        let (pinned, other) = (layout.tabs[0].w, layout.tabs[1].w);
        assert!(pinned > PIN_ICON_W && pinned < other, "{pinned} {other}");
        assert_eq!(layout.closes[0].w, 0.0);
    }
}

#[test]
fn a_pin_mark_and_a_second_pane_widen_a_named_pinned_tab() {
    // Only pinned tabs: the width theirs is a share of stays the same.
    let width = |wide, mark| {
        let pinned = PinnedStyle {
            mark,
            ..PinnedStyle::default()
        };
        let opts = Opts {
            pinned,
            ..Opts::default()
        };
        Layout::with_pins(1000.0, 1.0, 1, &[wide], opts).tabs[0].w
    };
    let plain = width(false, PinnedMark::Line);
    assert!(width(false, PinnedMark::Pin) > plain);
    assert!(width(true, PinnedMark::Line) > plain);
}

#[test]
fn a_divider_parts_the_pinned_tabs_from_the_others() {
    let layout = Layout::with_pins(1000.0, 1.0, 3, &[false; 1], Opts::default());
    let (pinned, next, line) = (layout.tabs[0], layout.tabs[1], layout.divider);
    assert_eq!(next.x - (pinned.x + pinned.w), DIVIDER_W);
    assert!(line.x > pinned.x + pinned.w && line.x + line.w < next.x);
    assert_eq!(layout.hit(line.x, 20.0), Hit::Caption);
    // Not wanted, or only one group: no room taken.
    let mut opts = Opts::default();
    opts.pinned.divider = false;
    let without = Layout::with_pins(1000.0, 1.0, 3, &[false; 1], opts);
    assert_eq!(without.tabs[1].x, without.tabs[0].x + without.tabs[0].w);
    assert_eq!(without.divider.w, 0.0);
    for pins in [0, 3] {
        let one = Layout::with_pins(1000.0, 1.0, 3, &vec![false; pins], Opts::default());
        assert_eq!(one.divider.w, 0.0, "{pins} pinned");
        assert_eq!(one.tabs[1].x, one.tabs[0].x + one.tabs[0].w);
    }
}

#[test]
fn a_pinned_width_is_a_share_of_a_tab_or_its_own() {
    let wide = |width: PinnedWidth, show: PinnedShow, count: usize| {
        let mut opts = Opts::default();
        opts.pinned.width = width;
        opts.pinned.show = show;
        let layout = Layout::with_pins(1000.0, 1.0, count, &[false; 1], opts);
        (layout.tabs[0].w, layout.tab_w)
    };
    let (pinned, other) = wide(PinnedWidth::Share(50), PinnedShow::Name, 3);
    assert_eq!(pinned, other / 2.0);
    // Pixels stay, however many tabs there are.
    for count in [1, 3, 20] {
        assert_eq!(
            wide(PinnedWidth::Pixels(130), PinnedShow::Name, count).0,
            130.0
        );
    }
    assert_eq!(wide(PinnedWidth::Pixels(60), PinnedShow::Icon, 3).0, 60.0);
    // An icon alone has no share of a tab to take.
    assert_eq!(
        wide(PinnedWidth::Share(50), PinnedShow::Icon, 3).0,
        PIN_ICON_W
    );
    // Never narrower than the icon.
    assert_eq!(
        wide(PinnedWidth::Share(30), PinnedShow::Name, 20).0,
        PIN_ICON_W
    );
}

#[test]
fn a_full_first_pinned_tab_is_as_wide_as_the_others_and_has_no_close_button() {
    let opts = Opts {
        full_first: true,
        ..Opts::default()
    };
    let layout = Layout::with_pins(1200.0, 1.0, 3, &[false, false], opts);
    assert_eq!(layout.tabs[0].w, layout.tabs[2].w);
    assert!(layout.tabs[1].w < layout.tabs[2].w);
    assert_eq!(layout.closes[0].w, 0.0);
}
