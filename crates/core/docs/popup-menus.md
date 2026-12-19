# Popup menus

`y-core` has two popup menus. Both stay.

| Use | When |
| --- | --- |
| `popmenu` | a right-click inside a window of ours: a row of icon buttons, the window's light or dark theme |
| `menu` | a tray icon's menu, or one that needs keyboard letters, image icons, a skin (`MenuDesign`) or screen readers (plain menus only: a skinned one is drawn by us) |

`popmenu` has no screen reader support yet, does not scroll and has a fixed
width. The plan is in
[`docs/design/popup-menus.md`](../../../docs/design/popup-menus.md).

## `popmenu`

A menu is a list of `Item`s. `track` shows it and returns when it is closed.

```rust
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use y_core::popmenu::{self, Button, Close, Controller, Entry, Item, Submenu};
use y_core::window;

const ID_COPY: u32 = 1;
const ID_OPEN: u32 = 2;
const ID_UPPER: u32 = 3;

/// Nothing to watch while the menu is open.
struct Plain;
impl Controller for Plain {}

fn entry(id: u32, label: &str, hint: &str) -> Item {
    Item::Entry(Entry {
        id,
        label: label.into(),
        hint: hint.into(),
        glyph: None,
        enabled: true,
        chevron: false,
    })
}

fn items() -> Vec<Item> {
    vec![
        Item::Icons(vec![Button {
            id: ID_COPY,
            glyph: '\u{E8C8}',
            tip: "Copy",
            enabled: true,
        }]),
        Item::Separator,
        entry(ID_OPEN, "Open", "Enter"),
        Item::Submenu(Submenu {
            label: "Convert".into(),
            glyph: None,
            items: vec![entry(ID_UPPER, "Upper case", "")],
        }),
    ]
}

/// Shows the menu once the current message is handled; the choice comes back
/// to `hwnd` as `done`, with the id in `wparam` (0: nothing chosen).
fn show_menu(hwnd: HWND, at: POINT, done: u32) {
    let window = hwnd.0 as isize;
    window::defer(move || {
        let hwnd = HWND(window as _);
        let dark = y_core::theme::is_dark();
        let id = match popmenu::track(hwnd, &items(), at, dark, &mut Plain) {
            Ok(outcome) => match outcome.close {
                Close::Chose(id) => id,
                Close::Dismissed(_) => 0,
            },
            Err(_) => 0,
        };
        window::post(hwnd, done, WPARAM(id as usize), LPARAM(0));
    });
}
```

### What to know

- **Call it through `window::defer`.** `track` runs its own message loop, which
  must not start while the window's handler is running.
- **`at` is in screen coordinates**, the menu's top-left corner; the menu is
  kept inside the monitor. To open above a point, subtract the height that
  `popmenu::size(&items, window::dpi(hwnd))` gives.
- **The owner must be in front.** The menu closes as soon as another window is.
  After a click in the window it already is; from a tray icon or a hotkey,
  call `window::set_foreground(owner)` first.
- **A right click outside** closes the menu and is then done again on the
  window under it.
- **A `Submenu`'s rows are given up front.** An `Entry` with `chevron: true`
  only draws the arrow: it is chosen like any row, and opening something else
  is the caller's job.
- **`glyph`** is a character of the "Segoe MDL2 Assets" font. `Button::tip` is
  not shown yet.
- **`Controller`** can watch the menu: it is told when it opens and which row
  is lit, gets a tick every 20 ms, and sees each message first. y-plore uses
  it to prepare the Windows shell menu in the background
  (`apps/y-plore/src/shell/menuhost.rs`).

Examples in the repository: `crates/y-editor/src/app/contextmenu.rs` (the
items) and `menu.rs` beside it (showing them).

## `menu`

A `PopupMenu` is a Windows menu, destroyed when dropped. Items are added with
the `add_*` methods; a submenu is another `PopupMenu` given to `add_submenu`.

```rust
use y_core::menu::PopupMenu;

let menu = PopupMenu::new()?;
menu.add_item(ID_OPEN, "&Open")?;
menu.add_check_item(ID_STARTUP, "Run at start-up", runs_at_startup)?;
menu.add_separator()?;
let chosen: Option<u32> = menu.track(owner, position);
```

- `track` opens the menu **above** the point, as a tray menu; `track_below`
  under it, for a right-click. Both bring the owner to the front.
- Like `popmenu::track`, they run their own message loop: call them through
  `window::defer` from a window's handler.
- `set_item_icon` takes a bitmap that must live as long as the menu.

### Skins

`PopupMenu::themed(design)` draws each row from a `MenuDesign`. The owner
window must then pass `WM_MEASUREITEM` to `menu::handle_measure_item`,
`WM_DRAWITEM` to `menu::handle_draw_item` and `WM_MENUCHAR` (keyboard letters)
to `menu::handle_menu_char`. y-pop does this.

### A menu filled by someone else

Do not wrap in a `PopupMenu` a menu that Windows or another program fills, such
as the shell's context menu: on drop, `PopupMenu` frees each item's data as its
own. `apps/y-plore/src/shell/shellmenu.rs` has a guard that only destroys the
menu.
