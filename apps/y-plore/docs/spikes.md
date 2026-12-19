# Y-Plore — spikes

The spikes of [`docs/design/file-explorer.md`](../../../docs/design/file-explorer.md)
("Spikes, before any phase"). They decide the direction: is the memory target
realistic, what do nice tabs cost without WinUI, how far do the standard
controls go in dark mode, how fast one gets to a folder (S8), and whether a
Finder-like column view earns its place (S9). Throwaway
code; the parts worth keeping (`listing`, `icons`, `lister`, `complete`) are in the crate's library.

> **The spikes' code was removed on 2026-12-05; the last commit with them is `3f6e4d5`.** This page keeps their results. To run
> one again: `git worktree add ../y-plore-spikes 3f6e4d5`, then the commands
> below in that folder. The "to run" headings below are as they were then.

Build once, in release (the numbers only mean something there):

```sh
cargo build -p y-plore --release
```

The executables land in `target/release/`: `s1-bench.exe`, `s1-list.exe`,
`s2-tabs.exe`, `s3-dark.exe`, `s4-fileops.exe`, `s5-shellmenu.exe`, `s6-wsl.exe`, `s7-git.exe`, `s10-popmenu.exe`, `s8-nav.exe`, `s9-columns.exe`, `s11-fileicons.exe`. Each one carries the suite's manifest (common
controls v6, per-monitor DPI v2), which is why they are binaries and not
examples.

## S1 — listing, sorting, icons, memory

### Headless benchmark (`s1-bench`) — measured 2026-11-18

```sh
s1-bench make <dir> 100000            # empty files, 24 extensions, 1 % folders
s1-bench list <dir> [--repeat 5] [--per-file]
```

On this machine (Windows 11, NTFS SSD, warm cache):

| Folder | Entries | Read (handle / Find) | Sort by name: `StrCmpLogicalW` / Rust natural | Store | Icons by extension |
| --- | --- | --- | --- | --- | --- |
| generated | 100 000 | 42 ms / 44 ms | 160 ms / 6.5 ms | 6.2 MB (65 B per entry) | 40 ms, 25 types |
| `C:\Windows\System32` | 5 037 | 1.1 ms / 1.4 ms | 3.1 ms / 0.4 ms | 0.3 MB | 87 ms, 56 types |
| `C:\Windows\WinSxS` | ~25 000 | — | 83 ms / 20 ms | — | — |

Memory (private working set, Task Manager's "Memory" column): 0.9 MB at
start, **8.3 MB with the 100 000-entry listing alive**, 9.2 MB once the icons
are looked up. Looking up icons maps about 10 MB of *shared* shell DLLs
(working set 15 → 25 MB) but adds only ~1 MB private.

Findings:

* **Reading is not the problem**: 100 000 entries in ~43 ms either way. The
  handle method (`GetFileInformationByHandleEx`) is ~5 % faster locally; it
  should matter more over SMB (64 KB per round trip). Keep it as the default.
* **`StrCmpLogicalW` is the bottleneck** (a shlwapi call per comparison:
  ~160 ms for 100 000 names). `listing::natural_cmp`, in Rust, is **~25×
  faster** and gives **exactly Explorer's order** on System32 and SysWOW64;
  on WinSxS 22 rows of ~25 000 differ (long hex runs with leading zeros).
  It reproduces Explorer's word sort (hyphens and apostrophes ignored,
  symbols < digits < letters, leading zeros as the last tie-break). The two
  can be compared live with F6 in `s1-list`/`s3-dark`.
* **Per-file icons must be lazy.** `--per-file` (real `.exe`/`.lnk`/`.ico`
  icons, which reads each file) took **20 s for 12 000 such files** (empty
  files here, so the shell's failure path; real files are also slow). The
  design's "visible rows only, on a worker, bounded cache" is a requirement,
  not an optimisation.
* **The store**: 65 bytes per entry once shrunk (32-byte record + UTF-16
  name + 4-byte order index). Growth without `shrink_to_fit` leaves ~45 %
  slack: shrink when a listing is complete.

### Window (`s1-list`) — to run

```sh
s1-list [folder] [--per-file] [--find]
```

A virtual list view (`LVS_OWNERDATA`) with the system image list, fed by the
background lister in batches. Status bar: entries, read time, time to the
first rows, sort time, icon types, and memory, refreshed every second.

Keys in the list: Enter/double-click opens, Backspace up, F5 re-read, F6
switch the sort (Rust / `StrCmpLogicalW`), F7 switch the read method, F9 trim
the working set. Click a column header to sort.

What to note:

| Check | Result |
| --- | --- |
| Private WS just after start, on a small folder | |
| … on the 100 000-entry folder (`s1-bench make`) | |
| … after F9 (what stays needed) | |
| First rows on the 100 000 folder: do they appear before the end? | |
| Scrolling 100 000 rows (drag the thumb, PgDn held): smooth? | |
| Selection, type-ahead (type a name), rubber-band, Ctrl+A | |
| A network share or `\\wsl.localhost\...`: window stays responsive while reading? | |
| `--per-file` on a folder of real `.exe`/`.lnk` (e.g. Start Menu): how long, does the UI stay usable? | |

## S2 — tabs in the title bar (`s2-tabs`) — to run

```sh
s2-tabs gdi
s2-tabs cpu            # default
s2-tabs d2d
s2-tabs cpu --no-mica
```

Live run (2026-11-24): the GDI display is good. The CPU renderer is slower,
and its blue title bar is smaller, leaving a small black strip; the doubled
min/max/close buttons are fixed by the default setting. GDI stays.

### Short version: what is still worth checking (5 minutes)

Already decided, nothing to test: the GDI renderer is the one to keep (faster
and lighter than the other two), Mica is given up, and the default way of
hiding Windows' own caption buttons works. So **ignore the renderer tables and
the F2 table below** and run only the GDI one:

```sh
s2-tabs gdi
```

You see a window whose title bar is our own strip of tabs. Try, and only
write down what does not work or looks wrong:

1. **The window:** drag it by the empty part of the strip; double-click that
   part (it maximizes); resize from the edges and corners, the top edge too.
2. **Windows' own features on our strip:** hover the maximize button (does the
   Snap Layouts flyout appear?); right-click the empty strip and press
   Alt+Space (does the system menu with Restore, Move, Size... appear?).
3. **Tabs:** Ctrl+T adds one; click one to switch; close with its × or a
   middle-click; drag one left or right to reorder it.
4. **Tabs between windows:** start `s2-tabs gdi` a second time, drag a tab out
   of the strip (a new window should appear where you drop it), then drag a
   tab onto the other window's strip (it should join it).
5. **Looks:** switch Windows between light and dark (does the strip follow?),
   move the window to a monitor with another scale (does everything stay
   sharp?), click another window (are the tab titles dimmed?).

The long tables below are the complete list, for reference.

The same window drawn by three renderers:

* **gdi**: GDI fills and ClearType text in a DIB-section back buffer; only
  the corners of rounded shapes and the translucent hover fills are blended
  by hand, per pixel, so they are anti-aliased. No alpha reaches the screen
  (so no Mica). First run: the fastest and lightest of the three.
* **cpu**: our own premultiplied pixel buffer (like `y_core::overlay::Canvas`),
  anti-aliased shapes, grayscale text, real alpha; no GPU.
* **d2d**: Direct2D + DirectWrite on an HWND render target.

Run each one in its own process (the DLLs a renderer loads stay loaded) and
read the body of the window: renderer, last paint time, F8 (average of 200
repaints) and memory. The tabs themselves are covered further down.

| Check | gdi | cpu | d2d |
| --- | --- | --- | --- |
| Private WS after start | | | |
| Private WS after F9 | | | |
| F8 average paint (ms), maximized | | | |
| Text quality (tab titles), shapes (rounded tabs) | | | |
| Mica visible behind the strip (not black)? | n/a | | |

With Mica (cpu, d2d), the whole window is an extended DWM frame, and Windows
keeps drawing its own minimize/maximize/close buttons there, under our
transparent strip (first run: doubled glyphs in the top-right corner). F2
cycles how they are hidden; the body shows the current setting. The system
menu (right-click on the strip, Alt+Space) is shown by `s2-tabs` itself in
every setting, so it cannot depend on `WS_SYSMENU`:

| F2 setting | Windows' buttons gone? | Snap Layouts on hover? | Right-click strip: system menu? | Alt+Space? | Taskbar Shift+right-click? |
| --- | --- | --- | --- | --- | --- |
| no `WS_SYSMENU` (default) | | | | | |
| theme attribute `WTNCA_*` | | | | | |
| off (the bug, for comparison) | | | | | |

Note the strip's colour too: with "Show accent colour on title bars"
turned on in Windows' colour settings, it may be the accent colour rather
than Mica's grey.

Frame behaviour, for any renderer:

| Check | Result |
| --- | --- |
| Drag the window by the empty strip; double-click it maximizes | |
| Resize from all edges and corners, top edge included | |
| Hover the maximize button: Snap Layouts flyout appears? | |
| Win+Arrow snapping, Aero Shake, maximize/restore | |
| Maximized: strip fully on screen, nothing cut at the top | |
| Right-click the strip: system menu (also on + and the search button, not on a tab) | |
| System menu items greyed right: Restore only when maximized, Move/Size/Maximize not when maximized | |
| System menu: Move then Size with the arrow keys | |
| Alt+Space opens the system menu (every F2 setting) | |
| Search button (magnifier, left of minimize): hover, click lists the tabs, picking one activates it | |
| Many tabs: they shrink before reaching the search button, room is left to drag the window | |
| Move to a monitor with another scale: everything rescales | |
| Switch Windows between light and dark: follows? | |
| Window inactive: titles dimmed | |

### Tab behaviour

What the design's "Tab behaviour" section asks for, in the parts that need
no real folders. Each tab's title stands for its folder.

* **Drag inside the strip**: the tab follows the pointer, the others slide
  aside; pinned and normal tabs stay in their groups. Ctrl on release leaves
  a copy where the tab was.
* **Drag out** (about 20 px past the strip): a floating copy of the tab
  follows the pointer, the tab itself is dimmed. Back over the strip, it is
  a reorder again.
* **Release over another `s2-tabs` strip** (a bar marks the place): the tab
  moves there; the window it left closes if it was its last tab. The other
  window may be another process: the tab travels as `WM_COPYDATA`.
* **Release anywhere else**: a new window there with the tab; for the only
  tab of a window, that window moves there. Ctrl copies instead of moving;
  Esc cancels.
* **Closing by mouse** (close button, middle-click): tab widths stay frozen
  until the pointer leaves the strip.
* **Hovering a tab** highlights the other tabs with the same title (make
  some with Ctrl+drag).
* **Right-click**: Close tab, Close other tabs, Close tabs to the right, Open
  in new window, Pin/Unpin, Duplicate, Reopen closed tab.
* **Keys**: Ctrl+T, Ctrl+Shift+T (reopen), Ctrl+W (not on pinned tabs),
  Ctrl+N (new window), Ctrl+Tab/Ctrl+Shift+Tab and Ctrl+PgDn/PgUp (switch),
  Ctrl+Shift+PgDn/PgUp (move the tab), Ctrl+1…8, Ctrl+9 (last), Ctrl+P (pin).

| Check | Result |
| --- | --- |
| Reorder by dragging: smooth, neighbours slide, groups respected | |
| Drag out: the floating tab follows; back in: reorder resumes | |
| Drop on another window's strip: marker, then the tab is there (this failed before the rework) | |
| Same between two processes (`s2-tabs gdi` twice) | |
| Drop on the desktop: new window under the pointer with the tab | |
| Only tab: window moves to the drop point, or merges into another strip | |
| Pinned tab dropped on another strip: lands among the pinned ones | |
| Ctrl+drop: copy, inside the strip and onto another window | |
| Esc during a drag, and Alt+Tab during a drag: nothing dropped, no floating tab left | |
| Close several tabs by clicking the same spot: widths frozen, then re-flow when leaving the strip | |
| Duplicate highlight on hover | |
| Tab menu and keys | |
| Closing the last window ends the process (Task Manager) | |
| Y-Snap minimize popup on an `s2-tabs` window (after rebuilding Y-Snap) | |

## S3 — dark mode on standard controls (`s3-dark`) — to run

```sh
s3-dark [folder]
```

Edit (address bar, Enter navigates), combo box (switches the list's view),
buttons, check boxes, tree (favourites and drives), the S1 list on a real
folder, status bar, right-click menu with a submenu and check marks. Buttons:

* **Mode**: system → dark → light;
* **List theme**: auto, `Explorer`, `DarkMode_Explorer`, `ItemsView`,
  `DarkMode_ItemsView`;
* **Own row colours**: our selection colour via `NM_CUSTOMDRAW`;
* **Header text fix**: our header text colour via the list's subclass.

Dark mode uses `uxtheme.dll`'s unnamed exports (ordinals 104, 133, 135,
136; see `src/dark.rs`). The status bar says whether they were
found.

What to note, in dark mode:

| Control | Looks right? | Notes |
| --- | --- | --- |
| Title bar | | |
| List: background, text, hover, selection (each list theme) | | |
| List: header (with and without the fix) | | |
| List: scrollbars | | |
| List: tooltips (hover a truncated name) | | |
| List with own row colours | | |
| Tree: background, text, expand buttons, selection, scrollbar | | |
| Edit and combo box (closed and dropped down) | | |
| Push buttons | | |
| Check boxes (text is expected to stay black) | | |
| Status bar (expected to stay light) | | |
| Right-click menu, submenu, check mark, disabled item | | |
| Switching mode live: everything follows without restarting? | | |

First live run (2026-11-24): in dark mode the column headers keep black text
and cannot be read unless the header text fix is on. It is now on from the
start (the checkbox is checked; still switchable to compare). So the hybrid
needs that fix for the header; the rest of the table is still to be filled.

What each result decides: if the list, tree, edit and menu are right with
`DarkMode_Explorer`/`DarkMode_ItemsView` and the header fix, the design's
hybrid stands (themed common controls). If only the rows are wrong, keep the
control and draw rows ourselves (own row colours). The status bar and check
boxes are expected to need our own drawing; Y-Plore would draw its own
status bar anyway.

## S4 — file operations (`s4-fileops`) — to run

```sh
s4-fileops [folder]
```

The S1 list plus everything phase 3 needs, to see whether the shell's own
machinery behaves as in Explorer (library: `fileops`, `clipfiles`, `watch`):

* **Operations** run by `IFileOperation`, one batch per action, on a worker
  STA thread (`fileops`); the window never blocks, the shell shows its own
  progress and conflict dialogs. The status line reports each result and its
  time.
* **Clipboard** (`clipfiles`): `CF_HDROP` + `Preferred DropEffect`, both ways.
* **Drag out**: a data object from `SHCreateDataObject`, `SHDoDragDrop` (the
  shell's own drag source, so the drag image comes for free).
* **Drop in**: the folder's own `IDropTarget` (`BHID_SFUIObject`), registered
  on the list and re-registered when the folder changes.
* **Watcher** (`watch`): `FindFirstChangeNotificationW` on the shown folder,
  re-list 250 ms after the last change (not while renaming).

Keys: Ctrl+C / Ctrl+X / Ctrl+V, Delete (Recycle Bin), Shift+Delete
(permanent), F2 (rename in place), Ctrl+Shift+N (new folder, then renamed in
place), Ctrl+Shift+C (path as text); the list's own Enter, Backspace, F5, F9.
Try it in a scratch folder.

| Check | Result |
| --- | --- |
| Ctrl+C here, paste in Explorer; copy in Explorer, Ctrl+V here (and cut both ways) | |
| Paste into the same folder: "- Copy" name as in Explorer | |
| Paste a name that exists elsewhere: conflict dialog (replace / skip / both) appears, in front of the window | |
| A large copy (a few GB, or many small files): window stays responsive, progress dialog, cancel works | |
| Delete: Recycle Bin; Explorer's Ctrl+Z undoes it? Shift+Delete asks for confirmation | |
| Delete a read-only file / a file in use / without rights: the shell's error dialog, status says so | |
| Rename with F2: only the name selected (not the extension)?; invalid name, existing name: shell message | |
| Ctrl+Shift+N: folder created, selected, editor open; `New folder (2)` when taken | |
| Drag from the list to an Explorer window, the desktop, a mail/browser upload box: drag image, copy vs move, Shift/Ctrl change the effect | |
| Drag from Explorer into the list; drag within the list onto itself (same folder) | |
| Drop onto a *folder row* (not supported yet: the list's own target is the shown folder) | |
| A change made in Explorer shows up within ~0.3 s; no refresh loop while a copy is running | |
| Long path (> 260), UNC share, `\\wsl.localhost\...`: copy, delete, rename | |
| Working set before / after a first operation (status bar): what the shell loads | |

First live run (2026-11-24): copy, cut, paste, both deletes, rename, new
folder, copy path, drop in, drag out and the watcher all work. Drag out first
failed because `SHCreateDataObject` was given absolute item lists with no
parent folder; it wants the parent folder plus each item's last id
(`ILFindLastID`), as `drag` in `s4-fileops` now does. The rest of the table
above is still to be filled in (conflicts, big copies, undo, long paths and
UNC/WSL, working set).

Known spike limits: the list re-reads on every change and loses its selection
(a phase-2 watcher would patch the listing); no drop target on folder rows; no
"cut" dimming of the source rows; no own progress or undo (Explorer's undo
stack is used if the shell offers it); the 260-char `MAX_PATH` of the
drag/clipboard path lists is the shell's, not ours.

## S5 — shell context menu on demand (`s5-shellmenu`) — to run

```sh
s5-shellmenu [folder]
```

The S1 list; a right-click shows the real shell menu (`IContextMenu` of the
selection, or of the folder on the empty part), built only at that moment
(library: `shellmenu`, with the owner-draw forwarding "Send to" and "Open with"
need). The status line gives, for each menu: bind + `QueryContextMenu` time,
entries, the verb chosen, total time, DLLs loaded before → after, private
working set before → after.

* **Right-click**: the menu. **Shift+right-click**: with the extended verbs.
* **F3**: switch where the menu is built. *In-process*: this process, so the
  extension DLLs stay loaded. *Helper process*: this same exe started with
  `--host`, which builds, shows and runs one menu and exits, taking its DLLs
  along. The status then gives the time from the click to the menu being ready
  (process start included), and the main process's memory, which must not move.
* **F8**: `CoFreeUnusedLibraries` + trim; DLLs and working set before → after.
  Tells whether the in-process DLLs can be taken back.

Try the same selections in both modes, in a fresh process each time (first
menu is the cold one, the second the warm one): a file (`.txt`), an `.exe`, a
folder, several files, the empty background, a file with third-party
extensions installed (7-Zip, Git, an antivirus, OneDrive).

| Check | in-process | helper |
| --- | --- | --- |
| First menu (cold): bind + query, total to visible | | |
| Second menu (warm) | | |
| Private WS before → after the first menu, and after F8 | | n/a |
| DLLs before → after (F8 gives some back?) | | n/a |
| Menu looks complete: Open with, Send to (icons), 7-Zip / Git submenus | | |
| Commands work: Open, Open with, Properties, Compress, Cut/Copy, Rename | | |
| Delete / Paste from the menu (background menu: Paste, New, Properties) | | |
| Helper: menu comes to the front, closes on a click elsewhere, no stray window | n/a | |
| A broken or slow extension: does the main window stay alive? | | |

What it decides: if the in-process cost is small (a few MB private WS and
F8 gives most of it back), "More options" stays in-process. If not, or if a
slow extension freezes the window, the helper variant is the way and its
click-to-ready time must be acceptable.

### Result (live run 2026-11-24, from `target/release/s5-shellmenu.log`)

| | in-process | helper |
| --- | --- | --- |
| First menu (cold), bind + query | 282 ms (446 ms on a `.md`) | 275-670 ms, every time (typically ~400 ms) |
| Later menus (warm) | 85-165 ms, +0.1-0.2 MB each | same as cold |
| Process start | n/a | 15-40 ms |
| DLLs | 46 → 119 on the first menu (+5 for a folder) | explorer unchanged (the helper has 119-123, then exits) |
| Private WS | 2.3 → 7.7 MB (+2.6 MB more for a folder), plateau ~10.5 MB | explorer unchanged |
| `CoFreeUnusedLibraries` (F8) | 16-17 DLLs back (115 → 98, 120 → 104); the next menu reloads them (+5.5 MB again) | n/a |
| Background menu | 35 ms | n/a |

Three helper runs took exactly ~669 ms (a `.md` file and 2 items): probably
one slow extension. Not covered by the log: choosing a command (every line has
`chosen=-`), how complete and nice the menu looks, an `.exe`. `total_ms` in the
log includes the time the menu stayed open and means nothing; `build_ms` and
`click_to_ready_ms` are the timings.

**Decision (user, 2026-11-24)**: the shell menu is always built in the helper
process, behind an internal, customizable menu with a "More options…" entry
that is prepared in the background while the internal menu is open (see the
design, "Shell interop"). ~400 ms is more than acceptable. In-process is
dropped. The internal menu, with an icon row on top, is spike S10.

Known spike limits: the keyboard menu key opens the menu at the pointer, not
at the focused row; no "New" submenu handling beyond what the shell does by
itself; the helper does not report which command was chosen.

## S10 — internal menu with an icon row, "More options…" prepared in the background (`s10-popmenu`) — to run

```sh
s10-popmenu [folder]
```

The S4 list (so every entry works) with the menu decided after S5: our own
popup, and the real shell menu behind a "More options…" entry. Library:
`popmenu` (the menu), `shellmenu` (now split into `prepare` and `track`).

* **Right-click**: the internal menu, drawn with GDI in a topmost
  non-activating popup that runs its own modal loop (mouse captured, keyboard
  taken from the owner's focus). First row of icon buttons: Cut, Copy, Paste,
  Rename, Delete; then Open, Copy as path, Delete permanently, and
  "More options…" (chevron). On the empty part: Paste, New folder, Refresh,
  Copy folder path, More options…. Keys: ↑ ↓ Tab, ← → in the icon row (→ on
  "More options…" opens it), Home/End, Enter/Space, Esc.
* **"More options…"** is the shell menu, built in a helper process (this same
  exe, `--host`): it builds the menu, tells the explorer it is ready, and
  waits to be told where to show it, or to be killed when the internal menu is
  dismissed.
* **Shift+right-click**: skips the internal menu, straight to the shell menu.
* **F3**: *when the helper starts* while the internal menu is open: `immediate`,
  `delay150`, `hover` (default, decided: when "More options…" is highlighted, mouse or
  keys), `click` (only on the click: the 400 ms baseline).
* **F4**: the menu's theme: system, dark, light.
* **Log**: `s10-popmenu.log` next to the exe, one `menu` line per menu:
  `first_paint_ms` (click to a visible menu), `open_ms` (how long it stayed
  open), `helper_start_ms` / `ready_ms` (since the menu opened),
  `helper_build_ms`, `wait_after_more_ms` (what the user waited after clicking
  "More options…": 0 when the helper was ready), `result`, `helper_wasted`
  (started, then not needed: the price of an early trigger). The helper adds
  its own `host` lines.

For each trigger, try the same things a few times: right-click a file, then
click "More options…" quickly (under a second), after a few seconds, and not
at all (pick Copy, or Esc).

| Check | Result |
| --- | --- |
| First paint of the menu (log `first_paint_ms`): instant? | |
| Icon row: look, hover, spacing; compared with Explorer's | |
| Icon-only buttons without tooltips: understandable? (tooltips are not built) | |
| Cut / Copy / Paste / Rename / Delete from the row do what the keys do | |
| Keyboard: ↑ ↓ ← → Home End Enter Esc; nothing leaks to the list behind | |
| Mouse: click, click outside (closes), click another window / Alt+Tab (closes) | |
| Right-click again on another row while open (closes, then?) | |
| Dark and light (F4), and following Windows' setting; DPI on another monitor | |
| Menu near the right and bottom edges: stays on the screen | |
| `wait_after_more_ms` per trigger when clicking "More options…" quickly / after a few seconds | |
| `helper_wasted` rate per trigger when you do not use "More options…" | |
| Shell menu after "More options…": same position, in front, commands work, no stray window | |
| The helper process disappears when the menu is dismissed (Task Manager) | |
| Rounded corners and shadow (Windows 11); Windows 10 not tested | |
| Memory of the explorer while the helper runs (it stays flat) | |

First live run (2026-11-24): the menu looks good; first paint of the internal
menu 4.6-15.5 ms. With `delay150` the helper was ready 470-1030 ms after the
menu opened (build 285-815 ms), so a click after ~1 s finds it ready
(`wait_after_more_ms=0`); every dismissal left a wasted helper. Three bugs in the
shell menu, fixed after it: it opened at the click and not where the internal
menu was (it now takes the internal menu's top-left, as Explorer's "Show more
options" does); it had no focus (the foreground right given to the helper at
spawn is cancelled by the user's own click: it is given again when "Show" is
sent), so it did not close on a click elsewhere; and commands seemed to do
nothing (`chosen=properties` was accepted, but the helper exited at once and
took the dialog, which the shell opens from its own thread, with it: the helper
now stays until its windows are gone, at least 1.5 s, and flushes the
clipboard for Cut/Copy before exiting). To re-check.

Second run: the shell menu works (its position is still the list item rather
than the internal menu; accepted for now). **Decision (user)**: the helper
starts when "More options…" has the focus, by mouse or keyboard (`hover`,
now the spike's default; the other triggers stay switchable with F3 for
comparison).

What it decides: the helper trigger (the cheapest one that makes "More
options…" feel instant), whether a GDI popup is good enough as the menu
(first paint, look, dark), and what the icon row needs next (tooltips,
configuration).

Known spike limits: no tooltips, no submenus, hover fills not anti-aliased,
entries fixed in code (the `y-plore.xml` customization is not built), the
menu is drawn at the click and shifted inside the work area (it does not flip
above the pointer), and as in S4/S5 the modal loops run inside the window
procedure of the main window (`y_core::window` does not guard re-entrancy).

## S6 — WSL from Windows (`s6-wsl`) — to run

```sh
s6-wsl                                                   # distributions only
s6-wsl \\wsl.localhost\<distribution>\<folder> [--repeat 5] [--trust]
```

Headless, **read-only, creates nothing**; the folder is one you choose. Library:
`wsl` (distributions from the registry, UNC path splitting) and `gitstatus`.

Without a folder: the distributions from `HKCU\…\Lxss` (name, WSL version,
disk location), read without starting anything, and what `wsl.exe -l -q`
costs. With a folder (this **contacts that distribution, and starts it if it is
stopped**, so the very first `wsl.exe` run shows the cold start; run it once on
a stopped distribution if you want that number):

* the start-up cost of any `wsl.exe` call (`wsl.exe -d <distro> -- true`);
* the folder listed over `\\wsl.localhost` by our own lister (both methods),
  then inside the distribution by `find -printf` and `ls -f`: what a
  no-binary agent could do, `wsl.exe` start included;
* `git status` by `git.exe` over `\\wsl.localhost` against `git` run inside the
  distribution (`wsl.exe -d … --cd … git status`), with and without untracked
  files, if the folder is in a repository, and libgit2 on the same
  `\\wsl.localhost` folder. Windows git and libgit2 refuse repositories owned
  by another user: if that is what the message says, run again with
  `--trust` (`safe.directory=*` for that one command; the owner check off for
  libgit2).

Already known (from the S1 benchmark, 100 000 empty files in one folder):
NTFS ~36 ms, `\\wsl.localhost` ~155 ms; `wsl.exe` ~115 ms per call on a running
distribution against ~7 ms for a process started inside it.

| Check | Result |
| --- | --- |
| Distributions listed from the registry, time; same as `wsl -l`? | |
| Cold start of a stopped distribution (first `wsl.exe -d … -- true`) | |
| A small folder over `\\wsl.localhost` vs inside: which is faster | |
| A big folder (thousands of entries): over 9P vs `find -printf` / `ls -f` | |
| `git status`: `git.exe` over `\\wsl.localhost` vs inside, small and big repository | |
| Does `git.exe` over `\\wsl.localhost` need `--trust`? Same counts as inside? | |
| Level 1 (slow location, git inside on demand) enough, or is the agent needed? | |

First run (2026-11-24, a 19-entry folder in a small repository of the Ubuntu
distribution, running; no `--trust`):

| | Result |
| --- | --- |
| Distributions from the registry | 0.0 ms (`wsl.exe -l -q`: ~35 ms) |
| Start-up of any `wsl.exe` call | 87-108 ms (median 92) |
| Listing over `\\wsl.localhost` | ~1 ms (both methods) |
| Same folder by `wsl.exe` + `find -printf` / `ls -f` | 83-96 ms: the `wsl.exe` start alone |
| `git status`, `git.exe` over `\\wsl.localhost` | FAILED: dubious ownership |
| `git status`, libgit2 over `\\wsl.localhost` | FAILED: not owned by the current user |
| `git status` by `wsl.exe` + git inside | ~87 ms, 78-95 (the `wsl.exe` start; the status itself is negligible) |

So: over 9P a small folder is ~90× faster than any per-call process (the
~90 ms of `wsl.exe` is the floor of an agent started per request; only a
persistent one could compete, and 1 ms is already instant); and Windows-side
git, in either form, refuses a distribution's repositories unless the owner
check is switched off, so git inside the distribution is the default route for
them. Not measured yet: a big folder over 9P, and git over UNC with `--trust`
(slow, or only blocked?). An untested cheap level 2 without a Linux binary: one
long-lived `wsl.exe -d <distro> -- bash` fed commands over stdin, which avoids
the ~90 ms per call.

Second run, with `--trust` (same repository): over `\\wsl.localhost`, `git.exe`
takes ~430 ms and libgit2 **8-12 s**, against ~90 ms for git inside the
distribution; and both Windows-side tools report **2 changed** files where git
inside reports **0**: they agree with each other, so it is how Windows sees
Linux files (modes or line endings, not yet pinned down), not a bug of one
tool. Over `\\wsl.localhost` git is slow *and* gives false "modified" marks.
Decision: repositories under `\\wsl.localhost` are always read by git inside
the distribution (`wsl.exe -d … --cd … git status`), never by `git.exe` or
libgit2 over the share.

eza (a libgit2 user, `src/fs/feature/git.rs`) does nothing about this: it
opens with `open_ext` (`FROM_ENV`), calls `statuses(None)` (libgit2's default
options) once per repository and caches it, has no threads, timeouts, owner
check handling or UNC handling (on Windows it only strips `\\?\`), and a
repository it cannot open is silently shown without git information. Its own
comment says `repo.statuses` "takes a long time". Worth taking from it: one
status per repository, kept; remembering paths that are not repositories
(`misses`). Not worth taking: its lookups scan the whole status list each time
(a map is needed for a list of many rows). It has no upstream or ahead/behind
either.

What it decides: if listing over `\\wsl.localhost` stays within a few times
NTFS and git inside the distribution is acceptable at the user's repository
sizes, level 1 is enough and no Linux binary is shipped.

## S7 — `git status` timing (`s7-git`) — to run

```sh
s7-git <repository folder> [--repeat 5] [--trust]
```

Headless, **read-only, creates nothing**: git runs with `--no-optional-locks`
so `status` does not even refresh the index. Library: `gitstatus` (the runner
and the parser of `--porcelain=v2 --branch -z`, with unit tests).

The question is **`git.exe` as a child process or libgit2 (`git2` crate) in
our process**, so both are measured on the same repository, with the same
options (untracked folders collapsed, renames detected, ignored left out):

* `git.exe`: how long finding the root takes (our own walk up looking for
  `.git`), the cost of starting it alone (`git --version`), `status` and
  `status -uno`, each with first run (cold-ish), minimum, median and maximum,
  and what the output gives: branch, upstream, ahead/behind, changed,
  untracked, unmerged, bytes.
* libgit2, in this process: `status` and `status -uno` **reopening the
  repository each time** (no state kept) and **keeping the handle** (what a
  long-lived explorer would do), with the open and status times apart, the
  same counts, and **this process's memory before and after** (libgit2 holds
  the index and objects in our process; `git.exe` pays that in a child that
  exits).

Run it on a few repositories of different sizes of your choice, with the
working tree clean and with some changes. `git2` is a dependency of the
`y-plore` spikes only (built without TLS or SSH: status needs neither).

| Check | Result |
| --- | --- |
| Process start alone (`git --version`) | |
| `status` on a small repository; on the largest you have | |
| `status -uno` vs `status`: how much do untracked files cost | |
| libgit2 reopened each time vs `git.exe`: faster or slower, per size | |
| libgit2 with the handle kept: how much faster than reopening | |
| libgit2's memory cost in this process (before → after) | |
| Same counts from `git.exe` and libgit2 (renames, submodules, ignored)? | |
| First run vs the next ones (file cache) | |
| Right after a build (many ignored or untracked files) | |
| Counts parsed match `git status` by hand | |
| Is a background refresh on change (debounced) cheap enough, or does a huge repository need `core.fsmonitor` / a timeout showing "…"? | |

First run (2026-11-24, `ypo-lite` itself: 378 tracked files, 16 changed, 21
untracked, a large ignored `target/`):

| | `git.exe` | libgit2, reopened | libgit2, handle kept |
| --- | --- | --- | --- |
| `status` | 38 ms (min 36, max 41) | ~11.8 ms median (open 0.9 + status ~10) | 5.6 ms |
| `status -uno` | 39 ms | ~10 ms | 5.2 ms |

`git --version` alone takes ~30 ms: process start is ~80 % of `git.exe`'s time
here. libgit2's first call took 161 ms (one-time initialization: do it on the
worker at start-up). Memory in our process: private working set 0.7 → 1.1 MB,
private bytes 1.0 → 1.4 MB. Counts identical (16 / 21 / 0, and 16 with `-uno`).
libgit2 does not report the upstream or ahead/behind yet (not implemented in
the spike, `graph_ahead_behind` would do). Too small a repository to decide:
the largest repository and a WSL one are still to run.

Second run (2026-11-24, a larger repository, `main` tracking a `gitea`
remote, 11 untracked, nothing changed):

| | `git.exe` | libgit2, reopened | libgit2, handle kept |
| --- | --- | --- | --- |
| `status` | 40 ms median (35-42) | 7.3 ms (open 0.9 + status 6.2) | 4.6 ms |
| `status -uno` | 36 ms | 6.6 ms | 4.2 ms |

Same shape as the small repository: `git.exe` is ~30 ms of process start plus
~6-10 ms of work, libgit2 only the work. Memory in our process +0.3 MB private
working set. The numbers are almost identical to the 378-file repository's, so
this one is probably not large enough to show a difference in scaling: nothing
here changes the decision (git command line everywhere), and the case where
`git.exe` or libgit2 might behave differently (tens of thousands of files)
is still unmeasured.

What it decides: whether the git column runs `git.exe` or libgit2 (the
design says `git.exe` first, as an assumption: the numbers above settle it;
actions such as fetch and pull would still go through `git.exe`, for the
user's credentials and hooks), and the refresh strategy: on every watcher
event, debounced, or limited by repository size.

## S8 — getting to a folder fast (`s8-nav`) — to run

```sh
s8-nav [folder]
```

The S1 list with, above it, back/forward/up, a tree button and the
breadcrumb; a folder tree that is hidden, docked or a flyout. What it should
do is in the design, "Getting to a folder fast"; in short:

* **Breadcrumb**: click a segment to go; click a chevron `›` to open the
  go-to box on that folder; `«` lists the folded segments when the path is
  too long.
* **Go-to box** (click the empty part of the bar, Ctrl+L, Alt+D or F4): the
  current folder's subfolders are listed under it.
  * typing filters (names starting with the text first, then containing it);
  * Tab completes as in a terminal: the only folder starting with the text
    (and goes into it, `\` added), or what several share; with nothing more
    to complete it selects the first match, then the next ones. ↓ / ↑ select
    the next / previous suggestion, Shift+Tab goes back through them,
    PgDn/PgUp by pages;
  * `\`, `/` or → confirm the selected one and list its subfolders; without a
    selection, they are typed as usual. Space is always a space;
  * Backspace drops the selection; on an empty fragment it goes up;
  * Enter goes (to the single match if there is one); Esc drops the
    selection, then closes the box; a click on a suggestion confirms it;
  * `~\`, `%APPDATA%\`, `D:`, `\server\share\` work.
* **Tree**: Ctrl+Shift+E or the tree button docks/hides it (the list
  follows a mouse selection at once, a keyboard one after a 300 ms pause);
  Ctrl+E opens it as a flyout over the list (Enter or a click goes and
  closes it, Esc or clicking elsewhere closes it). It reveals the current
  folder when shown, **without listing anything**: each level not opened
  yet shows only the folder on the path and a grey "… show all folders"
  ghost entry (click it, or Enter on it, to list that level). Moving to
  another folder collapses and frees the levels the previous reveal opened;
  levels you opened yourself stay. Stock shell icons, by drive type. The
  status bar shows the tree's last listing (count, time, folder).
* **Back/forward/up**: the buttons, Alt+← / Alt+→ / Alt+↑.

Status bar: the list's numbers, tree mode and item count, memory. The
suggestion list's header line: how many folders match, and the listing time.

| Check | Result |
| --- | --- |
| Reach a deep folder by keyboard only (e.g. `C:\Users\…\Dev\Github\ypo-lite\y-plore\src`): keystrokes, feel | |
| Tab: one match completes and goes in; several complete to what they share; then cycles | |
| Space typed in a name (`Program Files`), `\` confirming a selected suggestion | |
| Backspace climbing up the path in the box | |
| Large folder in the box (`C:\Windows\WinSxS`): listing time in the header, typing stays fluid | |
| Slow location in the box (a share, `\wsl.localhost\…`): how long it blocks (no worker yet) | |
| Breadcrumb: segments, chevrons, `«` on a long path with a narrow window | |
| Tree docked: reveal on navigation, expand speed, keyboard browsing | |
| Tree flyout vs docked: which one is useful | |
| Memory with the tree expanded deep (status bar) | |
| Ghost entries: reveal a deep folder on a share, then "show all" on one level — the branch already shown stays expanded, no duplicate | |
| Navigate elsewhere (breadcrumb, box): the old partial levels fold away, item count drops | |
| Icons: folder / open folder on the selection, drive types | |
| Anything missing to "get there fast" | |

Known spike limits: light theme only; folders are listed synchronously
(the time is shown, the worker is for later); no favourites or recent
folders in the box yet.

## S9 — column view (`s9-columns`) — to run

```sh
s9-columns [folder]
```

The macOS Finder's column view (Miller columns): one column per folder
level, side by side, scrolling horizontally. Selecting a folder opens its
column to the right; selecting a file shows its details there instead
(name, type, size, modified, attributes). The first column lists the
drives; the start folder (default: the user's profile) is revealed level by
level, each one selected in its parent's column.

Each column is an owner-data list view (as in S1/S3) over its own
`Listing`; only the newest column is read, by the window's one background
lister, and a newer selection cancels it. A selection made in a column
still being read is followed once that column is complete.

* **Keys**: ↑/↓ and type-ahead in a column; → or Enter into the selected
  folder's column; ← or Backspace back to the parent column; Enter or
  double-click on a file opens it; F5 re-reads the focused column; F9 trims
  the working set.
* **What is shown, and the memory of the choices** (decided with the user,
  2026-11-24): the focused column, and **one** column right of it with what
  its selection holds; nothing deeper. Each column remembers its selected
  entry (the "chain"): ← closes the columns beyond the child column but keeps
  the choices, and the selection of the column it leaves stays, in the grey
  of an unfocused list; → goes back into that remembered entry (not the first
  of the list) and opens the next column with its remembered selection, one
  level per key press, so ← ← → → returns to where you were. Moving up or
  down in a column chooses another entry there and forgets everything after
  it (the chain is cut); the same entry again keeps it. (First version of
  this restored the whole chain with one →: it reused the start-up reveal,
  which also moves the focus into each column it selects in. Restoring a
  remembered selection now never moves the focus, and only the focused column
  and the ones left of it open their selection.)
* **Mouse**: click a folder or a file; the horizontal scroll bar; a click on
  the empty part of a column drops its selection, and the columns to its
  right.

Status bar: column count, time to follow the last selection, the last
listing (entries, read time, first rows, shown after), memory.

| Check | Result |
| --- | --- |
| Start: the profile revealed column by column, the last level focused | |
| Holding ↓ in a big column of folders: the right column keeps up, no flicker | |
| Holding ↓ through `C:\Windows`: no stale column left when releasing | |
| → / ← / Enter / Backspace moving between columns feel like the Finder | |
| ← ← then → →: back on the same entries (the chain is remembered); the first entry only where nothing was chosen | |
| ← then ↑/↓ in the parent column, then →: the new choice, with nothing remembered after it | |
| After ←: the left-over selection is grey and clearly not the focus; nothing deeper is shown | |
| A large folder (`C:\Windows\WinSxS`): first rows, then complete; select while it is read | |
| Deep path: columns scroll, the newest one stays in view; scroll bar works | |
| File details panel: right content, readable | |
| Long names: ellipsis, label tip on hover | |
| An unreadable folder (`C:\System Volume Information`): empty column, error in the status bar | |
| Memory with 8–10 columns open (status bar), after F9 | |
| Move to a monitor with another scale: columns rescale | |
| Is the column view worth keeping as a view of the list (next to details)? | |

First live run (2026-11-24): works, but hard to navigate. Two causes found in
the code. (1) **Going back left the stale columns open**: ← only moved the
focus, so the columns beyond stayed, with the old selection still highlighted.
Model now (the Finder's, and ranger/yazi's preview pane): the focused column
plus **one** column showing what is selected in it, nothing deeper; going back
closes everything beyond that column and clears its selection. (2) **No fast
jump**: an owner-data list view cannot search by itself, and nothing answered
`LVN_ODFINDITEM`, so typing letters did nothing, here and in every other list
of the spikes. `Listing::find_prefix` and `FileList::on_find_item` now answer
it (case ignored, from the current row, wrapping), in `Browser` too (S1, S4,
S5, S10). Other apps with this view, from a web search (thin on key details):
Finder (arrows, Cmd+Up for the parent), ranger/yazi (fixed parent | current |
preview, `h`/`l`), Files for Windows, OneCommander, SPAN Finder; a reviewer of
one of them calls keyboard use "a confusingly dangerous cluster of 'where's the
focus?'", so a clear focus is the point to get right.

Known spike limits: fixed column width (no resize handles), light theme
only, hidden and system files shown, no watcher, no horizontal wheel.

**Result** (user, 2026-11-29): good. The checks above were not recorded one by
one. What it takes to have it in the app:
[`design/display-modes.md`](design/display-modes.md), "Column view".

## S11 — a file's own icon

Since step 4 of `design/icons.md`, a method `ours` runs the app's own loader
(`listing/fileicons.rs`) on the same files. (`s11-fileicons`) — run 2026-11-27

```sh
s11-fileicons [file...]
```

No window. For `docs/design/icons.md`, §2 (where what follows from it is
written): which call gives the icon of an `.exe`, `.ico` or `.lnk` without
adding it to the system image list. Each way runs in a process of its own,
after what the app has already done there (the system list, the lookups by
extension). The files: four of Windows' programs (one without an icon), the
app's `.ico`, six shortcuts made in a temporary folder (to a program, with an
icon of their own, to a folder, a text file, an `.ico`, a broken one), and
those given. Its pixels are compared with what `SHGetFileInfoW(SHGFI_ICON)`
gives, at 16 px. **The list's count of images does not tell whether one was
added** (it stayed at 504 through lookups that got new slots): the probe is
the slot a program not asked about yet gets at the end.

| Way | Slot after (59: none taken) | DLLs loaded | Private bytes, once | Compared with the shell's |
| --- | --- | --- | --- | --- |
| nothing asked | 59 | 0 | 0 KB | — |
| `SHGetFileInfoW(SHGFI_ICON)` | 64 | 24 | +1.6 MB | the reference |
| `SHGetFileInfoW(SHGFI_SYSICONINDEX)` | 64 | 6 | +0.6 MB | — (an index) |
| `SHDefExtractIconW` | 59 | 0 | +0 KB | same for `.exe`, `.ico`; no `.lnk` |
| `IShellLinkW`, then `SHDefExtractIconW` | 59 | 5 | +0.4 MB | `.lnk`: only the arrow is missing |
| `IExtractIconW` (the shell's handler) | 59 | 14 | +1.3 MB | arrow missing; the text file's link further off |
| `IShellItemImageFactory` at 48 px | 64 | 8 | +0.8 MB | visibly different at 16 px |

An image list of our own, 1000 images (the same one, each added apart):

| Size | Per image | Each replaced in place | Cut to 32 images |
| --- | --- | --- | --- |
| 16 px | 1.1 KB | +0 KB | −956 KB |
| 20 px | 1.6 KB | +0 KB | −1.5 MB |
| 24 px | 2.4 KB | +0 KB | −2.1 MB |
| 32 px | 4.2 KB | +0 KB | −3.8 MB |

One run on one machine. **Not measured**: how long a lookup takes, real
shortcuts, files on a share or a removable drive, programs with unusual
icons. Give files as arguments to compare them.

## S12 — Windows icons for the sidebar

`s12-sideicons [folder-for-pictures]`, no window. Asks only **where** each
icon is, then reads it with `SHDefExtractIconW` (16 and 32 px).

| Entry | Where Windows says it is | Result |
|---|---|---|
| plain folder; fixed, removable, network, CD, RAM, unknown drive | `SHGetStockIconInfo(SHGSI_ICONLOCATION)` | all extracted; the pictures looked at are right |
| Desktop, Documents, Downloads, Pictures, Music, Videos | `IKnownFolderManager`, the definition's icon | all extracted, right |
| Home (the profile) | the same | **no icon** in the definition; `imageres.dll,-123` looks like the plain folder |
| WSL | `%SystemRoot%\System32\wsl.exe`, index 0 (not asked: the known place) | the penguin |

No module was loaded beyond what the program had at its start, and no slot
of the system image list was taken (a new program still got 59, S11's
control). One run, one machine; the time was not measured, nor a
distribution's own icon looked for.

## S13 — why a libgit2 status is slow (`s13-gitwhy`) — run

For [`design/git.md`](design/git.md). It started from a third S7
run (user, 2026-11-28) on a large repository (Citron), nothing changed:

| | `git.exe` | libgit2 |
| --- | --- | --- |
| `status` | 419 ms median (first 1 048) | 3.3 s, handle kept or not; **first call 61.7 s** |
| `status -uno` | 412 ms | 3.3 s (one run of the five: 32.6 ms) |

Memory in our process: private working set 0.6 → 1.9 MB. libgit2 is about
8 times slower than `git.exe` here, and untracked files are not the cost.
`s7-git` runs git first, with `--no-optional-locks`, then libgit2: **both read
the same index.** git coped with it.

**What was suspected:** libgit2 compares each tracked file's details with
those in the index and, where they differ, **reads the file** to compare
contents (`diff_generate.c`, `maybe_modified`).

```sh
cargo run -p y-plore --release --bin s13-gitwhy -- <repository root>
```

Read-only. It prints the tracked entries, the submodules and the settings that
bear on this, then times five variants of the status, **each run apart**, with
libgit2's own counts of stat calls and **files read**: full; without untracked
files; without submodules; commit against index; index against files.

`--update-index` adds a run that lets libgit2 update the index, then
read-only runs again. **It writes `.git/index`**: only on a copy of the
repository.

First S13 run (user, 2026-11-28, same repository, later than the S7 run):
3 674 tracked entries, 22 of them submodules, `core.autocrlf = true`.
Every variant: 0 entries, **0 files read**.

| Variant | Time after the first run | Stat calls |
| --- | --- | --- |
| A. full | 33–34 ms (first 41) | 4 029 |
| B. without untracked | 33–36 ms | 4 029 |
| C. without submodules | 22 ms | 4 029 |
| D. commit against index | 1.4–1.9 ms (first 7) | 0 |
| E. index against files | 33–39 ms | 4 029 |

So libgit2 is not slow on this repository in this state: about 100 times
faster than in the S7 run; the submodules cost about 11 ms. The index had
been written again in between (user).

Further runs (user, 2026-11-28):

* The original folder again, its index written since: `s7-git` gives
  `git.exe` 42–58 ms and libgit2 33–46 ms.
* **A fresh copy:** every libgit2 status reads **3 652 files**, 51.4 s the
  very first time, then 3.1–3.5 s. The commit-against-index part stays under
  2 ms. Why the first reading is that slow is not measured.
* `--update-index` on the copy: that run 3.5 s, then **36–57 ms, 0 files
  read**.
* `s7-git` on the copy afterwards, on the index libgit2 wrote: `git.exe`
  48–51 ms, libgit2 35–50 ms. git was not run on the copy before the update.
  A copy changes creation times, which both tools compare: it is not
  necessarily the same case as the original folder.

**Why git and libgit2 differ** (read in the sources, not proven for this
repository): this build of libgit2 compares file times **with their fractions
of a second** (`GIT_USE_NSEC`, set by `libgit2-sys`'s build script); git
compares them only with `core.useNanosec`, off by default (`statinfo.c`,
`environment.c`; the installed git and its setting were not checked). On
Windows both take the creation time as `ctime` and zero as file id, user and
group. Which detail made libgit2 read the files here is not known, nor why git
took 0.42 s in the first run against 45 ms later.

**libgit2's own index update is not safe to use** (read in the 1.9.7 sources,
not reproduced):

* It reads the index when a status starts and writes it at the end. The lock
  is taken for the write only, and nothing checks that the file is still the
  one read: **an index change made meanwhile (`git add`, a commit, a
  checkout) would be overwritten.**
* If the index is locked at that moment, the write fails and **the whole
  status fails**.
* It writes entries, `TREE`, `NAME` and `REUC` only: other optional
  extensions (untracked cache, fsmonitor) are dropped.
* Apart from writing: a mandatory extension it does not know (split index,
  sparse index) makes the index unreadable for it.

**Decision** (user, 2026-11-28): the **git command line** is the engine, with
libgit2 as a later fallback when git is not found.

## S14 — git badges on icons (`s14-badges`, the git plan's GS1) — run

```text
cargo run -p y-plore --release --bin s14-badges -- [icon-file...]
```

The app's list control with made-up rows; nothing on disk is listed or changed,
and git is not run. Rows: each state on a folder and on a `.rs` file, then on
other types and on shortcuts, ghost rows, and 2000 mostly clean rows to
scroll. Rows 3, 6, 14 and 17 start selected. Icon files given (`.ico`, `.exe`,
`.dll`) add a set of badges made of each.

It opens on method A, the plan's shapes, 8 px, no edge. The status bar says
what is shown. Keys (`Shift` reverses `S`, `H`, `F`, `G`, `I`):

| Key | Changes |
| --- | --- |
| `0` `1` `2` `3` | No badge; **A** composed images; **B** image list overlays; **C** drawn after the row |
| `S` | The plan's shapes; a check for staged; all dots; all squares; two sets of catalog glyphs; the files given |
| `+` `-` | The badge's size (5 to 14 px on a 16 px icon, scaled with the icons) |
| `H` | Edge: none; ring in the window's colour, white, black; white disc |
| `F` | A folder's badge: as a file's, smaller, hollow |
| `G` | A ghost's icon: faded by the list (`LVIS_CUT`), by us, not faded |
| `I` | Icons: the system's size, 16, 20, 24, 32 px |
| `T` | Light, dark |
| `C` | The git column's symbols: shown, not |
| `P` | Times 200 repaints of the visible rows with each method, in a box (`Ctrl+C` copies it) |

Limits: icons larger than the system's small ones are scaled from its large
ones, so they may look rougher than at that display scaling; `I` shows the
badge's size there, not the exact icon. The git column keeps the display's
scaling. The header's text stays dark in the dark theme. The glyphs need
Segoe Fluent Icons (Windows 11).

### What to look at

1. **Method** (`1`, `2`, `3`): do the three look the same? Look at edges (dark
   or jagged outlines), selected and hovered rows, the window unfocused,
   scrolling, and a shortcut's arrow. Then press `P`.
2. **Readability** (`S`, `+` `-`): which badges can be told apart **without
   reading the names**? At which size? Are catalog glyphs usable?
3. **Edge** (`H`): can an orange or green badge be seen on the yellow folder?
4. **Folders** (`F`): should a folder's badge differ from a file's?
5. **Ghosts** (`G`): which fading, with the name struck through?
6. **Themes and sizes** (`T`, `I`): does the choice hold in both themes and at
   the icon sizes you use?

### To report

The method, shape set, size, edge, folder variant and fading you choose; what
looked wrong; the text of `P`'s box (with the display scaling).

### Results

Run by the user on 2026-11-28. One repaint of the visible rows, average of
200, 16 px icons (display scaling not reported):

| Method | ms | Images in the list |
| --- | --- | --- |
| no badge | 7.69 | 8 |
| A, composed images | 6.94 | 35 |
| B, overlays | 7.02 | 22 |
| C, drawn after the row | 7.79 | 8 |

**Speed does not separate the methods.** A and B came out faster than no badge
at all, which badges cannot cause: differences of this size (under 1 ms) are
noise or the order of the runs (no badge ran first). One run only. A's count
is of the icon and state pairs painted so far; it grows with them.

The settings in that run's box were **not** a choice.

A second run, with a look the user liked:

| Method | ms | Images in the list |
| --- | --- | --- |
| no badge | 4.64 | 3 |
| A, composed images | 4.25 | 19 |
| B, overlays | 4.33 | 17 |
| C, drawn after the row | 4.82 | 3 |

What the user said:

* **No difference seen between A, B and C.**
* The black ring is "fine". Readability "depends on the mode" (which one the
  word means was not said).
* Several display scalings were tried.
* Liked: the plan's shapes **with a check for staged**, a badge of 16 px on
  32 px icons (that is **8 on a 16 px icon**), a **ring in the window's
  colour**, a **smaller** badge on folders, ghosts faded by the list
  (**`LVIS_CUT`**). "It should be something configurable in the app!"

**Result: B** (G2).

## S15 — one list, every view (`s15-views`) — to run

For [`design/display-modes.md`](design/display-modes.md): can the common list
control do the new layouts, **grouping** included? With S18 (a list of our
own, not written yet) it decides which control Y-Plore uses.

```sh
cargo run -p y-plore --release --bin s15-views -- <a folder>
cargo run -p y-plore --release --bin s15-views -- --rows 100000
cargo test -p y-plore --bin s15-views -- --ignored --nocapture   # no window
```

A folder is **only read**. A rename opens the box and **throws the name away**.
There is no drag, no menu on files and nothing is opened.

Every command is in the menu. The keys all hold `Ctrl`, so that plain letters
stay for type-ahead.

| Keys | Does |
| --- | --- |
| `Ctrl+1` … `Ctrl+5` | Details, content, list, grid, tiles |
| `Ctrl` `+` / `-` | The size (each layout keeps its own) |
| `Ctrl+D` | Compact (at start) or normal |
| `Ctrl+N` | Grid: names on one or two lines |
| `Ctrl+T` / `Ctrl+B` | Light or dark; made-up git badges and faded rows |
| `Ctrl+G` | Grouping: none, name, type, modified, size |
| `Ctrl+W` | The way to group: **A**, **B**, **C** (below) |
| `Ctrl+K` | Folds or unfolds the focused item's section |
| `Ctrl+A`, `F2` | Select all; the rename box |
| `Ctrl+I` | Report: selection, what is on screen, memory (`Ctrl+C` copies it) |

| Way | What |
| --- | --- |
| **A** | The control's groups on our virtual list, through the **undocumented** `IOwnerDataCallback` (`samples/s15-views/owner_groups.rs` has the sources) |
| **B** | A list that stores its items, with the control's groups as documented |
| **C** | Headings as rows of our own in the virtual list |

Limits: pictures above the small size are **scaled from the system's large
icons**, so big ones are rough (sharpness is S16, not to be judged here);
content rows have no hover look; way C's headings can be selected with the
mouse; a menu bar that stays light; the folder is read on the UI thread and
not sorted as the app sorts; weeks start on Monday.

### Asked of the control without a window

Run by Claude on 2026-11-29: the `--ignored` test above, a **debug** build, made-up
rows, a window never shown, one machine, one run reported (a second gave
nearly the same). **Nobody saw a picture**: "painted" means that painting into
a bitmap ran and more than one colour came out. It says nothing of looks,
keyboard or mouse.

| Question | Answer |
| --- | --- |
| Tile view with owner data | **Accepted**, and it asks for each tile's lines. Whether they show well: to see |
| All five layouts, changed on the live control | Accepted and painted, with badges and faded rows on |
| Top index and count per page | Right in details, content and list. In grid **and tiles**: 0 and the total (600) |
| What is on screen, by rectangles and binary search | The same as asking every item, in all five layouts; under 4 ms at 100 000 |
| Row height, live | Follows the images **up and down**. 16 → 19 px compact, 25 with 8 px of padding; 20 → 21, 24 → 25, 32 → 33 |
| **Way A** | **Works here**: 11 groups, room for headings in details, content, grid and tiles; folding hides the items |
| Way B | Works, with the same placing as A |
| **List layout, grouped** | **No headings** with A or B, as documented. (C puts a heading in a row's place) |
| Way A, content right after details | **Wrong rectangles** at the top: only 18 of the items 0..39 on screen. Right after scrolling, and right with B. Cause not established (both layouts are the control's details view, so it may not lay its groups out again) |

At 100 000 rows (times include the spike's own grouping, about 0.2 s of a debug
build for A and C):

| | A, by name | C, by name | B, by name |
| --- | --- | --- | --- |
| Making the grouped list | 0.2 s | 0.2 s | **7 s** |
| Changing to grid | 16 ms | 14 ms | **35 s** |
| Back to details | 17 ms | 13 ms | **7 s** |
| Select all | 1 ms | 1 ms | 0.3 s |
| Private working set, added | about 3.5 MB (ungrouped adds as much) | about 3.5 MB | **about 38 MB** |

One figure stands out: with A grouped **by modified date**, the first jump to
the middle took **0.64–0.67 s** in both runs (6–9 ms by name). Not explained.

**So far:** B is out at 100 000 rows. A is worth trying by hand. List layout
has no headings with the control's groups.

### First live feedback (user, 2026-11-29)

The checks below were not recorded one by one.

* **Content rows: not liked.** Explorer's *content* view is preferred: it has
  columns without headers, so the information **is aligned** from row to row.
* **Grouping: it works, but the feel is not wanted.** Explorer shows groups
  more like a **tree**. Way C is closer, but neither its look nor its
  behaviour is the same.

Explorer's own screens are the reference; what five screenshots show is in
[`design/display-modes.md`](design/display-modes.md), "The reference:
Explorer's screens".

### To check by hand

Try a real folder, then 100 000 rows. Each grouping check is for **way A**
unless it says otherwise.

| Check | Result |
| --- | --- |
| Details, content, list, grid, tiles: which look right, which do not? | |
| Switching layouts: do the selection, the focus and the first item shown stay? | |
| Grid: arrows in two directions, `Shift`, `Ctrl`+click, rubber band, type-ahead (type a name) | |
| The same in tiles and list | |
| Grid: long names on two lines and on one (`Ctrl+N`); the focused item's full name; tips | |
| Resizing the window: do grid and tiles rearrange well? | |
| `F2` in each layout: is the box on the name? In content rows, also while typing | |
| Content rows: readable? Selection, focus, window not active, light and dark | |
| Tiles: the two lines | |
| Compact against **Explorer's compact view**, side by side: is our compact as tight? Is normal roomy enough? | |
| Badges and faded rows (`Ctrl+B`) at 16, 48, 96 and 256 | |
| Dark theme: every layout, and **the group headings** | |
| Grouped: headings in details, content, grid, tiles | |
| Grouped: arrows, page keys and `Shift` across headings; in grid, down from a short last line | |
| Grouped: a click on a heading; its fold arrow and `Ctrl+K`; keyboard while a section is folded | |
| Grouped: `Ctrl+A` with a section folded, then `Ctrl+I`: are folded items counted as selected? | |
| Grouped: type-ahead to a name in a folded section | |
| Grouped: after changing size, layout or density, and from details to content: anything misplaced? | |
| 100 000 rows grouped (A): scrolling by wheel, scroll bar, `End`, by each grouping | |
| Way C, to compare: how bad are its headings in grid, tiles and list? | |
| Another display scaling | |

### To report

The table, the text of `Ctrl+I` where something looks wrong, and any crash or
hang, with what was done just before: **way A is undocumented**.

## S18 — a list of our own (`s18-owngrid`) — run, approved

For [`design/display-modes.md`](design/display-modes.md): can a list **of our
own** give the look and the behaviour wanted ("The reference: Explorer's
screens"), and at what cost? **Stage 1:** details and content, with groups.
**Stage 2:** grid and list. All four come from **one layout code**
(`place.rs`).

```sh
cargo run -p y-plore --release --bin s18-owngrid -- <a folder>
cargo run -p y-plore --release --bin s18-owngrid -- --rows 100000
cargo test -p y-plore --bin s18-owngrid -- --ignored --nocapture   # no window shown
```

A folder is **only read**. A rename opens the box and **throws the name away**.
It starts as the screenshots do: dark, details, grouped by date, newest first.

| Keys | Does |
| --- | --- |
| Up, down, page, `Home`, `End` | Move; headings take the focus |
| Left, right, on a heading | Fold, unfold |
| `Shift`, `Ctrl` with them; `Ctrl+Space` | Extend; move without selecting; turn on or off |
| Letters | Type-ahead |
| `Ctrl+1` … `Ctrl+4` | Details, content, grid, list |
| `Ctrl` `+` / `-`, `Ctrl+D`, `Ctrl+T` | Size; compact or normal; light or dark |
| `Ctrl+G` | Grouping: none, name, type, modified, size |
| `Ctrl+O` | Where folders go: first, follow the sort, among the files |
| `Ctrl+A`, `F2`, `Ctrl+I` | Select all; rename box; report |
| Mouse | A heading selects its group; its chevron or a double-click folds; `Ctrl`, `Shift`; wheel; a rubber band **from empty space** |

Sorting: the column headers in details (Windows' own header control), or the
*Sort* menu.

**What follows the user's decisions, and what Claude proposed:** headings
take the focus, select their group, and left and right fold them (user). A
folded heading selects nothing, a click selects a group, chevron or
double-click folds, folders first by default (Claude's proposals, taken for
this trial).

**Stage 2, as agreed with the user** (2026-11-30):

| Where | What |
| --- | --- |
| Grid, up and down | Row by row, headings on the way; from a heading, down goes to the group's first file; a shorter row gives its last file |
| Grid, left and right | On a file: the one before or after, through the rows of the group. On a heading: fold, unfold |
| List | Groups do **not** fold, and show no chevron. A group taller than the window goes on in more columns under its heading |
| List, folded elsewhere | All files show; leaving the list, the group is folded again (and its files unselected) |
| List, left and right | On a heading: the heading before or after |

Claude's choices where nothing was said: in the list, up and down go through
the lines in order, and left and right on a file go a column over (into the
next group at its edge); coming **up** into a grid from a heading goes to the
column last used.

Limits: no drag of files, no context menu, nothing opens; details does not
scroll sideways; **every column of the list is as wide** (Explorer's seem to
fit their names); a selected name in the grid does not open beyond two lines,
and names break between words first; no badges, no tips; pictures above the
small size are scaled from large icons; groups keep their order when the sort
is turned over (by date,
newest first); names are not in natural order; headings do not stay at the top;
the rubber band cannot start on a row; **no accessibility** (a screen reader
sees an empty window); the folder is read on the UI thread.

### Without a visible window

Run by Claude on 2026-11-29: tests of the model with no window (lines,
geometry, sort, selection, with 5 000 random steps showing that **no folded
item is ever selected**), then the `--ignored` check: a **debug** build, a
window never shown, one machine, one run, display at 100 % as far as the
pictures show.

* Keys and clicks sent as messages did what is expected: heading focus and
  selection, fold and unfold, a click and the chevron, type-ahead, the rubber
  band, the rename box opening and closing. **Not** tried this way: `Shift` and
  `Ctrl` from the keyboard (tested in the model), double-click, wheel, scroll
  bar, header clicks and resizing.
* The control painted itself and its header into pictures. Claude compared
  details (dark, light), content (dark) and compact content with a folded
  heading with the screenshots: headings, indent, highlight, aligned right
  column and separators are as in them. That is a still picture: no hover, no
  scroll bar, nothing moving.

At 100 000 made-up rows, grouped by name or date:

| What | Time |
| --- | --- |
| Making the control | 0.36 s |
| Sorting and grouping | 0.19–0.21 s (0.08 s not grouped) |
| One paint | 3–6 ms |
| One arrow down | about 0.2 ms |
| Select all | under 0.5 ms |
| Folding and unfolding every section | 2 ms |

Memory: the private working set went from 12.4 MB (the made-up rows) to
26 MB. **Not to be compared** with S15 or the app's targets: the spike keeps
a second copy of every name in lower case for sorting.

Size of stage 1: about 3 800 lines of Rust in `samples/s18-owngrid/`, tests
and checks included (not counted apart), plus S15's rows, groups and images,
reused.

**Stage 2, without a visible window** (Claude, 2026-11-30, same conditions;
the grid's and list's arrows are also tested without a window):

* Sent as messages, as expected: the grid's arrows; no folding in the list,
  its heading-to-heading and column-to-column moves; a group folded in the grid
  shown in the list and folded again after, nothing hidden selected; a click
  and the rename box in both.
* Pictures of the grid and the list match the screenshots in how groups sit.
* **Seen in a picture:** scrolled sideways, a list group whose first column
  has left the window **shows no heading**: the title is at the group's left
  end.
* At 100 000 rows grouped by date: changing to any of the four layouts and
  painting 4–6 ms; a paint at the end 4–8 ms; one arrow about 0.2 ms. Memory
  as in stage 1 (26 MB at the end).

### First live feedback (user, 2026-11-30)

**"The feeling is good!"** The checks below were not recorded one by one.

### To check by hand

| Check | Result |
| --- | --- |
| Details, next to Explorer: headings, indent, highlight, spacing | |
| Content, next to Explorer; a narrow window | |
| Compact and normal | |
| Hover, selection, focus outline; window not active; light and dark | |
| Up and down through headings: is the group's selection clear? | |
| Left and right on headings; where the focus and the view go | |
| `Shift` and `Ctrl`, keys and mouse, across headings | |
| Folded groups: `Ctrl+A`, then `Ctrl+I` | |
| Click, chevron, double-click on a heading | |
| Rubber band, with scrolling past an edge, with `Ctrl` | |
| Wheel (and touchpad), scroll bar, thumb at 100 000 rows | |
| Header: sort, resize | |
| Type-ahead; the rename box in both layouts | |
| Where folders go (`Ctrl+O`) | |
| Resizing, flicker; another display scaling | |

Grid and list:

| Check | Result |
| --- | --- |
| Grid next to Explorer: cells, spacing, names; each size, up to 256 | |
| Grid arrows, `Shift` and `Ctrl` across headings; rubber band | |
| Grid resized: cells rearrange, the place is kept | |
| List next to Explorer: columns, headings, their width | |
| List scrolled sideways: scroll bar, wheel, touchpad, band past an edge | |
| List: a group's heading gone off to the left: does it bother? | |
| List: arrows; window made shorter and taller | |
| A group folded, then the list, then back | |
| Changing layout: selection, focus and place | |

### Live feedback on stage 2 (user, 2026-11-30)

**"Globally good"**, with renaming to improve: in the grid the box was one
line, held to the cell's width, where Explorer's covers the whole name on as
many lines as it needs; and in general the box's text **did not sit on the
name**.

**Reworked the same day.** Painting and the box now get the name's place from
one function (`control/names.rs`); the box is a multiline edit control in
every layout, because only that one lets its text's place be set, and the 2
pixels it adds around that place are read back and taken off. In the hidden
window: the box's first letter is **at the name's top in all four layouts, and
at its left edge in details, content and list**; in the grid the box has the
name's width, showed a long name on 7 lines and grew with typing. Pictures
looked right for grid and content.

**Tried again and approved** (user, 2026-12-01): the fix solves the rename
problem.

### Still to report

What accessibility asks for (a UI Automation provider for a virtual, grouped
list, in four layouts); the cost of drag and drop, tips and badges.

## S19 — memory of a light list (`s19-light`) — run

For [`design/display-modes.md`](design/display-modes.md), "A light display".
**Question:** can a list of **our own** be as light on memory as today's? It
decides **V26** (one list for every display, or two). **The bar** (user,
2026-12-01): no more than **1 MB** above today's list in an ordinary folder;
100 000 entries judged apart. Compact details first.

| Mode | What |
| --- | --- |
| `--none` | No list: what the window and the listing cost alone |
| `--today` | The app's `FileList` (the common control, owner data, double-buffered) |
| `--light` | Our own: compact details, **a painting buffer one row high**, one bit an item for the selection |
| `--light-window` | The same with a buffer of the window's size, as S18 paints |

One program, one mode a process, and for all the same `Listing`, the system's
shared small icons, font, columns and window (880 by 900 at 100 %, or
maximized). So it compares **the lists**, not the app: what the app adds (its
own image list, looks, files' own icons, git) is in none of them.

```sh
powershell -ExecutionPolicy Bypass -File y-plore\samples\s19-light\run.ps1 -Folder <a folder>
```

It builds in release, then runs 48 times (4 modes, the folder and 100 000
made-up rows, two window sizes, 3 repeats): about 10 minutes (an estimate,
not timed). A window opens, scrolls by itself and closes each time. **Do not
touch the mouse or the keyboard** meanwhile. The folder is only read. At the
end it prints, for each set, the middle of the three runs.

Each run notes the memory at: the first paint; after scrolling to the end page
by page (each page painted and **timed**); with everything selected; after a
trim (`F9`); and after painting the whole window again. The last two are close
to nothing in every mode if little is touched again: **"first" and "scrolled"
are what compares.** The results file also has private bytes, the working set
and its peak.

**What these figures may miss:** a bitmap made with `CreateCompatibleBitmap`,
the buffer of both modes of ours, may be kept by Windows **outside** the
process's private memory. So `--light` and `--light-window` showing the same
would not prove that the buffer's size costs nothing. Windows' own surface for
the window (compositing) is not counted either, in any mode.

By hand, to judge "nice" and the drawing:

```sh
cargo run -p y-plore --release --bin s19-light -- --today <a folder>
cargo run -p y-plore --release --bin s19-light -- --light <a folder>
```

| Check, `--light` next to `--today` | Result |
| --- | --- |
| Still nice? Rows, hover, selection, header | |
| Wheel and touchpad: smooth, no flicker or torn rows | |
| Dragging the scroll thumb, at `--rows 100000` | |
| Resizing the window and a column | |
| Arrows, page keys, `Shift`, `Ctrl`, `Ctrl+A`, typing a name | |

**Limits:** light theme only; no sort, rename, drag, menu, tips, rubber band,
sideways scrolling or accessibility in `--light` (today's list has most of
these for free); one display scaling a run; **rows differ by about a pixel**
(below), so today's shows slightly more. Not tried: freeing what a richer
display made, on coming back to light.

### Without a visible window

Run by Claude on 2026-12-01, debug build, windows never shown, 2 000 made-up
rows, 100 %: the three lists scroll to the end and select all; rows a page:
**42 today, 40 light**; the light list's keys and type-ahead do what is
expected and a row paints into a bitmap; a whole measured run ends and writes
its lines, and `run.ps1 -Summary` reads them. A release build compiles. **No
memory or time figure from this means anything** (nothing is painted on
screen), and `run.ps1`'s runs themselves were **not** started.

### Measured (user, 2026-12-01)

Release build, 96 DPI, 3 runs each (the middle one below), no problem
reported. A folder of 244 entries and 100 000 made-up ones; the list at 847 by
838 pixels, then maximized, 1903 by 1106. **Private working set, MB, after
scrolling to the end:**

| Data, window | No list | Today | Light | Light, window buffer |
| --- | --- | --- | --- | --- |
| 244, normal | 2.09 | 2.61 | 2.61 | 2.59 |
| 244, maximized | 2.09 | 2.61 | 2.60 | 2.59 |
| 100 000, normal | 9.71 | 10.20 | 10.25 | 10.31 |
| 100 000, maximized | 9.69 | 10.19 | 10.23 | 10.22 |

**Result: the light list meets the bar.** In the folder it is within 0.01 MB
of today's, at the first paint too; at 100 000 entries within 0.1 MB at both
points, which is no more than the runs differ among themselves. Private bytes
agree as well, and our list's working set (with shared pages) is about 0.3 MB
**under** today's. Once scrolled, either list adds about 0.5 MB to no list.
What grows with the count is the **listing**, the same for all: about 7.6 MB
more at 100 000 entries.

**The buffer's size is not seen at all.** At 1903 by 1106 a window's buffer is
about 8 MB (arithmetic), and the window mode shows no more than the row mode
in any counter of the process, the peak working set included. So these
counters do not see such a bitmap: its cost is **not measured**, neither shown
nor ruled out.

**One page, scroll and paint, ms (mean, middle of the runs):**

| Data, window | Today | Light | Light, window buffer |
| --- | --- | --- | --- |
| 244, normal | 28.5 | 11.7 | 12.5 |
| 244, maximized | 63.6 | 18.1 | 20.5 |
| 100 000, normal | 7.3 | 3.0 | 3.5 |
| 100 000, maximized | 10.2 | 5.1 | 6.9 |

Ours is **not slower**. Not a measure of the controls alone: a page of
today's has 2 rows more (about 5 %), ours does less (no theme parts, none of
what it lacks), the folder gives only 4 to 6 pages, and what is seen on screen
afterwards is not timed. The two modes of ours also scroll differently (the
row one moves what stays on screen), so their gap is not the buffer's alone.

### By hand (user, 2026-12-01)

"Light look and feel good, it feel faster than 'today' during the 100,000
entries test." An overall judgement: the checks above were **not recorded one
by one**.

## S20 — screen readers and our list (`s19-light`, `--light-uia`) — run

For [`design/display-modes.md`](design/display-modes.md): one list was decided
(V26), and today's gives screen readers its content for free. **Questions:**
can ours give **the same**, what does it **cost in memory**, and does
**Narrator** read it well? Only the compact details list; **no groups**, no
other layout.

It is a mode of S19's program: `--light-uia` is `--light` plus a **UI
Automation provider** (`samples/s19-light/uia/provider.rs`). `uia/client.rs`
reads a list through the same interface a screen reader uses, only that
window.

**What today's list says**, and ours was written after (the client, windows
never shown, a French Windows):

| Element | Patterns | Ours |
| --- | --- | --- |
| List (no name) | Selection, Scroll, Grid, Table | The same; named "Files" |
| Row: list item | SelectionItem, ScrollItem | The same; **also** says "n of N" |
| Cell: text, three a row | GridItem, TableItem (its column's name) | The same, but not "focusable" |

Grid size, column names, a cell's column, the selection, and walking through
all rows gave the same answers. **Announcements** from under the list, after a
Down key: both say the new row is selected; today's also says "selection
changed" when a row was selected before, ours does not. With the client inside
the list's **own** process ours was heard twice, though raised once (traced);
from a process of its own, as a screen reader is, once.

**Nothing is kept for a row:** a provider is made when asked and freed when
the client lets go.

### To measure

```sh
powershell -ExecutionPolicy Bypass -File y-plore\samples\s19-light\run-uia.ps1 -Folder <a folder>
```

**Screen readers off.** 18 runs (today, light without a provider, light with
it; the folder and 100 000 made-up rows; 3 repeats). **Not timed**: the long
part is walking 100 000 rows, in 6 of the runs (today's and ours with the
provider); each walk is given up after 3 minutes. A window opens and closes
each time; do not touch it. A second process reads the list: its own memory is **not** counted.
Noted for the list's process: alone; once the first rows are read; the most
while every row is walked, and after; once the client is gone. The results
file holds a few of the folder's file names.

`light` has no provider: it shows what the S19 list gives (next to nothing)
and what answering costs.

**Not measured:** selecting **all** 100 000 rows then asking for the
selection, which makes a provider for each in ours.

### With Narrator

```sh
cargo run -p y-plore --release --bin s19-light -- --today <a folder>
cargo run -p y-plore --release --bin s19-light -- --light-uia <a folder>
```

Narrator is turned on and off with `Win+Ctrl+Enter`. Do the same in both, and
note where ours says **less, more or differently**.

| Check | Today | Ours |
| --- | --- | --- |
| Opening the window: the list, its focused row | | |
| Up, down, page, `Home`, `End`: each row read once; position in the list | | |
| `Shift` + arrows, `Ctrl+Space`, `Ctrl+A`: what is said of the selection | | |
| Typing the start of a name | | |
| Reading columns (`Ctrl+Alt` + arrows): column names and values | | |
| Scan mode (`Caps Lock+Space`) down the list, past what is on screen | | |
| Leaving the window and coming back | | |
| The mouse over rows | | |
| `--rows 100000`: does it stay quick? | | |

**Limits:** a provider names a **row number**: right here, where the listing
never changes; the app will have to name the item and tell of changes. No
`ItemContainer` or `VirtualizedItem` (today's has neither). Magnifier,
other screen readers, high contrast and groups are not tried. The system-wide
**focus** announcement, which Narrator follows, is raised but was **not** seen
by any check (listening for it would watch every program): Narrator is its
test.

### Without a visible window

Run by Claude on 2026-12-01, debug build, windows never shown, 2 000 made-up
rows: the comparison above; a whole measured run for today's and ours with the
client in a process of its own, to the end, and `run-uia.ps1 -Summary` reading
it. A release build compiles. **Its memory figures mean nothing** (nothing
painted, both lists in one process), the visible runs were **not** started,
and **Narrator was not tried**.

### Measured (user, 2026-12-01)

Release build, visible windows, 3 runs each; no failure, no walk given up.
**Private working set of the list's process, MB** (middle of the runs):

| Data, stage | Today | Light, no provider | Light with provider | Against today |
| --- | --- | --- | --- | --- |
| 244, no client yet | 2.27 | 2.26 | 2.28 | +0.01 |
| 244, first rows read | 2.61 | 2.58 | 2.67 | +0.06 |
| 244, all walked | 2.65 | 2.59 | 2.68 | +0.03 |
| 100 000, no client yet | 9.81 | 9.82 | 9.82 | +0.01 |
| 100 000, first rows read | 10.16 | 10.17 | 10.26 | +0.09 |
| 100 000, all walked | 10.15 | 10.17 | 10.34 | +0.19 |

* **Within the bar** (today + 1 MB) at every stage.
* The provider costs nothing until a client asks. With one, in the folder ours
  and today's differ by less than the runs do among themselves. At 100 000,
  all walked, the 0.19 MB is more than that spread (today 10.15 to 10.21, ours
  10.29 to 10.34); private bytes agree: today 12.57 to 12.63, ours 12.67 to
  12.86.
* Walking adds under 0.1 MB after the first read: **nothing grows with the
  rows walked** to speak of. Neither list gives memory back in the 3 seconds
  after the client left.

**What the client got:** the same from both lists with a provider: 244 and
100 000 rows, three columns and their names, the new row announced once after
Down, and as many children in a walk (246 and 100 002). The light list without
a provider gives its scroll bar and no row. **A walk of 100 000 rows** took
25.5 to 25.9 s on today's and 13.9 to 14.0 s on ours (the two figures each
printed); at 244, 0.1 s or less.

### Narrator (user, 2026-12-01)

"Two are giving the same result with the Narrator": today's list and ours with
the provider. An overall judgement: the checks in the table above were **not
recorded one by one**.

**Result:** for the compact details list, ours can give a screen reader what
today's gives, within the memory bar.

**Not tried:** selecting all of 100 000 rows then asking for the selection,
groups, the other layouts.

## S21 — the lean ways of getting an icon, against `y-core`'s `IconCache` (`crates/core/examples/icon_probe.rs`, since removed: it is in git) — run 2026-12-06

For `crates/core/docs/design/icons.md`, phase 0. Each way in a process of its
own, after the system image list and the lookups by extension (as S11). Slot 51
is "none taken". One run, one machine (Windows 11, with Office, Firefox, 7-Zip,
VS Code, TortoiseGit and a file-sync client installed).

| Way | DLLs | Private | Slot after |
| --- | --- | --- | --- |
| `IconCache::for_file(.txt)` | 13 | +1.2 MB | 51 |
| `IconCache::for_file(two programs)`, `(dll, 3)` | 0 | +0 | 51 |
| `IconCache` at 48 px (image factory) | 10 | +0.7 MB | **59** |
| `IconCache::for_file(two .lnk)` | **23**, with TortoiseGit's and the sync client's | +1.4 MB | **60** |
| `IconCache::for_directory` | 2 | +0.2 MB | 51 |
| `IconCache::for_stock` (3 icons, `SHGSI_ICON`) | 2 | +0.2 MB | **61** |
| `IconCache::for_store_app` | **35** | **+4.1 MB** | 59 |
| `ExtractIconExW` / `SHDefExtractIconW` (two programs, also at 48 px) | 0 | +0 | 51 |
| the type's `DefaultIcon` + `SHDefExtractIconW` (.png .zip .pdf) | 2 | +0.1 MB | 51 |
| folder, stock, plain document by their places + `SHDefExtractIconW` | **0** | **+0** | 51 |
| `IShellLinkW` on two `.lnk` + `SHDefExtractIconW` | 4 | +0.25 MB | 51 |

**From four threads at once** (4 x 25 rounds, a fresh call each time):

| Way | Without an icon |
| --- | --- |
| `IconCache::for_stock` | **225 of 300** |
| `IconCache::for_directory` | 14 of 100 |
| `IconCache::for_file(.txt)` | 9 of 100 |
| `IconCache::for_file(program)`; lean program, folder, stock, document | **0** |
| lean type | 100 of 400: all of them `.txt`, which is not a thread matter (below) |

So Y-Pop-config's mutex is about the `SHGetFileInfoW`/`SHGSI_ICON` family: the
lean ways never fail from several threads.

**Types** (68 common extensions): 48 name an icon file, **20 do not**: `.txt .log
.ini .ps1` (Notepad), `.mp3 .wav .flac .m4a .ogg .avi .mov .ts .webm` (Media
Player), `.bmp .gif .ico .tif .webp` (Photos): their `DefaultIcon` is a package
resource, `@{Pkg?ms-resource://…/x.png}`; `.exe` is `%1`; `.lnk` has none. These
are **the commonest types on a Windows 11 machine**: a plain-document fallback
would show them wrongly. Other types name a file that is not Windows' (Office,
VS Code, 7-Zip, Firefox, XnView): those work.

**Pixels** against `IconCache` (max channel difference of 255): at 16 and 32 px
a program, the folder and the stock icons are the same (max 0-1); a program at
48 px too (2). At **20 and 24 px** they differ a lot (max 142-255, 50-140 pixels
of 400-576): today's cache draws the 32 px icon smaller, the lean call asks the
shell for 20 or 24; **which looks better is not known** (to look at). Folder and
stock at 48 differ because today's are the 32 px icon enlarged. The fallback
document differs from `.txt`'s icon as expected.

**Not measured**: the cost of the system image list for the 20 types above
(S11: 6 DLLs, +0.6 MB, a slot per type, for the way Y-Plore's list does it), and
of reading the package's PNG ourselves; how long any of it takes; sharpness.

### S21, after phase 3 (2026-12-07): `IconCache` now made the lean way

The same probe, `cache_*` cases now running the new `IconCache` (the case
titles still name the old calls). Slot 51 is still "none taken".

| `IconCache` call | DLLs before → after | Private before → after | Slot before → after |
| --- | --- | --- | --- |
| `for_file(.txt)` (a type with no icon file: the system list) | 13 → **9** | +1.2 MB → +0.96 MB | 51 → 51 |
| `for_file(two programs)`, `(dll, 3)` | 0 → 0 | 0 → 0 | 51 → 51 |
| at 48 px | 10 → **0** | +0.7 MB → **0** | 59 → **51** |
| `for_file(two .lnk)` (arrow included) | 23 → **4** | +1.4 MB → **+0.28 MB** | 60 → **51** |
| `for_directory` | 2 → **0** | +0.2 MB → **0** | 51 → 51 |
| `for_stock` (3 icons) | 2 → **0** | +0.2 MB → **0** | 61 → **51** |
| `for_store_app` | 35 → 35 | +4.1 MB → +4.1 MB | 59 → 59 (unchanged: no other way) |

From four threads at once (4 x 25 rounds): **0 without an icon in every case**
(`for_stock` 225 → 0 of 300, `for_directory` 14 → 0 of 100, `for_file(.txt)`
9 → 0 of 100). Left: the type the system list serves (`.txt` and the other 19
of the 68 common types, 9 DLLs, about 1 MB once; from four threads the process
grew 4 MB and 25 modules, the shell's list at work) and Store logos.
