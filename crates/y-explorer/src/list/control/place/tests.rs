use super::*;

/// What S18's tests laid out: groups of these sizes, under headings.
fn lines_of(sizes: &[usize]) -> Vec<usize> {
    sizes.to_vec()
}

/// One cell per row, headings 30 high, items 20.
fn rows(lines: &[usize]) -> Plan {
    Plan::new(
        Shape::Groups(lines),
        Spec {
            flow: Flow::Down,
            per: 1,
            cell: (500, 20),
            heading: 30,
            left: 0,
            width: 500,
        },
    )
}

/// 4 cells of 100 by 50, starting at 10, headings 30.
fn grid(lines: &[usize]) -> Plan {
    Plan::new(
        Shape::Groups(lines),
        Spec {
            flow: Flow::Down,
            per: 4,
            cell: (100, 50),
            heading: 30,
            left: 10,
            width: 420,
        },
    )
}

/// Columns of 3 cells of 100 by 20, under headings 30 high.
fn across(lines: &[usize]) -> Plan {
    Plan::new(
        Shape::Groups(lines),
        Spec {
            flow: Flow::Across,
            per: 3,
            cell: (100, 20),
            heading: 30,
            left: 0,
            width: 0,
        },
    )
}

fn tops(plan: &Plan, count: usize) -> Vec<(i32, i32)> {
    (0..count)
        .map(|l| plan.area(l).map(|a| (a.x, a.y)).unwrap())
        .collect()
}

#[test]
fn rows_have_their_headings_above_them() {
    let lines = lines_of(&[2, 1]);
    let plan = rows(&lines);
    let found: Vec<i32> = tops(&plan, 5).iter().map(|t| t.1).collect();
    assert_eq!(found, [0, 30, 50, 70, 100]);
    assert_eq!(plan.length(), 120);
    for (y, line) in [(0, 0), (29, 0), (30, 1), (69, 2), (70, 3), (119, 4)] {
        assert_eq!(plan.hit(5, y), Some(line), "at {y}");
    }
    assert_eq!(plan.hit(5, 120), None);
    assert_eq!(plan.hit(5, -1), None);
}

// Lines: H0, 6 items (1..=6), H1, 2 items (8, 9), H2, 5 items (11..=15).
#[test]
fn a_grid_starts_each_group_on_a_new_row() {
    let lines = lines_of(&[6, 2, 5]);
    let plan = grid(&lines);
    assert_eq!(
        tops(&plan, 8),
        [
            (0, 0),
            (10, 30),
            (110, 30),
            (210, 30),
            (310, 30),
            (10, 80),
            (110, 80),
            (0, 130)
        ]
    );
    assert_eq!(plan.hit(215, 35), Some(3));
    assert_eq!(plan.hit(215, 85), None, "past the end of a short row");
    assert_eq!(plan.hit(5, 35), None, "left of the first cell");
    assert_eq!(plan.hit(415, 35), None, "right of the last cell");
    assert_eq!(plan.hit(5, 140), Some(7), "a heading takes its whole line");
}

#[test]
fn grid_arrows_as_agreed() {
    use Arrow::{Down, Left, Right, Up};
    let lines = lines_of(&[6, 2, 5]);
    let plan = grid(&lines);
    let go = |from, arrow| plan.step(from, arrow, 3);
    assert_eq!(go(0, Down), Some(1), "from a heading, the first item");
    assert_eq!(go(2, Down), Some(6));
    assert_eq!(go(4, Down), Some(6), "a shorter row: its last item");
    assert_eq!(go(6, Down), Some(7), "from the last row, the next heading");
    assert_eq!(go(2, Up), Some(0));
    assert_eq!(go(6, Up), Some(2));
    assert_eq!(go(4, Right), Some(5), "on to the next row of the group");
    assert_eq!(go(5, Left), Some(4));
    assert_eq!(go(6, Right), None, "but not into the next group");
    assert_eq!(go(1, Left), None);
    // Up from a heading: the row above, at the column last used.
    assert_eq!(plan.step(7, Up, 3), Some(6));
    assert_eq!(plan.step(10, Up, 1), Some(9));
    assert_eq!(plan.step(10, Up, 0), Some(8));
    assert_eq!(go(15, Down), None);
    assert_eq!(go(0, Up), None);
}

// H0, items 1..=5 in two columns, H1, item 7, H2, items 9..=12.
#[test]
fn a_list_puts_groups_side_by_side() {
    let lines = lines_of(&[5, 1, 4]);
    let plan = across(&lines);
    assert_eq!(
        tops(&plan, 9),
        [
            (0, 0),
            (0, 30),
            (0, 50),
            (0, 70),
            (100, 30),
            (100, 50),
            (200, 0),
            (200, 30),
            (300, 0)
        ]
    );
    assert_eq!(
        plan.area(0).unwrap().width,
        200,
        "a heading spans its columns"
    );
    assert_eq!(plan.length(), 500);
    assert_eq!(plan.hit(150, 10), Some(0));
    assert_eq!(plan.hit(150, 55), Some(5));
    assert_eq!(plan.hit(150, 75), None, "under a short column");
    assert_eq!(plan.hit(250, 35), Some(7));
    assert_eq!(plan.hit(250, 95), None);
}

#[test]
fn list_arrows_as_agreed() {
    use Arrow::{Down, Left, Right, Up};
    let lines = lines_of(&[5, 1, 4]);
    let plan = across(&lines);
    let go = |from, arrow| plan.step(from, arrow, 0);
    assert_eq!(go(0, Down), Some(1));
    assert_eq!(go(3, Down), Some(4), "on to the next column");
    assert_eq!(go(5, Down), Some(6), "then the next heading");
    assert_eq!(go(0, Right), Some(6), "heading to heading");
    assert_eq!(go(8, Left), Some(6));
    assert_eq!(go(0, Left), None);
    assert_eq!(go(1, Right), Some(4));
    assert_eq!(go(3, Right), Some(5), "a shorter column: its last item");
    assert_eq!(go(5, Right), Some(7), "into the next group's first column");
    assert_eq!(go(7, Left), Some(4), "and back into the last one");
    assert_eq!(go(1, Up), Some(0));
}

#[test]
fn what_shows_going_down_and_across() {
    let lines = lines_of(&[50]);
    let plan = rows(&lines);
    assert_eq!(plan.visible(0, 100), (0..5, None));
    assert_eq!(plan.visible(40, 100), (1..7, None));
    let lines = lines_of(&[30, 3]);
    let plan = across(&lines);
    assert_eq!(plan.visible(0, 250), (0..10, None));
    // From the third column: the heading spans into view.
    assert_eq!(plan.visible(200, 150), (7..13, Some(0)));
}

#[test]
fn what_shows_is_all_and_only_what_meets_the_view() {
    let lines = lines_of(&[7, 1, 12, 3]);
    let count = lines.iter().map(|n| n + 1).sum::<usize>();
    for plan in [rows(&lines), grid(&lines), across(&lines)] {
        let down = plan.spec.flow == Flow::Down;
        for scroll in (0..plan.length()).step_by(7) {
            let (shown, spanning) = plan.visible(scroll, 130);
            for line in 0..count {
                let area = plan.area(line).unwrap();
                let (from, size) = if down {
                    (area.y, area.height)
                } else {
                    (area.x, area.width)
                };
                let meets = from < scroll + 130 && from + size > scroll;
                let listed = shown.contains(&line) || spanning == Some(line);
                assert!(!meets || listed, "line {line} missing at {scroll}");
            }
        }
    }
}

#[test]
fn scrolling_to_a_line_and_pages() {
    let lines = lines_of(&[50]);
    let plan = rows(&lines);
    assert_eq!(plan.showing(0, 500, 100), 0);
    // Line 10 is 210..230.
    assert_eq!(plan.showing(10, 0, 100), 130);
    assert_eq!(plan.showing(10, 150, 100), 150);
    assert_eq!(plan.clamp(5000, 100), 930);
    assert_eq!(plan.page(10, 100, true, 0), 14);
    assert_eq!(plan.page(10, 100, false, 0), 6);
    assert_eq!(plan.page(49, 100, true, 0), 50);
    assert_eq!(plan.page(1, 100, false, 0), 0);
    let plan = across(&lines);
    assert_eq!(plan.page(1, 300, true, 0), 7, "two columns on");
}

#[test]
fn a_band_covers_the_items_whose_cells_it_meets() {
    let lines = lines_of(&[6, 2, 5]);
    let plan = grid(&lines);
    let covered = |area| {
        let mut found = Vec::new();
        plan.covered(area, |line, _| found.push(line));
        found
    };
    let area = |x, y, width, height| Area {
        x,
        y,
        width,
        height,
    };
    assert_eq!(covered(area(150, 40, 100, 60)), [2, 3, 6]);
    // Across a heading: the items on both sides, never the heading.
    assert_eq!(covered(area(0, 90, 120, 80)), [5, 6, 8, 9]);
    assert_eq!(covered(area(0, 2000, 10, 10)), [] as [usize; 0]);
}

#[test]
fn folded_groups_and_empty_lists() {
    // The first group folded: its items are not lines.
    let lines = lines_of(&[0, 4]);
    let plan = grid(&lines);
    assert_eq!(plan.area(1).unwrap().y, 30);
    assert_eq!(plan.step(0, Arrow::Down, 0), Some(1), "to the next heading");
    let empty = lines_of(&[]);
    let none = |flow| {
        Plan::new(
            Shape::Items(0),
            Spec {
                flow,
                per: 3,
                cell: (100, 20),
                heading: 30,
                left: 0,
                width: 0,
            },
        )
    };
    for plan in [
        rows(&empty),
        across(&empty),
        none(Flow::Down),
        none(Flow::Across),
    ] {
        assert_eq!(plan.visible(0, 100), (0..0, None));
        assert_eq!(plan.hit(0, 0), None);
        assert_eq!(plan.step(0, Arrow::Down, 0), None);
        assert_eq!(plan.page(0, 100, true, 0), 0);
    }
}

#[test]
fn without_groups_a_line_is_a_row_and_there_is_no_heading() {
    let plan = Plan::new(
        Shape::Items(10),
        Spec {
            flow: Flow::Down,
            per: 1,
            cell: (400, 20),
            heading: 30,
            left: 0,
            width: 400,
        },
    );
    assert_eq!(plan.length(), 200, "no heading's height");
    assert_eq!(plan.area(3).map(|a| a.y), Some(60));
    assert_eq!(plan.hit(10, 60), Some(3));
    assert_eq!(plan.hit(400, 60), None, "right of the cell");
    assert_eq!(plan.slot_of(0), Some(0), "an item, not a heading");
    assert_eq!(plan.step(0, Arrow::Up, 0), None);
    assert_eq!(plan.step(0, Arrow::Down, 0), Some(1));
}
