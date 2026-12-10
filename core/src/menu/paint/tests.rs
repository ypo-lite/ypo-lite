use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
use windows::Win32::UI::WindowsAndMessaging::{GetMenuItemInfoW, MENUITEMINFOW, MIIM_DATA};

use super::super::{Border, ColorPair, PopupMenu};
use super::*;

/// Same shape as `menu`'s own `test_design` — duplicated rather than
/// shared, so the two test modules stay independent of each other.
fn test_design() -> MenuDesign {
    MenuDesign {
        base: ColorPair {
            text: Color::rgb(255, 255, 255),
            back: Color::rgb(32, 32, 32),
        },
        selected: ColorPair {
            text: Color::rgb(255, 255, 255),
            back: Color::rgb(0, 120, 215),
        },
        disabled_text: Color::rgb(120, 120, 120),
        border: Border {
            size: 0,
            round: 0,
            color: Color::rgb(0, 120, 215),
        },
        fill: Fill::Solid,
        padding: 0,
        margin: 0,
        edge: None,
        separator: SeparatorSpan::AfterIcons,
        icon_backdrop: None,
    }
}

/// Same shape as `menu`'s own `item_data` — duplicated for the same
/// reason `test_design` is.
fn item_data(menu: windows::Win32::UI::WindowsAndMessaging::HMENU, position: u32) -> usize {
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_DATA;
    unsafe { GetMenuItemInfoW(menu, position, true, &mut info) }.expect("GetMenuItemInfoW");
    info.dwItemData
}

fn measured_width(menu: windows::Win32::UI::WindowsAndMessaging::HMENU, position: u32) -> u32 {
    let mut measure = MEASUREITEMSTRUCT {
        CtlType: ODT_MENU,
        CtlID: 0,
        itemID: 0,
        itemWidth: 0,
        itemHeight: 0,
        itemData: item_data(menu, position),
    };
    let handled = handle_measure_item(LPARAM(&raw mut measure as isize));
    assert!(
        handled,
        "a themed item's own WM_MEASUREITEM must be recognised"
    );
    measure.itemWidth
}

#[test]
fn a_titled_separator_measures_wider_than_an_untitled_one_on_a_themed_menu() {
    let untitled = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    untitled.add_separator().expect("add_separator");
    let untitled_width = measured_width(untitled.handle(), 0);

    let titled = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    titled
        .add_titled_separator("A rather long section title")
        .expect("add_titled_separator");
    let titled_width = measured_width(titled.handle(), 0);

    assert!(titled_width > untitled_width);
}

#[test]
fn a_submenu_item_reserves_extra_width_for_its_own_arrow() {
    let mut menu = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    menu.add_item(1, "Leaf").expect("add_item");
    let leaf_width = measured_width(menu.handle(), 0);

    let submenu = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    menu.add_submenu("Leaf", submenu).expect("add_submenu");
    let submenu_width = measured_width(menu.handle(), 1);

    // Same text either way — the only possible difference is the
    // reserved arrow column (see `ItemKind::Normal`'s doc comment for
    // why one is reserved at all: Windows' own arrow is drawn in a
    // fixed system colour and must be clipped out, not relied on).
    assert!(submenu_width > leaf_width);
}

#[test]
fn handle_measure_and_draw_item_ignore_messages_that_are_not_theirs() {
    // Zero itemData: a themed item always has a non-zero one (see
    // `menu`'s own owner-drawn test), so this is indistinguishable from
    // "not one of ours" and must be declined, not dereferenced.
    let mut measure = MEASUREITEMSTRUCT {
        CtlType: ODT_MENU,
        CtlID: 0,
        itemID: 0,
        itemWidth: 0,
        itemHeight: 0,
        itemData: 0,
    };
    assert!(!handle_measure_item(LPARAM(&raw mut measure as isize)));
    assert!(!handle_measure_item(LPARAM(0)));

    let draw = DRAWITEMSTRUCT {
        CtlType: ODT_MENU,
        CtlID: 0,
        itemID: 0,
        itemAction: unsafe { std::mem::zeroed() },
        itemState: unsafe { std::mem::zeroed() },
        hwndItem: HWND::default(),
        hDC: HDC::default(),
        rcItem: RECT::default(),
        itemData: 0,
    };
    assert!(!handle_draw_item(LPARAM(&raw const draw as isize)));
    assert!(!handle_draw_item(LPARAM(0)));
}

#[test]
fn a_themed_leaf_and_submenu_item_both_draw_without_a_live_popup() {
    let mut menu = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    menu.add_item(1, "Leaf").expect("add_item");
    let submenu = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    menu.add_submenu("Group", submenu).expect("add_submenu");
    menu.add_separator().expect("add_separator");

    let hdc = unsafe { GetDC(None) };
    for position in 0..menu.item_count() {
        let mut draw = DRAWITEMSTRUCT {
            CtlType: ODT_MENU,
            CtlID: 0,
            itemID: 0,
            itemAction: unsafe { std::mem::zeroed() },
            itemState: unsafe { std::mem::zeroed() },
            hwndItem: HWND(menu.handle().0 as *mut _),
            hDC: hdc,
            rcItem: RECT {
                left: 0,
                top: 0,
                right: 120,
                bottom: 22,
            },
            itemData: item_data(menu.handle(), position),
        };
        assert!(handle_draw_item(LPARAM(&raw mut draw as isize)));
    }
    unsafe { ReleaseDC(None, hdc) };
}

/// Same coverage as the leaf/submenu draw test above, with a shortcut
/// hint on both rows this time — `draw_normal_item`'s
/// own shortcut branch (`data.shortcut`) must not panic just because
/// the label and hint are drawn into related-but-different rects.
#[test]
fn a_themed_item_with_a_shortcut_draws_without_a_live_popup() {
    let mut menu = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    menu.add_item_with_shortcut(1, "Notepad", Some("Win+N"))
        .expect("add_item_with_shortcut");
    let submenu = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    menu.add_submenu_with_shortcut("y-pop", submenu, Some("Win+Y"))
        .expect("add_submenu_with_shortcut");

    let hdc = unsafe { GetDC(None) };
    for position in 0..menu.item_count() {
        let mut draw = DRAWITEMSTRUCT {
            CtlType: ODT_MENU,
            CtlID: 0,
            itemID: 0,
            itemAction: unsafe { std::mem::zeroed() },
            itemState: unsafe { std::mem::zeroed() },
            hwndItem: HWND(menu.handle().0 as *mut _),
            hDC: hdc,
            rcItem: RECT {
                left: 0,
                top: 0,
                right: 160,
                bottom: 22,
            },
            itemData: item_data(menu.handle(), position),
        };
        assert!(handle_draw_item(LPARAM(&raw mut draw as isize)));
    }
    unsafe { ReleaseDC(None, hdc) };
}

/// [`edge_rule_draws`]'s row-state logic, direct — no `HDC` needed. Pins
/// down the [`EdgeRule`] naming's whole point: `Idle` fires on an idle
/// row, `Hover` on a selected one, `Always` on both — the opposite of
/// what porting PortAL's own `_SEL`/`_UNSEL` bit names literally would
/// have given (see `EdgeRule`'s own doc comment for that history).
#[test]
fn edge_rule_draws_on_the_row_states_its_name_says() {
    assert!(edge_rule_draws(EdgeRule::Idle, true));
    assert!(!edge_rule_draws(EdgeRule::Idle, false));

    assert!(!edge_rule_draws(EdgeRule::Hover, true));
    assert!(edge_rule_draws(EdgeRule::Hover, false));

    assert!(edge_rule_draws(EdgeRule::Always, true));
    assert!(edge_rule_draws(EdgeRule::Always, false));
}

/// Same "draws without a live popup" coverage as the tests above, with
/// `edge`/`icon_backdrop` both set this time — `handle_draw_item`'s own
/// icon-backdrop branch and `draw_normal_item`'s edge-rule branch must
/// not panic on a real (if tiny) row.
#[test]
fn a_themed_item_with_an_edge_rule_and_icon_backdrop_draws_without_a_live_popup() {
    let design = MenuDesign {
        edge: Some(EdgeRule::Always),
        separator: SeparatorSpan::AfterIcons,
        icon_backdrop: Some(Gradient {
            direction: GradientDirection::Horizontal,
            start: Color::rgb(255, 217, 150),
            end: Color::rgb(0, 0, 0),
        }),
        ..test_design()
    };
    let mut menu = PopupMenu::themed(design).expect("CreatePopupMenu");
    menu.add_item(1, "Leaf").expect("add_item");
    let submenu = PopupMenu::themed(design).expect("CreatePopupMenu");
    menu.add_submenu("Group", submenu).expect("add_submenu");

    let hdc = unsafe { GetDC(None) };
    for position in 0..menu.item_count() {
        for selected in [false, true] {
            let mut draw = DRAWITEMSTRUCT {
                CtlType: ODT_MENU,
                CtlID: 0,
                itemID: 0,
                itemAction: unsafe { std::mem::zeroed() },
                itemState: if selected {
                    ODS_SELECTED
                } else {
                    unsafe { std::mem::zeroed() }
                },
                hwndItem: HWND(menu.handle().0 as *mut _),
                hDC: hdc,
                rcItem: RECT {
                    left: 0,
                    top: 0,
                    right: 120,
                    bottom: 22,
                },
                itemData: item_data(menu.handle(), position),
            };
            assert!(handle_draw_item(LPARAM(&raw mut draw as isize)));
        }
    }
    unsafe { ReleaseDC(None, hdc) };
}

#[test]
fn padding_grows_the_measured_size_of_a_normal_row_but_not_a_separator() {
    let padded_design = MenuDesign {
        padding: 4,
        ..test_design()
    };
    let plain = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    plain.add_item(1, "Item").expect("add_item");
    let plain_width = measured_width(plain.handle(), 0);

    let padded = PopupMenu::themed(padded_design).expect("CreatePopupMenu");
    padded.add_item(1, "Item").expect("add_item");
    assert_eq!(
        measured_width(padded.handle(), 0),
        plain_width + 4 * 2,
        "2 * padding added to the row's own layout rect — the gap between rows"
    );

    // A separator ignores padding entirely — see `handle_measure_item`'s
    // own doc comment for why.
    let plain_sep = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    plain_sep.add_separator().expect("add_separator");
    let padded_sep = PopupMenu::themed(padded_design).expect("CreatePopupMenu");
    padded_sep.add_separator().expect("add_separator");
    assert_eq!(
        measured_width(plain_sep.handle(), 0),
        measured_width(padded_sep.handle(), 0),
    );
}

#[test]
fn margin_also_grows_the_measured_size_of_a_normal_row() {
    // Same shape as the padding test above — `margin` (the gap *within*
    // a row, between its border and its content) is a wholly separate
    // knob from `padding` (the gap *between* rows) but grows the row's
    // own layout rect the same way, so `handle_draw_item`'s
    // `content_rect` always has room to actually shrink into.
    let margined_design = MenuDesign {
        margin: 5,
        ..test_design()
    };
    let plain = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    plain.add_item(1, "Item").expect("add_item");
    let plain_width = measured_width(plain.handle(), 0);

    let margined = PopupMenu::themed(margined_design).expect("CreatePopupMenu");
    margined.add_item(1, "Item").expect("add_item");
    assert_eq!(
        measured_width(margined.handle(), 0),
        plain_width + 5 * 2,
        "2 * margin added to the row's own layout rect"
    );
}

#[test]
fn a_rounded_gradient_bordered_selected_row_draws_without_a_live_popup() {
    let design = MenuDesign {
        padding: 3,
        margin: 2,
        border: Border {
            size: 1,
            round: 8,
            color: Color::rgb(60, 60, 60),
        },
        fill: Fill::Gradient(Gradient {
            direction: GradientDirection::Vertical,
            start: Color::rgb(43, 43, 43),
            end: Color::rgb(26, 26, 26),
        }),
        ..test_design()
    };
    let menu = PopupMenu::themed(design).expect("CreatePopupMenu");
    menu.add_item(1, "Leaf").expect("add_item");

    let hdc = unsafe { GetDC(None) };
    let mut draw = DRAWITEMSTRUCT {
        CtlType: ODT_MENU,
        CtlID: 0,
        itemID: 0,
        itemAction: unsafe { std::mem::zeroed() },
        // ODS_SELECTED — the only state that routes through
        // `paint_selected_row`'s round/gradient/border pipeline.
        itemState: ODS_SELECTED,
        hwndItem: HWND(menu.handle().0 as *mut _),
        hDC: hdc,
        rcItem: RECT {
            left: 0,
            top: 0,
            right: 120,
            bottom: 22,
        },
        itemData: item_data(menu.handle(), 0),
    };
    assert!(handle_draw_item(LPARAM(&raw mut draw as isize)));
    unsafe { ReleaseDC(None, hdc) };
}

#[test]
fn inset_rect_never_inverts_past_the_centre() {
    let rect = RECT {
        left: 0,
        top: 0,
        right: 10,
        bottom: 4,
    };
    let inset = inset_rect(rect, 100);
    assert!(inset.left <= inset.right);
    assert!(inset.top <= inset.bottom);
}
