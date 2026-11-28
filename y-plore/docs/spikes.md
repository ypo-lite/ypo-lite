# y-plore — spikes

The spikes of [`docs/design/file-explorer.md`](../../docs/design/file-explorer.md)
("Spikes, before any phase"). They decide the direction: is the memory target
realistic, what do nice tabs cost without WinUI, how far do the standard
controls go in dark mode, how fast one gets to a folder (S8), and whether a
Finder-like column view earns its place (S9). Throwaway
code; the parts worth keeping (`listing`, `icons`, `lister`, `complete`) are in the crate's library.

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
| y-snap minimize popup on an `s2-tabs` window (after rebuilding y-snap) | |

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
boxes are expected to need our own drawing; y-plore would draw its own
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

For [`design/git-plan.md`](design/git-plan.md). It started from a third S7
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
