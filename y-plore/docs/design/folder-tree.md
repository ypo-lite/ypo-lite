# y-plore — the folder tree and the file list: where the data lives

Status: **design agreed** (2026-11-26, the user's answers folded in),
the 6 steps of §6 built (2026-11-26, live checks pending).
Follows phase 4, slice 15 (D13, the Folders view
of the sidebar, built in step 30 "folder, first try"). All questions
answered (§7).

## 1. How it works today

### 1.1 The file list (the right pane)

| What | Where | Owner |
| --- | --- | --- |
| The data: one `Listing` per window | `src/listing/mod.rs` | `View` (`src/ui/view.rs`), one per window |
| The control: a `SysListView32` with `LVS_OWNERDATA` | `src/controls/list.rs` | `FileList` inside `View` |
| The reading: one thread per request, batches posted back | `src/listing/lister.rs` | `Lister` inside `View` |

* **`Listing`** is compact: one UTF-16 arena for all the names (each
  NUL-terminated) and a fixed **32-byte `Entry`** per item (time, size,
  attributes, icon index, offset and length of the name), plus `order:
  Vec<u32>` that sorting and filtering permute (names never move).
* **The control holds no data.** It is a *virtual* list view: it is told
  only how many rows there are (`LVM_SETITEMCOUNT`), and asks for the text of
  a cell when it paints it (`LVN_GETDISPINFOW`). `FileList::on_dispinfo`
  answers with a **pointer into the arena** for the name (no copy) and
  formats the date or size into one reused buffer. The control keeps only
  the selection and focus state per row.
* So, for a folder with **100 000 files**, the data is in memory **once**:
  about 3.2 MB of entries, ~4 MB of names (20 characters on average), 0.4 MB
  of order: ~8 MB, and the control adds nothing per row except its state
  bits. This is already "the list in memory, the component filled only
  with what it shows".
* **Tabs do not keep listings.** A tab in the background keeps only its
  `ViewMemory` (selected names, top row, filter). Showing it re-lists its
  folder (`View::show` drops the old `Listing`). One listing per window,
  never one per tab.

Nothing to change here.

### 1.2 The folder tree (the sidebar's Folders view)

| What | Where |
| --- | --- |
| The pure tree (no window, no disk, unit tested) | `src/tree/mod.rs` (`Tree`, `Node`) |
| Painting, clicks, keys, the listing worker | `src/ui/sidebar/mod.rs` (`Sidebar::tree`, `list_folder`, `tree_listed`) |
| The roots (Home, drives, WSL) | `tree_roots()` from the places worker's `SHARED` |

* **One `Tree` per window** (`Sidebar::tree`), not per tab, not per process.
* A `Node` holds `name: String`, **`path: String` (the full path)**, `kind`,
  `parent`, `children: Vec<usize>`, `load`, flags. Nodes live in a slab
  (`Vec<Node>` + a free list).
* **Lazy**: a folder is listed only when expanded, on a thread of its own
  (`complete::subfolders`, posted back as `WM_TREE_LISTED`). The listing
  keeps **all** the subfolders, however many.
* **Reveal with ghosts** (from spike S8): the current folder is shown by
  opening its ancestors **without listing them**: each level not opened yet
  shows only the folder on the path and a grey *"… show all folders"* row.
* **Freeing**: folding a folder frees everything under it; the levels a
  reveal opened are folded and freed when the next reveal goes elsewhere.
  Closing a tab does nothing directly.

### 1.3 Problems found

| # | Problem | Where |
| --- | --- | --- |
| P1 | The reveal shows ghosts instead of the siblings: the user must click "… show all folders" on each level. | `Tree::reveal` |
| P2 | Each paint, and each mouse event that needs to know "what is row N", copies **every** row of the sidebar (§1.4). | `Sidebar::rows()` and its 9 callers |
| P3 | Merging a listing into a level is O(n²), and nothing limits n: a folder with 25 000 subfolders freezes the window. | `Tree::listed` |
| P4 | Finding a node is a linear scan over all nodes, lower-casing each path (`key()` allocates) at each comparison. | `Tree::listed`, `reveal`, `find` |
| P5 | Every node stores its full path: the parent's path repeated in each child. | `Node::path` |
| P6 | One tree per window: two windows list and hold the same folders twice. | `Sidebar::tree` |
| P7 | `subfolders` → `Vec<Folder{String}>` → `Vec<String>` → nodes: three copies of each name on the way in. | `sidebar::list_folder` |
| P8 | A folder created or deleted on disk is not seen until it is folded and opened again. | — |

### 1.4 P2 in detail

The sidebar has no list of rows kept somewhere: whenever it needs one, it
**builds it**. `Sidebar::rows()` (`ui/sidebar/mod.rs:687`) returns a fresh
`Vec<Row>`; in the Folders view, for **each visible row of the tree** (every
folder whose parent is open, not only those on screen) it makes a
`NodeRow { name: node.name.clone(), path: node.path.clone(), … }`: two heap
allocations and two string copies per row. In the Places view it clones
each `Place` the same way.

Who calls it:

| Caller | When | Uses |
| --- | --- | --- |
| `paint` (806) | every repaint (hover change, scroll, focus, a listing arriving…) | the ~30 rows on screen (`skip(first).take(visible)`) |
| `drop_over` (1286) | **every mouse move while files are dragged over the sidebar** | one row |
| `drag_row` (1096) | every mouse move while a shelf row is dragged | the shelf's range |
| `button_down`, `button_up`, `middle_up`, `right_up`, `activate` | each click | one row (`.get(index)` or `.into_iter().nth(index)`) |
| `shelf_zone` (1319) | every move of a drag | one row |

So the cost is proportional to the **whole open tree**, paid to use one row
or the ~30 on screen. Small today (a few hundred rows: microseconds), but
with `C:\Windows\WinSxS` open (~25 000 folders) a paint allocates ~50 000
strings (~3 MB, freed right after), and a drag over the sidebar does that
at every mouse move. Nothing is kept, so it is not a leak: it is CPU and
allocator churn, and the paint gets slower with every folder opened.

**The fix: keep the rows on screen, built once.** The sidebar keeps a
`screen: Vec<Row>` of **only the rows on screen** (~30 rows, a few KB) and a
`dirty` flag:

* it is rebuilt only when what is shown changes: the tree changes shape (a
  fold, a listing arriving), the places are read again, the view is
  switched, the sidebar scrolls or is resized. Not on a paint, not on a
  mouse move;
* `paint` draws `screen` as it is; hover, clicks and drags (always on a row
  on screen) read `screen[index - first]`: no allocation;
* the few uses that may be off screen (the keyboard mark after Home/End,
  type-ahead, a menu opened from the keyboard) build that one row on demand
  (`row(index)`), and the mark is scrolled on screen anyway;
* the shelf's range is computed from the sections' sizes, not from rows.

A borrowed row (no copy at all) was considered: the places live in a
`thread_local!` `RefCell`, so a reference cannot leave its `with_borrow`;
keeping the screen's rows is simpler and costs a few KB. The cost is then
tied to the screen, not to the tree.

## 2. The behaviour

### 2.1 Big folders are not listed in full (P3)

A folder with more than **`tree-max-folders`** subfolders (default
**100**) is a **big folder**:

* Its listing **counts** its folders but **keeps none of their names**:
  only the count is stored (the disk is read to the end, the memory stays
  small).
* The tree shows under it **only the folders the user went into**: the
  folder on the current path, and the ones opened before that are still
  referenced (§3.2). Each is listed itself as usual (and may be big too).
* Then a dim row **"127 more folders"** (the count less the ones shown),
  **not clickable**: to see them all, the user clicks the parent's row,
  which opens it in the list (made for thousands of entries).
* Below the limit, a folder is listed in full and all its subfolders show,
  as today.

Two different rows, not to be confused (Q8):

| Row | When | Click |
| --- | --- | --- |
| **"127 more folders"** | the folder **was listed** and is big | nothing (the parent's row opens it in the list) |
| **"… more folders"** | the folder was **not listed** (a level shown with `tree-reveal="path"` or `tree-network="path"`: only the path, to spare the disk); its count is unknown | lists it (then it shows its folders, or becomes "N more folders" if big) |

P3's O(n²) merge is still fixed (a level can be up to `max` folders plus the
visited ones, and `max` is configurable).

### 2.2 The reveal lists the levels (P1)

Revealing the current folder **lists every level on its path** (each level
shows its subfolders, or only the visited ones if it is big), so no ghost
row and no click to see the siblings. The folder on the path shows at once,
the others are merged in when their listing arrives (from the cache, at
once, if it has them).

### 2.3 Settings

```xml
<sidebar tree-reveal="list" tree-max-folders="100" tree-network="list"/>
```

| Setting | Values | Default | Meaning |
| --- | --- | --- | --- |
| `tree-reveal` | `list`, `path` | `list` | `list`: §2.2. `path`: the levels not opened by hand show only the folder on the path and the ghost row (today's behaviour) |
| `tree-max-folders` | number, `0` = no limit | `100` | §2.1 |
| `tree-network` | `list`, `path` | `list` | the same as `tree-reveal`, for UNC shares and `\\wsl.localhost` (a slow share can be set apart). With `path`, these folders are also never checked for freshness (§4) |

And, for Q7:

```xml
<session tree="no"/>
```

| Setting | Values | Default | Meaning |
| --- | --- | --- | --- |
| `<session tree>` | `yes`, `no` | `no` | `yes`: each tab's open leaves (§3.2) are written on its line of the state file, so the tree comes back after a restart; `no`: the tree is rebuilt from the current folder only, the state file stays as small as today |

Added 2026-11-26 (user):

```xml
<sidebar tree-dot-folders="hide"/>
```

| Setting | Values | Default | Meaning |
| --- | --- | --- | --- |
| `tree-dot-folders` | `hide`, `show` | `hide` | `hide`: the tree's listings leave out the dot folders (`.git`), which do not count for `tree-max-folders` or "N more folders". One shows while the current folder is it or is under it, or while the user left it open. The file list is not concerned |

**Built** the same day. A changed value applies to the listings made after
it. Until step 6, the folders given to the cache by anything else than the
tree's own listing must follow this setting too.

A bad value is a warning and the default is used (the config severity
split).

## 3. The shared folder cache (P4–P7)

### 3.1 What it holds

One **`FolderCache` per process**: every window runs on the one UI thread
(`ui/toplevel.rs`), so it is a `thread_local!` like the sidebar's `SHARED` —
no lock, no `Arc`. Only the **folder structure**: for each folder listed for
the tree, its subfolders. Never files (the list's `Listing` is its own
thing, not cached).

```text
FolderCache (thread_local, process-wide)
  (Big also keeps the number of folders, for "N more folders")
  map      lower-cased path → slot
  slots    Folder
    parent    slot (paths are built from it, never stored)
    name      in one UTF-16 arena shared by all
    children  Vec<slot>, natural order
    state     Unlisted | Listing | Listed | Big | Failed
              Big: more than max subfolders; only the visited ones are children
    written   the folder's last-write time when it was listed (§4)
    used      a tick for the LRU
  bytes    what it holds (for the budget and --stats)
```

A folder is one slot whatever the number of windows and tabs showing it
(P6); its name is stored once and its path never (P5); a listing result
finds its slot by the map (P4); the worker returns the names as one UTF-16
buffer, copied once into the arena (P7).

### 3.2 What a tab keeps: the minimal tree state

The tree shown is **computed**, from the cache and from what the active tab
says is open. A tab keeps only:

* its **current folder** (it has it already): every folder on its path is
  open;
* its **open leaves**: the folders the user opened by hand whose subfolders
  are shown, keeping only the deepest ones (`C:\a\b` open implies `C:\a`
  open; only `C:\a\b` is stored). Folding a folder drops the leaves under
  it; its parent becomes a leaf if nothing else is open under it.

That is a few paths per tab. Switching tabs rebuilds the rows from the
cache (no disk read if it has them, §4 then checks freshness). Two windows
or tabs on the same folders share the cache's slots. The window's `Tree`
keeps only what is needed to paint and hit-test fast: the visible rows as
`(slot, depth)` and the scroll position and cursor.

Q7: kept in the state file with the tab (the tree comes back after a
restart) or only for the session?

### 3.3 Cleaning (Q4: 256 KB)

A slot is **in use** while a tab of any window references it: on a tab's
current path or under one of its open leaves (with the folders listed under
them). Instead of counting references (easy to get wrong), a **sweep** marks
what all tabs of all windows reference (tabs × depth: a few hundred slots
at most) and everything not marked becomes **unused**:

* the sweep runs when a tab is closed, a window is closed, a tab goes
  elsewhere, or a folder is folded;
* unused slots stay in an **LRU** of **256 KB**, so going back or switching
  is instant; beyond that, the least recently used are freed;
* on a working-set trim (F9 and wherever the app trims) and when the last
  window of a session closes, every unused slot is freed at once;
* `--stats` shows the cache: folders, in use, bytes.

So closing a tab frees the folders that only it had open (they go to the
LRU, then out), exactly the case asked for.

## 4. Freshness: only what is shown, as cheaply as possible (P8)

The cache is not refreshed in the background, and nothing is read for a
folder that is not shown. When the tree is **shown again** (a tab switch,
the Folders view chosen, the window activated after a while), **only the
open folders on screen** are checked:

1. The tree is painted at once from the cache.
2. A worker takes the open folders on screen (their subfolders are what is
   shown) and, for each, reads its **last-write time** (`GetFileAttributesExW`,
   one call, no listing). A folder's last-write time changes when an entry
   is created, deleted or renamed directly in it (NTFS, ReFS, FAT).
3. Only the folders whose time changed are listed again; the result is
   merged (a folder gone is removed, a new one inserted in order) and the
   rows follow. Usually: a handful of cheap calls and no listing.

Plus two free sources:

* **The folder shown in the list**: when its listing ends, the lister also
  gives its folder's subfolders and last-write time to the cache (it read
  the whole folder anyway); while it is shown, the watcher
  (`shell/watch.rs`) re-lists it on any change, so the tree follows.
* **The go-to box and the breadcrumb** keep reading the disk themselves
  (they need fresh results), but when the user goes to a folder with the
  box, the listings it made of the levels on that path are **given to the
  cache** (they are fresh and are the levels the tree is about to show).
  Their last-write time is unknown: the next check reads it, without
  listing again.

**F5: a refresh asked for** (Q9). F5 (in the list or the tree) asks for
the data to be verified, in this order, each step on a worker and the
next one started when it ends:

1. **The current folder**: listed again (as today), and its subfolders
   given to the cache.
2. **The open folders visible in the tree**: listed again whatever their
   last-write time says (F5 is for when the time is not trusted, a share);
   folders created or deleted show at once.
3. **The rest of the cache, in the background**: the last-write time of
   each folder held (in use or in the LRU), listed again only if it
   changed; a folder that no longer exists is dropped from the cache (and
   from the open leaves of the tabs). Shares and WSL with
   `tree-network="path"` are skipped. A new F5, or closing the window,
   stops it; a call stuck on a dead share leaves its thread to end on its
   own (as the lister does).

Not checked more than once every few seconds per folder (a burst of tab
switches does not repeat the calls). Shares and WSL with
`tree-network="path"` are never checked (some servers do not keep a
folder's last-write time; there, folding and opening again lists it).

## 5. Fixes in the code, independent of the cache

* **P2**: rows by index, no `Vec<Row>` (§1.4).
* **P3**: the merge uses a sorted list of the names already there and one
  sort at the end: O(n log n).
* **P4**: the cache's map (until then, a map of the nodes being listed).

## 6. Plan

Each step builds, passes clippy and the tests, and is checked live by the
user before the next.

1. **P2, P3, P4 in place** (no behaviour change): the screen's rows kept
   (§1.4), the merge, the map. Tests: a 30 000-name listing merged into a
   revealed level.
   **Built** 2026-11-26: `Screen` in `ui/sidebar/mod.rs` (`screen`,
   `with_row`, `row_of`, `shelf_rows`; `rows()` is gone), `Tree::waiting`
   and `Tree::merge` in `tree/mod.rs`, 3 new tests (and the
   shelf range test rewritten). It also fixes a bug: when
   Home and the same folder under its drive both waited for a listing,
   only the first got it, the other stayed "loading" for ever.
2. **Limited listing**: `complete::subfolders_limited(path, max)` counts
   the folders, keeps their names only up to `max`, returns one UTF-16
   buffer, the count and the folder's last-write time; `Big` state in the
   tree, the "N more folders" row; `tree-max-folders` setting.
   **Built** 2026-11-26: `Subfolders` and `subfolders_limited` in
   `model/complete.rs`; `Load::Big`, `Note` (the ghost and the "N more
   folders" row, in place of `Node::ghost`) in `tree/mod.rs`; the setting
   in `settings.rs`; 6 new tests. Until step 4, "the folders the user went
   into" are the one on the current path and the ones left open. A folder
   on the current path is added back when its big parent is folded and
   opened again. A changed `tree-max-folders` applies to the listings made
   after it. The listing's last-write time is read but not used before
   step 3.
3. **The cache** (`src/tree/cache.rs`, pure, tested: slots, map, arena,
   merge of a re-listing, sweep, LRU budget, stats); the worker fills it;
   `Node::name`/`path` go.
   **Built** 2026-11-26: `tree/cache.rs` (`FolderCache`), a `thread_local!`
   in `ui/sidebar/mod.rs` (`FOLDERS`); a tree's `Node` is a slot of the
   cache. `--stats` logs the cache after each listing and around F9, which
   empties what is unused (brought forward from step 4, as is the sweep: on
   every change of a tree and when a window closes, so the cache is bounded
   from the start). Where it differs from §3:
   * A folder the cache still has **shows at once and is listed again**
     behind it: until step 6 can tell whether it changed, serving it from
     the cache alone would show old content.
   * No `Listing` or `Failed` state: a failed listing forgets what was known
     (`Unlisted`). Two windows asking for the same folder at once read it
     twice (a flag would stay set if the asking window closed first).
   * The index is keyed by a hash of the parent and the name, not by the
     lower-cased path: no path text is stored at all.
   * A big folder has no children in the cache: the ones shown are the
     window's own.
   * Eviction drops whole listings, the least recently used first; a slot is
     freed once no window holds it, no listing has it and no slot is under
     it.
   * Names now take the disk's spelling once their level is listed.
   * A tree that is not shown (the Places view) still holds its folders, as
     before; step 4 changes that.
4. **The tab's tree state** (§3.2): current path + open leaves per tab;
   the window's `Tree` becomes rows computed from cache + active tab; the
   ghost/`auto` mechanics go (except for `tree-reveal="path"`); sweep on
   tab/window close, navigation, fold; trim; `--stats`; `<session tree>`
   (open leaves on the tab's line when `yes`).
   **Built** 2026-11-26: `TabTree` (the open folders, and a folded folder
   of the way) on each tab's `Entry`; `tree/mod.rs` rewritten, its rows made
   of the cache, the current folder and the shown tab's `TabTree`
   (`Tree::rebuild`, which also says what to list): no nodes, no `auto`, no
   pruning. The `open` lines of a tab (in the state file with
   `<session tree="yes">`, always when a tab is carried to another window).
   How it is, where §3.2 does not say:
   * An open leaf is kept **with its root**: Home's folders are also under
     their drive, and opening one does not open the other.
   * "`C:\a\b` open implies `C:\a` open" means open as by hand: `C:\a` is
     **listed** and shows all its folders, even if it was a level of the way
     with a ghost when `b` was opened.
   * Folding a folder of the way to the current one is kept with the tab
     (not in the state file) until its current folder changes.
   * An open folder is **listed again when it comes to be shown** (another
     tab, navigation back to it), until step 6.
   * Until step 5, a level of the way that is not open by hand shows what the
     cache has of it, else the way and a ghost.
   * Nothing is held for the tree's rows while the Places are shown; the
     tabs' folders and open leaves are.
5. **Reveal lists the levels** (§2.2), the "… more folders" row for
   levels not listed, and the `tree-reveal`, `tree-network` settings;
   configuration reference and manual.
   **Built** 2026-11-26: `Reveal` and `Tree::set_reveal` in `tree/mod.rs`
   (`Note::ShowAll` is now `Note::Unlisted`, "… more folders"); the two
   settings in `settings.rs`, given to the sidebar with the two others
   (`TreeOptions`); 7 new tests. y-plore has no configuration reference nor
   manual yet: the settings are described in §2.3 and in `settings.rs`.
   How it is, where §2 does not say:
   * With `path`, a level not opened by hand shows the way and the ghost
     **even if the cache has its folders**: the same rows whatever was
     listed before.
   * `tree-network` rules a root that is a share (`\\…`, WSL included) **or a
     mapped network drive**, and all that is under it.
   * In `list`, a level being listed has no ghost. One that **could not be
     listed** gets it, to try again; it is not asked for again by itself
     until it is left and come back to.
   * A changed value applies at once.
   * Folders arriving above the current one do not push it out of view: the
     sidebar keeps scrolling to it until the user scrolls or uses the tree;
     after that the top row stays where it is. The keyboard's mark stays on
     its row.
6. **Freshness** (§4): last-write check on show; the lister feeds the
   cache; the go-to box hands its listings over on navigation; F5's three
   steps.

   **Built** 2026-11-26: `complete::probe` (the one call), `Ask`,
   `Tree::recheck`, `shown_folders`, `to_verify`, `after_probe` and
   `TabTree::drop_gone` in `tree/mod.rs`; `due`, `stamp`, `outdate`, `gone`
   in `tree/cache.rs`; the workers and F5's steps (`Verify`) in
   `ui/sidebar/mod.rs`; `View::take_subfolders` (the list feeds the cache)
   and `GoBox::listings_on`. How it is, where §4 does not say:
   * **FAT and exFAT are not checked but listed again.** §4 counts FAT among
     those that keep a folder's last-write time; as far as is known Windows
     does not update it there (not verified here: no such drive was tried).
     Known from the drive's filesystem name; a share that does not say is
     trusted, as designed.
   * A folder **the user opens is listed**, not only checked.
   * "The open folders on screen" are **all the open folders of the tree**,
     scrolled out of view or not: they are few, and a scroll then reads
     nothing.
   * Checked at most every **3 s** per folder. One thread per folder when
     the tree is shown again (a dead share holds up no other); one for the
     whole of F5's last step.
   * A changed `tree-max-folders` or `tree-dot-folders` makes every listing
     of the cache **outdated**: made again when shown, or by F5.
   * F5's last step drops a folder only if **its drive or share still
     answers**: a drive taken out keeps what was open on it.
   * F5 in the sidebar does what F5 in the list does.

## 7. Decisions taken (2026-11-26, user)

| | Question | Decided |
| --- | --- | --- |
| Q1 | Reveal setting | `tree-reveal="list|path"`, default `list`, **plus** `tree-max-folders` (default 100) |
| Q2 | Network / WSL levels too | Yes, configurable: `tree-network` |
| Q3 | What a tab keeps | Its current folder and its open leaves: the minimal state to rebuild the tree fast (§3.2) |
| Q4 | LRU of unused folders | 256 KB |
| Q5 | Refreshing | Never in the background; only what is shown, checked when shown again, as lightly as possible (§4) |
| Q6 | Breadcrumb / go-to box | They read fresh themselves; the go-to box gives its listings to the cache when the user goes to a folder |
| Q7 | Open leaves in the state file | Configurable: `<session tree="yes|no">` (default `no` proposed: the state file stays small) |
| Q8 | The rows of a level not shown in full | "N more folders" (listed, big: not clickable, the parent's row opens it in the list) vs "… more folders" (not listed: a click lists it) (§2.1) |
| Q9 | F5 | Verifies the current folder, then the folders visible in the tree, then the rest of the cache in the background (§4) |

P2's fix (§1.4): keep the rows on screen, rebuilt only when what is shown
changes.
