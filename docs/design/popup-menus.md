# Popup menus

State on 2026-12-19, and the plan to have one menu for all the apps.
Status: **draft**, step 1 is done.

## Goal

Any app can show the menu of y-plore's file list: it follows the light or dark
theme of Windows, can have a row of icon buttons, and comes from `y-core`.
y-pop can also change its look (skins) and show applications as buttons.
Windows menus stay available, for where they suit better.

## Today

`y-core` has two menus:

| | `y_core::menu` | `y_core::popmenu` |
|---|---|---|
| Drawn by | Windows (or us, row by row, when themed) | us, the whole window |
| Row of icon buttons | no | yes |
| Light / dark | only when themed | yes |
| Skins | yes (`MenuDesign`) | no |

Who uses what:

| Menu | Uses |
|---|---|
| y-plore: file list, column header, start page | `popmenu` |
| y-dit (all menus, from `y-editor`) | `popmenu` |
| y-plore: address bar, sidebar | `menu` |
| y-plore: tab right-click, list of tabs | neither: hand-written in `ui/tabmenu.rs` |
| y-plore: View button | its own window (`ui/viewmenu.rs`), not looked at yet |
| y-pop | `menu`, themed |
| y-snap, y-coustic, y-term: tray icon | `menu` |

One menu stays outside: the Windows shell menu (`shell/shellmenu.rs`). Windows
and its extensions fill it, so we cannot draw it ourselves.

The config apps use WinUI menus and are not concerned.

## Decisions (2026-12-19)

- Both menus stay. `menu` (Windows menus) is not removed; each menu of an app
  uses the one that suits it.
- `popmenu` gets screen reader support **before** more menus move to it.
- y-pop keeps `theme="native"`, the plain Windows menu.

## Which menu where

A proposal, to be confirmed menu by menu.

| Menu | Proposed | Why |
|---|---|---|
| Right-click inside a window (files, tabs, text) | `popmenu` | buttons, same look as the window |
| y-plore: list of tabs | `popmenu`, once it scrolls | same look as the tab's menu |
| y-plore: address bar, sidebar | `popmenu` | same |
| Tray icons of y-snap, y-coustic, y-term | stay `menu` | short lists, no buttons needed |
| y-pop, `theme="native"` | stays `menu` | decided |
| y-pop, skins | `popmenu`, later | application buttons |
| Windows shell menu | stays a Windows menu | Windows fills it |

## What `popmenu` lacks

| Missing | Needed by |
|---|---|
| Screen reader support | every menu that moves |
| A real check mark (y-dit fakes it with an icon) | y-dit, y-plore tabs |
| Scrolling when the menu is taller than the screen | list of tabs, y-pop |
| A width that fits the text (fixed at 280) | tab paths, y-pop |
| Letters to choose a row with the keyboard | y-pop |
| Image icons, not only font icons | y-pop |
| Skins: colours, borders, gradient, spacing | y-pop |
| Sub-menus filled when they open | y-pop (folder browsing) |
| Columns (`<break/>`) | y-pop |
| Buttons with application icons, on several lines | y-pop |
| Tooltips | buttons, y-pop items |

## Steps

Each step leaves every app working.

1. **Document** (done): how to use both menus,
   [`crates/core/docs/popup-menus.md`](../../crates/core/docs/popup-menus.md).
2. **Screen readers**: the open menu, its rows and buttons are announced.
   y-plore's file list already does this for itself (`ui/ownlist/access.rs`),
   a starting point.
3. **Basics**: check mark, scrolling, width, keyboard letters.
4. **y-plore**: tabs, address bar and sidebar menus move to `popmenu`.
5. **Skins**: image icons, and a style given by the app; light and dark are
   the two built in.
6. **y-pop skins**: lazy sub-menus, columns, tooltips, application buttons,
   then the skinned menu moves.

New apps (y-view) use `popmenu` for their right-click menus from the start.
