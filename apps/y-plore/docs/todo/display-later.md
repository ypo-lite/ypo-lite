# Display modes: not built

Specification kept from [`../design/display-modes.md`](../design/display-modes.md): grouping, the column view, thumbnails, the reference screens of Explorer, the spikes S16 and S17, and the open decisions. Tiles have their own file: [`tiles.md`](tiles.md). The layouts built so far are in [`../design/display-views.md`](../design/display-views.md).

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
before the new displays: [own-list.md](../design/own-list.md) (draft, to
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

### Later, each with its own plan

| What | Why later |
| --- | --- |
| Tiles | Last in V1's order; between details and grid. **Draft plan: [tiles.md](tiles.md)** (2026-12-04) |
| Grouping | Headings, folding, selection through headings, screen readers: designed in display-modes and tried in S18, but its own plan; the menu has its place for it |
| Thumbnails | Need S17 and their own design |
| Folder preferences, the column view | display-modes, order of work |
