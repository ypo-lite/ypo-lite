//! Tests of `layout`.

use super::*;
use y_core::scrollbar::TrackHit;

fn metrics() -> Metrics {
    Metrics {
        width: 400,
        pad: 8,
        row_height: 40,
        separator: 10,
        icon: 24,
        gap: 8,
        name_width: 100,
        percent_width: 40,
        scrollbar: 12,
    }
}

fn layout(count: usize, max_rows: usize, scroll: usize) -> Layout {
    Layout::new(metrics(), count, max_rows, scroll)
}

#[test]
fn the_size_follows_the_rows_shown_and_the_separator() {
    // Master and microphone only: no separator.
    assert_eq!(layout(2, 8, 0).size(), (400, 16 + 80));
    // An application row brings the separator.
    assert_eq!(layout(3, 8, 0).size(), (400, 16 + 120 + 10));
    assert_eq!(layout(8, 8, 0).size(), (400, 16 + 320 + 10));
    // The surface is made for the tallest.
    assert_eq!(Layout::max_size(metrics(), 8), (400, 16 + 320 + 10));
}

#[test]
fn rows_stack_with_the_separator_after_the_microphone() {
    let l = layout(4, 8, 0);
    assert_eq!(l.row_rect(0).unwrap().top, 8);
    assert_eq!(l.row_rect(1).unwrap().top, 48);
    assert_eq!(l.row_rect(2).unwrap().top, 8 + 80 + 10);
    assert_eq!(l.row_rect(3).unwrap().top, 8 + 120 + 10);
    assert!(l.row_rect(4).is_none());
}

#[test]
fn a_scrolled_list_shows_a_window_of_rows() {
    let l = layout(12, 5, 4);
    assert_eq!(l.visible(), 5);
    assert!(l.row_rect(3).is_none());
    assert_eq!(l.row_rect(4).unwrap().top, 8, "first shown row is on top");
    assert_eq!(l.row_rect(8).unwrap().top, 8 + 4 * 40);
    assert!(l.row_rect(9).is_none());
    // Past the separator none is drawn, but a scrolling list keeps its height.
    assert_eq!(l.size(), (400, 16 + 200 + 10));
}

#[test]
fn scrolling_is_clamped_to_the_end() {
    assert_eq!(layout(10, 5, 99).scroll, 5);
    assert_eq!(layout(3, 5, 2).scroll, 0, "everything fits");
    assert_eq!(layout(10, 5, 5).visible(), 5);
}

#[test]
fn a_hit_says_which_row_and_which_part() {
    let l = layout(4, 8, 0);
    let (bar_left, bar_right) = l.bar_span();

    let icon = l.hit(20, 20).unwrap();
    assert_eq!((icon.row, icon.part), (0, Part::Icon));

    let on_bar = l.hit((bar_left + bar_right) / 2, 60).unwrap();
    assert_eq!(on_bar.row, 1);
    match on_bar.part {
        Part::Bar(level) => assert!((level - 0.5).abs() < 0.01),
        other => panic!("{other:?}"),
    }

    // On the name, between the icon and the bar.
    let name = l.hit(60, 20).unwrap();
    assert_eq!(name.part, Part::Row);
    // On the percentage.
    assert_eq!(l.hit(390 - 5, 20).unwrap().part, Part::Row);
}

#[test]
fn the_separator_and_the_outside_hit_nothing() {
    let l = layout(4, 8, 0);
    // Between row 1 (ends at 88) and row 2 (starts at 98).
    assert!(l.hit(100, 92).is_none());
    assert!(l.hit(100, 2).is_none(), "the top padding");
    assert!(l.hit(-1, 20).is_none());
    assert!(l.hit(400, 20).is_none());
    assert!(l.hit(100, 9999).is_none());
}

#[test]
fn a_hit_on_a_scrolled_list_names_the_row_of_the_list() {
    let l = layout(12, 5, 4);
    assert_eq!(l.hit(100, 10).unwrap().row, 4);
    assert_eq!(l.hit(100, 8 + 4 * 40 + 5).unwrap().row, 8);
}

#[test]
fn dragging_clamps_the_level_outside_the_bar() {
    let l = layout(3, 8, 0);
    let (left, right) = l.bar_span();
    assert_eq!(l.drag_level(left - 50), 0.0);
    assert_eq!(l.drag_level(right + 50), 1.0);
    assert!((l.drag_level((left + right) / 2) - 0.5).abs() < 0.01);
}

#[test]
fn the_bar_span_is_never_empty() {
    let narrow = Metrics {
        width: 100,
        ..metrics()
    };
    let (left, right) = Layout::new(narrow, 3, 8, 0).bar_span();
    assert!(right > left);
}

#[test]
fn the_scrollbar_exists_only_when_the_list_does_not_fit() {
    assert!(!layout(5, 5, 0).scrollable());
    assert!(layout(6, 5, 0).scrollable());
    assert!(layout(5, 5, 0).track_rect().is_none());
    assert!(layout(5, 5, 0).thumb().is_none());
}

#[test]
fn the_gutter_is_taken_from_the_rows() {
    let plain = layout(5, 5, 0);
    let scrolling = layout(12, 5, 0);
    assert_eq!(plain.bar_span().1 - scrolling.bar_span().1, 12);
    assert_eq!(
        plain.percent_rect(0).unwrap().right - scrolling.percent_rect(0).unwrap().right,
        12
    );
    // The scrollbar stays clear of the rows' content.
    let track = scrolling.track_rect().unwrap();
    assert!(track.left >= scrolling.percent_rect(0).unwrap().right);
    assert!(track.right <= 400 - 8);
}

#[test]
fn the_thumb_shows_how_much_is_shown_and_where() {
    let top = layout(10, 5, 0);
    let track = top.track_rect().unwrap();
    let height = track.bottom - track.top;
    let (t0, b0) = top.thumb().unwrap();
    assert_eq!(t0, track.top, "at the top when not scrolled");
    assert_eq!(b0 - t0, height / 2, "half the list is shown");

    let end = layout(10, 5, 5);
    let (t1, b1) = end.thumb().unwrap();
    assert_eq!(b1, track.bottom, "at the bottom when fully scrolled");
    assert_eq!(b1 - t1, b0 - t0);
}

#[test]
fn a_thumb_is_never_smaller_than_a_handle() {
    let l = layout(200, 5, 0);
    let (top, bottom) = l.thumb().unwrap();
    assert_eq!(bottom - top, 24, "twice the gutter");
}

#[test]
fn the_scrollbar_is_hit_in_the_gutter_only() {
    let l = layout(12, 5, 0);
    let (thumb_top, thumb_bottom) = l.thumb().unwrap();
    let gutter = 400 - 8 - 12;
    assert_eq!(
        l.scrollbar_hit(gutter + 5, thumb_top + 2),
        Some(TrackHit::Thumb(2.0))
    );
    assert_eq!(
        l.scrollbar_hit(399, thumb_bottom + 5),
        Some(TrackHit::After),
        "out to the window's edge"
    );
    assert!(l.scrollbar_hit(gutter - 1, thumb_top + 2).is_none());
    assert!(l.scrollbar_hit(gutter + 5, 2).is_none(), "above the track");

    let scrolled = layout(12, 5, 7);
    let (top, _) = scrolled.thumb().unwrap();
    assert_eq!(
        scrolled.scrollbar_hit(gutter + 5, top - 3),
        Some(TrackHit::Before)
    );
    assert!(layout(5, 5, 0).scrollbar_hit(395, 50).is_none());
}

#[test]
fn a_row_is_not_hit_in_the_gutter() {
    let scrolling = layout(12, 5, 0);
    assert!(scrolling.hit(400 - 8 - 5, 20).is_none());
    assert!(scrolling.hit(400 - 8 - 12 - 5, 20).is_some());
    // Without the scrollbar the same column is the row's.
    assert!(layout(5, 5, 0).hit(400 - 8 - 5, 20).is_some());
}

#[test]
fn dragging_the_thumb_maps_the_pointer_to_a_scroll_position() {
    let l = layout(12, 5, 0);
    let track = l.track_rect().unwrap();
    let (top, bottom) = l.thumb().unwrap();
    let travel = (track.bottom - track.top) - (bottom - top);

    assert_eq!(l.scroll_for_thumb(track.top - 50, 0), 0, "above: the top");
    assert_eq!(
        l.scroll_for_thumb(track.bottom + 50, 0),
        7,
        "below: the end"
    );
    // Halfway down the travel is halfway down the scroll.
    let halfway = l.scroll_for_thumb(track.top + travel / 2, 0);
    assert!((3..=4).contains(&halfway), "{halfway}");
    // The grab point is where the thumb was taken, not its top.
    assert_eq!(
        l.scroll_for_thumb(track.top + travel + 6, 6),
        7,
        "grabbed 6 px down, dragged to the end"
    );
}

#[test]
fn a_page_moves_by_the_rows_shown_and_stops_at_the_ends() {
    let l = layout(12, 5, 0);
    assert_eq!(l.paged(1), 5);
    assert_eq!(l.paged(-1), 0);
    assert_eq!(layout(12, 5, 5).paged(1), 7);
    assert_eq!(layout(12, 5, 7).paged(1), 7);
    assert_eq!(layout(12, 5, 3).paged(-1), 0);
}
#[test]
fn selection_moves_and_stops_at_the_ends() {
    assert_eq!(move_selection(0, 1, 5), 1);
    assert_eq!(move_selection(0, -1, 5), 0);
    assert_eq!(move_selection(4, 1, 5), 4);
    assert_eq!(move_selection(2, -1, 5), 1);
    assert_eq!(move_selection(0, 0, 0), 0);
}

#[test]
fn the_selection_stays_in_view() {
    let l = layout(12, 5, 0);
    assert_eq!(l.scroll_to_show(3), 0, "already shown");
    assert_eq!(
        l.scroll_to_show(5),
        1,
        "just enough to show it at the bottom"
    );
    assert_eq!(l.scroll_to_show(11), 7);

    let scrolled = layout(12, 5, 7);
    assert_eq!(
        scrolled.scroll_to_show(6),
        6,
        "just enough to show it on top"
    );
    assert_eq!(scrolled.scroll_to_show(0), 0);
    assert_eq!(scrolled.scroll_to_show(9), 7);
}
