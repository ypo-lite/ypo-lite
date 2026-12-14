use windows::Win32::Graphics::Gdi::HMONITOR;

use super::*;
use crate::popmenu::{Entry, Submenu};

fn entry(id: u32) -> Item {
    Item::Entry(Entry {
        id,
        label: format!("{id}"),
        hint: String::new(),
        glyph: None,
        enabled: true,
        chevron: false,
    })
}

fn submenu(items: Vec<Item>) -> Item {
    Item::Submenu(Submenu {
        label: "More".into(),
        glyph: None,
        items,
    })
}

/// Rows 1, "More" (10, "More" (20)), 2.
fn stack(at: POINT) -> Stack {
    let items = [
        entry(1),
        submenu(vec![entry(10), submenu(vec![entry(20)])]),
        entry(2),
    ];
    let area = RECT {
        left: 0,
        top: 0,
        right: 1000,
        bottom: 800,
    };
    let monitor = Monitor {
        handle: HMONITOR::default(),
        bounds: area,
        work_area: area,
        dpi: 96,
    };
    Stack::new(&items, at, monitor)
}

/// The middle of row `cell` of level `depth`.
fn over(stack: &Stack, depth: usize, cell: usize) -> POINT {
    let level = &stack.levels[depth];
    let rect = level.cells[cell].rect;
    POINT {
        x: level.origin.x + (rect.left + rect.right) / 2,
        y: level.origin.y + (rect.top + rect.bottom) / 2,
    }
}

fn chose(close: Option<Close>) -> Option<u32> {
    match close {
        Some(Close::Chose(id)) => Some(id),
        _ => None,
    }
}

#[test]
fn a_sub_menu_opens_beside_its_row_after_the_delay() {
    let mut menu = stack(POINT { x: 100, y: 100 });
    let start = Instant::now();
    menu.pointer_moved(over(&menu, 0, 1), start);
    menu.tick(start + SUBMENU_DELAY / 2);
    assert_eq!(menu.levels.len(), 1);
    menu.tick(start + SUBMENU_DELAY);
    assert_eq!(menu.levels.len(), 2);
    let (parent, child) = (&menu.levels[0], &menu.levels[1]);
    assert_eq!(child.origin.x, parent.origin.x + parent.size.0 - 4);
    assert_eq!(
        child.origin.y + 4,
        parent.origin.y + parent.cells[1].rect.top
    );
}

#[test]
fn it_opens_on_the_left_at_the_edge_of_the_screen() {
    let mut menu = stack(POINT { x: 900, y: 100 });
    menu.click(over(&menu, 0, 1));
    let (parent, child) = (&menu.levels[0], &menu.levels[1]);
    assert_eq!(child.origin.x, parent.origin.x - child.size.0 + 4);
}

#[test]
fn crossing_other_rows_on_the_way_in_keeps_the_sub_menu() {
    let mut menu = stack(POINT { x: 100, y: 100 });
    let start = Instant::now();
    menu.click(over(&menu, 0, 1));
    menu.pointer_moved(over(&menu, 0, 2), start);
    // Into the sub-menu before the other row had it closed.
    menu.pointer_moved(over(&menu, 1, 0), start + SUBMENU_DELAY / 2);
    menu.tick(start + SUBMENU_DELAY * 2);
    assert_eq!(menu.levels.len(), 2);
    assert_eq!(menu.levels[0].hot, Some(1), "its row is lit again");
    assert_eq!(chose(menu.click(over(&menu, 1, 0))), Some(10));
}

#[test]
fn staying_on_another_row_closes_the_sub_menu() {
    let mut menu = stack(POINT { x: 100, y: 100 });
    let start = Instant::now();
    menu.click(over(&menu, 0, 1));
    menu.pointer_moved(over(&menu, 0, 2), start);
    menu.tick(start + SUBMENU_DELAY);
    assert_eq!(menu.levels.len(), 1);
    assert_eq!(menu.hovered_id(), Some(2));
}

#[test]
fn the_keys_go_in_and_out_of_the_levels() {
    let mut menu = stack(POINT { x: 100, y: 100 });
    for key in [VK_DOWN, VK_DOWN, VK_RIGHT] {
        assert!(menu.key(key.0).is_none());
    }
    assert_eq!(menu.levels.len(), 2);
    assert_eq!(menu.hovered_id(), Some(10));
    menu.key(VK_DOWN.0);
    menu.key(VK_RETURN.0);
    assert_eq!(menu.levels.len(), 3);
    assert_eq!(menu.hovered_id(), Some(20));
    menu.key(VK_LEFT.0);
    assert_eq!((menu.levels.len(), menu.levels[1].hot), (2, Some(1)));
    menu.key(VK_ESCAPE.0);
    assert_eq!((menu.levels.len(), menu.levels[0].hot), (1, Some(1)));
    assert!(matches!(menu.key(VK_ESCAPE.0), Some(Close::Dismissed(_))));
}

#[test]
fn enter_chooses_in_a_sub_menu() {
    let mut menu = stack(POINT { x: 100, y: 100 });
    for key in [VK_DOWN, VK_DOWN, VK_RETURN] {
        menu.key(key.0);
    }
    assert_eq!(chose(menu.key(VK_RETURN.0)), Some(10));
}
