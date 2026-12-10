use windows::Win32::Graphics::Gdi::CreateBitmap;
use windows::Win32::UI::WindowsAndMessaging::{MFT_MENUBREAK, MIIM_BITMAP, MIIM_DATA, MIIM_FTYPE};

use super::*;

#[test]
fn menu_select_is_decoded_by_item_kind() {
    let menu = LPARAM(0x1234);
    let wparam = |item: usize, flags: usize| WPARAM(flags << 16 | item);

    assert_eq!(
        decode_menu_select(wparam(0, 0xFFFF), LPARAM(0)),
        MenuSelect::Closed
    );
    assert_eq!(
        decode_menu_select(wparam(105, 0), menu),
        MenuSelect::Command {
            menu: HMENU(0x1234 as *mut _),
            id: 105
        }
    );
    assert_eq!(
        decode_menu_select(wparam(2, MF_POPUP.0 as usize), menu),
        MenuSelect::Submenu {
            menu: HMENU(0x1234 as *mut _),
            position: 2
        }
    );
    assert_eq!(
        decode_menu_select(wparam(0, MF_SEPARATOR.0 as usize), menu),
        MenuSelect::Other
    );
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

#[test]
fn a_mnemonic_is_the_character_after_a_single_ampersand() {
    assert_eq!(mnemonic(&wide("P&ageant")), Some('a'));
    assert_eq!(mnemonic(&wide("&Word")), Some('w'));
    assert_eq!(mnemonic(&wide("R&&D")), None);
    assert_eq!(mnemonic(&wide("R&&D &Labs")), Some('l'));
    assert_eq!(mnemonic(&wide("Plain")), None);
    assert_eq!(mnemonic(&wide("Trailing&")), None);
}

#[test]
fn mnemonic_markers_are_stripped_for_measuring() {
    assert_eq!(without_mnemonic_markers(&wide("P&ageant")), wide("Pageant"));
    assert_eq!(without_mnemonic_markers(&wide("R&&D")), wide("R&D"));
    assert_eq!(
        without_mnemonic_markers(&wide("Trailing&")),
        wide("Trailing")
    );
}

/// Today's exact look (see [`MenuDesign::padding`]/[`MenuDesign::
/// margin`]'s doc comments): zero-size/zero-round border, no padding,
/// no margin, solid fill — every existing test below exercises this
/// shape unless it says otherwise. Also used by `paint`'s own tests —
/// duplicated there rather than shared, so the two test modules stay
/// independent of each other.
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

/// `dwItemData` for the item at `position`, via `MIIM_DATA` — the same
/// lookup `set_menu_item_bitmap` itself does, used here to feed
/// [`handle_measure_item`] without a real `TrackPopupMenu` message loop
/// to source one from. Also used by `paint`'s own tests, for the same
/// reason `test_design` is duplicated there.
fn item_data(menu: HMENU, position: u32) -> usize {
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_DATA;
    unsafe { GetMenuItemInfoW(menu, position, true, &mut info) }.expect("GetMenuItemInfoW");
    info.dwItemData
}

fn measured_width(menu: HMENU, position: u32) -> u32 {
    let mut measure = windows::Win32::UI::Controls::MEASUREITEMSTRUCT {
        CtlType: windows::Win32::UI::Controls::ODT_MENU,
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
fn a_themed_menus_items_are_owner_drawn_a_native_menus_are_not() {
    let themed = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    themed.add_item(1, "Item").expect("add_item");
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_FTYPE | MIIM_DATA;
    unsafe { GetMenuItemInfoW(themed.handle(), 1, false, &mut info) }.expect("GetMenuItemInfoW");
    assert!(info.fType.contains(MFT_OWNERDRAW));
    assert_ne!(
        info.dwItemData, 0,
        "text/kind/colours live behind dwItemData"
    );

    let native = PopupMenu::new().expect("CreatePopupMenu");
    native.add_item(1, "Item").expect("add_item");
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_FTYPE | MIIM_DATA;
    unsafe { GetMenuItemInfoW(native.handle(), 1, false, &mut info) }.expect("GetMenuItemInfoW");
    assert!(!info.fType.contains(MFT_OWNERDRAW));
    assert_eq!(info.dwItemData, 0);
}

/// Regression test: `PopupMenu::themed` must paint the *whole* popup's
/// background, not leave that to individual rows — a themed `HMENU`
/// that skipped this shows the OS's raw default menu background through
/// every [`MenuDesign::margin`] gap instead of the theme, once rows
/// stopped flat-filling their entire `rcItem` (see [`set_menu_background`]'s
/// doc comment for how this was found: assumed already wired up by
/// analogy with PortAL's `OnInitMenuPopup`, without checking `y-pop`
/// itself actually did it — it didn't).
#[test]
fn a_themed_menu_paints_its_own_background_a_native_menu_does_not() {
    let themed = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    let mut info: MENUINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUINFO>() as u32;
    info.fMask = MIM_BACKGROUND;
    unsafe { GetMenuInfo(themed.handle(), &mut info) }.expect("GetMenuInfo");
    assert!(
        !info.hbrBack.is_invalid(),
        "a themed popup must set its own background brush"
    );

    let native = PopupMenu::new().expect("CreatePopupMenu");
    let mut info: MENUINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUINFO>() as u32;
    info.fMask = MIM_BACKGROUND;
    unsafe { GetMenuInfo(native.handle(), &mut info) }.expect("GetMenuInfo");
    assert!(
        info.hbrBack.is_invalid(),
        "a native popup keeps the OS default, untouched"
    );
}

/// A submenu created through the lazy-`browse` path ([`append_submenu`],
/// not `PopupMenu::themed`) needs the same background paint — the other
/// of the two places a themed `HMENU` is ever created.
#[test]
fn a_lazily_appended_themed_submenu_also_paints_its_own_background() {
    let root = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    let submenu =
        append_submenu(root.handle(), "Sub", Some(test_design())).expect("append_submenu");

    let mut info: MENUINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUINFO>() as u32;
    info.fMask = MIM_BACKGROUND;
    unsafe { GetMenuInfo(submenu, &mut info) }.expect("GetMenuInfo");
    assert!(!info.hbrBack.is_invalid());
}

/// A themed item's shortcut hint reserves extra width (`shortcut text
/// width + 15`, PortAL's own gap — see `paint`'s `SHORTCUT_GAP`) at
/// measure time, and a native item's `\t`-joined text is what
/// `add_item_with_shortcut`
/// composes for it — the two halves this feature's own bug report
/// turned out to need (see `y-pop`'s docs: "no shortcut-text rendering
/// in `y-core::menu` today, themed or not").
#[test]
fn a_shortcut_hint_widens_a_themed_item_and_tab_joins_a_native_ones_text() {
    let themed = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    themed.add_item(1, "Notepad").expect("add_item");
    let plain_width = measured_width(themed.handle(), 0);

    themed
        .add_item_with_shortcut(2, "Notepad", Some("Win+N"))
        .expect("add_item_with_shortcut");
    let with_shortcut_width = measured_width(themed.handle(), 1);
    assert!(
        with_shortcut_width > plain_width,
        "a shortcut hint must reserve extra row width, got {with_shortcut_width} <= {plain_width}"
    );

    let native = PopupMenu::new().expect("CreatePopupMenu");
    native
        .add_item_with_shortcut(1, "Notepad", Some("Win+N"))
        .expect("add_item_with_shortcut");
    let mut buf = [0u16; 64];
    let len = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetMenuStringW(
            native.handle(),
            1,
            Some(&mut buf),
            windows::Win32::UI::WindowsAndMessaging::MF_BYCOMMAND,
        )
    };
    let text = String::from_utf16_lossy(&buf[..len as usize]);
    assert_eq!(
        text, "Notepad\tWin+N",
        "Win32 right-aligns anything after a menu item's own \\t"
    );
}

#[test]
fn an_icon_on_a_themed_item_does_not_touch_hbmpitem_or_change_its_measured_width() {
    let menu = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    menu.add_item(1, "Item").expect("add_item");
    let before = measured_width(menu.handle(), 0);

    let bitmap = unsafe { CreateBitmap(16, 16, 1, 1, None) };
    menu.set_item_icon(1, bitmap).expect("set_item_icon");

    // `hbmpItem` must stay unset: an owner-drawn item paints its own
    // icon in `handle_draw_item` — see `set_menu_item_bitmap`'s doc
    // comment for why Windows is never asked to draw one itself here.
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_BITMAP;
    unsafe { GetMenuItemInfoW(menu.handle(), 1, false, &mut info) }.expect("GetMenuItemInfoW");
    assert!(info.hbmpItem.is_invalid());

    // The icon column is reserved for every `Normal` row alike, icon or
    // not (see `ICON_SIZE`'s doc comment) — adding one must not change
    // the measured width, which is exactly what keeps a mix of icon and
    // no-icon rows lining their text up in one column.
    let after = measured_width(menu.handle(), 0);
    assert_eq!(
        after, before,
        "the icon column is reserved regardless of whether this item has an icon"
    );

    let _ = unsafe { DeleteObject(bitmap.into()) };
}

/// Nested themed submenus, several owner-drawn items each — dropping
/// this must reclaim every `ItemData` (see `free_owner_draw_data`)
/// without crashing or double-freeing, whether an item was added
/// through `PopupMenu` (the `Group`) or straight onto a raw `HMENU`
/// (the browsed-folder shape `append_item`/`append_submenu` exist for).
#[test]
fn dropping_a_themed_menu_with_nested_submenus_does_not_crash() {
    let mut root = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    root.add_item(1, "Leaf").expect("add_item");
    root.add_titled_separator("Section")
        .expect("add_titled_separator");

    let inner = PopupMenu::themed(test_design()).expect("CreatePopupMenu");
    inner.add_item(2, "Nested leaf").expect("add_item");

    let raw_submenu =
        append_submenu(inner.handle(), "Raw", Some(test_design())).expect("append_submenu");
    append_item(raw_submenu, 3, "Raw leaf", Some(test_design())).expect("append_item");
    append_disabled_item(raw_submenu, "(empty)", Some(test_design()))
        .expect("append_disabled_item");

    root.add_submenu("Group", inner).expect("add_submenu");
    drop(root);
}

fn has_menu_break(menu: HMENU, position: u32) -> bool {
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_FTYPE;
    unsafe { GetMenuItemInfoW(menu, position, true, &mut info) }.expect("GetMenuItemInfoW");
    info.fType.contains(MFT_MENUBREAK)
}

/// [`PopupMenu::add_break`] arms the very next item, native and themed
/// alike, and nothing else — the item before it, and any item after the
/// one right after it, stay unmarked.
#[test]
fn add_break_marks_only_the_item_right_after_it() {
    for design in [None, Some(test_design())] {
        let menu = PopupMenu::new_maybe_themed(design).expect("CreatePopupMenu");
        menu.add_item(1, "Before").expect("add_item");
        menu.add_break();
        menu.add_item(2, "After").expect("add_item");
        menu.add_item(3, "Unmarked").expect("add_item");

        assert!(!has_menu_break(menu.handle(), 0));
        assert!(has_menu_break(menu.handle(), 1));
        assert!(!has_menu_break(menu.handle(), 2));
    }
}

/// A break armed with nothing appended after it is simply never
/// consumed — not carried onto whatever some *other*, later-built menu
/// happens to append next.
#[test]
fn a_trailing_add_break_is_harmless() {
    let menu = PopupMenu::new().expect("CreatePopupMenu");
    menu.add_item(1, "Only").expect("add_item");
    menu.add_break();
    assert!(!has_menu_break(menu.handle(), 0));
}
