//! **One layout code for every layout** (`docs/design/display-plan.md`, step
//! 2), from spike S18's `place.rs`: where each line is, and what that gives
//! (hit tests, what is on screen, scrolling, where the arrows go, what a
//! rubber band covers). No window: unit tested.
//!
//! A **line** is what the list shows in order: an item, or (grouped) a
//! group's heading. Each group is a **block**: its heading, then its items in
//! cells. Not grouped, there is one block with no heading, and a line is a
//! row of the listing.
//!
//! Details and the grid use it, through
//! [`Geometry`](super::geometry::Geometry): flowing down, no heading, one
//! cell per lane or as many as fit. What list and grouping need (across,
//! headings) is here already, tested, and used when they are built (steps 5
//! and 6).
//!
//! * **Down** (details, content, grid): blocks one under the other; a block's
//!   items fill rows of `per` cells, across then down. Details and content
//!   are this with one cell per row.
//! * **Across** (list): blocks side by side; a block's items fill columns of
//!   `per` cells, down then across, under a heading that spans them.
//!
//! A **lane** is a row of cells going down, a column going across. A
//! **slot** is a cell's place in its lane. Positions are in the content's own
//! coordinates, not the window's. Nothing is stored per item.

// What details and the grid do not ask yet is kept for the other layouts.
#![allow(dead_code)]

use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Flow {
    Down,
    Across,
}

#[derive(Clone, Copy, Debug)]
pub struct Spec {
    pub flow: Flow,
    /// Cells in a lane.
    pub per: usize,
    pub cell: (i32, i32),
    /// A heading's height; not used when nothing is grouped.
    pub heading: i32,
    /// Down: where the first cell starts.
    pub left: i32,
    /// Down: how wide a heading's line is.
    pub width: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arrow {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug)]
struct Block {
    /// The heading's line.
    head: Option<usize>,
    /// The first item's line; the items' lines follow one another.
    first: usize,
    items: usize,
    /// Along the flow.
    start: i32,
    size: i32,
}

impl Block {
    /// The block's first line.
    fn opens(&self) -> usize {
        self.head.unwrap_or(self.first)
    }
}

pub struct Plan {
    pub spec: Spec,
    blocks: Vec<Block>,
    length: i32,
}

fn add(a: i32, b: i64) -> i32 {
    (i64::from(a) + b).min(i64::from(i32::MAX)) as i32
}

/// What is laid out: the items of an ungrouped list, or the groups, each
/// with a heading and the number of its items **shown** (none when folded).
#[derive(Clone, Copy, Debug)]
pub enum Shape<'a> {
    Items(usize),
    Groups(&'a [usize]),
}

impl Plan {
    pub fn new(shape: Shape<'_>, mut spec: Spec) -> Self {
        spec.per = spec.per.max(1);
        spec.cell = (spec.cell.0.max(1), spec.cell.1.max(1));
        let shapes: Vec<(Option<usize>, usize, usize)> = match shape {
            Shape::Items(0) => Vec::new(),
            Shape::Items(count) => vec![(None, 0, count)],
            Shape::Groups(groups) => {
                let mut line = 0;
                groups
                    .iter()
                    .map(|&items| {
                        let head = line;
                        line += 1 + items;
                        (Some(head), head + 1, items)
                    })
                    .collect()
            }
        };
        if !matches!(shape, Shape::Groups(_)) {
            spec.heading = 0;
        }
        let mut length = 0;
        let blocks = shapes
            .into_iter()
            .map(|(head, first, items)| {
                let lanes = items.div_ceil(spec.per) as i64;
                let size = match spec.flow {
                    Flow::Down => add(spec.heading, lanes * i64::from(spec.cell.1)),
                    // A group is never narrower than a column.
                    Flow::Across => add(0, lanes.max(1) * i64::from(spec.cell.0)),
                };
                let block = Block {
                    head,
                    first,
                    items,
                    start: length,
                    size,
                };
                length = add(length, i64::from(size));
                block
            })
            .collect();
        Self {
            spec,
            blocks,
            length,
        }
    }

    /// How long the content is, along the flow.
    pub fn length(&self) -> i32 {
        self.length
    }

    fn lines(&self) -> usize {
        self.blocks.last().map_or(0, |b| b.first + b.items)
    }

    fn block_of(&self, line: usize) -> Option<usize> {
        if line >= self.lines() {
            return None;
        }
        self.blocks
            .partition_point(|b| b.opens() <= line)
            .checked_sub(1)
    }

    /// The block at a place along the flow, kept inside the content.
    fn block_at(&self, along: i32) -> Option<usize> {
        let along = along.clamp(0, (self.length - 1).max(0));
        self.blocks
            .partition_point(|b| b.start <= along)
            .checked_sub(1)
    }

    /// An item's slot in its lane; `None` for a heading.
    pub fn slot_of(&self, line: usize) -> Option<usize> {
        let block = self.blocks[self.block_of(line)?];
        (block.head != Some(line)).then(|| (line - block.first) % self.spec.per)
    }

    pub fn area(&self, line: usize) -> Option<Area> {
        let block = self.blocks[self.block_of(line)?];
        let (cell, per) = (self.spec.cell, self.spec.per);
        if block.head == Some(line) {
            return Some(match self.spec.flow {
                Flow::Down => Area {
                    x: 0,
                    y: block.start,
                    width: self.spec.width,
                    height: self.spec.heading,
                },
                Flow::Across => Area {
                    x: block.start,
                    y: 0,
                    width: block.size,
                    height: self.spec.heading,
                },
            });
        }
        let at = line - block.first;
        let (lane, slot) = ((at / per) as i64, (at % per) as i64);
        Some(match self.spec.flow {
            Flow::Down => Area {
                x: add(self.spec.left, slot * i64::from(cell.0)),
                y: add(block.start + self.spec.heading, lane * i64::from(cell.1)),
                width: cell.0,
                height: cell.1,
            },
            Flow::Across => Area {
                x: add(block.start, lane * i64::from(cell.0)),
                y: add(self.spec.heading, slot * i64::from(cell.1)),
                width: cell.0,
                height: cell.1,
            },
        })
    }

    /// The line whose cell holds this point.
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let (along, across) = match self.spec.flow {
            Flow::Down => (y, x - self.spec.left),
            Flow::Across => (x, y - self.spec.heading),
        };
        if along < 0 || along >= self.length {
            return None;
        }
        let block = self.blocks[self.block_at(along)?];
        let inside = along - block.start;
        let (lane, slot) = match self.spec.flow {
            Flow::Down => {
                if inside < self.spec.heading {
                    return block.head;
                }
                if across < 0 {
                    return None;
                }
                (
                    (inside - self.spec.heading) / self.spec.cell.1,
                    across / self.spec.cell.0,
                )
            }
            Flow::Across => {
                if y < 0 {
                    return None;
                }
                if y < self.spec.heading {
                    return block.head;
                }
                (inside / self.spec.cell.0, across / self.spec.cell.1)
            }
        };
        let (lane, slot) = (lane as usize, slot as usize);
        let at = lane * self.spec.per + slot;
        (slot < self.spec.per && at < block.items).then(|| block.first + at)
    }

    /// The line nearest a point: what a page lands on.
    fn nearest(&self, x: i32, y: i32) -> Option<usize> {
        let along = match self.spec.flow {
            Flow::Down => y,
            Flow::Across => x,
        };
        let block = self.blocks[self.block_at(along)?];
        let inside = (along - block.start).max(0);
        let per = self.spec.per;
        let lanes = block.items.div_ceil(per);
        let (lane, slot) = match self.spec.flow {
            Flow::Down => {
                if inside < self.spec.heading || lanes == 0 {
                    return Some(block.opens());
                }
                let lane = (inside - self.spec.heading) / self.spec.cell.1;
                let slot = (x - self.spec.left).max(0) / self.spec.cell.0;
                (lane as usize, slot as usize)
            }
            Flow::Across => {
                if y < self.spec.heading || lanes == 0 {
                    return Some(block.opens());
                }
                let lane = inside / self.spec.cell.0;
                let slot = (y - self.spec.heading) / self.spec.cell.1;
                (lane as usize, slot as usize)
            }
        };
        let at = lane.min(lanes - 1) * per + slot.min(per - 1);
        Some(block.first + at.min(block.items - 1))
    }

    /// The lines that show from `scroll` over `view` pixels along the flow,
    /// and, going across, a heading that spans into view from a column
    /// before them.
    pub fn visible(&self, scroll: i32, view: i32) -> (Range<usize>, Option<usize>) {
        if self.length == 0 || scroll >= self.length {
            return (0..0, None);
        }
        // The first or last line of the lane at a place along the flow.
        let line_at = |along: i32, last: bool| {
            let block = self.blocks[self.block_at(along).unwrap_or(0)];
            let inside = (along.clamp(0, self.length - 1) - block.start).max(0);
            let lane = match self.spec.flow {
                Flow::Down if inside < self.spec.heading => return (block.opens(), None),
                Flow::Down => ((inside - self.spec.heading) / self.spec.cell.1) as usize,
                Flow::Across => (inside / self.spec.cell.0) as usize,
            };
            if block.items == 0 {
                return (block.opens(), None);
            }
            let across = self.spec.flow == Flow::Across;
            if last {
                let end = ((lane + 1) * self.spec.per).min(block.items);
                (block.first + end - 1, None)
            } else if across && lane == 0 {
                (block.opens(), None)
            } else {
                let spanning = if across { block.head } else { None };
                (
                    block.first + (lane * self.spec.per).min(block.items - 1),
                    spanning,
                )
            }
        };
        let (first, spanning) = line_at(scroll, false);
        let (last, _) = line_at(scroll + view.max(1) - 1, true);
        (first..last + 1, spanning)
    }

    pub fn clamp(&self, scroll: i32, view: i32) -> i32 {
        scroll.min(self.length - view).max(0)
    }

    /// The scroll position that shows `line`, moving as little as it can.
    pub fn showing(&self, line: usize, scroll: i32, view: i32) -> i32 {
        let Some(area) = self.area(line) else {
            return self.clamp(scroll, view);
        };
        let (from, size) = match self.spec.flow {
            Flow::Down => (area.y, area.height),
            // A heading may span more than the view: its first column.
            Flow::Across => (area.x, area.width.min(self.spec.cell.0)),
        };
        let wanted = if from < scroll {
            from
        } else if from + size > scroll + view {
            from + size - view
        } else {
            scroll
        };
        self.clamp(wanted, view)
    }

    /// Calls `found` for each **item** whose cell meets the area.
    pub fn covered(&self, area: Area, mut found: impl FnMut(usize, Area)) {
        let right = area.x + area.width;
        let bottom = area.y + area.height;
        let (from, to) = match self.spec.flow {
            Flow::Down => (area.y, bottom),
            Flow::Across => (area.x, right),
        };
        if to <= 0 || from >= self.length {
            return;
        }
        let (Some(first), Some(last)) = (self.block_at(from), self.block_at(to - 1)) else {
            return;
        };
        for block in &self.blocks[first..=last] {
            let (shown, _) = self.visible_in(block, from, to);
            for at in shown {
                let line = block.first + at;
                if let Some(cell) = self.area(line)
                    && cell.x < right
                    && cell.x + cell.width > area.x
                    && cell.y < bottom
                    && cell.y + cell.height > area.y
                {
                    found(line, cell);
                }
            }
        }
    }

    /// The items of a block whose lanes meet `from..to` along the flow.
    fn visible_in(&self, block: &Block, from: i32, to: i32) -> (Range<usize>, usize) {
        let (offset, step) = match self.spec.flow {
            Flow::Down => (block.start + self.spec.heading, self.spec.cell.1),
            Flow::Across => (block.start, self.spec.cell.0),
        };
        let first = ((from - offset).max(0) / step) as usize;
        let end = ((to - offset).max(0) as usize).div_ceil(step as usize);
        let per = self.spec.per;
        let items = (first * per).min(block.items)..(end * per).min(block.items);
        (items, per)
    }

    /// Where an arrow goes from `line`; `None`: nowhere. `slot` is the column
    /// the keyboard last was in, for coming up into a grid from a heading.
    ///
    /// **Down** (the user agreed): up and down move between rows, headings
    /// on the way; from a heading, down goes to the group's first item; a
    /// shorter row gives its last item; left and right on an item go through
    /// the group's items. **Across**: up and down go through the lines in
    /// order; left and right go a column over, and on a heading to the
    /// heading before or after.
    pub fn step(&self, line: usize, arrow: Arrow, slot: usize) -> Option<usize> {
        let at = self.block_of(line)?;
        let block = self.blocks[at];
        let per = self.spec.per;
        let head = block.head == Some(line);
        let before = at.checked_sub(1).map(|at| self.blocks[at]);
        let after = self.blocks.get(at + 1).copied();
        // The item at `slot` of a block's last lane, or its last item.
        let in_last_lane = |b: Block, slot: usize| {
            let last = (b.items - 1) / per * per;
            b.first + (last + slot.min(per - 1)).min(b.items - 1)
        };
        match self.spec.flow {
            Flow::Down => match arrow {
                Arrow::Down if head && block.items > 0 => Some(block.first),
                Arrow::Down if head => after.map(|b| b.opens()),
                Arrow::Up if head => before.map(|b| {
                    if b.items > 0 {
                        in_last_lane(b, slot)
                    } else {
                        b.opens()
                    }
                }),
                _ if head => None,
                _ => {
                    let item = line - block.first;
                    match arrow {
                        Arrow::Up if item >= per => Some(line - per),
                        Arrow::Up => block.head,
                        Arrow::Down if item / per < (block.items - 1) / per => {
                            Some(block.first + (item + per).min(block.items - 1))
                        }
                        Arrow::Down => after.map(|b| b.opens()),
                        Arrow::Left => (item > 0).then(|| line - 1),
                        Arrow::Right => (item + 1 < block.items).then(|| line + 1),
                    }
                }
            },
            Flow::Across => match arrow {
                Arrow::Up => line.checked_sub(1),
                Arrow::Down => (line + 1 < self.lines()).then_some(line + 1),
                Arrow::Left if head => before.map(|b| b.opens()),
                Arrow::Right if head => after.map(|b| b.opens()),
                Arrow::Left => {
                    let item = line - block.first;
                    if item >= per {
                        Some(line - per)
                    } else {
                        before
                            .filter(|b| b.items > 0)
                            .map(|b| in_last_lane(b, item % per))
                    }
                }
                Arrow::Right => {
                    let item = line - block.first;
                    if item / per < (block.items - 1) / per {
                        Some(block.first + (item + per).min(block.items - 1))
                    } else {
                        after
                            .filter(|b| b.items > 0)
                            .map(|b| b.first + (item % per).min(b.items - 1))
                    }
                }
            },
        }
    }

    /// About a view further along the flow, one line at least.
    pub fn page(&self, line: usize, view: i32, forward: bool, slot: usize) -> usize {
        let Some(area) = self.area(line) else {
            return line;
        };
        let end = self.lines().saturating_sub(1);
        let x = match (self.slot_of(line), self.spec.flow) {
            (None, Flow::Down) => self.spec.left + slot as i32 * self.spec.cell.0,
            _ => area.x,
        };
        let (mut x, mut y) = (x, area.y);
        let lane = match self.spec.flow {
            Flow::Down => self.spec.cell.1,
            Flow::Across => self.spec.cell.0,
        };
        let by = (view - lane).max(lane) * if forward { 1 } else { -1 };
        let past = match self.spec.flow {
            Flow::Down => {
                y += by;
                y < 0 || y >= self.length
            }
            Flow::Across => {
                x += by;
                x < 0 || x >= self.length
            }
        };
        let limit = if forward { end } else { 0 };
        if past {
            return limit;
        }
        match self.nearest(x, y) {
            Some(found) if found != line => found,
            _ => limit,
        }
    }
}

#[cfg(test)]
mod tests {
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
}
