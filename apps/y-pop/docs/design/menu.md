# y-pop: the tray menus

How y-pop turns `y-pop.xml` into popups. `y-pop` is PortAL's rewrite, an
application launcher driven by hotkeys and popup menus; what it is based on is
in [`portal-analysis.md`](portal-analysis.md). Search, the other way in, is in
[`search.md`](search.md). What the menus still lack is in
[`../todo/menu.md`](../todo/menu.md). The XML syntax is in the
[configuration reference](../configuration.md).

## Decisions

- **The menu is a native owner-draw `HMENU`.** It keeps what Windows gives for
  free (keyboard navigation, submenu timing, click-outside dismiss,
  accessibility). Type-to-search has no seat there: `TrackPopupMenu` owns the
  message loop, so typing jumps to the next `&` accelerator, which is the
  native behaviour; the search window is the answer to "find it by typing".
  An overlay presenter family (`list`, `radial`, …) was designed as an
  alternative and is not built: [`../todo/boards.md`](../todo/boards.md).
- **Folder browsing** (`browse="true"`) and **Store app launch**
  (`IApplicationActivationManager`) are in, always on; PortAL's `#ifdef`
  features became plain code. No updater (y-snap has none either).
- **No DLL plugin system, clean-slate config** (see the porting precedents in
  `CLAUDE.md`): `y-pop.xml` is hand-parsed with `y_core::xml`, repeated data
  are child elements (`<hotkey>`, `<var>`), not PortAL's numbered attributes.
  A malformed document aborts with a line number; a recognised-but-wrong value
  is a warning balloon and the rest loads (y-snap's severity split).
- **`override="true"`** on a hotkey (`HotkeyBinding::can_override`) is the
  low-level-hook fallback; y-snap calls the same thing `steal-from-shell`.

## The configuration tree

`model.rs`: a **flat arena**, `ConfigTree { nodes: Vec<NodeData>, … }`
addressed by `NodeId(u32)`, built once at load and **swapped wholesale on
reload**, never patched, so no subsystem can see a half-updated tree and no
non-owning index can dangle. One allocation for the nodes; `children` are
index vectors, so dropping a deep tree is not recursive. Strings are interned
(`variables::Pool`, `Arc<str>`): two nodes with the same `exe`, or an `icon`
reusing the `exe`, share one allocation. `hotkey_owner` is a direct array
(`WM_HOTKEY`'s id minus a base), so a key press resolves to its node in one
read, with no hash. No dependency was added for any of this.

Node kinds: `Group` (a submenu, or a tray root), `App`, `Separator`
(optionally titled), `About`, `Quit`, `Settings` (opens `y-pop-config` next to
`y-pop.exe`), and `Break` (a menu-column break at that point among its
siblings, `MF_MENUBREAK`; a node of its own rather than PortAL's attribute on
the item it follows). Every node but `Break` has `name`, `icon`, `hotkeys`
(0+ `<hotkey>` children, no wrapper element), `default`, `tooltip`,
`keywords`. An `App` adds `exe`, `param`, `path`, `shell`, `elevate`, `events`
(`start`/`exit`) and, for a browsed folder, `Browse { filter, depth,
open_folder, index }`: `depth` is how many levels of subfolders get their own
submenu, `open-folder` (`all`/`max-depth`/`never`) whether a browsed submenu
also carries an entry to open the folder itself.

`browse` children are **not in the arena**: the folder is listed when the
submenu is about to open (`WM_INITMENUPOPUP`, PortAL's own trick), so a file
dropped in a folder shows up at the next opening without touching the XML.
`menu.rs` keeps a per-open `Session` (lazy browse, icon and tooltip
bookkeeping) with two command-id spaces, tree nodes and files discovered at
browse time. No backend-neutral `MenuLayout` was built.

**Variables**: the built-in table (`%win%`, `%mydocs%`, …, `builtins.rs`) is
resolved once at load from `SHGetKnownFolderPath` (`y_core::known_folders`,
cached), custom `<var>` overlaid on top; `%clipboard%`/`%clipboards%` are
resolved lazily at launch. Expansion is a pure function,
`expand(text, &vars)`.

## Launching

`launch.rs` has three routes: `CreateProcessW`, `ShellExecuteExW` when `shell`
or `elevate` asks for it, and `IApplicationActivationManager` for a Store app.
What the user launches goes through the shell by default, because that is what
records it in the Windows history search reads (see
[`search.md`](search.md#history-and-recent-210)). `start`/`exit` events run at
start-up and quit. Reloading without a restart: a registered window message
(`y_pop::ipc`) after `y-pop-config` saves; a file that does not load keeps the
old configuration.

## Drawing the native popup

`y_core::menu` owns the owner-draw machinery; `y-pop` supplies the design.

- Every themed item is `MFT_OWNERDRAW` with a boxed `ItemData` behind
  `dwItemData` (necessary: `dwTypeData` stops being text once owner-drawn).
  `PopupMenu::drop` walks the whole live menu tree reclaiming every
  `ItemData` (and the background brush) before `DestroyMenu`.
- Icons: `Icon::to_bitmap` (`DrawIconEx` into a zeroed DIB section,
  premultiplied once) feeds a native `hbmpItem` or, owner-drawn, an
  `AlphaBlend`; `set_item_icon` / `set_item_icon_by_position` (a submenu item
  has no command id; its "id" slot is the submenu handle) probe the item's own
  type to choose. The `Bitmap` is owned by `Session` as long as the popup is
  open. Every themed row reserves the fixed icon column
  (`y_core::menu::ICON_SIZE`) so text lines up whether or not a row has an icon.
  A group, and a browsed folder, default to the generic folder icon.
- **Built-in icons** (`icon="@name"`, `internal_icons.rs`): y-pop's own icon
  (`@ypop`), About/Quit/Settings/folder and ~25 shell stock icons (`@lock`,
  `@world`, `@printer`, …); one catalogue feeds `resolve_icon` and the
  "Built-in" source of `y-pop-config`'s icon picker. `@app` stays a Store
  app's logo; an unknown `@name` is read as a file path.
- **Tooltips** (`tooltip="…"`, 500 ms hover): `WM_MENUSELECT` is decoded
  (`y_core::menu::decode_menu_select`), `menu::tooltip_for` resolves it against
  tips recorded in `Session` as items are appended, and `tooltip.rs` arms a
  one-shot `SetTimer` and shows a click-through `Overlay` under the row
  (`y_core::menu::item_rect`), coloured from the popup's design (pale yellow
  for `theme="native"`). Not a `TTM_*` control: the overlay themes for free.
  One line, no wrapping; browsed files have no tooltip; the delay is fixed.
- **Shortcuts column**: `add_item_with_shortcut` composes `"{text}\t{shortcut}"`
  natively and draws it themed in `disabled_text`; `menu::shortcut_text`
  resolves the `show-shortcuts` inheritance and formats the hotkey.
- A **titled separator** is drawn with an `EDGE_ETCHED` groove (PortAL's
  `MENU_SEP`/`MENU_TITLE` look); with `theme="native"` it falls back to a
  disabled row, since a plain `HMENU` cannot draw one.
- A submenu item draws its own arrow glyph (▶) **and** calls
  `ExcludeClipRect` over its rectangle: Windows still draws its fixed-colour
  arrow after `WM_DRAWITEM` returns for any `MF_POPUP` item, even owner-drawn,
  and that native arrow is what must be suppressed (PortAL does the same
  "in order to not redraw the system arrow"). Drawing without the exclusion
  gives a double arrow; omitting both leaves an arrow invisible on dark themes.
- **Popup background**: `set_menu_background` (`MIM_BACKGROUND`) is called
  wherever a themed `HMENU` is created (`PopupMenu::themed`, the themed branch
  of `append_submenu`, the lazy-browse path); without it the gaps left by
  `padding` show the OS default.
- A tray icon's double-click delivers both `NIN_SELECT` and
  `WM_LBUTTONDBLCLK`, so `YPop::show_menu` refuses to open a second popup while
  one is open (the second would clobber the first's `Session`).
  `TrayEvent::Select` exists in `y-core` because mouse-hover
  (`WM_MOUSEMOVE`) used to be taken as a click.

## Themes and skins (`MenuDesign`)

`theme` is `native`, `default`, `flat`, `dark` or `auto` (`Auto` resolved
against `y_core::theme::is_dark` each time a popup opens, not cached at load).
`default`, `flat` and `dark` are **PortAL's own three built-in skins**
(`DEFAULT`/`FLAT`/`DARK` consts in `skins.rs`), reproduced with their real
values. Remember when reading PortAL's source that its colour literals
(`0xf9d996`) are `COLORREF`s, little-endian `0x00BBGGRR`, not `#RRGGBB`: a
`COLORREF` read as RGB turns its blues yellow (this happened once).

`y_core::menu::MenuDesign` (`crates/core/src/menu/design.rs`) replaced a flat
six-colour struct: `base` and `selected` colour pairs, `disabled_text`,
`border { size, round, color }`, `fill: Solid | Gradient`, `padding`, `margin`,
`icon_backdrop: Option<Gradient>`, `edge: Option<EdgeRule>`. Every slot is
concrete (no PortAL-style partial fallback to system colours: `theme="auto"`
tracking the OS light/dark setting for the whole palette is the better
analogue).

- **`padding`** is the gap *between* rows (each row's cell is inset on all four
  sides, idle and selected alike, so the grid stays even); **`margin`** is the
  gap *inside* a row, between its border and its content, reserved for every
  row so content does not shift when hover toggles. (The names follow this
  codebase's vocabulary, which is the reverse of CSS.) Together with `round`
  they give the Windows 11 flyout look of a floating rounded pill; the
  built-in light/dark skins ship `round = 6`, `padding = 3`, `border.size = 0`.
  A native popup has no controllable outer frame, so there is no "margin around
  the popup".
- **Border, round and gradient apply to the selected row only**, as in PortAL
  (`ODS_SELECTED`); an idle row is a flat `base.back` fill. `edge`
  (`idle`/`hover`/`always`, a vertical rule between icon and text) and
  `icon_backdrop` (a gradient behind the icon column, idle rows only) are their
  own fields. `edge` renames PortAL's `_SEL`/`_UNSEL` because PortAL's
  `itemSelected` local is inverted from its name. `default` → `Idle`,
  `dark` → `Always`, `flat` → none; `dark` also uses its hover gradient as the
  icon backdrop.
- One design for the whole popup tree: PortAL has one process-global skin too;
  there is no per-group override.
- **XML**: `<y-pop theme="…">` chooses the base; one optional `<skin>` child
  (a second warns) holds the overrides, each independently optional:
  `back-color`, `text-color`, `hover-back-color`, `hover-text-color`,
  `disabled-text-color`, `padding`, `margin`, `edge`, and the children
  `<border size round color/>`, `<background-gradient start end direction/>`
  (`h`/`v`; setting only one of `start`/`end` warns and applies nothing),
  `<icon-gradient …/>` (same shape). A skin without a `theme` resolves as
  `theme="auto"`, since naming a colour clearly wants something themed to paint
  it onto. Syntax and examples: [configuration reference](../configuration.md#skin).
  (`<y-pop back-color="…">` on the root was the first shape; it moved onto
  `<skin>`.) `ThemeOverrides` (`theme.rs`) is `Option` per slot, `None`
  keeping the base's value; `skins::resolve_design` layers it.
- **Drawing order** in `handle_draw_item` for a selected row with a round
  border and a gradient, the maximal case (simpler configs are subsets):
  1. paint rect = `rcItem` inset by `padding`;
  2. `BeginPath`/`RoundRect`/`EndPath`/`SelectClipPath` to the paint rect;
  3. if `border.size > 0`, flat-fill the paint rect with the border colour (it
     becomes the ring once step 4 clips a smaller rect on top: GDI has no
     variable-radius stroke);
  4. re-clip to the paint rect inset by `border.size`;
  5. fill: `GradientFill` (two `TRIVERTEX`, `GRADIENT_FILL_RECT_H`/`_V`) or a
     solid brush;
  6. restore the clip to the full row (icon, text and arrow must not be clipped
     at the rounded corners);
  7. icon backdrop, edge, icon, text, submenu arrow, positioned relative to the
     paint rect.
  An idle row, or `round == 0`, is a plain `FillRect` of the paint rect.
  Separators are not inset: a titled or untitled rule reads as a full-width
  divider.
- `handle_measure_item` adds `2 * padding` to both item dimensions.

## Memory

The tree is the arena above plus interned strings (exact-string layer only;
prefix sharing is not built, see the todo). A popup lives as long as it is
open: its `Session`, bitmaps and `ItemData` are reclaimed with it. y-pop trims
its working set once, at start-up (`y_core::app::run`), not per use.
