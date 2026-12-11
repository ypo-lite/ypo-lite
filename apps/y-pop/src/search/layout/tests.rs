use super::*;
use RowKind::{Header, Item, Prefixes};

fn spec(max_list_height: i32) -> Spec {
    Spec {
        width: 640,
        scale: 1.0,
        max_list_height,
        footer: true,
        band: false,
    }
}

fn pane(rows: usize, selected: Option<usize>) -> PaneSpec {
    PaneSpec { rows, selected }
}

#[test]
fn the_columns_keep_their_height_whatever_they_hold() {
    let few = Layout::columns(&spec(1000), &[pane(2, Some(0)), pane(0, None)], 0, 0);
    let many = Layout::columns(&spec(1000), &[pane(90, Some(0)), pane(90, None)], 0, 0);
    assert_eq!(few.size, many.size);
    assert_eq!(few.size, (640, 56 + 26 + 320 + 34));
    assert_eq!(few.list, Some(Rect::new(0, 56, 640, 56 + 346)));
    assert_eq!(few.footer, Some(Rect::new(0, 402, 640, 436)));
}

#[test]
fn the_last_three_panes_show_in_three_thirds() {
    let panes = [
        pane(3, Some(0)),
        pane(3, Some(1)),
        pane(3, Some(2)),
        pane(0, None),
    ];
    let layout = Layout::columns(&spec(1000), &panes, 2, 0);
    let columns = layout.columns.as_ref().unwrap();
    let shown: Vec<(usize, i32, i32)> = columns
        .panes
        .iter()
        .map(|pane| (pane.pane, pane.rect.left, pane.rect.right))
        .collect();
    assert_eq!(shown, [(1, 0, 213), (2, 213, 426), (3, 426, 640)]);
}

#[test]
fn the_rows_of_the_focused_column_are_the_layouts_rows_and_the_others_are_panes() {
    let panes = [pane(3, Some(1)), pane(4, Some(0)), pane(2, None)];
    let layout = Layout::columns(&spec(1000), &panes, 1, 0);
    assert_eq!(layout.rows.len(), 4);
    assert!(layout.rows.iter().all(|row| row.kind == RowKind::Compact));

    let columns = layout.columns.as_ref().unwrap();
    let row = layout.rows[2].rect;
    assert_eq!(
        layout.hit_test(row.left + 5, row.top + 5),
        Some(Hit::Row(2))
    );
    let left = columns.panes[0].rows[1];
    assert_eq!(
        layout.hit_test(left.left + 5, left.top + 5),
        Some(Hit::Pane(0, 1))
    );
    let preview = columns.panes[2].rows[1];
    assert_eq!(
        layout.hit_test(preview.left + 5, preview.top + 5),
        Some(Hit::Pane(2, 1))
    );
}

#[test]
fn a_column_shows_its_selection_and_the_focused_one_its_scroll() {
    let fit = column_fit(&spec(1000));
    assert_eq!(fit, 10, "(320 - 12) / 30");
    let panes = [pane(50, Some(30)), pane(50, Some(12))];
    let layout = Layout::columns(&spec(1000), &panes, 1, 7);
    let columns = layout.columns.as_ref().unwrap();
    assert_eq!(columns.panes[0].first, 21, "its selection on the last row");
    assert_eq!(columns.panes[1].first, 7);
    assert_eq!(layout.first..layout.end, 7..17);

    assert_eq!(scroll_column(&spec(1000), 7, 3), 3, "up");
    assert_eq!(scroll_column(&spec(1000), 7, 8), 7, "still in view");
    assert_eq!(scroll_column(&spec(1000), 7, 20), 11, "down");

    let last = Layout::columns(&spec(1000), &panes, 1, 49);
    assert_eq!(last.first, 40, "no further than a full column");
}

#[test]
fn the_columns_shrink_on_a_small_monitor_down_to_one_row() {
    let height = |max| {
        let layout = Layout::columns(&spec(max), &[pane(5, Some(0))], 0, 0);
        layout.list.unwrap().height()
    };
    assert_eq!(height(200), 200);
    assert_eq!(height(10), 26 + 30 + 12);
    assert_eq!(column_fit(&spec(10)), 1);
}

#[test]
fn the_details_buttons_sit_along_the_bottom_of_the_last_pane_as_many_as_fit() {
    let panes = [pane(3, Some(0)), pane(0, None)];
    let layout =
        Layout::columns(&spec(1000), &panes, 0, 0).with_details_buttons(&[40, 40, 40, 40, 40]);
    let columns = layout.columns.as_ref().unwrap();
    let last = columns.panes.last().unwrap().rect;
    assert_eq!(columns.buttons.len(), 3, "three of 60 fit in 213 less 24");
    assert!(columns.buttons.iter().all(|b| b.right <= last.right - 12));
    assert_eq!(columns.buttons[0].bottom, last.bottom - 12);

    let button = columns.buttons[1];
    assert_eq!(
        layout.hit_test(button.left + 2, button.top + 2),
        Some(Hit::Details(1))
    );
    let parts = layout.details_parts(last);
    assert!(parts.bottom <= columns.buttons[0].top);
}

#[test]
fn the_letter_band_stays_on_top_and_takes_its_height_from_the_list() {
    let rows = [Header, Item, Item, Item];
    let plain = spec(190);
    let banded = Spec {
        band: true,
        ..plain
    };
    let layout = Layout::new(&banded, &rows, 2).with_letters(3);
    let band = layout.band.unwrap();
    assert_eq!(band, Rect::new(0, 56, 640, 88));
    assert_eq!(layout.rows[0].rect.top, 88 + 6, "the rows start under it");
    assert!(layout.size.1 - 34 <= 56 + 190, "and the list is no taller");

    let letter = layout.letters[2];
    assert_eq!(
        layout.hit_test(letter.left + 1, letter.top + 1),
        Some(Hit::Letter(2))
    );
    assert_eq!(Layout::new(&plain, &rows, 0).band, None);
    assert!(
        Layout::new(&plain, &rows, 0)
            .with_letters(3)
            .letters
            .is_empty()
    );
}

#[test]
fn twenty_seven_letters_fit_the_narrowest_window() {
    let spec = Spec {
        width: 560,
        band: true,
        ..spec(400)
    };
    let layout = Layout::new(&spec, &[Header, Item], 0).with_letters(27);
    assert_eq!(layout.letters.len(), 27);
    assert!(layout.letters[26].right <= 560 - 16);
}

#[test]
fn a_jump_puts_the_row_on_top_unless_the_window_would_no_longer_be_full() {
    let rows = vec![Item; 40];
    let spec = spec(232); // 4 rows.
    assert_eq!(scroll_to_top(&spec, &rows, 10), 10);
    assert_eq!(scroll_to_top(&spec, &rows, 38), 36);
    assert_eq!(scroll_to_top(&spec, &rows, 36), 36);
    let few = vec![Item; 2];
    assert_eq!(scroll_to_top(&spec, &few, 1), 0, "everything fits");
}

#[test]
fn the_width_follows_the_monitor_within_limits() {
    assert_eq!(width_for(1366, 1.0), 560, "a small screen: the minimum");
    assert_eq!(width_for(1600, 1.0), 640);
    assert_eq!(width_for(1920, 1.0), 720, "a big one: the maximum");
    assert_eq!(width_for(3840, 1.0), 720);
    // 4K at 200 %: the same window, twice the pixels.
    assert_eq!(width_for(3840, 2.0), 1440);
    assert_eq!(width_for(2560, 1.5), 1024, "1707 logical wide: 683 logical");
}

#[test]
fn with_nothing_to_list_the_window_is_the_input_row_and_the_footer() {
    let layout = Layout::new(&spec(400), &[], 0);
    assert_eq!(layout.list, None);
    assert_eq!(layout.input, Rect::new(0, 0, 640, 56));
    assert_eq!(layout.footer, Some(Rect::new(0, 56, 640, 90)));
    assert_eq!(layout.size, (640, 90));

    let collapsed = Layout::new(
        &Spec {
            footer: false,
            ..spec(400)
        },
        &[],
        0,
    );
    assert_eq!(collapsed.size, (640, 56), "one row high");
    assert_eq!(collapsed.footer, None);
}

#[test]
fn rows_stack_without_gaps_between_the_input_and_the_footer() {
    let rows = [Header, Item, Item, Prefixes];
    let layout = Layout::new(&spec(1000), &rows, 0);

    let list = layout.list.unwrap();
    assert_eq!(list.top, layout.input.bottom);
    let mut y = list.top + 6;
    for (placed, kind) in layout.rows.iter().zip(rows) {
        assert_eq!(placed.kind, kind);
        assert_eq!(placed.rect.top, y);
        assert_eq!((placed.rect.left, placed.rect.right), (0, 640));
        y = placed.rect.bottom;
    }
    assert_eq!(y, 56 + 6 + 28 + 52 + 52 + 34);
    assert_eq!(list.bottom, y + 6);
    assert_eq!(layout.footer.unwrap().top, list.bottom);
    assert_eq!(layout.size.1, list.bottom + 34);
    assert!(!layout.more_above && !layout.more_below);
    assert_eq!(layout.visible(), 0..4);
}

#[test]
fn a_long_list_is_capped_and_says_there_is_more() {
    let rows = vec![Item; 20];
    // Room for six items: 6 padding + 6 × 52 + 6 padding.
    let layout = Layout::new(&spec(6 + 6 * 52 + 6), &rows, 0);
    assert_eq!(layout.rows.len(), 6);
    assert_eq!(layout.list.unwrap().height(), 6 + 6 * 52 + 6);
    assert!(layout.more_below && !layout.more_above);

    let scrolled = Layout::new(&spec(6 + 6 * 52 + 6), &rows, 10);
    assert_eq!(scrolled.visible(), 10..16);
    assert!(scrolled.more_above && scrolled.more_below);

    let last = Layout::new(&spec(6 + 6 * 52 + 6), &rows, 99);
    assert_eq!(
        last.first, 19,
        "scrolling past the end stops at the last row"
    );
    assert_eq!(last.rows.len(), 1);
}

#[test]
fn no_layout_is_taller_than_the_maximum() {
    let spec = spec(6 + 6 * 52 + 6);
    let tallest = max_height(&spec);
    for rows in [
        vec![],
        vec![Item],
        vec![Item; 3],
        vec![Header, Item, Item, Prefixes],
        vec![Item; 50],
        vec![Header; 50],
    ] {
        for first in [0, 1, 7] {
            let height = Layout::new(&spec, &rows, first).size.1;
            assert!(
                height <= tallest,
                "{height} > {tallest} for {} rows",
                rows.len()
            );
        }
    }
    // The full list reaches it, to the pixel.
    assert_eq!(Layout::new(&spec, &[Item; 50], 0).size.1, tallest);

    let collapsed = Spec {
        footer: false,
        ..spec
    };
    assert_eq!(max_height(&collapsed), tallest - 34);
}

#[test]
fn the_action_menu_hangs_under_its_row_at_the_right_edge() {
    let rows = [Header, Item, Item, Item];
    let spec = spec(1000);
    let layout = Layout::new(&spec, &rows, 0);
    let row = layout.rect_of(1).unwrap();
    let limit = max_height(&spec);
    let before = layout.size;

    let layout = layout.with_menu(row, 3, limit);
    let menu = layout.menu.clone().unwrap();

    assert_eq!(menu.rect.right, 640 - 14, "at the right edge");
    assert_eq!(menu.rect.width(), 300);
    assert_eq!(menu.rect.top, row.bottom - 6, "tucked under the row");
    assert_eq!(menu.rect.height(), 3 * 34 + 2 * 6);
    assert_eq!(menu.items.len(), 3);
    assert_eq!(menu.items[0].top, menu.rect.top + 6);
    assert!(
        menu.items
            .windows(2)
            .all(|pair| pair[0].bottom == pair[1].top)
    );
    assert!(
        menu.items
            .iter()
            .all(|item| item.left > menu.rect.left && item.right < menu.rect.right)
    );
    assert_eq!(layout.size.0, before.0);
    assert!(
        layout.size.1 >= menu.rect.bottom,
        "the window grows to hold it"
    );
}

#[test]
fn a_menu_that_reaches_the_footer_pushes_it_to_the_new_bottom() {
    let rows = [Header, Item, Item];
    let spec = spec(1000);
    let layout = Layout::new(&spec, &rows, 0);
    let row = layout.rect_of(2).unwrap();
    let footer_before = layout.footer.unwrap();

    let layout = layout.with_menu(row, 4, max_height(&spec));
    let menu = layout.menu.clone().unwrap();
    let footer = layout.footer.unwrap();

    assert!(menu.rect.bottom > footer_before.top, "it does reach it");
    assert_eq!(footer.bottom, layout.size.1, "the footer is the last thing");
    assert_eq!(footer.height(), footer_before.height());
    assert!(
        menu.rect.bottom <= footer.top,
        "and the menu does not cover it"
    );
    assert!(layout.size.1 <= max_height(&spec));
}

#[test]
fn a_menu_that_fits_above_the_footer_leaves_it_alone() {
    let rows = [Header, Item, Item, Item, Item, Item];
    let spec = spec(1000);
    let layout = Layout::new(&spec, &rows, 0);
    let row = layout.rect_of(1).unwrap();
    let (footer, size) = (layout.footer, layout.size);
    let layout = layout.with_menu(row, 2, max_height(&spec));
    assert_eq!((layout.footer, layout.size), (footer, size));
}
#[test]
fn near_the_bottom_the_menu_opens_upwards() {
    let rows = vec![Item; 12];
    let spec = spec(6 + 5 * 52 + 6);
    let limit = max_height(&spec);
    let layout = Layout::new(&spec, &rows, 0);
    let last = layout.rows.last().unwrap().rect;

    let layout = layout.with_menu(last, 6, limit);
    let menu = layout.menu.clone().unwrap();
    assert!(menu.rect.bottom <= limit, "{} > {limit}", menu.rect.bottom);
    assert!(
        menu.rect.top >= layout.input.bottom,
        "never over the input row"
    );
    assert!(
        menu.rect.bottom <= last.top + 6 + 1,
        "above its row, not over it"
    );
    assert!(layout.size.1 <= limit);
}

#[test]
fn a_menu_taller_than_the_window_still_fits_inside_it() {
    let spec = spec(120);
    let limit = max_height(&spec);
    let layout = Layout::new(&spec, &[Item], 0);
    let row = layout.rows[0].rect;
    let layout = layout.with_menu(row, 12, limit);
    let menu = layout.menu.unwrap();
    assert_eq!(menu.rect.top, 56, "pinned under the input row");
}

#[test]
fn hit_testing_finds_the_menu_before_what_is_under_it() {
    let rows = [Header, Item, Item, Item];
    let spec = spec(1000);
    let layout = Layout::new(&spec, &rows, 0);
    let row = layout.rect_of(1).unwrap();
    let layout = layout.with_menu(row, 3, max_height(&spec));
    let menu = layout.menu.clone().unwrap();

    let inside = |item: Rect| (item.left + 5, item.top + 5);
    for (n, item) in menu.items.iter().enumerate() {
        let (x, y) = inside(*item);
        assert_eq!(layout.hit_test(x, y), Some(Hit::Menu(n)));
    }
    // The panel's own padding is the menu, not the row beneath it.
    assert_eq!(
        layout.hit_test(menu.rect.left + 2, menu.rect.top + 2),
        Some(Hit::MenuPanel)
    );
    // Outside it, the window as before.
    assert_eq!(layout.hit_test(10, 10), Some(Hit::Input));
    let below_row_one = layout.rect_of(1).unwrap();
    assert_eq!(
        layout.hit_test(20, below_row_one.top + 2),
        Some(Hit::Row(1))
    );
}

#[test]
fn the_menu_scales_with_the_monitor() {
    let spec = Spec {
        scale: 2.0,
        width: 1280,
        ..spec(2000)
    };
    let layout = Layout::new(&spec, &[Item, Item], 0);
    let row = layout.rows[0].rect;
    let menu = layout.with_menu(row, 2, max_height(&spec)).menu.unwrap();
    assert_eq!(menu.rect.width(), 600);
    assert_eq!(menu.items[0].height(), 68);
}

#[test]
fn the_buttons_end_the_selected_row_with_the_more_button_last() {
    let layout = Layout::new(&spec(1000), &[Header, Item, Item], 0);
    let row = layout.rect_of(1).unwrap();
    let layout = layout.with_row_buttons(1, &[40, 60]);
    let buttons = layout.buttons.clone().unwrap();

    assert_eq!(buttons.row, 1);
    assert_eq!(buttons.items.len(), 2);
    assert_eq!(buttons.items[0].width(), 40 + 20);
    assert_eq!(buttons.items[1].width(), 60 + 20);
    assert_eq!(buttons.more.width(), 26, "a square");
    assert_eq!(buttons.more.right, row.right - 16, "flush with the padding");
    assert_eq!(buttons.items[0].left, buttons.left);
    assert_eq!(buttons.items[0].right + 4, buttons.items[1].left);
    assert_eq!(buttons.items[1].right + 4, buttons.more.left);
    assert_eq!(
        buttons.more.top - row.top,
        row.bottom - buttons.more.bottom,
        "centred vertically"
    );
}

#[test]
fn a_row_with_no_labelled_button_still_gets_the_more_button() {
    let layout = Layout::new(&spec(1000), &[Item], 0).with_row_buttons(0, &[]);
    let buttons = layout.buttons.unwrap();
    assert!(buttons.items.is_empty());
    assert_eq!(buttons.left, buttons.more.left);
}

#[test]
fn buttons_that_would_crowd_the_row_are_left_to_the_menu() {
    let layout = Layout::new(&spec(1000), &[Item], 0);
    // Half of 640 is 320: the ⋯ (26), then 4 + 100 each.
    let buttons = layout
        .with_row_buttons(0, &[80, 80, 80, 80])
        .buttons
        .unwrap();
    assert_eq!(buttons.items.len(), 2, "the first ones, in order");
    assert!(640 - buttons.left <= 320 + 16);
}

#[test]
fn the_buttons_are_hit_before_the_row_under_them() {
    let layout = Layout::new(&spec(1000), &[Item, Item], 0).with_row_buttons(0, &[40, 40]);
    let buttons = layout.buttons.clone().unwrap();
    let middle = |r: Rect| ((r.left + r.right) / 2, (r.top + r.bottom) / 2);

    for (n, button) in buttons.items.iter().enumerate() {
        let (x, y) = middle(*button);
        assert_eq!(layout.hit_test(x, y), Some(Hit::Button(n)));
    }
    let (x, y) = middle(buttons.more);
    assert_eq!(layout.hit_test(x, y), Some(Hit::More));
    // Between two buttons, and left of the strip: the row.
    let first = buttons.items[0];
    assert_eq!(layout.hit_test(first.right + 1, y), Some(Hit::Row(0)));
    assert_eq!(layout.hit_test(buttons.left - 1, y), Some(Hit::Row(0)));
    // Only the row that has them.
    let other = layout.rect_of(1).unwrap();
    assert_eq!(layout.hit_test(x, other.top + 20), Some(Hit::Row(1)));
}

#[test]
fn the_buttons_scale_with_the_monitor() {
    let spec = Spec {
        scale: 2.0,
        width: 1280,
        ..spec(2000)
    };
    let buttons = Layout::new(&spec, &[Item], 0)
        .with_row_buttons(0, &[40])
        .buttons
        .unwrap();
    assert_eq!(buttons.more.width(), 52);
    assert_eq!(
        buttons.items[0].width(),
        40 + 40,
        "labels are measured, padding scales"
    );
}

#[test]
fn the_chevron_ends_the_input_row_and_the_field_stops_before_it() {
    let plain = Layout::new(&spec(1000), &[], 0);
    let layout = Layout::new(&spec(1000), &[], 0).with_chevron();
    let chevron = layout.chevron.unwrap();

    assert_eq!(chevron.right, 640 - 16);
    assert_eq!(chevron.width(), 26);
    assert_eq!(
        chevron.top - layout.input.top,
        layout.input.bottom - chevron.bottom
    );
    assert!(layout.input_parts().field.right < plain.input_parts().field.right);
    assert_eq!(layout.input_parts().field.right, chevron.left - 12);

    let (x, y) = (
        (chevron.left + chevron.right) / 2,
        (chevron.top + chevron.bottom) / 2,
    );
    assert_eq!(layout.hit_test(x, y), Some(Hit::Chevron));
    assert_eq!(layout.hit_test(100, y), Some(Hit::Input));
    assert_eq!(
        plain.hit_test(x, y),
        Some(Hit::Input),
        "none unless asked for"
    );
}

#[test]
fn a_folded_window_is_the_input_row_alone() {
    let folded = Spec {
        footer: false,
        ..spec(1000)
    };
    let layout = Layout::new(&folded, &[], 0).with_chevron();
    assert_eq!(layout.size, (640, 56));
}

#[test]
fn the_line_of_prefixes_has_a_clickable_chip_for_each_prefix() {
    let rows = [Header, Item, Prefixes];
    let layout = Layout::new(&spec(1000), &rows, 0).with_prefix_chips(&[60, 50, 40]);
    let row = layout.rect_of(2).unwrap();

    assert_eq!(layout.prefix_chips.len(), 3);
    assert_eq!(
        layout.prefix_chips[0].left,
        row.left + 16,
        "from the padding"
    );
    assert_eq!(layout.prefix_chips[0].width(), 60 + 20);
    assert_eq!(
        layout.prefix_chips[0].right + 6,
        layout.prefix_chips[1].left
    );
    for (n, chip) in layout.prefix_chips.iter().enumerate() {
        let (x, y) = ((chip.left + chip.right) / 2, (chip.top + chip.bottom) / 2);
        assert_eq!(layout.hit_test(x, y), Some(Hit::Prefix(n)));
    }
    let gap = layout.prefix_chips[0].right + 2;
    assert_eq!(layout.hit_test(gap, row.top + 17), Some(Hit::Row(2)));
}

#[test]
fn without_that_line_on_screen_there_are_no_chips() {
    let layout = Layout::new(&spec(1000), &[Header, Item], 0).with_prefix_chips(&[60]);
    assert!(layout.prefix_chips.is_empty());
    // Chips that would run off the row are left out.
    let layout = Layout::new(&spec(1000), &[Prefixes], 0).with_prefix_chips(&[300, 300, 300]);
    assert_eq!(layout.prefix_chips.len(), 1);
}
#[test]
fn at_least_one_row_is_placed_however_little_room() {
    let layout = Layout::new(&spec(0), &[Item, Item], 0);
    assert_eq!(layout.rows.len(), 1);
}

#[test]
fn scaling_multiplies_every_size() {
    let at = |scale: f32| {
        let spec = Spec {
            scale,
            width: (640.0 * scale) as i32,
            ..spec(10_000)
        };
        Layout::new(&spec, &[Header, Item], 0)
    };
    let (one, two) = (at(1.0), at(2.0));
    assert_eq!(two.input.height(), 2 * one.input.height());
    assert_eq!(two.size.1, 2 * one.size.1);
    let odd = at(1.25);
    assert_eq!(odd.input.height(), 70);
    assert_eq!(odd.rows[0].rect.height(), 35);
}

#[test]
fn hit_testing_finds_the_part_under_a_point() {
    let rows = [Header, Item, Item];
    let layout = Layout::new(&spec(1000), &rows, 0);
    let item = layout.rect_of(1).unwrap();

    assert_eq!(layout.hit_test(10, 10), Some(Hit::Input));
    assert_eq!(
        layout.hit_test(10, layout.input.bottom - 1),
        Some(Hit::Input)
    );
    assert_eq!(
        layout.hit_test(10, layout.input.bottom),
        Some(Hit::Nothing),
        "list margin"
    );
    assert_eq!(layout.hit_test(100, item.top), Some(Hit::Row(1)));
    assert_eq!(layout.hit_test(100, item.bottom - 1), Some(Hit::Row(1)));
    assert_eq!(
        layout.hit_test(100, item.bottom),
        Some(Hit::Row(2)),
        "half open"
    );
    assert_eq!(layout.kind_of(0), Some(Header));
    assert_eq!(
        layout.hit_test(100, layout.rect_of(0).unwrap().top),
        Some(Hit::Row(0))
    );
    assert_eq!(
        layout.hit_test(5, layout.footer.unwrap().top + 1),
        Some(Hit::Footer)
    );

    assert_eq!(layout.hit_test(-1, 10), None);
    assert_eq!(layout.hit_test(640, 10), None);
    assert_eq!(layout.hit_test(10, layout.size.1), None);
}

#[test]
fn a_scrolled_row_is_found_by_its_list_index() {
    let rows = vec![Item; 10];
    let layout = Layout::new(&spec(6 + 3 * 52 + 6), &rows, 4);
    let top = layout.rows[0].rect;
    assert_eq!(layout.hit_test(50, top.top + 1), Some(Hit::Row(4)));
    assert_eq!(layout.rect_of(0), None, "scrolled out");
}

#[test]
fn an_item_row_has_its_icon_then_two_lines_of_text() {
    let layout = Layout::new(&spec(1000), &[Item], 0);
    let row = layout.rows[0].rect;
    let parts = layout.item_parts(row);

    assert_eq!(parts.icon.width(), 32);
    assert_eq!(parts.icon.height(), 32);
    assert_eq!(parts.icon.left, 16);
    assert_eq!(
        parts.icon.top - row.top,
        row.bottom - parts.icon.bottom,
        "centred vertically"
    );
    assert!(parts.title.left > parts.icon.right);
    assert_eq!(parts.title.left, parts.subtitle.left);
    assert!(parts.title.bottom <= parts.subtitle.top);
    assert!(parts.subtitle.bottom <= row.bottom);
    assert_eq!(parts.title.right, 640 - 16);
    assert_eq!(parts.trailing.width(), 0);
}

#[test]
fn the_input_row_has_a_glyph_then_a_field() {
    let layout = Layout::new(&spec(1000), &[], 0);
    let parts = layout.input_parts();
    assert!(parts.icon.right < parts.field.left);
    assert_eq!(parts.field.top, 0);
    assert_eq!(parts.field.bottom, 56);
    assert_eq!(parts.field.right, 640 - 16);
    assert_eq!(parts.icon.top, 56 - parts.icon.bottom, "centred in the row");
}

#[test]
fn scrolling_to_a_row_moves_the_list_as_little_as_possible() {
    let mut rows = vec![Header];
    rows.extend([Item; 9]);
    rows.push(Header);
    rows.extend([Item; 5]);
    let spec = spec(6 + 4 * 52 + 6);

    // Already visible: unchanged.
    assert_eq!(scroll_to_show(&spec, &rows, 0, 2), 0);
    // Just below the window: one step brings it in at the bottom.
    let shown = Layout::new(&spec, &rows, 0).end;
    let first = scroll_to_show(&spec, &rows, 0, shown);
    assert!(first > 0);
    let layout = Layout::new(&spec, &rows, first);
    assert!(layout.visible().contains(&shown));
    assert!(
        !Layout::new(&spec, &rows, first - 1)
            .visible()
            .contains(&shown),
        "and no further than needed"
    );
    // Far down and back up.
    let down = scroll_to_show(&spec, &rows, 0, rows.len() - 1);
    assert!(
        Layout::new(&spec, &rows, down)
            .visible()
            .contains(&(rows.len() - 1))
    );
    // Up to a row under a header: the header comes with it.
    assert_eq!(
        scroll_to_show(&spec, &rows, 12, 11),
        10,
        "row 10 is a header"
    );
    assert_eq!(scroll_to_show(&spec, &rows, 5, 3), 3);
}
