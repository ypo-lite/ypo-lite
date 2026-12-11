# Tiles, to build

Status: draft; nothing built; questions T1 to T6 are open. It follows the six steps of [`../design/display-views.md`](../design/display-views.md), which are built.
It does not repeat [`../design/display-modes.md`](../design/display-modes.md), where tiles are first described.

## In short

* **What a tile is:** the picture at the left, and beside it the name and one
  or two lines about the item (its type, its size), in a box of the same width
  for every item. Tiles go **across, then down**, and scroll down, like the
  grid. Sizes 32, 48 and 64. This is Explorer's *Tiles* view.
* **Where it sits:** between content and grid, in the view menu and in
  `y-plore.xml` (`layout="tiles"`).
* **Almost nothing new underneath.** The grid already gives the layout code
  its cells, the arrows both ways, the rectangle over cells, painting one lane
  at a time, the rename box and the tip in a cell, and a screen reader's list
  of named items. Content already gives the type's name (asked of Windows
  once per extension), the dimmed second lines, and git's state in words. A
  tile is a grid cell drawn the content way.
* **The lines come only from the listing** (name, type, size, date,
  attributes): no file is opened, no property handler asked, as the spec
  says.
* **Not in this plan:** grouping (its own plan, next), thumbnails.

## What a tile shows

```
 ┌──────────────────────────────────┐
 │ ┌──────┐  report-2026.xlsx       │
 │ │ pic  │  Microsoft Excel Worksheet
 │ │  48  │  24.6 KB                │
 │ └──────┘                         │
 └──────────────────────────────────┘
```

* The name on the first line, in the list's font, cut with "…" when too long
  (the tip shows it whole).
* Under it, dimmed as content's labels: the type, then the size. A folder has
  its type ("File folder") and no size.
* Git's state, where git is shown: in words after the type, as in content
  ("Microsoft Excel Worksheet · modified"), or as the badge on the picture
  only (T3).
* Selected, hovered, focused, dropped on, cut, deleted (struck): as in the
  grid, over the whole tile.

## Questions for the user

Each has the leaning that the steps below assume.

| # | Question | Leaning |
| --- | --- | --- |
| **T1** | Which lines under the name: *type and size* (Explorer's), *date and size*, or a choice in `y-plore.xml`? | Type and size, as Explorer; a choice later if asked |
| **T2** | How wide is a tile: a fixed width that grows with the size (about 250 px at 48, at 100 %), or tiles stretched to fill the window's width? | Fixed, as Explorer and as our grid; the empty room at the right stays |
| **T3** | Git's state: in words on the type line (as content), or only the badge on the picture? | In words, as content: the same code, and it reads without the badge |
| **T4** | The name on one line, or on two before it is cut? | One line, as Explorer; the tip shows the rest |
| **T5** | What a click picks: anywhere on the tile, or only the picture and the text (the rest of the tile starts a rectangle, as the grid does)? | Anywhere on the tile, as content's rows: a tile is a small row; a rectangle starts between tiles and after the last |
| **T6** | Sizes: 32, 48, 64 (the spec), or also 96? | 32, 48, 64 |

## Steps

Each step ends with clippy clean and the tests passing; the user checks each
live.

### Step 1 — the layout in the model and the menu

* `Layout::Tiles` (`tiles`), sizes 32, 48, 64 (default 48), between content and
  grid in `Layout::ALL` and the menu; a picture for the menu and the button
  (a glyph of the icon font, to pick by eye).
* `<list layout="tiles" size="...">` read and warned about as the others; the
  state file keeps the tiles' size like the others' (an older state file
  still loads).
* Tests as for the other layouts.

### Step 2 — the tiles' places

* The metrics: the tile's width (T2) and height (the picture, or three lines
  of text if taller, plus room); the grid's cells (`Cells`) with that width,
  so the layout code, the keys, pages, `Home`/`End`, the rectangle and the
  wheel (one lane a notch) work as in the grid.
* Inside a tile: the picture's place, the name's line, the two lines under
  it, as `ContentPlaces` does for content.
* The name's area for the rename box (one line, the list's font) and for the
  tip (cut on one line, T4); what a click hits (T5).
* Tested in the layout code and in a hidden window, as the grid was.

### Step 3 — painting

* `tile_card` in `ownlist/paint.rs`: the highlight over the tile, the
  picture, the name, the dimmed lines, git's words (T3), cut and deleted
  looks; one lane at a time, as the grid.
* Badges sized as in the grid. The pictures at 32, 48 and 64 come from what
  the grid already loads (no new image list size but 32, already used by
  details).

### Step 4 — the rest, and the docs

* Screen readers: the grid's list of named items (nothing new expected; to
  check with Narrator).
* The View button's tip says the sort (no header), as for the other layouts.
* `rsc/y-plore.xml`, the user manual, the roadmap.
* Memory measured: tiles at 64, then back to compact details.

## What to try at the end

Tiles at 32, 48, 64, light and dark, 100 % and 150 %; a narrow window (one
tile a lane); long names and long type names (cut, tips); folders; git states,
deleted items, cut marks; keys both ways, `Page Up/Down`, `Home`/`End`; a
rectangle; rename; drag out and drop on a folder tile; a folder of 100 000
entries; switching to and from tiles keeps the item at the top.

## Risks

| Risk | What we do |
| --- | --- |
| A type name much longer than the tile (some are) | Cut with "…", like the name; the tip shows the name only, as Explorer's |
| The type's name asked of Windows for many new extensions while scrolling a big folder | Already kept per extension (content); measured with the 100 000 entries run |
| Tiles look too much like content in a narrow window | Expected: at one tile a lane they are close; the difference is the fixed width and no right column |
