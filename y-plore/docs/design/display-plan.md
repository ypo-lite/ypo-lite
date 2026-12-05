# Choosing the display: the View button and the layouts — plan

Status: **steps 1 to 6 built** (2026-12-04, with what steps 4 and 6 had left); step 1's live
check passed for now ("fine for now", user), step 2 changes nothing visible,
step 4's grid and its memory fix checked ("it works", user), step 5's content
checked ("display is good", user), the checks of steps 3 and 6 are pending. M1 to M6
decided (user, 2026-12-04): our own popup, the order as written, the others as
their leanings. It is the detailed
plan that [own-list-plan.md](own-list-plan.md), "After: the new displays",
promised once our list took over (step 9, done). What the displays are, and
the decisions already taken, are in [display-modes.md](display-modes.md); this
plan does not repeat them, it says **in what steps they get into the app**.

## In short

* **Goal:** a **View button** at the right of the status bar opens a menu, in
  y-plore's own drawing (not a plain Windows menu), where the user picks how
  the current tab shows its folder: the **layout** (details, content, grid,
  list), the **size** of the pictures, **compact or normal** spacing, and the
  sort. Later in the same menu: grouping.
* **The button comes first, with little behind it.** It is built and checked
  with what already exists (details, sort, hidden files) plus normal spacing,
  which is cheap. Each layout is then added to it as it is built. The menu
  never shows a choice that does nothing.
* **The layouts come from S18**, which had details, content, grid and list from
  one layout code, with a look and feel the user approved. S18 is a source to
  port from, not code to copy: it had one list per process, a listing that
  never changes, no file actions, no screen readers.
* **The light display stays**: compact details with small shared pictures is
  still what a new tab shows unless `y-plore.xml` says otherwise, and its
  memory is measured again after each step, also after visiting a richer
  layout and coming back.
* Grouping and thumbnails each get their **own plan** later; nothing here
  closes a door to them.

## Where we start from

| What | State |
| --- | --- |
| Our list (`src/ui/ownlist/`) | The default since 2026-12-02. **Compact details only**: one row height, 16 px pictures, the header control, the painter works one row at a time |
| `ownlist/geometry.rs` | Places of rows only; its doc already says other layouts will add theirs there |
| S18 (`samples/s18-owngrid/`) | `place.rs`: one layout code for every layout (blocks, lanes, cells; hit tests, what is on screen, arrows both ways, rubber band). `control/names.rs`: names on one or two lines, shared by paint and rename. Pictures above 16 scaled from the system's large icons |
| The status bar (`ui/statusbar.rs`) | One line of text, painted by the window; **no button, no click** |
| A popup of our own drawing | The look picker (`ui/lookpicker.rs`): a grid of cells, keys, Esc, a click outside closes it. The pattern for the menu |
| A tab's memory (`model/tabs.rs`) | Selection, top row, filter; **no display value** |
| Pictures (`ui/listimages.rs`) | One image list per process, one size |
| Today's list (`--legacy-list`) | Kept until the user says to remove it (P4); **removed 2026-12-05** |

## Rules for the whole plan

1. **y-plore never changes how a folder is displayed by itself** (display-modes,
   first rule). Only the user's choice does, per tab.
2. **A step ends with something the user can try**, and a check list for it,
   as in the own-list plan.
3. **Every layout does everything details does**, or the plan says what is
   left out ("What every layout must do", display-modes). Above all: never act
   on another file than the one shown as selected.
4. **Rich things are made when shown and freed on leaving**: larger image
   lists, larger fonts, buffers. Compact details is measured again at each step.
5. **`--legacy-list` is not taught the new layouts** (removed 2026-12-05). There the button offers
   only what that list can do (sort, hidden files); the rest is greyed with a
   word saying why.

## The menu

What the user sees, proposed (the look is decided at step 1, on the real
thing):

```
 ┌──────────────────────────────────────────┐
 │  ☰ Details   ≡ Content   ▦ Grid   ⫴ List  │  layouts, pictures + words
 │  ────────────────────────────────────────  │
 │  Size      ○──●──○──○──○      24          │  the current layout's sizes
 │  Spacing   [ Compact | Normal ]            │
 │  ────────────────────────────────────────  │
 │  Sort by   Name · Type · Modified · Size  ↓│
 │  Group by  None …                (later)  │
 │  ────────────────────────────────────────  │
 │  ☐ Show hidden files            Ctrl+H     │
 └──────────────────────────────────────────┘
```

* **The button**: at the right end of the status bar, the current layout's
  picture and its name ("Details"), a chevron. A tip says the size and
  spacing. The status text keeps the rest of the bar and is cut before the
  button, never under it.
* **Each choice applies at once** and the menu **stays open** (as the look
  picker), so trying sizes is quick; Esc, a click outside or the button again
  closes it. Enter on a choice applies and closes.
* **Keyboard**: a key opens it (which one is V4, slice 17 of phase 4; until
  then `Alt+V`, proposed), arrows move, Space or Enter chooses, Tab goes from
  one section to the next. Screen readers: the popup is a list of named items
  with their state (selected, checked), as the look picker should be too.
* **Size**: also `Ctrl` + wheel and `Ctrl` `+` / `-` in the list, within the
  layout (display-modes: the wheel **never** changes the layout).
* Drawn with the GDI painter, in the window's palette (light, dark, high
  contrast falls back to system colours as the list does). Pictures from the
  icon font (`Font::Icon`), so nothing is shipped.

## The display value

One value per tab, as display-modes fixed it: **layout, a size per layout,
density, sort** (sort is already in the tab), later **grouping** and **where
folders go**.

* Kept in the tab's memory, written to the state file with the tab, carried
  with it to another window, given to a duplicate and to a tab opened from it.
* **Navigating keeps it.** No folder preference (a later step).
* A **new tab** starts with what `y-plore.xml` says:
  `<list layout="details" size="16" spacing="compact" …/>`, the attributes
  next to the existing `icons`, `folder-color`, `program-icons`. Default as
  today. Documented in `configuration.md` and in `rsc/y-plore.xml`.
* Sizes are **at 100 %** (V3), scaled with the window.
* An unknown value in the state file falls back to the default, silently (it
  is ours); in `y-plore.xml` it is a warning, as other settings.

## The steps

### Step 1 — the button, the menu, the value

* The display value in the tab, the state file and `y-plore.xml`; tests of
  reading, writing, duplicating and moving a tab.
* The status bar gets a **button** (hit test, hover, press, keyboard focus is
  not needed: the menu has its key) and leaves room for it.
* The **menu** popup with what works now: *Details* (the only layout shown),
  **Spacing** compact / normal, *Sort by* and its direction (the same as the
  header's), *Show hidden files*.
* **Normal spacing** in details: taller rows (Explorer's normal is about 1.5
  times compact; to set by eye), the same pictures. Rename box, tips, header
  and screen readers follow the row height. The light display is unchanged.
* With `--legacy-list`: sort and hidden files only.

To try: the button in light and dark, at 100 / 150 / 200 %, in a narrow
window; each choice with the mouse and the keyboard; spacing per tab, kept
after a restart, moved with a tab to another window; Narrator on the menu.
Memory of compact details as today's.

**Built** (2026-12-04):

| Where | What |
| --- | --- |
| `model/display.rs` | `Display` (layout, spacing), its words; in `Tab`, written as the tab's `display details compact` line (state file, a carried tab) |
| `settings/list.rs` | `<list layout spacing>`: what a new tab starts with (`Settings::new_tab_display`) |
| `ui/app/tabs.rs`, `side.rs`, `main.rs` | A new tab, a new window and the first tab take the setting (`App::fresh_tab`); folders opened in tabs from the list (`Ctrl+Enter`, middle click, the menu) take the tab's display |
| `ui/statusbar.rs` | The View button: picture, word, chevron, at the bar's right; hover, shown pressed while the menu is open; the text is cut before it |
| `ui/viewmenu.rs` | The menu: layouts (Details only), spacing, sort keys (git's only with a git column) and direction, hidden files. Geometry, arrows and choices unit tested |
| `ui/app/display.rs` | Opening it (a click, `Alt+V`), what a choice changes (`WM_VIEW_CHOSEN`), the button following the tab |
| `ui/ownlist/mod.rs` | Normal spacing: room 14 px around the picture instead of 4 (`NORMAL_ROOM`, to set by eye); the row at the top stays there. `ListControl::set_display`, which today's list ignores |

Left out of step 1, to do before step 2 or noted for later:

* **Screen readers do not see the menu's choices** (the look picker does not
  give them either). A UI Automation provider for both popups is a piece of
  its own.
* The status bar's tip (size and spacing) is not there: no size yet, and the
  word on the button says the layout.
* A sort chosen in the menu and the header both work on the same tab value;
  the sort was already kept per tab.

### Step 2 — one layout code

No visible change. S18's `place.rs` comes into `ownlist/geometry.rs` (or a
`place.rs` beside it): blocks, lanes and cells, flowing **down** or
**across**, without headings for now (grouping adds them). Details becomes
"one cell per lane, flowing down", and everything that asks the geometry
today (painting, hit tests, keys, rubber band, scroll, what is on screen for
files' own icons, the tab's place, screen readers' rows) asks it the same way.
The tests of today's geometry must still pass unchanged, plus S18's.

A tab's place becomes "the first item seen" rather than a row index, so it
means something in every layout (display-modes, "What the code assumes").

**Built** (2026-12-04): `ownlist/place.rs` is S18's layout code, taking the
groups' sizes (`Shape`) instead of S18's `Lines`; S18's tests came with it,
plus one without groups. `Geometry` keeps its methods and its tests, and
answers through it (details: one cell per lane, flowing down, as wide as the
columns, no heading); the scroll bar and the screen readers' scroll size ask
it for the rows' height. What details does not use yet (arrows both ways,
pages by the view, a rubber band over cells) is in `place.rs`, tested, and
waits for the grid. Not changed: the keys (`key_target`), which go one row and
one page of rows as today's list does, and the painter, which walks rows one
row high: both are details' own, the grid gets its own.

A tab's place: `ViewMemory.top` is already the first item seen
(`top_row`), which in a grid is the first item of the first lane shown; it
needs no other shape.

### Step 3 — pictures by size, larger details

* **Image lists per size in use**, made on demand, freed when no tab of the
  process shows that size any more. The single `icons` setting becomes what
  new tabs use. Git's badges and the shortcut arrow follow, up to a largest
  badge size.
* **Where larger pictures come from** (S16's question): proposed, as S18 did,
  the system's 16, 32, 48 and 256 px lists, scaled down for sizes between.
  S16 is run **only if** something looks wrong next to Explorer (an icon with
  no large picture coming back small in a corner is the known risk). Glyphs
  and folder looks are drawn at any size already.
* Details at 16, 20, 24, 32 and 48, the size row of the menu, `Ctrl` + wheel.

To try: each size in light and dark, at 150 %; badges; programs and
shortcuts; memory at 48 against compact 16, and back at 16 after.

**Built** (2026-12-04):

| Where | What |
| --- | --- |
| `model/display.rs` | A size per layout (`sizes`, `size`, `set_size`, `step_size`), written in the `display` line as `details:24`; a line without sizes reads as 16 |
| `settings/list.rs` | `<list size>`: one of details' sizes, else a warning |
| `ui/listimages.rs` | One image list per pixel size, made on demand; `hold` / `let_go` by each view; the last one gone frees the list and the files' icons of that size (`filecache::drop_size`). The small one (the system's size) is never freed and is today's list's. `pixels(size)` scales a size as the system's small images are (16 is exactly theirs). A type's image above that size: from the system's 32 or 48 px list (the smallest not smaller), shrunk by area averaging over alpha (`resize`, tested) |
| `ui/filecache.rs` | A folder's files' icons cached per size (`folder|pixels`), each picture knowing its list; an icon arriving for a size no list holds is dropped |
| `ui/view.rs`, `rows.rs` | The rows draw from the list of `Rows::pixels`, set by `View::set_display` with the hold |
| `ui/ownlist` | The picture's side comes with the display; `Ctrl` + wheel (`Notice::Zoom`), and `Ctrl` `+` / `-` in the view, step the size |
| `ui/viewmenu.rs` | The Size row (the layout's sizes), `Ctrl` + wheel over the menu too |

Not done in this step:

* **S16 not run** (M3): the system's 256 px list is not used (the grid will
  need it, with the known risk of small images in a corner).
* The badges follow the picture's size as before; their largest size is for
  the grid, where pictures pass 48.
* The text keeps the list's font at every size, as Explorer's details do.
* Memory at 48 against compact 16, and back, is for the check below.

To try: each size in light and dark, at 150 %; folders with programs and
shortcuts (their own icons at each size); git badges; glyph style and folder
looks; the menu's Size row, `Ctrl` + wheel and `Ctrl` `+` / `-`; a tab at 32
and another at 16 in two windows; `--stats` memory at 48, then back at 16
(the larger list goes).

### Step 4 — grid

Pictures and names under them (two lines; the selected one opens to more),
across then down, sizes 48 to 256. From S18, with what S18 left out:

* Keys both ways (agreed for S18's stage 2), type-ahead, `Ctrl+A`, rubber band
  **from a cell too** (S18 could only start one in empty space: to decide on
  the real thing).
* Rename box on the name's two lines (`names.rs`), tips for cut names, drag
  out and drop on a folder cell, the context menu, open, cut marks, git badges
  and name colours, deleted rows (git) faded and struck.
* **Sorting without a header**: the menu (V5); the status bar's tip says the
  sort.
* Screen readers: the items as a list of named items (no columns); to check
  with Narrator, never tried with a grid.
* What is on screen comes from the layout code, so files' own icons are asked
  only for those.

To try: everything in "What every layout must do" (display-modes), in a
folder and at 100 000 entries; memory at 96 px, and compact details after.

**Built** (2026-12-04), all but what is listed after:

| Where | What |
| --- | --- |
| `model/display.rs` | `Layout::Grid` (`grid` in the state file and `<list layout>`), sizes 48, 64, 96, 128, 256; `<list size>` is the size of the layout given, whatever the attributes' order |
| `listing/icons.rs`, `ui/listimages.rs` | The system's 256 px list (`SHIL_JUMBO`, **S16 not run**: the corner case it was to measure is handled instead). A type with no image that large has its 48 px one in the corner: it is drawn at 48 in the middle, as Explorer does, not stretched |
| `vcs/badge.rs` | Past 48 px a badge grows a quarter as fast as the picture |
| `ownlist/geometry.rs` | `Cells`: the grid's spec for the layout code; an item's cell, the cells a rectangle touches, the arrows, pages; tested |
| `ownlist/mod.rs` | S18's grid metrics (two lines of name under the picture); no header, nothing sideways; the item at the top stays through a change of layout; a click is on an item only on its picture or its name's text, **the rest of a cell starts a rectangle** (the S18 question, decided as Explorer does); arrows both ways keeping the column, pages, `Home`/`End` |
| `ownlist/paint.rs` | One lane high, as the rows are one row high; the row's mark, picture and name colour factored and shared |
| `ownlist/rename.rs`, `tip.rs` | The rename box centred on the name's first line (single line: the error tip needs it), up to twice the cell's width; the tip when the name needs more than two lines |
| `ownlist/access/` | In the grid, no grid or table pattern and no cells: a list of named items. Narrator not tried |
| `ui/viewmenu.rs` | Grid in the layouts, its sizes in the Size row |

Added after (2026-12-04, asked by the user): the view menu's Size row
follows a change of layout at once; a **Show git here** check box under the
hidden files, where `Ctrl+G` switches something, doing what `Ctrl+G` does
(`App::git_switch`, `git_toggle`).

**Memory that did not come back** (found by the user, 2026-12-04): our own
lists were freed, but the system's 48 and 256 px lists, which the types'
pictures were copied from, **keep every image they are asked for until the
process ends** (probe `probe_memory_of_the_types_through_the_sizes`: 5.2 MB
for 36 types at 256, never given back). A type's picture above the small size
is now **loaded by us** from where its type's `DefaultIcon` says
(`icons::type_icon_location`, `AssocQueryStringW`; the folder's from the
shell) with `SHDefExtractIconW`, and freed with our list. Only a type with no
such place (a Store app's resource, `%1`, a handler: 7 of 36 here) still
comes from the system's lists. Left for good after a first visit of every
size: about 1.4 MB instead of 5.7; later visits add nothing. To check by
eye: a type's large picture is the one Explorer shows (a `DefaultIcon` may
differ from what an icon handler draws).

Not done in this step:

* **The selected item's name opening to more than two lines**, over the cell
  below (Explorer's): the tip shows the whole name meanwhile.
* **The status bar's tip saying the sort** (the grid has no header to show
  it): the view menu shows it.
* Wheel: one lane a notch in the grid (three would jump a screen at 256).
* Narrator with the grid, and the memory at 96 and 256 px: for the check.

To try (step 4): the grid at each size, light and dark, 100 % and 150 %;
narrow and wide windows (cells to a lane follow); arrows, `Page Up/Down`,
`Home`/`End`, type-ahead, `Ctrl+A`; click, `Ctrl`/`Shift` click, a rectangle
from empty space and from a cell's empty part; double click opens; rename
(`F2` and a second click on the name), with a long name; tip on a cut name;
drag out, drop on a folder cell; right click; cut marks; git badges, name
colours, deleted items struck; programs and shortcuts with their icons;
types with no 256 px icon (centred, not blurred); back to details keeps the
item at the top; `--stats` memory at 96 and at 256, then back in details.

### Step 5 — content

Explorer's content rows as the user's screenshots show them: full width, thin
separators, name large with *Type* under it, and *Date modified* / *Size* at
the same place in every row, labelled, no header. Sizes 32 to 64. Git state in
words in the row. Sorting by the menu as in the grid.

**Built** (2026-12-04):

| Where | What |
| --- | --- |
| `model/display.rs` | `Layout::Content` (`content`), sizes 32, 48, 64, between details and grid in the menu |
| `listing/icons.rs` | `type_name`: Explorer's *Type* of an extension (or a folder), asked of the shell once per extension and kept |
| `ownlist/mod.rs` | `Large`: the name's font a fifth larger (S18), plain and struck, made from the list's font (again at a DPI change); `ContentPlaces`: S18's places (picture at 30, the right column at 63 % of the width but never on the name's 120 px); without columns no header and nothing sideways, for content as for the grid; the row is hit over its whole width, as in details |
| `ownlist/paint.rs` | `content_row`: highlight inset as S18's, a thin line between rows (not under a highlighted one nor the last), the name large (struck when deleted), *Type:* and git's words under it (a folder has no type), *Date modified:* and *Size:* at the right, dimmed |
| `ownlist/rename.rs`, `tip.rs`, `access/` | The box on the name's line in the large font; the tip when the name is cut; a list of named items |

Not done: git's state is words on the second line, not coloured symbols.

To try: content at 32, 48, 64, light and dark, 100 % and 150 %; narrow
windows (the right column stays clear of the name); a long name (cut, tip);
rename with `F2` and a second click (the box in the large font, on the name);
folders (no type); git states; deleted items struck; cut marks; drag and
drop on a folder row; back to details keeps the item at the top.

### Step 6 — list

Small pictures and names, down then across, scrolling **sideways**. Columns as
wide as their longest name (S18 made all equal; Explorer fits them, to do).
Sizes 16 to 32.

**Built** (2026-12-04):

| Where | What |
| --- | --- |
| `model/display.rs` | `Layout::List` (`list`), sizes 16, 20, 24, 32, second in the menu |
| `ownlist/geometry.rs` | `list`: the layout code's **across** flow, as many items to a column as the view's height holds; `sideways()`: the scroll that shows an item, puts it first, pages, is `scroll_x`; no scrolling down; tested |
| `ownlist/mod.rs` | **One width for every column**, the widest name of the listing (measured once per name as the listing grows, again for another folder or font), between 60 and 320 px: what the list view's own list mode does (one width for all), not a width per column (decided here: per column needs every name before a column to place it); rows as details' (compact or normal room); keys both ways (`Plan::step` across); a new folder starts at the left; a change of layout keeps the first item in sight |
| `ownlist/handler.rs` | The wheel a column a notch sideways; a rectangle past the left or right edge scrolls sideways; a cell (not a row) painted again on hover |
| `ownlist/paint.rs` | One column high: a column's items into one bitmap, then to the screen |
| `ownlist/rename.rs`, `tip.rs`, `access/` | The box on the name in its cell; the tip on a cut name; a list of named items, a cell off screen sideways said so |

Not done: the cost of measuring the names of a folder of 100 000 entries is
for a benchmark run.

To try: the list at 16 to 32, light and dark, 100 % and 150 %; a folder with
a very long name (columns at their limit, the name cut, its tip); the
arrows, `Home`/`End`, `Page Up/Down`; the wheel; a rectangle across columns
and past an edge; rename (the box in the cell); drag out, drop on a folder;
a large folder (columns follow as it is read); back to details keeps the item
in sight.

### What steps 4 and 6 had left

**Built** (2026-12-04):

| Where | What |
| --- | --- |
| `ui/viewmenu.rs`, `ui/tabtip.rs`, `ui/app/display.rs` | **The View button's tip**: the size and spacing ("48 px, compact"), and in a layout without a header the sort ("Sorted by modified, newest first"). The tabs' tooltip control serves it, its area moved to the button while the pointer is there; the text follows a change made while the pointer rests there |
| `ui/view/edgescroll.rs`, `ownlist/mod.rs` | **Files dragged to the list layout's left or right edge** scroll it sideways, as at the top and bottom of the other layouts (`Area::sideways`: the pointer's x, the speed still in items' heights); tested |
| `ownlist/mod.rs`, `paint.rs` | **The grid's selected name opens** whole when it needs more than two lines: the focused item, selected, its name drawn after the lanes over the cells below (to the window's bottom at most), in the selection's colour; a click there is on it; where it was is painted again when it moves. Not while renaming; a cut mark's colour is not shown on it; tested |

To try: the tip over the button in each layout, and after `Ctrl` + wheel with
the pointer resting on it; dragging files to the list's sides; a long name
selected in the grid, light and dark, then the arrows, a click on the cell
under it, scrolling.

### Later, each with its own plan

| What | Why later |
| --- | --- |
| Tiles | Last in V1's order; between details and grid. **Draft plan: [tiles-plan.md](tiles-plan.md)** (2026-12-04) |
| Grouping | Headings, folding, selection through headings, screen readers: designed in display-modes and tried in S18, but its own plan; the menu has its place for it |
| Thumbnails | Need S17 and their own design |
| Folder preferences, the column view | display-modes, order of work |

## Risks

| Risk | How the plan meets it |
| --- | --- |
| A layout that half works (a file action missing in the grid) | Rule 3; each step has the full check list of "What every layout must do" |
| Memory grows with each layout | Rule 4; compact details measured at each step, before and after visiting |
| Screen readers in a grid, never tried | Narrator at step 4, before content and list |
| The menu hides something users need every day (sort) | Sort stays on the header in details; the menu adds a way, takes none away |
| Two lists to keep | Rule 5: the legacy list gets nothing new |

## Decisions for you

| | Question | Leaning |
| --- | --- | --- |
| ~~M1~~ | **Decided** (user, 2026-12-04): drawn by us. The menu: drawn by us (pictures, size steps, stays open while trying) or a plain Windows menu (follows the system, less code, closes at each choice)? | Drawn by us: "a nice menu", and the look picker is the pattern |
| ~~M2~~ | **Decided** (user, 2026-12-04): as written. Order: the button with spacing first, then the layout code, sizes, grid, content, list (as above), or the grid earlier (before larger details)? | As above: V1's order, and the grid needs the sizes anyway |
| **M3** | Larger pictures: scale the system's lists as S18 did, S16 only if something looks wrong? | Yes |
| **M4** | The key that opens the menu until slice 17 sets keys | `Alt+V` |
| **M5** | Normal spacing: Explorer's normal by eye, or a number you give? | By eye, beside Explorer, at step 1 |
| **M6** | `y-plore.xml` attributes on `<list>` (`layout`, `size`, `spacing`), or a `<display>` element of its own? | On `<list>`: it already says how the list looks |
