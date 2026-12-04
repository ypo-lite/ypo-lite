# Display modes of the file list — specification (draft)

Status: **draft, nothing built, some decisions open** (2026-11-29). The steps
that bring it into the app: [display-plan.md](display-plan.md) (2026-12-03). It takes
up improvements 2, 3 and 4 (grouping) of [improvements.md](improvements.md),
takes in the [icon size plan](icon-size-plan.md), and looks again at the column
view (spike S9). Dual pane (5) and the advanced git tools are **not** part of
it; where a choice here would close a door for them, it says so.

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

## Grouping

The entries of a folder shown in **sections**, each with a heading.

### What it groups by

Proposed, all from what the listing already has:

| Key | Sections |
| --- | --- |
| Name | First letter; digits and other signs apart |
| Type | One per type; folders are one |
| Modified | Today, yesterday, earlier this week, last week, earlier this month, last month, earlier this year, older |
| Size | Ranges (to set); folders: V19 |
| Git state | Conflict, changed, staged, new, ignored, clean (in a repository only) |

Grouping is **apart from sorting**: the group key says which section an item
is in, the sort orders the items **inside** it.

### The model

Whatever draws it, the listing gives **one shown order** and a **table of
sections** (title, first item, count, folded). It has no window and reads no
disk, so it is unit tested, and it can be designed before the control is
chosen.

### Behaviour (proposed)

| Case | Proposed |
| --- | --- |
| Headings | Title and count. **Not items**: never part of the selection or of a file operation |
| Folding | A section can be folded. Folded items are **not selected** and nothing acts on them: folding unselects them |
| `Ctrl+A` | Every item in the sections not folded (V16) |
| Click on a heading | Selects its items; its arrow folds |
| Arrows, page, `Shift` | Cross sections as one list. In grid, down from a short last line goes to the nearest item of the next section |
| Type-ahead | In the shown order, folded items skipped |
| Type-to-filter | Sections left empty are not shown; counts are of what is shown |
| Folders | **Decided** (user): in the same sections as files; no sections that only part folders from files. Their place inside a section is a setting ("Where folders go"). By type, folders are a type. By size they have none (y-plore computes no folder's size): they are in *No size* |
| A rename, a new file, a change on disk | The item may **move to another section**. Selection and focus follow it; the view scrolls to it only for what the user did |
| A folder still being read | Items arrive **in the middle**, not only at the end. Today's rule that added batches need no care for the selection no longer holds |
| Dates | Ranges are worked out when the folder is listed or sorted, in local time, not while it sits on screen |
| Deleted rows (git) | In the section their own data gives; where there is none (size, date), to design |
| 100 000 entries | Sections are worked out with the sort; to measure |

Kept per tab with the layout: the key, its direction, and the folded sections
(folded ones perhaps only while the tab is in that folder, V17).

## The reference: Explorer's screens

From five screenshots by the user (2026-11-29; Windows 11, dark theme, grouped
by date modified, sorted by it, newest first). The user wants **this look and
feel** for content and grouping; S15's content rows and groups are not it.
This section replaces what the sections above and below propose where they
differ. What a still picture cannot show (keyboard, clicks, scrolling, a
narrow window) is **not known**.

### Group headings, details

* A heading is a **light row**: a fold chevron at the far left, then the title
  in a larger font. About **as high as an item's row**, with no extra room, no
  line and **no count**.
* The items are **indented** under the title, and an item's highlight starts
  after the chevron's place. Together it reads like a tree.
* The highlight stops at the end of the last column. The column header stays
  above the groups.

### Group headings, other layouts

| Layout | What shows |
| --- | --- |
| Icons (grid) | Chevron and title on a line of their own; each group starts a new line of cells |
| Small icons | The same, over wide cells with a 16 px icon and the name, across then down |
| Content | The same headings between its rows |
| **List** | **Groups side by side**, each starting a new column, its title **above** it; no chevron is shown; the view scrolls sideways |

So Explorer **does** group its list view, which S15's ways A and B cannot do.

### Content

* Rows over the full width, **thin separators** between them, inset at both
  ends; a 32 px picture or so.
* Left: the name in a larger font; under it *Type:* and its value.
* Right, **starting at the same place in every row** (about two thirds
  across): *Date modified:* with its value, and *Size:* under it. These are the
  "fake columns": aligned, **labelled**, no header.
* A folder has its name and date only; its row is as high as a file's. Some
  files show no *Type* line.

### Headings with the keyboard (user)

* **Decided:** a heading **takes the focus** as up and down move through the
  list.
* **Decided:** while it has the focus, **all its items are selected**.
* **Decided:** **left and right fold and unfold** it.

This replaces, in "Behaviour (proposed)" above, headings that are never part
of the selection and that arrows cross. What follows from it:

* A heading is still not a file, but with the focus on it **`Delete`, copy,
  cut and drag act on every file of its group**. The status bar's count of
  selected items shows how many.
* The **focus can be on something that is not a file**: rename, open and the
  context menu need a rule there.
* Folding the focused heading: by V25 its items are then unselected, so that
  nothing acts on what is not seen (as V16).
* Left and right fold only **on a heading**; on an item of a grid they move
  between items.

Proposed, not said by the user: a click on a heading gives it the focus; its
chevron or a double-click folds; headings scroll away with their rows. To
design: `Shift` and `Ctrl` across headings.

### Where folders go

A setting (user). Grouped, it applies **inside each section**; without
grouping, to the whole list.

| Value (proposed) | Folders are |
| --- | --- |
| `first` | Before the files, in both directions. **y-plore today** |
| `with-sort` | Before the files ascending, after them descending: what the user's screenshot of Explorer shows, sorted by date, newest first |
| `mixed` | Among the files, wherever the sort puts them |

By name, `first` and `with-sort` differ only in descending order. (V24)

### Small icons

The layout table above left Explorer's *small icons* out as close to *list*.
It is not the same: it goes across then down and scrolls **down**. Whether it
is wanted is V21.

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

## Column view

**S9's results were good** (user, 2026-11-29; the checks were not recorded one
by one). It is a very different display, **its own phase after** the layouts
of one listing, with its own design. It was tried alone. In the app, these
have no answer yet:

| Question | Why it matters |
| --- | --- |
| What is the **tab's folder**: the focused column's, or the deepest shown? | Breadcrumb, tab title, tree, "paste here", new folder |
| What do **Back / Forward** do? | Each ← → would fill the history |
| Selection | S9 keeps a chain of selections; file operations take the focused column's |
| One listing and one watcher **per column** | Today a window has one of each |
| Git | Several folders of one repository at once; badges only |
| Filter | The focused column, presumably |
| Details of a selected file | S9 has a panel for it. With thumbnails it comes close to the preview pane that is **not** wanted |
| Dual pane, later | Columns in one pane of two is very narrow |
| Grouping | Proposed: none in columns |

### With the Folders view of the sidebar

The user's doubt: the two might not go together. Both show the hierarchy. Not
tried. The ways:

| Way | What happens | Concern |
| --- | --- | --- |
| **Both, as they are** | The tree follows the focused column, as after any navigation; a folder chosen in the tree rebuilds the columns down to it | Redundant, and takes width. Each ← → moves the tree's mark: it should follow after a pause, as S8's did, and must not list more than it does now |
| **The tree not offered in columns** | A columns tab shows *Places* only | The sidebar's view belongs to the window, the layout to the tab: changing tab would change the sidebar **by itself** |
| **Columns replace the tree** | The columns are a way to browse in the sidebar's place | The same concern, and a bigger one |

**Leaning:** the first. Nothing is hidden by itself, and the user closes what
they find redundant. To judge in a mock-up in the app's frame, in the column
phase.

## Thumbnails

A step of its own, after the grid. What improvement 3 asks of an analysis
stays.

### No cache on disk (decided)

y-plore writes no thumbnail to disk. What it keeps is in memory, and goes with
the folder as files' own icons do. So a folder seen again is decoded again:
S17 has to show that this is quick enough. A thumbnail **embedded in a file**
(JPEG EXIF) is not a cache. The **Windows** thumbnail cache is not ours
either: **not used for now** (user). To look into later: using it, and perhaps
writing into it or cleaning it. Writing there would change the decision above,
so it would be decided anew.

### Loading levels

Loading is **always lazy** in this sense: what is on screen comes first, on a
worker, and the list never waits. The level says what happens to **the
rest**. **Two levels** (decided, user); the figures are proposed:

| Folder | Read | Kept |
| --- | --- | --- |
| Up to *N* pictures (default 100) | Visible first, then all the others quietly | All, while the folder is shown |
| More than *N* | Visible, and about a screen ahead | Those near the screen; the farthest are dropped first, within the budget |

* **A memory budget in bytes comes before the levels.** A count alone does not
  bound memory: 100 pictures are 3.5 MB at 96 px and 56 MB at 384. When the
  budget is full, a small folder behaves as a large one.
* The count is of files whose **extension** can have a thumbnail: no file is
  read to count. It is known when the listing ends; until then only what is
  visible is read.
* Sketch of the setting, to confirm (V14):
  `<thumbnails keep-all-up-to="100" memory="32"/>` (memory in MB; 32 is a
  placeholder until S17).
* **The levels change loading only, never the display** (the first rule): a
  folder of 10 000 pictures looks like one of 10.

### The rest, in short

* **Only in the layouts and sizes where the user turned them on** (V9), never
  by folder content. This choice is the explicit request that the main
  design's "never opens a file to show it" asks for; that rule then needs
  rewording there.
* **No shell thumbnail provider.**
* **Decoding with Windows Imaging Component**: JPEG first (embedded EXIF
  thumbnail, reduced-size decode), then PNG. To check: DLLs, memory, time,
  and whether it belongs in a **helper process** as the shell menu does
  (decoders read untrusted files).
* Visible items only, cancelled on scroll and on leaving, limits on file size
  and dimensions, nothing read on network places or for files that are only
  online.
* The type's icon shows until the thumbnail is there, and stays if there is
  none. The cell's size does not change.
* To design: how git badges and the shortcut arrow sit on a picture, and
  pictures that are not square.

## Decisions to take

| | Question | Leaning |
| --- | --- | --- |
| ~~V1~~ | **Decided:** details sizes, then grid, then list and tiles. Where *content* goes in that order is V18 | |
| ~~V2~~ | **Decided:** layout + size | |
| **V3** | Sizes **at 100 %** or in pixels (was D1)? | At 100 % |
| **V4** | Keys. `Ctrl+1…8` for layouts, or something else? | To be set with slice 17 (configurable shortcuts) |
| **V5** | Sorting without a header: View menu only, or a sort control always in sight? | View menu; the status bar says the sort |
| **V6** | Git outside details: badges and name colour only? | Yes; nothing is turned on by force |
| ~~V7~~ | **Decided:** the column view later, after these layouts. How it goes with the Folders view is for that phase | |
| **V8** | Memory target for a grid with thumbnails | To set from S15 and S17's figures |
| **V9** | How thumbnails are turned on: a switch of the tab, or one setting for every grid from a size up? | A switch of the tab, off by default |
| **V10** | Does the git panel, and the sidebar, keep their own sizes (was "Not in this task")? | Yes |
| **V11** | The git column's symbols grow with the details' size (was D3)? | No, at first |
| **V12** | Density: per tab or one setting? What does a new tab have? | Per tab; new tabs as set in `y-plore.xml`, by default as today looks |
| ~~V13~~ | **Decided:** the Windows thumbnail cache is not used for now; looked into later | |
| **V14** | Two levels: **decided**. Open: the default count and budget | 100; budget from S17 |
| ~~V15~~ | **Decided:** folders in the same sections as files, first in each | |
| **V16** | `Ctrl+A` with folded sections: only what shows? | Yes: never act on what is not seen |
| **V17** | Which grouping keys; are folded sections remembered? | Name, type, modified, size first; git state later. Folds forgotten on leaving the folder |
| **V18** | When does *content* come in the order of work? | After the grid |
| ~~V19~~ | **Decided:** grouped by size, folders are in *No size* | |
| ~~V20~~ | **Decided:** *content* is a layout of its own | |
| **V21** | *Small icons* too? **Open** (the user showed it so that we know of it) | Not in the plan for now; look again once the grid exists |
| ~~V22~~ | **Decided:** where folders go is **a setting** (see "Where folders go") | |
| ~~V23~~ | **Decided:** no count beside a heading's title | |
| **V24** | The setting's values and default; one for the app, or per tab | `first` by default, one for the app |
| **V25** | A **folded** heading with the focus: are its hidden items selected? | No: it selects nothing |
| ~~V26~~ | **Decided:** one list for every layout, replacing today's (user, 2026-12-01, after S19). Today's stays until ours passes its live checks, screen readers included (S20) | |
| **V27** | The light display: what it is, and its budget | Compact details (and compact list), shared small pictures; budget: today's list + **1 MB** at most in an ordinary folder (agreed) |

## Spikes

Run by the user. Each ends in a table of checks and a stated result in
[spikes.md](../spikes.md).

### S15 — one list, every view (`s15-views`)

**Decides, with S18:** common control or our own. Do it first.

**Written (2026-11-29); the live run is left.** What the control answered in a
window never shown is in [spikes.md](../spikes.md), "S15". In short, on this
machine: tile view is accepted; way A makes groups and folds them; the **list
layout shows no headings** with the control's groups; way B is **ruled out**
at 100 000 rows (7 s to make, 35 s to change to grid, debug build); row
heights follow the images up and down; what is on screen can be found from the
rectangles. Open: wrong rectangles with A right after details → content, and a
0.6 s first jump with A grouped by date. Looks, keyboard and mouse are not
tried.

The app's list control over a **real folder** (read only), switched live
between details, list, icon and tile views. Keys for the picture's size (16 to
256), spacing, one or two name lines, light and dark. It also draws made-up
git badges and ghost rows, and fades some as cut.

To answer:

1. Does tile view work with owner data, with lines of our choice?
2. Icon view: selection, rubber band, two-way keys, type-ahead, rename box,
   tips, long names, resize and rearrange.
3. How to know the visible items in each view, and whether it is fast enough.
4. Does switching keep selection, focus and the first visible item?
5. 100 000 entries: scrolling, `Ctrl+A`, memory.
6. Row height up **and down** in details, changing live.
7. Dark theme, badges as overlays at large sizes, custom draw in each view.
8. **Sections**, ways A, B and C: in which views each works, with folding,
   selection and keyboard; for B, time and memory at 100 000.
9. **Content rows** painted by us, with the rename box and tips in place.
10. **Compact and normal** row heights and cell margins, next to Explorer's.

### S18 — a list of our own (`s18-owngrid`)

**Decides, with S15.** It was "only if needed"; grouping makes it needed. Its
target is "The reference: Explorer's screens": details with groups (the
standalone header control could give the columns: to check), content, grid,
and the list layout's side-by-side groups. A
trial of **the risky parts only**, on a real folder (read only), with our
painter: all of them from one layout code, sections with folding,
compact, virtual scrolling at 100 000, selection with mouse (rubber band too)
and keyboard, type-ahead, a rename box, dark theme.

To report, beside S15's results: what behaves worse than the common control,
the code's size, paint time and memory. **Accessibility** is read about and
tried far enough to say what a provider for a virtual, grouped list asks for.
Drag and drop and tips are not in the trial: their cost is stated.

**Stage 1** (details, content): "the feeling is good" (user, 2026-11-30).
**Stage 2** (grid, list): "globally good" (user, 2026-11-30); its rename fix
is approved (user, 2026-12-01). How groups behave
in the grid and the list, agreed with the user for it, is in
[spikes.md](../spikes.md), "S18". All four layouts come from one layout code.

### S16 — pictures at larger sizes (`s16-sizes`)

**Decides:** where types' icons come from. It is the icon size plan's spike,
widened to 256.

`SHGetImageList` (16, 32, 48, 256) with scaling down for the others, against
extraction at the exact size. To look at: sharpness at each size next to
Explorer, **icons without a 256 picture** (known to come back small in a
corner of the large one: to check), shortcut arrow, glyphs and folder looks at
256, badge sizes, memory and DLLs.

### S17 — decoding thumbnails (`s17-thumbs`)

**Decides:** formats, engine, in process or helper, V8. No window, as S11. On
a folder of pictures **the user gives**.

Per method (EXIF thumbnail, reduced-size decode, full decode and scale): time
per file and per screenful (with
no disk cache, that is the wait at each visit), peak and kept memory, DLLs loaded,
orientation, failures on damaged and very large files, and how quickly a
cancel takes effect. It can wait until the grid is decided.

### Later

* **Columns in the app's frame**, in the column phase: a mock-up of where the
  tab's folder, breadcrumb, history and the Folders view go, more than a code
  spike.

## Order of work (proposed)

The control is chosen (V26). How our list gets into the app, which comes
before the new displays: [own-list-plan.md](own-list-plan.md) (draft, to
review).

1. S15, then S18; **the control is chosen** on both.
2. S16.
3. This document goes from draft to decided; a slice plan follows.
4. Build: the per-tab display value and its state; several image sizes; the
   chosen control or the changes to today's; details sizes and density; grid;
   content; list and tiles. **Details sizes wait for the choice of control**,
   so that work specific to it is not done twice.
5. Grouping. Its needs are part of the choice in step 1 and of the design from
   the start; when it is built can still change.
6. S17, the thumbnail design, then thumbnails.
7. Folder preferences. Columns.
