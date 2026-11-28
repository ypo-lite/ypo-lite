# The file list's icon size — plan

Status: **noted, nothing built, nothing decided** (2026-11-29). A task of its
own, apart from git (`git-plan.md`). It came from the badge spike (S14,
`docs/spikes.md`), whose `I` key showed other icon sizes. The list's images
are described in `icons.md`, §2 and §3.

"Read in the code" below means just that. What is marked **to check** has not
been tried.

## Aim

Let the user choose the size of the icons in the **file list**, with or
without git. Proposed, to confirm:

```xml
<list icon-size="auto"/>   <!-- auto | 16 | 20 | 24 | 32 -->
```

`auto` (default) is today's behaviour. Changes apply live. A wrong value warns
and keeps the default.

Not in this task: the sidebar, folder tree, tabs, quick jump, path bar, git
panel and menus keep their sizes.

## Decisions to take first

| | Question | Notes |
| --- | --- | --- |
| **D1** | Are the numbers **screen pixels** or sizes **at 100 %**, scaled by the display? | In pixels, `16` at 150 % is smaller than `auto` (24 px). At 100 % values, `32` at 150 % is 48 px: another source of icons, and a badge of 24. **Leaning: at 100 %**, as `badge-size` and the widths are |
| **D2** | Which sizes? A list of values, or any number in a range? | A list is easier to check. Is 48 wanted? |
| **D3** | Do the git column's symbols grow too? | Today 10 px at 100 %, whatever the icons. Leaning: no, at first |
| **D4** | Anything but the setting (`Ctrl`+wheel, a menu)? | A change made in the app must be kept somewhere: the setting alone is simplest. Leaning: no |

## How it is today (read in the code)

* `ui/listimages.rs` holds **one image list for the process**, shared by every
  window's list (`LVS_SHAREIMAGELISTS`). Its size is the **system small image
  list's**, taken when it is made. It does not follow a window to a monitor of
  another scaling (`icons.md` says why).
* It holds, in slots: types' icons (copied from the system small list), glyphs
  drawn at the list's size, catalog file icons, files' own icons (added and
  freed by `ui/filecache.rs`), faded copies for deleted rows, and **git's 14
  overlays**.
* `ui/filecache.rs` asks for a file's own icon at `listimages::size()`; the
  worker is given the size with each request.
* The row's height is the control's, from the images and the font.

## What each part needs

| Part | Today | To do |
| --- | --- | --- |
| **Types' icons** (Windows style) | Copied from the system **small** list | **The main work**, see below |
| **A shortcut to a folder or document** | `fileicons::type_icon` copies the **small** list's image, then adds the arrow | The same new source: asked at a larger size it would be scaled up |
| **Programs, icons, other shortcuts** | `Icon::extract` at the size asked; the arrow too | Nothing known. To check by eye at each size |
| **Glyphs** (glyph style, folder looks) | Drawn at the list's size | Nothing known |
| **Catalog file icons** | `looks::image`, kept by file **and size** | Nothing known |
| **Badges** | `BadgeLook::side` scales `badge-size` by the icon's size | Check each size, see "Cases" |
| **Deleted rows** | `windows` fade by the control, or our faded copy | Our copies are made again with the rest |
| **Row height** | Follows the control | Change it live: **to check** |
| **Git column, panel** | Own sizes | Nothing (D3) |

### Where larger types' icons come from — to check

The system keeps image lists of several sizes; an icon's **index is the same
in all of them** (S14 relied on this for the large one). `listing/icons.rs`
gives the index, by type, without reading the file.

* **A. `SHGetImageList`** (`SHIL_SMALL`, `SHIL_LARGE`, `SHIL_EXTRALARGE`:
  16, 32 and 48 at 100 %), taking the exact size where there is one and
  scaling **down** the next larger otherwise (20, 24).
* **B. Extract** each type's icon at the exact size from where it comes from.
  Sharper for 20 and 24, more work, and finding a type's source without
  loading shell handlers is what S11 warns about.

A small spike, in the way of S11: for a set of types, **how sharp** each is at
20 and 24 (side by side with Explorer), and what A **costs** (memory, DLLs
loaded, slots taken in the shared lists). S14's pictures are not evidence: it
scaled with `DrawIconEx` from the large list only, and the user saw them at
its own settings.

## Changing the size while the app runs

Every image must be made again. Two ways:

1. **Keep the list's handle** and give it the new size
   (`ImageList_SetIconSize`, documented to empty the list). No list view ever
   holds a dead handle. **To check:** that each view then takes the new row
   height (S14 sent the font again), and that overlays can be set anew.
2. A new image list, given to every view, the old one destroyed **only after
   the last has the new one**. Windows are told of settings by posted
   messages, so there is a moment when some still hold the old one.

Leaning: 1.

In both, in one step, before anything paints:

* `listimages`: empty the type, glyph, file and faded slots, **and the
  overlays** (`overlays`, `drawn`): they are never freed today.
* `filecache`: drop every image and request (`filecache::clear` does for the
  program-icons setting).
* **An icon being read at the old size may arrive after the change.** The list
  would scale it into a slot and the cache would keep it, blurred, until the
  folder is left. A request needs to carry what it was made for (the size, or
  a number that changes with it), and a late one be dropped. **To check** what
  `ImageCache::loaded` does with a request it no longer knows.
* Every window: new row height, repaint. **Rows do not move**, so the
  selection stays; if anything reorders, it goes through
  `View::keeping_items`.

## Cases to handle and check

**Settings**

* No attribute; each value; a wrong one; the file removed or malformed while
  running (the app keeps what it had).
* `auto` to the same size in pixels as the setting before: nothing to redo.
* Changed together with `icons="windows|glyphs"`, `program-icons`, the catalog,
  the theme or git's look.

**Icons**

* Windows style and glyph style; a folder with a look (glyph, colour, file
  icon); a catalog icon still being read, or failed.
* Types: folder, no extension, unknown type, a type with no program, `.exe`
  with and without an icon, `.ico` with only small pictures, `.lnk` to a
  program, a folder, a document, with its own icon, broken.
* The shortcut arrow at each size.
* A drive's root; hidden and cut files; a network folder and files only
  online (types' icons only, as now).

**Git**

* `badge-size` 5 and 14 at each size (14 at 32 is a badge of 28); the three
  folder variants; the five edges, whose width grows with the icon.
* The question mark has a **hand-drawn 6 px form**: which sizes now give 6.
* Glyph and file-icon badges; `shape="none"`.
* Deleted rows with each `deleted-fade`.

**The list**

* Row height up **and down**; the scroll position; an empty folder; a folder
  still being read; 100 000 rows.
* A change **during a rename** (the edit box's place), a drag, an open menu.
* Selection, focus, type to find, page up and down. `filecache` asks which
  rows are on screen by the control's count per page: it must follow.
* Tips for long names and for renamed files.
* A narrow Name column with large icons.

**Windows and displays**

* Several windows and tabs at once.
* 100 %, 150 % and 200 %; two monitors of different scaling. The images stay
  **one size for the process**, as now; following each monitor is not part of
  this task.
* A change of the display's scaling while running.

**Memory** (S11: an image costs 1.1 KB at 16 px, 1.6 at 20, 2.4 at 24, 4.2 at
32)

* The cache's budget of 1024 images not in use is then up to about 4 MB at 32;
  decide whether the budget counts images or bytes.
* `--stats` before and after several changes of size: what is freed comes
  back.

## Tests

* Pure: the setting's values and warnings; the size in pixels each gives at a
  scaling; badge sizes at each.
* The real list **painted off screen** at each size, changing between them,
  with git's marks and deleted rows, and the selection checked after
  (`ui/view/tests.rs` has the means). A paint that is not tested is not known
  to work: an untested one crashed the app (`git-plan.md`).
* Those tests run without the app's manifest, so with the older common
  controls, and nobody sees them: **sharpness and row height need the live
  checks**.

## Steps

1. Decide D1 to D4.
2. The spike on types' icons (A or B). **Run by the user.**
3. The setting, and the size taken **at start only**: types' icons from the
   new source, everything else following.
4. The change while running.
5. The cases above, documentation (`icons.md`, the comments of
   `rsc/y-plore.xml`).

Step 3 can be used on its own if 4 proves costly.
