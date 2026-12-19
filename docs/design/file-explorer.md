# File explorer — design

A Ypo-Lite **file explorer**: tabs, a fast list, quick access to the folders
you use, and nothing that runs unless you ask for it. Its name is
**`y-plore`** (chosen 2026-11-18: "explore" in the suite's `y-` pun style).

Status: **the app is built** (it is `apps/y-plore`; the spikes are done). This document is the founding design: the problem, the architecture, the UI-toolkit question (can tabs look good without WinUI? yes), the features planned (git, pins, favourites, WSL) and the spikes that settled the risky choices (see "Spike results"). How the built app works is in [`apps/y-plore/docs/design/`](../../apps/y-plore/docs/design/); what is left is in [`apps/y-plore/docs/todo/`](../../apps/y-plore/docs/todo/). Numbers elsewhere in this document that are not in "Spike results" were targets or estimates, not facts.

There is no GUIPro ancestor for this app, so the "reinterpret prior art" rule
in `CLAUDE.md` does not apply. It does answer an open question in
[`exploration.md`](../../apps/y-term/docs/todo/exploration.md):
*"How far should the file list go before it counts as a file manager, and
does that belong in this app or in its own?"* Answer proposed here: its own
app, with a shared listing/git layer that `y-term`'s `ls` view can reuse (see
"Relation to Y-Term").

## Why Explorer is slow, and what we skip

Most of Explorer's cost is not listing files. It is everything the shell
namespace runs *around* each file, much of it third-party code loaded into the
Explorer process:

| Explorer does | Cost | `y-plore` |
| --- | --- | --- |
| **Thumbnail providers** (`IThumbnailProvider`): opens and decodes images, video, PDF, Office files | Disk reads, codecs, the thumbnail cache | **Never.** Optional single-file preview pane later, on explicit request |
| **Property handlers** (`IPropertyStore`): reads metadata (dimensions, duration, author) for columns and tooltips | Opens every file | **Never.** Columns are only what the directory listing returns |
| **Folder type sniffing**: looks at the contents to choose a "Pictures"/"Music" view | Reads files, changes columns | **Never.** One view, user-chosen columns |
| **Per-file icon handlers** (`IExtractIcon`) and **overlay handlers** (OneDrive, TortoiseGit, Dropbox) | In-process extensions called for every visible item | **Off.** Icons by extension, overlays drawn by us (git) |
| **Context menu handlers** (`IContextMenu`): every registered extension (7-Zip, Defender, git clients, cloud sync) loads on right-click | DLLs loaded into the process, often slow, sometimes crash-prone; they stay loaded | **Our own fast menu first**; the shell menu only on demand (see "Shell interop") |
| **Shell namespace** (Home, Gallery, OneDrive, phones, Control Panel, Libraries) | `IShellItem` enumeration, the property system | **File system only.** Paths, drives, known folders, UNC shares |
| **Windows Search integration**, recent-files and Quick access tracking | Indexer queries, jump lists | None by default; our own small session/recent lists |
| **XAML islands** in Windows 11 Explorer's header (tabs, address bar, command bar) | The XAML runtime in-process | Plain Win32 (see "UI toolkit") |

The rule: **`y-plore` never opens a file to show it.** Everything on screen
comes from the directory enumeration (name, size, times, attributes) and from
the per-extension icon. Anything that reads file contents (preview, git
status, a folder's size) is an explicit, asynchronous, cancellable feature.

## Goals and targets

Targets to hold the design to, all **to be measured** in the spikes:

* **Private working set** with one window, three tabs over ordinary folders:
  **under ~10 MB.** (Explorer itself typically sits at many tens of MB, and
  more with extensions loaded.) The tray tools are at 0.3–1.3 MB; a windowed
  app with a list and icons will not get there, but it should stay in the
  same order of magnitude.
* **Window shown → first rows painted**: under 100 ms from a warm start.
* **Local NTFS folder of 100 000 entries**: listed, sorted and scrollable in
  a few hundred milliseconds, with the first screenful shown before the end.
* **The UI thread never touches the disk.** A sleeping drive, a dead network
  share or a slow WSL path can make a tab say "loading…", never freeze the
  window.

## Architecture

One process, several top-level windows, several tabs per window. The model
has no window handles, so it is testable without a UI, like `y-term`'s
Session.

```
Windows       Window ─ tab strip ─ address bar ─ list view ─ sidebar ─ status bar
                │ shows one
Tabs          Tab: location, back/forward history, view settings (sort, columns, hidden files)
                │ owns (while active or recent)
Listings      Listing: compact entry store for one folder, filled by a worker
                │ produced by                       │ kept fresh by
Workers       Enumerator (thread pool)            Watcher (ReadDirectoryChangesW)
                │ optional decorators
Providers     icons (per extension) · git status · (later) WSL agent
```

### Listing a folder

* **Enumeration** on a worker thread with `FindFirstFileExW(…,
  FindExInfoBasic, …, FIND_FIRST_EX_LARGE_FETCH)`: no 8.3 short names, large
  buffers. If spike S1 shows it matters for huge folders,
  `GetFileInformationByHandleEx(FileIdExtdDirectoryInfo)` on an opened
  directory handle returns many entries per call with less overhead. Either
  way: **one system call stream per folder, no per-file call afterwards.**
* Results are posted to the window in **batches** (a private `WM_APP`
  message, as in `y-snap`), so the first screenful appears while a large
  folder is still being read.
* **Compact storage**: one `Vec<u16>` arena for all names (UTF-16, what both
  Windows and the list control speak, so no conversion per paint) and a
  fixed-size record per entry (name offset/length, size, modified time,
  attributes, icon index, flags), about 32–40 bytes. 100 000 entries ≈ 4 MB
  of records plus the names. No `PathBuf`/`String` per entry.
* **Sorting**: natural order like Explorer (`file2` before `file10`) through
  `CompareStringEx` with `SORT_DIGITSASNUMBERS`, folders first. Sorting is an
  index permutation over the records, so changing the sort never copies names.
* **Filtering** (type-to-filter in the current folder) is another
  permutation, recomputed on each keystroke; it never re-reads the disk.
* **Long paths**: everything goes through `\\?\` internally; the address bar
  shows the normal form.

### Keeping it fresh, and what an inactive tab costs

* **Only the visible tab of each window is watched**, with
  `ReadDirectoryChangesW` (overlapped, one worker for all watches),
  debounced, and applied as edits to the listing (insert/remove/update one
  record) rather than a full re-list.
* **A background tab is marked stale**, not watched. On activation it
  re-lists (fast for local folders) and restores the scroll position and the
  selection by name.
* **Memory budget**: listings of tabs that have not been shown for a while
  (or beyond a total entry budget) are dropped entirely; the tab keeps only
  its path, history, scroll position and selected names. This is what keeps
  "20 tabs open" cheap: an idle tab costs a few hundred bytes.
* Network paths and WSL paths have no reliable change notifications: they
  get a manual refresh (F5) and an optional slow poll while visible.

## Icons: the memory question

Icons are where a naive implementation spends its memory (one `HICON` per
file) and where Explorer spends its time (per-file handlers). The plan:

1. **The system image list, by index.** `SHGetFileInfoW(name,
   attributes, SHGFI_SYSICONINDEX | SHGFI_USEFILEATTRIBUTES)` returns an
   *index* into the shell's per-process image list. `SHGFI_USEFILEATTRIBUTES`
   tells the shell **not to touch the file**: it answers from the extension
   and the attributes alone, so no icon handler runs. Each distinct icon is
   stored once in the image list, a row stores only an `i32`, and drawing is
   `ImageList_Draw`. Sizes come from `SHGetImageList(SHIL_SMALL / SHIL_LARGE
   / SHIL_EXTRALARGE)` to match the DPI.
   *(Since 2026-12-07 `y_core::icon` reads the place of a type's icon and
   extracts it instead, which loads no DLL and takes no slot; see
   `crates/core/docs/design/icons.md`. This design's list still uses the
   system image list for the rows.)*
2. **A per-extension cache** of that index, exactly the reasoning already
   documented in `y_core::icon::IconCache` (one shell lookup per extension,
   one for every folder). A typical machine has a few hundred distinct icons:
   at 16 px that is a few hundred KB, at 32 px about 1 MB.
3. **Files that carry their own icon** (`.exe`, `.ico`, `.lnk`, `.url`, a
   folder with a `desktop.ini` icon) are the exception. They need a real
   lookup, which reads the file. These are resolved **lazily, for visible
   rows only, on a worker**, show the generic icon until then, and live in a
   bounded LRU. A setting chooses: per-file icons for these types, or never.
4. **No overlay icons** from the shell. Git status (later) is drawn by us
   as a small badge or a column.
5. Optional **built-in glyph mode**: a tiny embedded monochrome set (folder,
   file, image, code, archive, executable…) chosen by extension, no shell
   call at all. Cheapest possible, and consistent in dark mode.

## UI toolkit: can we have nice tabs without WinUI?

**Yes.** Tabs are the easiest part to draw ourselves; the expensive parts of a
file explorer are the list (keyboard, selection, rename, drag, accessibility)
and the theming of standard controls.

The options:

| Option | Memory / start | Tabs | List | Dark mode | Accessibility |
| --- | --- | --- | --- | --- | --- |
| **WinUI 3** (`windows-reactor`, like the config apps) | Heavy: tens of MB private, Windows App SDK runtime, slower start | Native `TabView`, nice | `ListView`/`ItemsRepeater`, virtualized | Free | Free |
| **Plain common controls** (`SysTabControl32`, `SysListView32`, `SysTreeView32`) | Very light | Dated look, no close buttons, no title-bar tabs | Virtual `ListView` (`LVS_OWNERDATA`): fast, complete | Partial; needs theme tricks | Free |
| **Everything custom-drawn** (one HWND, Direct2D/DirectWrite) | Light to medium (see below) | Anything we want | All of it to write: scrolling, selection, rename, type-ahead, drag | Ours | A UI Automation provider to write |
| **Hybrid (proposed)** | Light | Custom-drawn strip in the title bar | Virtual `ListView` | Custom parts: ours; list: themed | List: free; strip: small provider later |

**Proposed: hybrid.**

* **The frame and the tab strip are ours.** A standard top-level window with
  a custom title bar: `WM_NCCALCSIZE` to take over the caption area,
  `DwmExtendFrameIntoClientArea`, and `DwmSetWindowAttribute`
  (`DWMWA_SYSTEMBACKDROP_TYPE` for **Mica**, `DWMWA_USE_IMMERSIVE_DARK_MODE`,
  rounded corners). Tabs sit in the title bar like Chrome or Windows Terminal:
  rounded active tab, close button on hover, `+` button, middle-click to
  close, drag to reorder, drag out to a new window, a compact "pinned" form.
  Windows 11's **Snap Layouts** flyout keeps working if `WM_NCHITTEST`
  returns `HTMAXBUTTON` over our maximize button. None of this needs XAML;
  it is a few hundred lines of hit-testing and painting.
* **The file list is a virtual `ListView`** (`LVS_REPORT | LVS_OWNERDATA`):
  the control asks for the rows it paints (`LVN_GETDISPINFO`) and stores
  nothing per item, so 100 000 rows cost nothing extra. It gives us for free
  keyboard navigation, type-ahead, multi-selection and rubber-band, in-place
  rename (`LVM_EDITLABEL`), column headers with sort arrows, icon/list/details
  views, and screen-reader support. Its look is Explorer's own (it *is* the
  control Explorer's classic view uses), with `SetWindowTheme(…,
  L"Explorer")` for the modern selection highlight.
* **Dark mode** is the real risk of this choice. `DarkMode_Explorer` /
  `DarkMode_ItemsView` themes cover the list, header and scrollbars, and
  menus need `uxtheme`'s undocumented `SetPreferredAppMode`. Notepad++ and
  others ship this, but it is undocumented and can shift between Windows
  builds. Spike S3 decides whether it is acceptable; the fallback is to
  custom-draw the list rows (`NM_CUSTOMDRAW`) while keeping the control's
  behaviour, and only then to consider a fully custom list.

**Rendering the custom parts.** Three choices, to settle with spike S2:

* **GDI only**: lightest, but no anti-aliasing for the rounded tab shapes.
* **DirectWrite over a GDI DIB** (`IDWriteBitmapRenderTarget`) plus our own
  anti-aliased shapes into the pixel buffer, the same CPU-buffer approach as
  `y_core::overlay::Canvas`: good text, no GPU device.
* **Direct2D** on an HWND render target: easiest to write, but brings in a
  Direct3D device and the GPU driver's user-mode DLLs, a cost measured in MB.

The tab strip is small and redraws rarely, so the middle option looked like
the likely winner. **The measurement chose GDI** (see the S2 result under
"Spikes"), with the corners and translucent fills blended by hand.

## Layout

```
┌──────────────────────────────────────────────────────────────────────┐
│ [≡] [ src ×] [ docs ] [📌 ypo-lite] [ + ]                  ─  □  ×  │  tabs in the title bar
├──────────────────────────────────────────────────────────────────────┤
│ ← → ↑ ⟳ │ C: › Dev › Github › ypo-lite › core            │ 🔎 filter │  breadcrumb / edit / filter
├────────────┬─────────────────────────────────────────────────────────┤
│ Pinned     │ Name              Modified          Size   Git         │
│  ypo-lite  │ 📁 docs           2026-11-17 18:02          ●           │
│  guipro    │ 📁 src            2026-11-18 09:40          M           │
│ Favourites │ 📄 Cargo.toml     2026-11-12 11:03   1 KB               │
│  Dev       │ 📄 README.md      2026-11-15 16:21   6 KB   M           │
│  Downloads │                                                         │
│ Drives     │                                                         │
│  C:  D:    │                                                         │
│ WSL        │                                                         │
│  Ubuntu    │                                                         │
├────────────┴─────────────────────────────────────────────────────────┤
│ 4 items · 1 selected (6 KB) · main ↑1 · 2 modified                   │  status bar
└──────────────────────────────────────────────────────────────────────┘
```

* **Address bar**: breadcrumb and go-to box with completion, see "Getting to
  a folder fast" below.
* **Sidebar** (collapsible): session pins, configured favourites, drives,
  known folders, WSL distributions. Drives are listed from `GetLogicalDrives`,
  and their labels and free space are read **on a worker with a timeout**, so
  a disconnected network drive never blocks the sidebar.
* **Status bar**: counts, selection size, and the context providers' segments
  (git branch and state).
* A later **split view** (two lists side by side in one window, the classic
  dual-pane copy/move) fits the model, but is not in the first version.

## Getting to a folder fast: breadcrumb, go-to box, tree

The goal: reach the folder you want in as few keystrokes or clicks as
possible, without waiting. Three tools, one model; tried in spike S8.

### Breadcrumb

The address bar shows the path as segments: `C: › Dev › Github › ypo-lite`.

* **Click a segment**: go there. **Middle-click**: open it in a new tab.
* **Click a chevron `›`**: the go-to box opens on that folder, its subfolders
  listed below (instead of Explorer's plain dropdown, so typing filters it
  at once).
* **Too long for the bar**: the first segments fold into a `«` button that
  lists them.
* **Click the empty part**, `Ctrl+L`, `Alt+D` or `F4`: the go-to box, on the
  current folder.
* **Back, forward, up** buttons next to it (`Alt+←`, `Alt+→`, `Alt+↑`).
  Later: right-click back/forward lists the history; dropping files on a
  segment copies or moves them there.

### Go-to box: completion as in a terminal

The breadcrumb turns into a text box holding the current path and a
trailing `\`; the subfolders of the last complete folder are listed under
it, in natural order.

* **Typing** filters that list: names starting with the text first, then
  names containing it, case-insensitive.
* **Tab completes, as in a terminal** (decided after the first S8 run: the
  first version made Tab select and Space confirm, which felt wrong):
  * one folder starts with the text: it is completed, a `\` is added and its
    subfolders are listed, ready for the next Tab;
  * several do: what they all share is completed (`Pro` → `Program`);
  * nothing more to complete: Tab selects the first match and puts it in the
    box, each further **Tab** (or **↓**) moves to the next one, **Shift+Tab**
    (or **↑**) back.
* **Space is always a space** (folder names have them: `Program Files`).
  `\` or `/` while a suggestion is selected **confirm** it: the box becomes
  `…\that folder\`, its subfolders are listed, and typing goes on from there;
  without a selected suggestion `\` is just typed.
* **Backspace** on a selected suggestion returns to what was typed; on an
  empty fragment (the box ends with `\`) it goes **up one folder**, so
  holding it climbs the path.
* **Enter** goes to the folder in the box (the selected suggestion
  included); if what was typed matches a single suggestion, to that one.
  **Alt+Enter** opens it in a new tab. **Esc** first drops the selection,
  then closes the box.
* **Any path works**: `D:`, `\\server\share\`, `~\` (the user profile),
  `%APPDATA%\`, and text without a separator is relative to the current
  folder.
* **Later**: when the text is not a path (no `\`, no `:`), favourites,
  pins, recent folders and open tabs that match are listed too: this is
  the "quick jump" of "Tabs, pins, favourites" and the same box.
* Folders are listed once per box session and cached; listing runs on a
  worker with a timeout, so a slow share shows "listing…" and never
  freezes typing (the spike lists synchronously and shows the time).

### Tree

Useful to see where you are and to browse an unknown hierarchy, but it takes
room, so it is **not always shown**:

* **Docked** (`Ctrl+Shift+E` or the tree button toggles it): a pane at the
  left; selecting a folder shows it in the list.
* **Flyout** (`Ctrl+E` when it is not docked): it opens over the list,
  focused, on the current folder; arrows browse, Enter or a click goes
  there and closes it, Esc closes it.
* **Contents**: favourites and pins (later), home, drives, WSL distributions
  (later). The current folder is revealed (its ancestors expanded) when the
  tree is shown.
* **Lazy and cheap**: a folder's children are listed only when it is
  expanded. Every folder gets an expand button without checking whether it
  has subfolders (that check is one of Explorer's slow paths over the
  network); the button disappears if expanding finds none.
* **Revealing lists nothing**: to show `C:\Users\me\Dev\project`, each
  level not opened yet gets only the folder on the path, plus a grey
  **ghost entry** "… show all folders" that lists that level when clicked
  (or Enter). The folder names are in the path itself, so revealing a deep
  folder on a slow share costs no listing at all, and memory holds a handful
  of items instead of every sibling at every level. Levels opened that way
  for an earlier folder are collapsed and freed when the reveal moves on; a
  level the user opened (expand button or ghost) stays as they left it.
  Showing all merges the listing into the items already there, so an
  expanded branch keeps its state.
* **Icons**: the stock shell icons (folder, open folder, fixed, network,
  removable or optical drive, home), from the system image list: no disk
  access, unlike per-folder icons (`desktop.ini`), which are left out of
  the tree. The drive type comes from `GetDriveTypeW`, which does not touch
  the drive.
* **Control**: the standard `SysTreeView32` (keyboard, type-ahead,
  accessibility for free; its dark theme is tested in S3). It keeps a copy
  of each visible name, which stays small since only expanded folders are
  in it.

## Shell interop: explicit and lazy

The shell is used where it is correct and cheap, and kept out of the hot path.

* **Open**: `ShellExecuteExW` (the `y_core::shell::open` route). "Open with…"
  through `SHOpenWithDialog`.
* **File operations**: copy, move, delete to the Recycle Bin, rename, new
  folder through **`IFileOperation`**, on a dedicated STA worker. It brings
  the conflict dialog, progress, undo, Recycle Bin and long-path handling,
  all of which are hard to get right by hand. (Same conclusion as `y-term`'s
  spike S6.) An internal `CopyFileExW` engine with our own progress stays an
  option if `IFileOperation`'s dialogs prove unwelcome.
* **Clipboard**: copy/cut/paste as `CF_HDROP` + `Preferred DropEffect`, so it
  interoperates with Explorer both ways; "copy path" as text
  (`y_core::clipboard`).
* **Drag and drop**: as a source, a data object from `SHCreateDataObject` with
  an `IDragSourceHelper` drag image; as a target, the destination folder's own
  `IDropTarget`, so drops from Explorer, browsers and mail clients behave as
  in Explorer.
* **Right-click** is two-level:
  1. **Our own menu**, built instantly: Open, Open with…, Open in new tab,
     Copy path, Rename, Delete, New folder, Open terminal here, Pin, Add to
     favourites, Properties, and the provider actions (git).
  2. **"More options…"** (or `Shift`+right-click) shows the real shell menu
     (`IContextMenu` of the selection). **Decided after S5 (2026-11-24): it is
     always built in a short-lived helper process**, never in the explorer.
     Measured: in-process, the first menu loads ~73 DLLs and adds ~5.5 MB of
     private working set, and `CoFreeUnusedLibraries` gives back only ~16 of
     those DLLs; the helper costs ~300-700 ms per menu (cold every time, about
     15-40 ms of it process start) and leaves the explorer's memory unchanged.
     A crashing or slow extension takes down the helper, not the explorer.
     The 400 ms is hidden by building the menu **while our own menu is open**:
     the helper is started when "More options…" gets the focus in the
     internal menu (pointed by the mouse or reached with the keyboard; decided
     after S10: no helper is spent on a right-click that picks an icon-row
     action), builds its menu, reports ready and waits; "More options…" then only tells it to
     show the menu at the same spot, and dismissing the internal menu ends the
     helper. `Shift`+right-click goes straight to the helper.
  3. **The internal menu is the product's own, customizable**: the entries
     that are listed above, in an order and a grouping the user chooses
     (`y-plore.xml`), and a **first row of icon buttons** (Copy, Cut, Paste,
     Rename, Delete, ... as in Windows 11's Explorer) so the common actions
     are one click away and the menu stays compact. A native `HMENU` cannot
     hold a horizontal icon row, so it is drawn by us, in the same GDI
     renderer as the tabs (which also gives the dark theme the native menus
     lack). Spike S10.
* **Properties**: `SHObjectProperties` / `SHMultiFileProperties`, which open
  the standard dialog (this does load property sheet extensions, on demand).
* **Not supported**: virtual shell locations (Control Panel, phones over MTP,
  Libraries, Home, Gallery). An "Open in Explorer" command covers them.

## Tabs, pins, favourites and quick access

Three tiers, from the most temporary to the most permanent:

| Tier | Lifetime | Where | Use |
| --- | --- | --- | --- |
| **Pinned tab** | the session (restorable) | tab strip, compact, left, not closed by `Ctrl+W` | the folder you keep returning to today |
| **Session pins** | the session | sidebar "Pinned" section | a short working set: "pin folder in the current session" |
| **Favourites** | permanent | `y-plore.xml`, sidebar "Favourites", each with an optional shortcut | the configured preferred folders |

Plus two automatic lists: **recent folders** (MRU of visited folders, stored
by us, not Windows' Quick access) and per-tab **back/forward history**.

* **Quick jump** (`Ctrl+P` or similar): one fuzzy search box over favourites,
  pins, recent folders and the open tabs; Enter goes there, `Alt+Enter` opens
  in a new tab. The fuzzy matcher of `y-pop`'s search is the obvious thing to
  reuse.
* **Keyboard first**: `Ctrl+T`/`Ctrl+W`/`Ctrl+Tab`, `Alt+←/→/↑`, `Ctrl+L`,
  type-to-filter, `F2` rename, `Ctrl+Shift+N` new folder, `Alt+1…9` for
  favourites (keys to be agreed and made configurable).
* **Session restore** (optional): on exit, write the windows, tabs and pins
  to a small session file next to the config; reopen them on start.
* **Configuration**: one XML file, `y-plore.xml`, parsed with `y_core::xml`
  and following the suite's severity split (a malformed document aborts with
  a line number; a bad favourite is a warning and the rest loads). A config
  app comes later, if ever.

### Tab behaviour

How the strip behaves, modelled on Firefox, Opera and Chrome rather than on
a menu-driven design. Ideas agreed 2026-11-18; the drag model is tried in
spike S2, the rest needs real folders and comes with phases 1–2.

**Dragging a tab** (Firefox/Opera model):

* **Inside the strip**, the dragged tab follows the pointer pixel by pixel
  and the other tabs slide aside (a short animation), so reordering is
  visual. Pinned and normal tabs stay in their own groups.
* **Out of the strip** (past a small margin), the tab leaves it and a small
  floating copy of it follows the pointer (a `y_core::overlay` window). No
  window is created yet.
* **Released over a Y-Plore window's strip**, the tab moves there, at the
  place a marker shows. **Released anywhere else**, a new window opens at
  that spot with the tab. **Esc** cancels.
* **The only tab of a window** works the same way: dropped on another strip,
  it merges and its window closes; dropped elsewhere, its window moves there.
* The source window keeps the mouse capture for the whole drag, so a move
  between our own windows is a plain function call. A target in another
  Y-Plore process receives the tab as `WM_COPYDATA` (location, history, view
  settings); the same message lets a second instance hand its tabs to the
  first.
* **Ctrl while dropping** copies the tab instead of moving it.

**Each tab keeps its own state**: location, back/forward history, selection,
scroll position, sort and view settings. A background tab drops its listing
(see "what an inactive tab costs") and keeps only that state; it re-reads
the folder when shown again.

**Files dragged onto the strip** (as Explorer does):

* a folder dropped on the empty part of the strip opens in a new tab;
* hovering a tab while dragging files switches to it after about 500 ms, so
  the drop can land in that folder's list;
* files dropped on a tab itself are copied or moved into that tab's folder
  (the folder's own `IDropTarget`, see "Shell interop").

**Closing with the mouse**: after a close by mouse, tab widths stay frozen
until the pointer leaves the strip, so the next close button is under the
pointer and several tabs close by clicking in place (Chrome).

**Many tabs**: tabs shrink down to a minimum width, then the strip scrolls
(wheel, arrows at its ends), and a "list all tabs" button opens a menu of
them (Firefox).

**Telling tabs apart**:

* a tooltip with the full path;
* two tabs with the same folder name show their parent too
  (`src · y-snap`, `src · y-pop`);
* **hovering a tab highlights the other tabs showing the same folder**
  (Opera does this for identical URLs), which shows duplicates at a glance.

**Opening tabs from the list**: middle-click or Ctrl+click on a folder opens
it in a background tab; Ctrl+Shift+click in a foreground one.

**Tab menu**: kept short, as in Explorer: Close tab, Close other tabs, Close
tabs to the right, Open in new window, plus Pin/Unpin, Duplicate and Reopen
closed tab.
Pinned tabs are kept by "close other / to the right".

**Keys**: `Ctrl+T`, `Ctrl+W` (not on a pinned tab), `Ctrl+Shift+T` reopen,
`Ctrl+N` new window, `Ctrl+Tab`/`Ctrl+Shift+Tab` and `Ctrl+PgDn`/`Ctrl+PgUp`
switch, `Ctrl+Shift+PgDn`/`PgUp` move the tab, `Ctrl+1…8`, `Ctrl+9` last.

**Sessions**: with session restore on, windows and tabs reopen as they were;
pinned tabs are always restored.

### Being resident, and replacing Explorer

* **Instant open**: optionally stay resident with a tray icon, the window
  hidden instead of destroyed on close, the working set trimmed when hidden.
  Re-opening is then a `ShowWindow`. A global hotkey (`y_core::hotkey`) opens a
  window on demand. This trades a resident ~few MB for zero start-up time.
  Not resident is the default.
* **Opening folders from other programs** ("default file manager") means
  changing the `Directory`/`Drive`/`Folder` `shell` verbs in
  `HKCU\Software\Classes`. It works but intercepts more than expected (other
  programs' "show in folder" calls, some system dialogs) and must be cleanly
  undoable. Opt-in only, with an "undo" command, and documented. `Win+E`
  itself cannot be reassigned without a hook; `y-snap`/`y-pop` style hotkeys
  are the honest alternative.
* **Integration with the suite**: `y-pop` folder items and search results get
  an "open in Y-Plore" action; `y-snap` already handles placing two windows
  side by side.

## Git integration (later)

Planned in
[`apps/y-plore/docs/design/git.md`](../../apps/y-plore/docs/design/git.md)
(trust, indicators, panel; **read only** at first). **Decided 2026-11-28:**
the git command line, as below, with libgit2 only as a later fallback when
git is not found. WSL comes after that plan. New in it: git runs only in
trusted folders, since a status can run programs a repository's
configuration names.

Shared design with `y-term`'s context providers
([`exploration.md`](../../apps/y-term/docs/todo/exploration.md),
"Context by folder, and git"):

* On entering a folder, find the repository root on a worker (walk up looking
  for `.git`, cached per root).
* **One** `git status --porcelain=v2 --branch -z` per repository, run in the
  background, cached by repository, never one call per file or per folder.
  It gives branch, upstream, ahead/behind and per-path states; folder states
  are aggregated from the paths under them.
* **Invalidation** by the watcher: changes to `.git/HEAD`, `.git/index`, refs,
  or the worktree (debounced), never on a timer.
* **Display**: a "Git" column or a small badge drawn by us (no shell overlay
  handler), branch and counts in the status bar.
* **Actions** in our context menu and a status-bar menu: fetch, pull
  `--ff-only`, stash, stash pop, commit with a message prompt, open the diff
  in a configured tool. They run as background jobs with progress and a
  result notification.
* **Huge repositories**: honour the repo's own `core.fsmonitor`/
  `core.untrackedCache`; a per-repository off switch; a timeout after which
  the column says "…" rather than waiting.
* **One backend: the git command line, everywhere (decided after S6/S7,
  2026-11-24).** Windows paths run `git.exe`; paths under `\\wsl.localhost`
  run `wsl.exe -d <distro> --cd <folder> git …`, i.e. git *inside* the
  distribution. Only the launcher differs: the parser of `--porcelain=v2
  --branch -z`, the per-repository cache and the git column are shared
  (`y_plore::gitstatus`). Why:
  * S6: over `\\wsl.localhost`, `git.exe` takes ~430 ms and libgit2 8-12 s
    for a tiny repository, against ~90 ms inside (almost all of it the
    `wsl.exe` start); both also refuse the repository ("dubious ownership"
    unless the owner check is switched off) and, with it off, report files as
    modified that git inside the distribution does not (modes or line
    endings). So WSL needs the command line anyway, as do fetch, pull and the
    other actions (the user's credentials, hooks and config).
  * S7, first run on a small repository: libgit2 ~5-12 ms against `git.exe`
    38 ms (30 ms of it process start). A background refresh hides that, so
    libgit2 would only add a second backend and a C library to a
    size-optimized build for ~30 ms.
  * eza, a libgit2 user, has no answer to the ownership or slow-share
    problems either (it shows no git information when the open fails) and
    notes that `statuses` "takes a long time".
  * **Open**: libgit2 for local repositories stays an option only if S7 on the
    largest local repository shows `git.exe` too slow; the git column's
    backend interface keeps that door open.
  * Details worth taking from eza: one status per repository, kept; remember
    the paths that are not repositories; a map, not a scan, to look up a row.
  Spike shared with `y-term`'s S3.

## WSL: a dedicated analysis

WSL folders are reachable from Windows as `\\wsl.localhost\<distro>\…`
(formerly `\\wsl$`). They are served by a **9P file server inside the WSL VM**
through a network redirector. Consequences, to verify in spike S6:

* **Enumeration works with the same code** (it is a UNC path), but every
  directory read is a round trip into the VM, and per-entry metadata is
  slower than on NTFS. Large trees (`node_modules`, `target/`) are where it
  hurts.
* **Change notifications are not reliable** over this path (expect none):
  refresh is manual or by slow polling while visible.
* **Accessing a distribution starts it** (and the VM if it is not running),
  which takes seconds. So the sidebar lists distributions **from the
  registry** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss`, one
  subkey per distribution with its `DistributionName`), without running
  `wsl.exe` and without touching `\\wsl.localhost`. A distribution is only
  contacted when the user opens it.
* **git over 9P is slow and wrong** (measured in S6): `git.exe` scanning a
  Linux worktree through 9P takes ~430 ms and libgit2 8-12 s where Linux `git`
  inside the distribution takes ~90 ms, and a Windows git reading a Linux
  repository disagrees on file modes or line endings (2 files "changed" on a
  repository that git inside reports clean). Windows git and libgit2 also
  refuse such a repository as owned by someone else. Git for these folders
  therefore always runs inside the distribution.
* **Listing over 9P is fast** (measured in S1/S6): ~1 ms for a small folder,
  ~155 ms for 100 000 entries (NTFS: ~36 ms), while any process started per
  request costs ~90 ms (`wsl.exe`) before doing anything.

Two levels of support:

1. **Level 1, a slow location (first version).** `\\wsl.localhost` paths
   are treated like a network share: asynchronous listing, no watcher,
   manual/poll refresh, git run *inside* the distribution (`wsl.exe -d
   <distro> --cd <path> git status --porcelain=v2 …`), never `git.exe` or
   libgit2 over 9P (decided after S6, see "Git integration"). "Open terminal here" runs
   `wsl.exe -d <distro> --cd <path>`. Little code, already useful.
2. **Level 2, an agent (only if level 1 is too slow).** A small helper
   running *inside* the distribution, started once per distribution through
   `wsl.exe` and kept alive, speaking a compact binary protocol over its
   stdin/stdout: list a directory (`getdents64` + `statx`, natively fast),
   watch with `inotify` (real change notifications), run git natively. The
   Windows side uses it as another enumerator/watcher/provider behind the same
   interfaces as local folders.
   * Costs: shipping a Linux binary (a static `musl` build of a tiny Rust
     crate in the same workspace, cross-compiled), versioning the protocol,
     getting the binary into the distribution (run it from `/mnt/c/…`
     directly, or copy it into `~/.cache`), the start-up latency of
     `wsl.exe`, and keeping the agent's lifetime tied to the explorer's.
   * A no-binary variant (`find -printf` / a shell script) is a cheaper
     intermediate step, without `inotify`.
   * File operations between Windows and Linux still go through 9P
     (`IFileOperation` on the UNC path); within one distribution, the agent
     can do them natively (`cp`, `mv`).

Decision rule: build level 1, measure it on a real `node_modules`-sized
tree, and start level 2 only if the numbers say so. S6 so far points to level
1 being enough (listing over 9P ~1 ms small, ~155 ms for 100 000 entries;
git inside ~90 ms); a Linux agent would only pay for itself through `inotify`
(change notifications) or a very large tree, neither measured yet. A cheaper
step before any binary: one long-lived `wsl.exe -d <distro> -- bash` fed
commands over stdin, to avoid the ~90 ms of each `wsl.exe` start (untested).

## Relation to Y-Term

`y-term`'s exploration proposes a compact `ls` view, git context providers
and multi-window `cp`/`mv`, and stops at "this is a small file manager, a
different product". Proposed split:

* **`y-plore`** is the file manager: tabs, list, file operations, sidebar.
* **A shared crate**, created when the second user actually exists (not
  before): the listing engine (enumerator, compact entry store, watcher), the
  context-provider trait and the git provider. `y-term`'s `ls` view becomes a
  second surface over the same listing.
* **Cross-links**: "Open terminal here" in `y-plore` opens `y-term` (or the
  user's configured terminal) in that folder; `y-term` can "reveal" its cwd in
  `y-plore`.

## Spikes, before any phase

Each answers one question that changes a decision; throwaway UI only.

| # | Spike | Answers |
| --- | --- | --- |
| S1 | `FindFirstFileExW` vs `GetFileInformationByHandleEx` into the compact store, 100 k entries, + virtual `ListView` + system image list | Listing time, memory per entry, scroll smoothness, **whether the target working set is realistic** |
| S2 | Custom title bar with tabs: DWM frame, Mica, dark title, Snap Layouts, drag to reorder; drawn with GDI, DirectWrite-on-DIB and Direct2D | **What "nice tabs" cost** in MB for each renderer, and which one to keep |
| S3 | Dark mode on `ListView`, header, scrollbars, edit control, menus | Whether the themed common controls are acceptable, or rows must be custom-drawn |
| S4 | `IFileOperation` on an STA worker, clipboard interop with Explorer, drag and drop both ways | That file operations behave exactly as in Explorer |
| S5 | Shell context menu on demand: time to first show, working set before/after, after `CoFreeUnusedLibraries`; out-of-process variant | Whether "More options" can stay in-process |
| S6 | Listing and `git status` on `\\wsl.localhost` vs inside the distribution, on a large tree; distribution discovery from the registry | Whether WSL level 2 is needed |
| S7 | `git status --porcelain=v2` timing on a small and a huge repository (shared with `y-term`'s S3) | Refresh strategy for the git column |
| S8 | Breadcrumb, go-to box with terminal-like completion, tree docked or as a flyout (see "Getting to a folder fast") | Whether reaching a folder is as fast as intended, the cost of the tree, and which tree mode to keep |
| S9 | Column view (Miller columns, as in the macOS Finder): one list per folder level side by side, details of a selected file, only the newest column read in the background | Whether a column view is worth having next to the details list, and what each open column costs |

S1–S3 decide the direction and should come first. They are built in the
`y-plore` crate; how to run them, and the results, are in
[`apps/y-plore/docs/spikes.md`](../../apps/y-plore/docs/spikes.md).

### Spike results

What each spike decided, with the evidence (measured on the development
machine, Windows 11, NTFS SSD, warm cache; details and raw numbers in
[`apps/y-plore/docs/spikes.md`](../../apps/y-plore/docs/spikes.md)). "Open" is what the
spike did not settle.

| # | Decision | Evidence | Open |
| --- | --- | --- | --- |
| S1 | Enumerate with `GetFileInformationByHandleEx` (default); compact store; **our own natural sort**; icons by extension through the system image list, **per-file icons lazy** (visible rows, worker, bounded cache) | 100 000 entries read in 34–43 ms, held in 6.2 MB (65 bytes each); sort 11 ms against 159 ms for `StrCmpLogicalW`, same order as Explorer on System32; private WS 8–9 MB with listing and icons; eager per-file icons took 20 s for 12 000 `.exe`/`.lnk` | Scroll smoothness of the window part not written down |
| S2 | **GDI renderer** for the title-bar tabs, corners and hover fills blended by hand; **Mica given up**, so there is no extended frame and nothing to hide: the frame keeps Windows' borders and `WS_SYSMENU`, `WM_NCCALCSIZE` removes the caption, and we draw the strip and track the system menu ourselves. (Removing `WS_SYSMENU` was only the cure for Windows' own caption buttons showing through a Mica frame, which the CPU and Direct2D renderers needed.) | GDI clearly faster and lighter than the CPU buffer and Direct2D; the CPU renderer is slower and its smaller blue title bar leaves a black strip; the doubled min/max/close buttons appeared only with Mica, and the setting fixed them | Tab drag between windows, Snap Layouts: no explicit confirmation yet |
| S3 | **Themed common controls** (`DarkMode_Explorer`/`ItemsView`) are acceptable in dark mode, with the **header text fix on** (the header keeps black text otherwise) | Live run: render OK | Remaining table rows (tree, edit, menus) not written down |
| S4 | **`IFileOperation` on an STA worker**; clipboard as `CF_HDROP` + `Preferred DropEffect`; drag out by `SHDoDragDrop` with a data object (parent folder + child ids); drop in through the folder's own `IDropTarget`; a change watcher re-lists | Copy, cut, paste, recycle and permanent delete, rename, new folder, copy path, drag in and out, watcher: all work | Conflict dialog, a big copy, undo, long paths and UNC |
| S5 | **The shell context menu never lives in the explorer**: it is built in a short-lived helper process | In-process: +73 DLLs and +5.5 MB private WS on the first menu, `CoFreeUnusedLibraries` gives back ~16 DLLs; helper: 300–700 ms per menu (≈15–40 ms of it process start), explorer unchanged | |
| S10 | **Own internal menu** (GDI popup, first row of icon buttons) as the default; **"More options…" = the helper's shell menu**, started when that entry gets the focus, shown at the internal menu's place; the helper lingers until the chosen command's windows are gone | Internal menu first paint 4.6–15.5 ms; helper ready 470–1030 ms after the menu opened | Tooltips on the icon buttons; the shell menu opens at the list item, not at the internal menu (accepted); customization (`y-plore.xml`) not built |
| S6 | **WSL level 1** (a slow location): list over `\\wsl.localhost`; git always **inside** the distribution; distributions from the registry; no Linux binary | Listing over 9P ~1 ms (19 entries), ~155 ms for 100 000 (NTFS ~36 ms); any `wsl.exe` call ~90 ms; Windows git over 9P ~430 ms, libgit2 8–12 s, both with false "changed" files and the ownership refusal, git inside ~90 ms | A big folder over 9P; `inotify` (no change notifications over 9P) |
| S7 | **One git backend: the git command line** (`git.exe`, or `wsl.exe … git` inside a distribution); libgit2 only if a very large local repository shows `git.exe` too slow | `git.exe` 36–40 ms (≈30 ms process start); libgit2 5–12 ms and +0.3–0.4 MB in our process; same counts | A repository with tens of thousands of files |
| S8 | Go-to box: **Tab completes as in a terminal**, **Space is always a space**, `\` or `/` confirms a selected suggestion; the box lists subfolders under it | User run: "much better" after the change | **Tree: which mode, or at all** (docked, flyout, hidden) not decided; listing in the box is synchronous (needs the worker) |
| S9 | Column view: the **focused column plus one**, each column **remembers its selection** (a chain, grey when unfocused), ← hides and → restores one level, type-ahead in every virtual list (`LVN_ODFINDITEM`) | User run: works after two fixes | Whether the column view is kept at all (it is an extra view, not phase 1) |

Corrections to what this document assumed before: names are sorted with our
own comparison, not `CompareStringEx` (25× faster, same order); per-file
icons are mandatory lazy; owner-data lists need `LVN_ODFINDITEM` for
type-ahead; a GDI renderer is enough for anti-aliased-looking tabs.

## Phases (after the spikes)

1. **Skeleton**: one window, custom frame and tab strip, virtual list of one
   folder, navigation (double-click, back/forward/up, breadcrumb, typed path),
   open with the default program. Per-extension icons. Measured against the
   targets. Planned in
   [`apps/y-plore/docs/design/skeleton.md`](../../apps/y-plore/docs/design/skeleton.md).
2. **Tabs for real**: several tabs and windows, drag between windows, pinned
   tabs, stale/dropped listings for background tabs, watcher on the visible
   tab.
3. **File operations**: rename, new folder, delete, copy/cut/paste, drag and
   drop, through `IFileOperation`; our own context menu.
4. **Sidebar and config**: favourites (`y-plore.xml`), session pins, recent
   folders, drives, known folders; quick jump; type-to-filter; session restore.
   Planned in
   [`apps/y-plore/docs/design/sidebar-and-state.md`](../../apps/y-plore/docs/design/sidebar-and-state.md).
5. **Shell menu on demand, properties, open with**; per-file icons for
   `.exe`/`.lnk`/`.ico`; hidden/system files toggle; columns and sort
   persistence.
6. **Git** column, status bar, actions.
7. **WSL** level 1 (then level 2 if S6 says so).
8. **Optional**: resident mode with tray and hotkey, default-file-manager
   registration, split view, single-file preview pane, documentation set
   (README, user manual, configuration reference, development notes, as for
   the other apps).

## Open questions

Settled by the spikes (see "Spike results"):

* **List**: the themed virtual `ListView`, with the header text fix (S3).
* **Renderer for the custom parts**: GDI (S2).
* **Shell context menu**: a helper process, behind our own menu (S5, S10).
* **WSL level 2**: not needed so far; no Linux binary (S6).
* **Minimum Windows version**: Mica is given up, so the frame needs nothing
  newer than what the GDI strip and the extended frame need; Windows 10 has
  not been tried.

Still open:

* **Resident or not by default**, and is the tray icon expected for this app
  as for the rest of the suite?
* **Replacing Explorer** for "open folder": in scope at all, and if so with
  which safeguards?
* **Shared crate with `y-term`**: confirm the split, and when to extract it.
* **The folder tree**: docked, flyout, hidden, or not at all (S8 settled the
  go-to box, not the tree).
* **The column view** (S9): kept as an optional view later, or dropped.
* **libgit2 for local repositories**, only if a very large repository shows
  `git.exe` too slow (S7).
