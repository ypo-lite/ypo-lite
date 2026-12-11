# Display modes of the file list

What the layouts are (details, grid, content, list), density, what every layout must do, and the memory rules of a light display. How it was built: [`display-views.md`](display-views.md). Grouping, the column view, thumbnails and tiles are not built: [`../todo/display-later.md`](../todo/display-later.md).

"Read in the code" and "documented" mean just that. What is marked **to
check** has not been tried.

## Rules already decided (user)

* **y-plore never changes how a folder is displayed by itself.**
* The display is **per tab**.
* Later, a button may **store a preference for a folder**, and remove it.
* Thumbnails are **in the listing**, not a "peek" or a preview pane.
* Grouping is **the user's decision**; nothing is guessed. It is **designed
  with the layouts**, since it changes how the list shows and behaves.
* The display is chosen as **layout + size**, not as named presets (V2).
* Order: **larger sizes in details, then grid, then list and tiles** (V1).
* A **compact** density is wanted, as Explorer's.
* Thumbnail loading has **configurable levels**: in a folder with many
  pictures it is lazy, to limit memory.
* **y-plore writes no thumbnails to disk.** The user would have no control of
  such a cache.
* Details may have **bigger icons**, and information may be laid out **other
  than in columns**.

## Words

Choices that are easy to mix up, kept apart:

| Word | What it says | Values |
| --- | --- | --- |
| **Layout** | Where items go and what each shows | details, content, list, grid, tiles, columns |
| **Size** | The side of an item's picture, at 100 % | 16 … 256 |
| **Density** | The room around and between items | normal, compact |
| **Grouping** | The sections the items are put in | none, or by a key |
| **Picture** | What the picture is | the type's icon, a glyph or look, the file's own icon, a thumbnail |

So "thumbnails" is **not a layout**: it is a kind of picture that a layout may
show from some size up.

## The layouts

All **proposed**.

| Layout | An item | Order and scrolling | Sizes | Good for |
| --- | --- | --- | --- | --- |
| **Details** (today) | A row: picture, name, columns | Down; vertical | 16, 20, 24, 32, 48 | Work, sorting, git |
| **Content** | A full-width row: picture, name, and its information on one or two lines under or beside it, without columns | Down; vertical | 32, 48, 64, 96 | Reading about each item; bigger pictures in a narrow window |
| **List** | Small picture and name | Down, then the next column; **horizontal** | 16 … 32 | Many short names |
| **Grid** | Picture, name under it (two lines) | Across, then down; vertical | 48, 64, 96, 128, 192, 256 | Pictures, folders told apart by their looks |
| **Tiles** | Picture, name and one or two lines beside it (type, size) | Across, then down; vertical | 32, 48, 64 | Between details and grid |
| **Columns** | One list per folder level (S9) | Horizontal between levels | 16 … 24 | Moving through a hierarchy |

Explorer's "small icons" is not proposed: it is close to *list*.

A tile's lines come only from what the listing has (name, type, size, date,
attributes): no property handler, no file opened.

### Details and content

Details is **not tied to 16 px icons**: it gets larger sizes. Showing the
information **other than in columns** is proposed as a **layout of its own**,
*content* (Explorer's name for it; ours is open), because it differs in more
than looks:

* no column header, so it sorts as grid does (V5);
* each row is painted by us, whole;
* what a row says is arranged by what matters, and can include the git state
  **in words**, which has no column here;
* it remembers its own size.

To check in S15: whether the common control does it with the row painted by us
(row height from the images, the rename box and tips moved to the name).

**Columns is not like the others.** The others are ways to show **one
folder's listing**. Columns shows **several folders at once** and changes what
navigating means. See its own section.

## Density

**Compact** takes away room around and between items; it changes **no size,
no content and no behaviour**.

* Proposed: **normal** and **compact**, kept per tab with the layout, and
  meaningful in every layout (row height; the cells' margins in grid and
  tiles). The headings of groups follow it.
* **To check first, by eye:** the common control's details rows are tight
  already. Today's list may be close to Explorer's *compact*, and then the
  new work is the **roomier** normal. Which of the two a new tab has is V12.
* The control has no setting for the row height. To check in S15: images
  taller than the icon (padded; the overlays too), or rows of our own.
* The sidebar, tree and git panel are not covered (V10).

## What every layout must do

The list of what works today in details. A layout is not done until each line
works in it, or is written here as left out.

| Area | Must work |
| --- | --- |
| Selection | Click, `Ctrl`, `Shift`, rubber band, `Ctrl+A`; kept when the layout changes |
| Keyboard | Arrows **in two directions** in grid, tiles and list; page, home, end; type-ahead; `Enter`, `Backspace` |
| Files | Rename in place, context menu (mouse and keyboard), drag out, drop (empty space; folder rows are not built yet), cut shown faded |
| Opening | Double-click, middle click and `Ctrl+Enter` on folders |
| Listing | Virtual, 100 000 entries, first rows before the end, type-to-filter, hidden toggle, quiet refresh |
| Pictures | Windows and glyph styles, folder looks, catalog file icons, files' own icons (visible items only), shortcut arrow |
| Git | Badges, name colour, deleted rows (faded, struck through, **never acted on**) |
| Sorting | **A way to sort and to see the sort without a column header** (V5) |
| Looks | Light and dark, label tips, 100 / 150 / 200 % |
| Tabs | Layout, size, sort and place kept; moved with the tab to another window; restored with the session |
| Access | Keyboard only; screen reader as far as the control gives it |

What a layout without columns loses, and what stands in:

| In details | Elsewhere |
| --- | --- |
| Header: sort and its arrow | A *View* menu and keys (V5) |
| Date and size | Item tip; tiles' lines |
| Git status column | Badges and name colour only. With `badge` off, git states would not show: say so, or force nothing (V6) |

## What the code assumes today

Read in the code; each needs work whatever control draws the new layouts.

* **One image list per process, one size** (`ui/listimages.rs`). Per tab means
  two windows can show **two sizes at once**: one list per size in use, made
  on demand and freed after. This **replaces** the icon size plan's way of
  resizing the one list, and its single `<list icon-size>` setting becomes the
  default of new tabs (V3).
* **Git's overlays** live in that list and have its size; each size in use
  needs its own. The badge's side follows the icon's, which at 256 would give
  a badge of 128: a **largest size** is needed.
* **Which rows are on screen** (`ui/filecache.rs`) comes from the top index
  and the count per page. In icon view the control returns **0** and **the
  total number of items** ([documented](https://learn.microsoft.com/en-us/windows/win32/Controls/lvm-getcountperpage)),
  so as it is, it would ask for every file's picture. Visibility has to come
  from the items' rectangles.
* **A tab's place** is `ViewMemory.top`, a row index, restored with the same
  two messages. It has to become "first visible item" for every layout.
* **Custom draw** (name colour, ghosts, git column) is written for details'
  cells.
* **The picture cache** (`imagecache.rs`) already has no window and says it is
  meant for thumbnails too. Its budget counts **images**; with sizes up to 256
  it has to count **bytes**.

## The main technical question

Can the current virtual `SysListView32` do the new layouts, **with
grouping**?

**Grouping weighs the most.** The control has groups of its own
([`LVGROUP`](https://learn.microsoft.com/en-us/windows/win32/api/commctrl/ns-commctrl-lvgroup)),
but **not documented for our kind of list**. Ours is *virtual*
(`LVS_OWNERDATA`): it stores no item, only a count, and asks for each row as
it paints it. The documentation (read 2026-11-29):

* "[Grouping] is not available on controls that have the LVS_OWNERDATA style"
  and "Grouping is available in all views except list view"
  ([overview](https://learn.microsoft.com/en-us/windows/win32/controls/list-view-controls-overview),
  "Arranging List Items by Group");
* "LVM_ENABLEGROUPVIEW is not supported under the LVS_OWNERDATA style"
  ([the message](https://learn.microsoft.com/en-us/windows/win32/controls/lvm-enablegroupview));
* yet `LVGROUP.cItems` is "Read-only in non-owner data mode", which suggests
  the control has a way of its own for owner data. Community articles reach it
  through the undocumented `IOwnerDataCallback` (way A). Not tried.

So, even with the control's groups, the **list** layout would have none
(documented).

The ways to have sections, all **to check**:

| Way | For | Against |
| --- | --- | --- |
| **A.** Native groups on the virtual list through `IOwnerDataCallback` | Keeps the control | **Undocumented** interface; may change with Windows |
| **B.** A list that is not virtual, with `LVGROUP` as documented | Documented | Every entry inserted into the control: time and memory at 100 000; the list's code changes anyway |
| **C.** Headings as rows of our own in the virtual list | Simple in details and content | A heading takes **one cell** in grid, tiles and list, so it does not serve them; every row number has to skip headings; selection must be kept off them |
| **D.** A control of our own | Sections, density, content rows and grid are all ours to draw, one behaviour everywhere | Everything below to write and keep |

About the control as a whole:

* **For it:** selection, keyboard, rubber band, rename, tips, accessibility
  and virtual lists come with it, and `LVM_SETVIEW` changes the view live. S3
  has the switch between details, list and small icons.
* **Doubts, all to check:** whether **tile view** works with owner data
  (`LVM_SETTILEINFO` is documented as unsupported there; per-item lines might
  come through the item's `cColumns`, or tiles may have to be drawn by us);
  how icon view with owner data behaves at 100 000 items; control over
  spacing and two-line names; the dark theme; large overlays.
* **Against our own control:** everything in "For it" would be ours to write
  and keep, including a UI Automation provider. Its cost is not estimated.

**Proposed:** decide **neither way beforehand**. With grouping, compact and
content rows wanted, a control of our own is a real candidate, no longer a
last resort. Build both trials (S15, S18) and choose on what they show. One
control for every layout is preferred over two that must behave alike.

What does not depend on the choice: the sections' model, the per-tab display
value, images by size, and where pictures come from.

## One list or two, and what the app asks of it

The user's questions (2026-11-30): do the new layouts work with drag and drop,
the menus and the other integrations; do we keep today's list and switch to
the new one for some features, or does the new one do everything, with memory
still low?

### What depends on the list today

Read in the code: `ui/app.rs`, `ui/app/` and `shell/` **name no list view
message**. The app asks the list view's module (`ui/view.rs`) through its own
methods (selected paths, the row at a point, rename, and so on). The control
is spoken to there (and in `ui/filecache.rs`): about 20 messages sent and 11
notifications received. So a new control goes **behind the same module**.

**Nothing below was tried with S18.** "Same" means the code works from paths
or from the listing, not from the control.

| Feature | What the new list must do |
| --- | --- |
| File operations, clipboard | Same (paths) |
| Own menu, shell menu in its helper | Same; the list gives the paths and where the menu opens, and needs the right click's selection rules |
| Drag **out** | Same drag; the list must **see it start** (a press and a move), so a press on a selected item must not drop the selection until the button is released. Not in S18 |
| Drop **in** | Same drop target; the list gives what is under the pointer, scrolls near an edge, and may light a folder (not built today either) |
| Watcher, refresh, filter, hidden files | The listing is the same; the selection and the focus must be carried over **by item**, as today |
| Files' own icons | Needs the visible items: the layout code has them |
| Git badges, faded and deleted rows | To paint ourselves (S15's content rows did it with overlays) |
| Git status column | A column of the header, painted by the existing drawing code |
| Open (Enter, double click, middle click) | To add |
| Rename | Done in S18 but for writing the name and its errors |
| Tips for long names | **To write** |
| Columns: sideways scroll, reorder, kept widths | **To write** (the header control gives part) |
| **Screen readers** | **To write**: a UI Automation provider. Today the control gives it for free. Not looked at |

### One list (decided, V26)

**One list for every layout, replacing today's** (user, 2026-12-01, after
S19). Not two:

* every feature above, and each one to come, would be built and checked
  **twice**;
* keyboard, selection and headings would **behave differently** from one
  layout to another;
* two lists to switch between cost state to carry over at each switch.

On the way, both can exist **while the new one is built** (a cargo feature or
a hidden setting). Today's goes when the new one passes **today's live
checks**, details first. If it cannot (screen readers above all), the choice
is made again, with what was learnt.

**Screen readers: spike S20, run 2026-12-01**
([spikes.md](../spikes.md), "S20"). In windows never shown, a UI Automation
client gets from our compact details list what it gets from today's: rows,
cells, column names, selection, the announcement of a newly selected row.
**Measured** (user, 2026-12-01): with a client attached ours stays within
0.2 MB of today's, even after it walked 100 000 rows, and the walk took it
about 14 s against 26 s on today's. With **Narrator** both lists give the same
result (user; checks not recorded one by one). Groups, the other layouts and
asking for the selection with 100 000 rows selected are not tried.

### A light display (required)

**The user's requirement** (2026-11-30): the new displays are nicer, and close
to Explorer, but **the user must still have a choice that is very low on
memory, and still nice**. Whether "one list" holds depends on whether it can
give that.

**Proposed: a light display** (V27), with a budget it is held to:

| What costs | In the light display |
| --- | --- |
| Pictures | Small ones, **shared**: types' icons or the app's glyph style. No thumbnails, no files' own icons |
| The painting buffer | **One row high**, reused for each row, as the sidebar does |
| Per item | The selection as a bit; the order the listing already has |
| Rich things (large images, larger fonts, grouping's tables) | Made only when a display that needs them is shown, and **freed on leaving it** |

The buffer is the one to watch. S18 makes one **as large as the window** at
each paint: by arithmetic, about 3 MB for 880 by 900 and **33 MB for a
maximized 4K window** (whether it stays in the working set once freed is not
measured). One row of 880 by 28 is about 0.1 MB, one of 3 840 by 42 about
0.6 MB.

**The test** (spike S19, **written 2026-12-01, to run**;
[spikes.md](../spikes.md), "S19"): the same real folder and 100 000 entries,
in today's list and in a list of our own set up as above, same window size and
scaling, private working set after the first paint, after scrolling through,
and after `F9`, with each page's paint timed. **Run by the user.** The bar
(user, 2026-12-01): at most **1 MB** above today's list in an ordinary folder,
100 000 entries judged apart; compact details first.

**Measured** (user, 2026-12-01): the light list is **within 0.01 MB of
today's** in a folder of 244, and within 0.1 MB at 100 000 entries, and it
paints no slower. So **memory is no reason for two lists**. By hand, the user
finds its look and feel good, and faster than today's at 100 000 entries. Not
settled by it: screen readers, and what the
missing features and a visit to a richer display would cost. The process's
counters do **not see** the painting buffer, whatever its size: the
arithmetic above stays unmeasured. The row buffer is kept: it asks Windows for
much less, and was not slower.

* Ours close to today's: **one list**, the light display being one of its
  settings.
* Ours clearly heavier, with no cure: **keep today's control as the light
  display**. It would then have fewer features (no content layout, no groups
  as wanted), and what acts on files would still be built and checked on both.

### Memory

What follows describes S18 **as it is**, not a light display. An earlier
version of this section said nothing in a list of our own asks for much more
memory: that went too far, the painting buffer of a large window does.
Nothing is **measured** in the app:

* S18 keeps about 17 bytes per item (where it is in the sections, both ways,
  and whether it is selected); 9 with smaller numbers: under 2 MB at 100 000
  items. The virtual control keeps next to nothing per item.
* Nothing is kept per line or per cell: places are worked out.
* S18 makes a bitmap of the window's size **at each paint** and frees it
  (about 3 MB for an 880 by 900 window): to compare with the control's own
  buffering, and perhaps to paint in strips.
* The 14 MB S18 added at 100 000 rows includes **a second copy of every
  name**, which the app's listing would not need.
* Pictures are the large part, and cost the same with either control.

To measure with the app's listing and `--stats`, against today's figures,
**before** today's list is removed.

## Sizes and memory

A picture of side *s* pixels takes about *s*² × 4 bytes (S11 measured 4.2 KB
at 32).

| Side in pixels | One picture | 100 | 1 000 |
| --- | --- | --- | --- |
| 48 | 9 KB | 0.9 MB | 9 MB |
| 96 | 36 KB | 3.5 MB | 35 MB |
| 144 (96 at 150 %) | 81 KB | 8 MB | 79 MB |
| 256 | 256 KB | 25 MB | 250 MB |
| 384 (256 at 150 %) | 576 KB | 56 MB | 563 MB |

* **Types' icons and glyphs are shared**: a grid of any folder is cheap with
  them.
* **Thumbnails and files' own icons are per file.** What is on screen is
  bounded by the window's area (about 4 bytes per pixel the pictures cover:
  a few MB, more on a large 4K window). What grows without limit is what is
  **kept** after scrolling: it needs a budget in bytes, freed on leaving the
  folder as now.
* The target of under ~10 MB was set for the details list. A grid of
  thumbnails will not fit in it. It needs **its own target** (V8).

## Choosing the display

Proposed:

* A **View button** at the bar's right with a menu: the layouts, the sizes of
  the current one, *Sort by*, *Show hidden files*.
* Keys: one per layout (V4), and `Ctrl` + wheel (or `Ctrl` `+` / `-`) for the
  size within a layout. The wheel **never changes the layout**: Explorer does,
  and it is easy to do by accident.
* `y-plore.xml` says what a **new tab** starts with.
* A tab keeps its layout when it **navigates**. A duplicate or a tab opened
  from it starts with the same.
* Each layout **remembers its own size** in the tab, so going to grid and back
  returns to the same sizes.

Folder preferences (the button that stores) are a later step. Only what they
would hold is fixed now, so the state kept per tab is **one value**: layout,
size per layout, density, sort, grouping. It can be stored per folder later
without a change of shape.
