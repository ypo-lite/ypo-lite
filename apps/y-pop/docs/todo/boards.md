# The boards and the overlay presenters, to build

Nothing here is built. It is the part of the old overlay specification that concerns the icon-first layouts for one group (`radial`, `grid`, `strip`, later `free`), the `Presenter` seam they need, and what the native menu still lacks. `popup="overlay"` with `popup-style="radial"` or `"runner"` parse today and fall back to `list` with a warning (`runner` warns that it is replaced by `<search>`). Search itself is built: [`../design/search.md`](../design/search.md); the mockup [`../design/overlay-modes-mockup.html`](../design/overlay-modes-mockup.html) shows the boards too. Section numbers are those of the old specification; §2.13 is "the search layer inside other presenters".

## 1. Where these modes fit

### 1.1 The family

| What | Shape | Best for | Enabled by |
|---|---|---|---|
| `list` | Vertical themed popup, submenus fly out | Any tree, any size | `popup-style="list"` (roadmap step 6, v1) |
| **search** | Input box, ranked results from the tray menus and the sections added to it (recent, Start menu, search-only groups, plugins) | Finding anything, by name, keyword, path or hotkey | `<search hotkey="…"/>` on `<y-pop>` (§2) |
| `radial` | Ring or 3×3 keypad of slots | 4–8 frequent items, numpad or mouse flicks | `popup-style="radial"` |
| `grid` | Tiles in sections, like the Start menu | 10–40 items you recognize by icon | `popup-style="grid"` |
| `strip` | One row of icons (a dock) | A handful of items near the cursor or an edge | `popup-style="strip"` |
| `free` *(later)* | Tiles placed by hand in `y-pop-config` | Designing your own panel | `popup-style="free"` |

Search is **not a `popup-style`**. A popup style says how *one group* is
shown. Search is not about one group: it covers every tray menu at once, and
it is also the layer any overlay presenter shows when you start typing in it
(§2.13). So `popup-style="runner"` goes away. The reader should warn that it
is replaced by `<search>`, instead of today's "not implemented yet".

`popup-style` can already be set on `<y-pop>` and on any `<group>`
(`apps/y-pop-config/docs/spec.md` §1.1, §1.4). That is how modes mix: a `radial`
tray root can hold a group that opens as a `list`.

### 1.2 What every overlay presenter needs first

1. **`MenuLayout`, for real.** The plan's status note under "The menu" says
   the backend-neutral walk was skipped for the native popup and should be
   reconsidered once a second presenter exists. Every mode here needs it.
   Per item: kind, name, icon source, tooltip, shortcut text, `keywords`,
   layout hints (§3.6) and the item's *path* in the tree. Browse folders
   stay lazy.
2. **The `Presenter` host**: placement on the monitor under the cursor (at
   its DPI), activation and focus (§1.3), dismiss (click outside, `Esc`,
   focus loss), one place that turns a chosen item into a launch, and a way
   for one presenter to hand an item to another (a radial slot opening a
   `list`).
3. **The search core** (§2.12): the matcher, the index of the configuration,
   and the text-input state machine. Pure Rust except the input box's
   drawing, unit-tested like `config.rs`.
4. **Large icons.** `y_core::icon` returns menu-size icons
   (`y_core::menu::ICON_SIZE`). Search wants 24–32 px, the boards 32–48 px
   (`SHGetImageList(SHIL_EXTRALARGE)` or `ExtractIconExW`'s large slot). The
   cache key needs a size.
5. **Canvas primitives.** `y_core::overlay::Canvas` has rectangles, rounded
   corners and GDI text. Search needs a caret and a text selection. The
   radial needs anti-aliased circles and ring sectors. Plain pixel loops on
   the existing buffer, testable without a window.

## 3. The boards

### 3.1 What the boards share

- **Tiles.** Icon plus label. A group tile previews up to four of its icons.
- **Groups open in place** with a back control ("‹ Explorers"). Radial opens
  a nested ring instead (§3.2).
- **Browse folders hand off to `list`**, anchored to the tile: their contents
  have unknown size and no icons worth arranging.
- **Typing** opens the search layer (§2.13), or, where `typing="hints"`,
  hint letters (§3.3). Not dimming in place.
- **Spatial arrows** move to the nearest tile in that direction; `Enter`
  launches or opens, `Backspace` goes back, `Esc` closes the layer, then goes
  back, then closes.
- **Separators**: a titled one starts a section with a header, an untitled
  one a section with a rule. `break` starts a new column in `grid`, ignored
  elsewhere.

### 3.2 `radial`: ring or keypad, numpad first

#### Slots are numpad positions

```
   7  8  9         nw  n  ne
   4  5  6    =     w  ·  e        (5 is the center button, 0 a modifier)
   1  2  3         sw  s  se
      0
```

An 8-slot ring maps one-to-one onto the numpad around 5. A 4-slot ring uses
8, 6, 2, 4 only, and a diagonal digit there does nothing (with a short
message). `slot="9"` and `slot="ne"` are the same position; digits are
probably what most people will write.

This makes the radial a **numpad menu that can also be flicked**: the same
position is the same item whether it is reached by `9`, by a flick up and to
the right, or by a click. Muscle memory carries across all three.

Nested groups compose: `6` opens Dev, `2` picks Git Bash. So "62" is a
two-key shortcut that was never configured as one. Possible later addition,
from marking menus: **expert mode**. If the whole sequence is typed within
~250 ms of opening, nothing is drawn at all, and the ring only appears when
you hesitate.

#### Shape

`shape="ring"` (default) or `shape="keypad"`: a 3×3 grid of square cells
that mirrors the numpad exactly. Same slots, same keys, same hit-testing by
direction, so a flick works on both. The keypad shape reads better for
numpad users and labels fit more easily. The ring reads better for mouse
flicks. Both show the digit in each slot's corner.

#### 5, the center button

The center (the hub, numpad 5, or a mouse release in the center) is one
button whose job is an option:

| `five=` | 5 does | Notes |
|---|---|---|
| `center` *(proposed default)* | Opens the **center slot**: `slot="5"` at the root; in a nested group, its `default="true"` item. With none set, behaves as `back`. | Gives the most-used item the easiest key. The hub shows its icon. |
| `back` | Back one level; closes at the root. | The old behaviour. `.` and `Esc` do this anyway. |
| `repeat` | Relaunch the last item launched from this radial. | "Do it again" without remembering where it was. Remembered per session, or across sessions with `history`. |

#### 0, the modifier

| `zero=` | 0 does | Notes |
|---|---|---|
| `actions` *(proposed default)* | Arms an action: the next digit opens an **action ring** for that slot instead of launching it. `0 5` acts on the current group itself. | Action ring, 4 slots: `8` Run as administrator, `6` Open containing folder, `2` Copy path, `4` Edit in y-pop-config; `5` launches normally. For a group: `8` Open as list, `6` Edit. Right-click on a slice opens the same ring, so the mouse has it too. |
| `search` | Opens the search layer scoped to this ring. | Same as `/`. |

(Revision 2 had a third value, `page`. It was removed: on a ring without a
second page, 0 would do nothing, and it gave the mouse no way to change
page. Pages are handled separately, below.)

`0 then digit` (tap 0, then the digit) is proposed rather than *holding* 0,
because holding a key while pressing another on the same hand is awkward on
the numpad, and a tap works identically with the digit row.

#### The other numpad keys

| Key | Does |
|---|---|
| `.` | Back one level; closes at the root. |
| `Enter` | Picks the highlighted slot (arrows highlight); with nothing highlighted, same as 5. |
| `+` / `-` | Next / previous page, if the ring has pages. |
| `/` | Search layer, scoped to this ring. |
| `*` | Unassigned. A candidate for "toggle labels" or "reveal this ring in y-pop-config". |

#### Opening it from the numpad

The radial's hotkey can itself be a numpad key (`Ctrl+Num0`, or a bare key
like `Num/` if the user gives up that key). The hotkey parser needs the
`Num0`…`Num9`, `NumDecimal`, `NumAdd`, `NumSubtract`, `NumMultiply`,
`NumDivide`, `NumEnter` names. Check `y_core::hotkey`'s key table before
assuming they exist.

#### Win32 details

- **Read the numpad by scan code, not by virtual key.** With Num Lock off,
  numpad 8 arrives as `VK_UP`, 7 as `VK_HOME`, 5 as `VK_CLEAR`, and `.` as
  `VK_DELETE`. The dedicated arrow and navigation keys send the same virtual
  keys but with the **extended-key bit** (bit 24 of `lParam`) set; the
  numpad's don't. So "not extended + navigation VK" means numpad, whatever
  the Num Lock state. Numpad Enter is the reverse: `VK_RETURN` *with* the
  extended bit.
- **Keyboards without a numpad**: the digit row gives the same numbers, so
  the same meaning (`keys="numpad"`, default, accepts both). An alternative
  cluster that keeps the 2D shape: `keys="qwe"` maps Q W E / A S D / Z X C
  onto 7 8 9 / 4 5 6 / 1 2 3, with Space as 0.
- No hook needed: the overlay is the foreground window while open, so plain
  `WM_KEYDOWN`.

#### Mouse

Unchanged from the first revision. Selection is by direction from the edge
of the center out to twice the radius. Press, flick, release is a marking
menu. A click beyond twice the radius closes. The hub is the 5 button, and
right-click is the 0 modifier on that slice.

#### Rings, slots, pages

- A ring has 4 or 8 slots: 1–4 items get 4, 5–8 get 8. More than 8 loads with
  a warning and the extra items go into a "More" slot placed last, unless
  the group uses `<page>`.
- Items fill slots in config order (8, 9, 6, 3, 2, 1, 4, 7, clockwise from
  north) unless they pin one with `slot`. An empty slot stays empty, so adding
  an item never moves the others.
- **Pages** (still to be confirmed, see below).
- A nested group opens a new ring **centered where the pointer is** (or on
  the slot, from the keyboard), parent faded behind. The other option, a
  second, larger ring around the first, is kept in the mockup for
  comparison only.

#### Pages: keep only if they work with the mouse

A `<page>` child of a radial group would hold up to 8 more items with their
own slots, so 16 items share one hotkey. The test it has to pass is that a
mouse-only user can reach page 2 as easily as a numpad user. Proposed ways
in, all available together whenever a ring has more than one page (and none
of them shown otherwise):

| Input | Changes page by |
|---|---|
| Mouse | **Wheel** over the ring, and **page tabs** ("1", "2") drawn under the ring; clicking one switches. The hub also shows "1/2". |
| Numpad | `+` / `-`. |
| Digit row / `qwe` | `PgDn` / `PgUp`. |

The wheel is the main mouse path: no movement away from the ring, and it
works mid-gesture (button held, wheel turned, flick, release). The tabs make
pages visible, since a wheel alone is undiscoverable.

**The alternative: no pages, a "More" slot.** Page 2 becomes an ordinary
group placed in a slot (`<group name="More" slot="7">`), opening a nested
ring like any group. It needs no new concept, no new input and no new
element, and works identically with mouse, numpad and flicks (`7` then a
digit). The cost is one slot on page 1 and one extra step.

Recommendation: ship the **More slot** (it is just a group, so it exists
anyway), and add `<page>` only if real use shows the extra step matters. The
mockup has both ("Page 2: Pages / More slot") so they can be compared.

```xml
<group name="Quick" popup="overlay" popup-style="radial">
  <hotkey key="Ctrl+Num0"/>
  <radial shape="keypad" keys="numpad" five="center" zero="actions"/>
  <app name="Notepad" slot="8" exe="%win%\notepad.exe"/>
  <group name="Dev" slot="6">
    <app name="VS Code" default="true" …/>   <!-- 6 then 5 -->
    …
  </group>
  <app name="File Explorer" slot="5" exe="%win%\explorer.exe"/>
  <group name="More" slot="7">            <!-- the "More slot" alternative -->
    <app name="Calculator" exe="calc.exe"/>
    …
  </group>
</group>
```

The plan's caution still holds: radial is for **one small, frequently used
group**. `y-pop-config` should warn past 8 items per page or 2 levels of
nesting.

### 3.3 `grid`

Tiles in sections, like the Start menu's pinned area.

- `columns` (default 5). Tile sizes per node: `tile="small"` (icon only),
  `"medium"` (default), `"wide"` (2×1, icon and label side by side plus the
  tooltip).
- Groups open in place (§3.1). Inline expansion was considered. It shifts
  every row below, which works against learning positions.
- **Typing**, `typing=`:
  - `search` *(default)*: the search layer (§2.13) over the board, over the
    whole board's subtree (nested groups included). Each result shows its
    path below the current group. `↑`/`↓` move in the results, `Enter`
    launches. `Esc` returns to the board as it was.
  - `hints`: every tile shows a letter; pressing it launches the tile or
    opens the group, whose tiles get their own letters. The default letter
    is the first letter of the name not already taken. `hint="n"` pins one.
    No search at all in this mode, and `/` still opens the search layer.
- The first revision's "dim non-matching tiles in place" is dropped. Matches
  were hard to spot among dimmed tiles, and nested items were invisible
  unless a badge was added. The mockup keeps it under "Dim (old)" to
  compare.
- Parameters: `<grid columns="5" tile-size="84" labels="always|hover"
  typing="search|hints"/>`.

### 3.4 `strip`

One row of icons, like a dock. Unchanged from the first revision.

- `anchor="cursor"` (default) or a screen edge (`bottom`/`top`/`left`/
  `right`, vertical for left/right).
- Separators become thin dividers; labels on hover, or `labels="always"`.
- A group or folder opens a `list` stack above its icon.
- `typing` as in `grid`; hint letters suit a strip well.
- Parameters: `<strip anchor="cursor" icon-size="40" labels="hover|always"/>`.

### 3.5 `free` (later)

Tiles placed by hand on a panel of a chosen size: `cell="3,1"` (column, row)
plus `tile` per node, written by a drag-and-drop editor in `y-pop-config`.
Without that editor it isn't worth shipping. Tiles without a `cell` take the
first free cells, so a new item never disappears. Titled separators can carry
a `cell` too, to label areas.

### 3.6 Layout hints are per presenter

`slot`, `tile`, `hint` and `cell` each belong to one presenter. A node can
carry several, so the same group can be a radial on one hotkey and a grid on
another. A hint the current presenter doesn't use is **silently ignored**. A
wrong value (`slot="up"`, `cell="a,b"`) is a non-fatal warning.

### 3.7 Skin

Boards and search use the active theme and `<skin>`: `back`/`text` for the
panel, `hover-*` for selection, the `disabled-text-color` slot for second
lines and headers, `<border>` for the outline. **Search takes only those**
(`ThemeOverrides::for_search`): the row spacing, edge rule, separator and
gradients of a `<skin>` are about menu rows, and in the `<skin>` of `<search>`
they warn. Proposed additions on
`<skin>`: `tile-radius` (default from `<border round>`) and `panel-alpha`
(0–255). A blurred background is not proposed: blur doesn't combine with
`UpdateLayeredWindow`.

---

## 4. Build order

Search is built ([`../design/search.md`](../design/search.md)). What is left, in order:

1. **`MenuLayout`** (§1.2), with the native popup moved onto it first so
   nothing regresses.
2. **`Presenter` host + `list`** (roadmap step 6), with type-to-search on
   top of the search core.
3. **`radial`** with the numpad (§3.2). Ring first, then keypad shape, pages,
   and the action ring.
4. **`grid`** with the search layer and hint letters, then **`strip`**.
5. **`free`** with the `y-pop-config` editor.
6. **Plugins** (§2.11, [`search-plugins.md`](search-plugins.md)), later, once search has been used for a while: the
   worker thread and `wasmi` host, the ABI and the `y-pop-plugin` crate,
   then the three example plugins.

The boards' typing depends on the search core, which is built.

---

## 5. Open questions

1. **5's default**: `center` (proposed), `back`, or `repeat`? And should a
   nested group's center be its `default="true"` item, or always "back"?
2. **0's default**: `actions` (proposed) or `search`? Should 0 be
   tap-then-digit (proposed) or hold-while-pressing?
2b. **Radial pages**: "More slot" only (recommended), `<page>` with wheel and
   tabs as well, or neither?
2c. **Tray menus section**: `columns` (proposed) or `a-z` as the default?
   Should `a-z` include browsed folders' files too, or stay apps only?
2d. **Plugin capabilities**: is the `allow` list in §2.11 the right first
   set? (Not urgent: plugins come later.)
3. **Expert mode** for the radial (no drawing if the digits come fast
   enough): wanted?
4. **`keys="qwe"`**: worth supporting, or is the digit row enough for
   keyboards without a numpad?
6. **Reveal with the native popup** can only open the right submenu, not
   highlight the row. Acceptable, or should Reveal always use an overlay
   `list` even when `popup="native"`?
7. **Edit**: is starting `y-pop-config` on an entry (`--select`) the right
   handoff, or should Edit open `y-pop.xml` in a text editor at that line
   when `y-pop-config` isn't installed?
8. **Grid typing default**: `search` (proposed) or `hints`?
9. **Names**: `grid`, `strip`, `free`, `<page>`, `five`/`zero` as attribute
   names (the last two are short but odd; `center-key`/`zero-key` are
   alternatives).

## The `Presenter` seam and the `list` presenter

The native popup (`menu.rs`) walks the `ConfigTree` directly, with a per-open `Session` for lazy folders and icons; no backend-neutral `MenuLayout` was built. A second presenter needs one: walk the tree into items, icons, tooltips, shortcuts, submenus in order, `Browse` already expanded, and the item's path in the tree.

```rust
pub trait Presenter {
    /// Runs its own input loop until a leaf is chosen or the popup is
    /// dismissed. Owns keyboard nav, submenu/group handling and
    /// click-outside dismiss, none of which comes free as with `TrackPopupMenu`.
    fn show(&mut self, layout: &MenuLayout, at: POINT) -> Option<NodeId>;
}
```

- **`list`**: a vertical popup on `Overlay`, submenus flown out to the side, arrow keys, accelerator letters, Home/End, type-to-search over the current level (the search core's matcher), hover delay for submenus. The first presenter to build, as the proof that the seam works; the native popup should be moved onto `MenuLayout` first so that nothing regresses.
- **Tooltip overlay**: already built for the native popup (`tooltip.rs`, an `Overlay` under the row); `list` reuses it.
- **Multi-button rows** (idea, not designed): a row that is a strip of N icon-only buttons (Firefox's cut/copy/paste, Explorer's Cut/Copy/Rename/Share/Delete). Impossible on the native popup (one hit rectangle per item); viable once `list` owns its input. Candidates: a per-app trailing strip (Run as admin / Open containing folder / Copy path), the same for browsed files, a utility row pinned atop a group (Reload config / Edit `y-pop.xml` / Pin this group). Needs a row kind, sub-rectangle hit-testing and left/right navigation between the buttons.
- `runner` would have been a single search box over a flat list; that role is now search. Whether `y-term`'s eventual UI reuses the search core (matcher, input, window) is to be decided when `y-term` has a design; the matcher already lives in `y-core` (`crates/core/src/matcher.rs`).
