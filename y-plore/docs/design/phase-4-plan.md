# y-plore — phase 4: sidebar and config (draft)

Design: [`docs/design/file-explorer.md`](../../../docs/design/file-explorer.md),
sections "Layout", "Tabs, pins, favourites and quick access" and "Being
resident". Phase 4 in the design's list: favourites (`y-plore.xml`), session
pins (the **shelf** here, D5), recent folders, drives, known folders; quick
jump; type-to-filter;
session restore. With phase 4 and a first README and user manual, y-plore is
a **first version**: something to use every day instead of Explorer.

Status: **decided** (2026-11-25): D1–D5 and D7–D12 by the user, D6
follows from them. What is still marked "proposed" is a detail to confirm
while building. Slices 1 to 13 and 15 built (slice 8's part B on 2026-11-27), live checks
pending (below). Next: 14, 16 and 17; slice 19 (cleanup,
added 2026-11-26) whenever suits, its part C after the spikes are removed. Added after a first use (user, 2026-11-25):
D13–D15 and slices 11–15 (fixes, the breadcrumb's clicks, drive space,
the new-tab page, the folder tree).

## Where we start

* `y-plore.xml` exists (`settings.rs`): `<operations>`, `<tabs>`, read once at
  start, the suite's severity split, looked for with `--config`, next to the
  executable, then `%APPDATA%\Ypo-Lite\`.
* One process, several windows (`ui/toplevel.rs`); a tab travels as text
  (`model::tabs::encode`: location, history, sort, selection, scroll, pin),
  which a session file can reuse as it is.
* A second `y-plore` start is a second process, with its own windows.
* The strip's search button lists the tabs in a native menu: the slot kept
  for quick jump.
* The list has type-ahead (letters jump to a name, `LVN_ODFINDITEM`).
* y-pop had a fuzzy matcher (`y-pop/src/search/matcher.rs`, now `y_core::matcher`), in y-pop's own
  crate.

## Decisions to make

### D1 — The sidebar's form — decided (user, 2026-11-25): A, docked

* **A (chosen)**: a docked pane at the left of the list, collapsible
  (`Ctrl+B`, and a button at the left of the bar), shown by default, its
  width dragged and remembered. Drawn by us with the GDI painter (sections
  with a heading, one row per place, icon and name), like the strip and the
  status bar: a few dozen rows, no need for a control. Keyboard: `F6` moves
  the focus bar → sidebar → list; arrows, Enter, type-ahead inside.
* B: a flyout over the list (a key or a button), hidden otherwise: no room
  taken, one more step each time.
* C: both, as the design's tree (docked or flyout).

The **folder tree** was left out of phase 4 at first: the sidebar holds
places, not a hierarchy. Brought back by D13 (user, 2026-11-25), as a
second view of the sidebar.

### D2 — What the sidebar shows — decided (user, 2026-11-25)

In this order: **Favourites** (D3); **This PC** (home, Desktop, Documents,
Downloads, then the drives) and **WSL** (the distributions, from the
registry, no `wsl.exe`: cheap; going into one is phase 7's work, but listing
it is free); **Shelf** (the session's folders, D5). **No Recent
section**: recent folders are for quick jump only (D6). An empty section is
not shown. Drives come from `GetLogicalDrives`; labels and free
space are read **on a worker with a timeout**, a disconnected network drive
shows greyed, and nothing touches a drive on the UI thread.

### D3 — Favourites: who writes them — decided (user, 2026-11-25): A, the app edits the file

* **A (chosen)**: `y-plore.xml`, `<favourites>` with
  `<folder path="…" name="…" key="Alt+1"/>`, and the app may **add and remove**
  favourites from the UI ("Add to favourites" on a folder, a tab, the
  sidebar's menu): it edits the file as text, inserting or removing the one
  line, so the rest (comments, order, layout) is untouched; the file is
  re-read when it changes on disk.
* B: read-only: favourites are written by hand in the file, the app only
  reads (and re-reads on change). Simplest; no "Add to favourites".
* C: favourites in the app's own state file (D7), not in `y-plore.xml`.

Keys: `Alt+1`…`Alt+9` by default for the first nine, a `key` attribute to
choose another one.

### D4 — Quick jump — decided (user, 2026-11-25)

**`Ctrl+P`** opens a box under the strip: one fuzzy search over open tabs
(of every window), favourites, the shelf, recent folders, drives, and the closed
tabs and previous sessions of D10, each row tagged with where it comes
from. Enter goes there (an open tab is switched to, in its window),
`Alt+Enter` opens in a new tab. The matcher **moves from y-pop to `y-core`**
(two apps use it now), rather than being copied.

The strip's one tool button today has a magnifier and lists the tabs. With
D10 it stays the **tab-list menu** (its glyph becomes a chevron, as
Firefox's "List all tabs"), and quick jump gets its own **magnifier button**
next to it. (Proposed; follows from D4 and D10.)

### D5 — The shelf — decided (user, 2026-11-25)

The sidebar's session folders are the **Shelf** (the word "pin" stays for
pinned tabs only). **Put on shelf** (a folder's menu, a tab's menu, or a
folder or tab dragged onto the Shelf section) adds a folder; **Take off
shelf** removes it. The shelf belongs to the session: kept by session
restore (D7), gone when the session is not restored. It is the quick-access
and drop-target set of the day's work, between a pinned tab (a tab, in
one window) and a favourite (permanent, in `y-plore.xml`). Its entries can
be reordered by dragging; a shelf entry can be made a favourite.

### D11 — A folder's look — decided (user, 2026-11-25)

Every folder shows the same folder glyph, so pinned tabs (icon only) cannot
be told apart. A folder can be given **its own look**:

* **a glyph and a colour**: one of about 24 Segoe Fluent glyphs (star, code,
  music, photo, briefcase, cloud, …) and one of about 8 colours, readable in
  light and dark;
* **or an icon from a file** (`.ico`, or an `.exe`/`.dll` and an index),
  read **on a worker** and cached, never on the UI thread; a file that
  cannot be read falls back to the folder glyph.

The look is **per folder**: wherever that folder shows (a pinned or normal
tab, the shelf, a favourite, a quick-jump row) it has that look. A
favourite's look is in `y-plore.xml` (`<folder path="…" icon="star"
color="red"/>`, or `icon="C:\…\app.ico"`); any other folder's look belongs to
the session (state file, D7). Chosen with **Folder look…** in a tab's, a
shelf entry's or a favourite's menu: a small picker (glyph grid, colours,
"From a file…", "Default").

### D12 — Files dropped on the sidebar — decided (user, 2026-11-25)

**Every folder entry** of the sidebar (favourites, home and known folders,
drives, the shelf) takes files dropped on it: copied or moved into that
folder by the list's rules (move on the same volume, copy across, Ctrl
copies, Shift moves), as Explorer's navigation pane. Hovering an entry
highlights it and does not navigate. A WSL entry takes them too (its path
is a `\\wsl.localhost` folder). A folder or tab dropped on the Shelf
*section* (not on an entry) puts it on the shelf instead (D5).

### D6 — Recent folders (follows from D2 and D4)

The folders shown, most recent first, the last **50** kept, for quick jump
(not in the sidebar), stored in the state file (D7). `<recent keep="50"/>`, `keep="0"` turns it off.
Folders that no longer exist are not checked when listed (that would touch
the disk): they fail when opened, as a typed path does, and are dropped from
the list then.

### D7 — Session restore and the state file

* **What**: every window (position, size, maximized) with its tabs (the
  carried-tab text: history, sort, selection, pins), the sidebar's width and
  state, the shelf, the folder looks (D11), the recent folders.
* **Where (proposed)**: `y-plore-state.txt`, next to the `y-plore.xml` in use
  (so a portable copy keeps its state with it). Ours to write; not meant to
  be edited.
* **When written (proposed)**: shortly after a change (debounced, a second or
  two), so a crash or a log-off keeps it, not only on exit.
* **Which session is restored — decided (user, 2026-11-25): the browsers'
  model, configurable.** What was open when the **last window closed**.
  Closing one window of several does not remove the others from the
  session, and that window's tabs are not restored.
  `<session restore="yes|no|pinned"/>`: `yes` (default) every window and
  tab, `pinned` only the pinned tabs (and the shelf), `no` a fresh
  window.
* **Previous sessions — decided (user):** whatever `restore` says, the last
  few sessions are kept and **offered in a menu, as browsers do**, to bring
  one back (its windows and tabs) on demand. Proposed: the last **5**, each
  shown with when it ended and what it held ("Yesterday 18:40 — 2 windows,
  9 tabs"); also, during a session, the **windows closed** in it. Where the
  menu is: to decide (D10).
* **When restored**: at start without a folder argument. With a folder
  argument, a window on that folder only (the session stays available in
  the menu).

### D8 — A second start — decided (user, 2026-11-25)

One process: a second `y-plore [folder]` finds the running one (its
windows' class), hands it the folder as `WM_COPYDATA` and exits. Where the
folder opens is **configurable**, `<instance open="auto|tab|window"/>`:

* `auto` (default): a **new tab** if the running process has only one window,
  a **new window** if it has several;
* `tab`: a new tab of the most recently active window;
* `window`: always a new window.

The window that gets it comes to the front. A second start with no folder
argument opens a window as Ctrl+N would.

### D9 — Type-to-filter — decided (user, 2026-11-25)

Letters typed in the list keep jumping to a name, and
add a **filter box** at the right of the bar (`Ctrl+F` focuses it): the list
shows only the names containing the text (plain, not fuzzy), the
status line says "12 of 340 shown", Esc clears it. The filter belongs to the
tab and is dropped when the tab goes to another folder.

### D10 — Where previous sessions and closed windows are offered — decided (user, 2026-11-25): A

* **A (chosen)**: the strip's **tab-list button** menu (today: every tab of
  the window) gets, below the tabs, **Recently closed** (tabs and windows of
  this session) and **Previous sessions**, each a submenu; the same entries
  are searchable in quick jump.
* B: a **History** section at the bottom of the sidebar.
* C: only in quick jump (`Ctrl+P`, typing "session").

### D13 — The folder tree: a second view of the sidebar — decided (user, 2026-11-25), details proposed

History: spike S8 built the tree (shown at the left, or over the list on a
key) but its results were never written down; phase 1 left it out ("the
tree belongs to the sidebar, phase 4") and D1 left it out again. Not
rejected: it slipped.

Decided: the sidebar has **two views**, the **Places** of D2 (favourites,
This PC, WSL, shelf) and a **Folders** tree, switched by a button at the
top of the sidebar (and a key, proposed `Ctrl+Shift+E` as in S8). The
view is kept per window, as the sidebar's width. **No separate docked or
flyout tree** (S8's two modes): the sidebar as built, shown or hidden by
`Ctrl+B` and its button, is better than both (user).

Proposed, from the design's "Tree" and S8:

* Roots: home, the drives, the WSL distributions (favourites and shelf stay
  in Places).
* Lazy: a folder is listed only when expanded, on a worker; every folder
  gets an expand button without checking for subfolders, dropped if
  expanding finds none.
* The current folder is **revealed** (its ancestors expanded) without
  listing anything: a level not opened yet shows only the folder on the
  path and a grey "… show all folders" entry. Levels opened by an earlier
  reveal are folded and freed when the reveal moves on.
* Clicks as in Places: click opens in the current tab, middle click a
  background tab, right click the menu; files dropped on a folder (D12).
* To decide while building: the standard tree control (`SysTreeView32`,
  keyboard and accessibility for free, its dark theme tried in S3) or our
  painted rows with indentation and an expand glyph (the same look as
  Places, one back buffer row high, but expand, scroll and keys to write).
  Proposed: painted, as Places, to keep one look and the low memory.

### D14 — The new-tab page — decided (user, 2026-11-25), details proposed

As the browsers' setting for a new tab: `<tabs new-tab="same-folder|home|
D:\…|start">`, the first three as today (default stays `same-folder`), and
**`start`**: a **start page**, a view of its own in the tab (not a folder,
no blank page).

* **What it shows**: the sidebar's places, with the room of the whole list:
  Favourites, This PC (home, known folders, drives), WSL, the shelf, and
  (proposed) the recent folders and previous sessions. The drives as
  **tiles** with their label, a **space bar** and "120 GB free of 476 GB"
  (the same values as D15's overlay, from the same worker).
* **Configurable** (proposed): which sections and in which order,
  `<start-page sections="favourites this-pc wsl shelf recent"/>`; an
  unknown section is a warning.
* Proposed: a click opens the place in this tab (the start page is
  replaced, as typing an address over a browser's new tab), middle click
  a background tab; arrows, Enter and type-ahead as in the sidebar; files
  dropped on a tile as on a sidebar entry (D12).
* Proposed: the tab shows "Start" with a home glyph; Back from the first
  folder opened returns to it; it is kept by the session like any tab;
  the navbar shows an empty path, and the go-to box still works.
* Later, with quick jump (slice 9): typing on the start page filters it.

### D15 — Drive space — decided (user, 2026-11-25)

The sidebar no longer writes the free space beside a drive's name (it hid
the total, and the name lost room). Hovering a drive (or the keyboard
mark resting on it, proposed) shows a small **overlay** beside the row:
the label, the file system (proposed), a bar of the space used, "120 GB
free of 476 GB". The worker of slice 5 already reads the space
(`GetDiskFreeSpaceExW` gives the total too); nothing is read on hover.
`<sidebar free-space>` goes away (an unknown attribute is a warning, so
an old file still loads).

## Rules

* The UI thread never touches the disk: drives, labels, free space, the
  existence of a favourite or a recent folder are asked of workers or found
  out when opened.
* What is in `y-plore.xml` follows the severity split: a malformed file is
  reported with its line, a wrong favourite is a warning and the rest loads.
* The state file is written by us only, atomically (a temporary file, then a
  rename), and a damaged one is ignored with a notice, never fatal.

## Slices

1. **State file and session restore** (D7): the state file (written
   atomically, debounced after a change), windows with their tabs and
   places, `<session restore="yes|no|pinned">`. **Built**: `src/state/`
   (format, `at_start`, the writer thread), the session kept by
   `ui/toplevel.rs`. Decided while building: a session not restored whole
   (a folder given, `restore="no"` or `"pinned"`) is kept as `previous` in
   the file, which slice 2 turns into the list of 5; a window whose place
   is on no monitor now keeps its size and is placed by the system; the
   windows are restored most recently active last, so it is on top.
   Added after (user, 2026-11-25): closing windows one by one keeps only
   the last, so **Exit** (`Ctrl+Shift+Q`, and *Exit y-plore* in the system
   menu) closes every window and keeps them all, as a browser's Quit; and
   `WM_ENDSESSION` (shut down, restart, log off) writes the state at once
   instead of after the 1.5 s delay. Live checks for these: two windows,
   `Ctrl+Shift+Q`, restart (both back, same order on top); the same from
   the system menu (right-click on the strip, `Alt+Space`); two windows
   open, log off and on, then start y-plore (both back).
   Live checks: close and restart (windows, places, maximized, tabs, pins,
   selection, scroll); close one of two windows then the other (only the
   last comes back); `restore="pinned"` and `"no"`; a folder argument
   (only that folder opens, the old session is under `previous` in the
   file); a damaged state file
   (notice, fresh window); a window on an unplugged second monitor.
2. **Previous sessions and recently closed** (D7, D10): the last 5 sessions
   and this session's closed windows kept in the state file; the tab-list
   button becomes a chevron and its menu gets *Recently closed* and
   *Previous sessions*. **Built**: `state/history.rs` (5 sessions, 10
   closed windows, the labels), `previous` blocks, `closed` windows and
   `ended` in the state file, the registry of `ui/toplevel.rs`, the menu of
   `ui/tabmenu.rs`. Decided while building:
   * *Recently closed* holds this window's closed tabs (the Ctrl+Shift+T
     list, any of them, not kept across starts), a separator, then the
     windows closed in the session ("Window: src", "3 tabs").
   * The last session **always** becomes the latest previous one at
     start, without its closed windows (user, 2026-11-25: with one
     process, few starts would add one otherwise). Restored whole, it also
     goes on (its closed windows stay), so the latest previous session
     repeats what is open. A session with the same folders in the same
     windows as the latest previous one replaces it rather than being
     added (a restart with nothing changed: where the windows are, the
     selection and the history do not count).
   * Bringing a session back opens its windows where they were, beside
     the ones open (they join this session), and takes it off the list; a
     closed window is taken off the list when reopened too.
   * A window that closes because its only tab went to another window is
     not a closed window.
   * "When" is the session's last change: "Today 18:40", "Yesterday
     18:40", else the date as the list writes it; a session from a slice-1
     file has none and says "Earlier".
   Live checks: the chevron; close tabs and a window, reopen each from the
   menu (any of them, not only the latest); a start with a folder, then
   *Previous sessions* brings the old windows back; the labels; a tab
   dragged out of a one-tab window into another does not show as a closed
   window.
3. **Single instance** (D8): a second start hands its folder over,
   `<instance open="auto|tab|window">`. **Built**: `ui/instance.rs`, the
   setting in `settings.rs`. Decided while building:
   * The running process is found by our window class **and** the same
     executable file (`QueryFullProcessImageNameW`): a portable copy and
     an installed one, or a debug and a release build, stay apart.
   * `--stats` and `--config` keep a process of their own (a measure of
     its own process; another configuration).
   * The folder is made absolute by the second start (the running process
     has another current directory) and goes to the **most recently
     active** window, which opens it as a tab or a window beside itself;
     the window that gets it is restored if minimized and comes to the
     front (`AllowSetForegroundWindow` by the second start).
   * If the running process does not answer within 3 s (hung, or elevated:
     UIPI blocks the message), the second start runs on its own.
   * Known gap: two starts at the very same moment both find no running
     process and both run (no named mutex); harmless.
   * A folder start while y-plore runs no longer starts a new session, so
     with `restore="yes"` previous sessions come from a folder start with
     no y-plore running, or a change of `restore`.
   Live checks: `y-plore C:\Windows` with one window open (a tab), with
   two (a window), with `open="tab"` and `"window"`; `y-plore` alone (a
   window, as Ctrl+N); the window minimized (restored, in front); a
   relative folder (`y-plore ..` from a console); `--stats` starts its own
   process.
4. **Recent folders** (D6): the list, kept in the state file (used by quick
   jump in slice 9). **Built**: `state/recent.rs`, `recent` lines at the
   top of the state file, `<recent keep>` in `settings.rs`, kept by
   `ui/toplevel.rs`. Decided while building:
   * A folder becomes the latest when a window **shows it** (its listing
     ends well): a navigation, a tab shown, a restored window. The same
     folder read again in that window (F5, a change on disk) does not
     count, so a busy folder in a background window does not keep coming
     first.
   * Any folder that **fails** to be read leaves the list, not only one
     opened from quick jump: a share that is briefly away is dropped too
     (it comes back the next time it is shown).
   * Folders are told apart ignoring ASCII case, as the tabs do.
   * `keep="0"` empties the list at the next start.
   Nothing shows them before slice 9; live check: browse a few folders,
   look at the `recent` lines of `y-plore-state.txt` (newest first, no
   duplicates, F5 does not reorder, a deleted folder opened is gone).
5. **Sidebar** (D1, D2, D12): the docked pane, `Ctrl+B` and its button,
   width dragged and kept, This PC (home, known folders, drives on a
   worker), WSL, `F6` focus cycle, keyboard inside, files dropped on an
   entry.
   **Built**: `src/places/` (the sections and their rows, tested;
   `drives.rs` the drives, each read on a thread of its own), Downloads
   added to `y-core`'s known folders, `ui/sidebar/` (`layout.rs` the
   geometry, tested; `mod.rs` painting, mouse, keyboard, drops), the
   toggle button left of Back, `Ctrl+B`, `F6`/`Shift+F6`,
   `<sidebar free-space="yes|no">` in `settings.rs`, a `sidebar <width>
   shown|hidden` line per window in the state file. Decided while
   building:
   * **Per window** (user): each window has its own sidebar, shown or not
     and its width, kept with the window in the session; a new window
     (Ctrl+N, a tab moved out, a second start) takes the one of the
     window that opened it; a fresh start with nothing restored has the
     default (shown, 220).
   * **Memory** (user: keep the RAM low): the places are read once per
     process and shared by every window; a window keeps only its small
     state and a back buffer **one row high**, reused for each row (rows
     all have the same height, scrolling goes by whole rows), so a
     sidebar costs a few dozen KB per window, not a buffer its size.
   * **Drives**: letters and type touch no drive; label and free space are
     read on a thread per drive, 2.5 s in all: one that does not answer
     (no disc, a server away) is greyed, and can still be opened. Read
     at start, when a drive comes or goes (`WM_DEVICECHANGE`, by the most
     recently active window only), and when a window comes to the front
     if the last read is older than 30 s (free space, mapped drives:
     there is no broadcast for those).
   * The free space is shown only if the name still fits beside it.
   * Section headings fold on a click (Enter, Left/Right); folded
     sections are not kept across starts.
   * The selected row is the place that **is** the current folder (not
     an ancestor of it).
   * Focus (user): the window holds it while the sidebar is active; the
     sidebar draws a mark on the keyboard's row. `F6` goes bar → sidebar
     → list (the sidebar skipped when hidden); Esc in the sidebar goes to
     the list; Up/Down, PgUp/PgDn, Home/End, Enter or Space, type-ahead
     (1 s), Shift+F10 or the menu key for the menu.
   * Click: opens in the current tab; middle click: a background tab;
     right click: Open / Open in new tab / Open in new window.
   * Drops (D12): on a place, copy or move by the list's rules (Shift,
     Ctrl, same drive), no switch on hover; elsewhere on the sidebar,
     nothing.
   Live checks: `Ctrl+B` and the button (the list takes the room; state
   kept per window across a restart); drag the edge (limits, the list
   keeps 200 px; kept); a USB stick in and out (appears, goes); a mapped
   network drive with the server off (greyed, the others not held up);
   a DVD drive without a disc; `<sidebar free-space="no">`; a narrow
   sidebar (the free space goes first); WSL running or not (listed
   either way, from the registry); `F6`/`Shift+F6` around, Esc, arrows,
   type-ahead, Enter, the menu key; click, middle click, right click;
   files dropped on a drive (copy) and on a folder of the same drive
   (move), with Ctrl/Shift; dark and light; a second monitor with
   another DPI; Ctrl+N takes this window's sidebar; memory with
   `--stats` with and without the sidebar.
6. **Favourites** (D3): `<favourites>`, the sidebar section, `Alt+1…9`, Add
   to / Remove from favourites editing the file as text, re-read on change.
   **Built**: `src/settings/` (was `settings.rs`; `favourites.rs` reads
   `<favourites>` and edits the file as text, tested), the Favourites
   section first in `src/places/` (each favourite checked on the places
   worker), `ui/settings_watch.rs` (the file read again on change),
   `Alt+1…9` and `Ctrl+D` in `ui/navbar/shortcut.rs`, the entry in the
   list's menu (one folder selected, or the folder itself from the
   background), the tab menu and the sidebar's menu. Decided while
   building:
   * `Ctrl+D` (user) adds the current folder or removes it. (Explorer
     uses `Ctrl+D` for Delete; y-plore follows the browsers.)
   * **The whole file reloads live**, not only the favourites: every
     window takes the new settings; what is wrong is said by the most
     recently active window. A file that cannot be parsed changes nothing
     and is said; the app never edits it.
   * Keys: a favourite's own `key`, else `Alt+1…9` for the first nine in
     order (a digit taken by a favourite's own key is skipped); computed,
     never written in the file. A key that is one of y-plore's own, or
     another favourite's, is not used, with a warning. The Windows key is
     refused. The key shows dimmed at the right of the row.
   * Added: the folder's name is the default name, so no `name` is
     written; the line goes after the last favourite with its
     indentation, in a new `<favourites>` block before `</y-plore>` if
     there is none, or a new file. Removed: the one line, only if the
     favourite is alone on it (else: "remove it in the file").
     Renaming and reordering are done in the file for now.
   * A favourite that is not a folder (deleted, a share away) is greyed;
     a new one is taken as there until the next check says.
   * The file is written on a worker (atomically); the watcher then
     brings it to every window. The watcher waits on the file's folder;
     if that folder does not exist yet (`%APPDATA%\Ypo-Lite` before the
     first favourite), it looks again every 5 s, so the first favourite
     can take up to 5 s to show.
   Live checks: `Ctrl+D` on a folder (the row appears, the status line
   says so, the file gets one line, comments kept), `Ctrl+D` again
   (removed); from the list's menu (a folder selected, the background),
   the tab menu, the sidebar's menu; `Alt+1…9` open them; a `key="Ctrl+L"`
   (warning, not used); edit `y-plore.xml` by hand while y-plore runs (all
   windows follow; `close-button` changes at once); break the file (a
   notice, nothing changes; Ctrl+D refused with a message); a favourite
   on a share that is away (greyed, the rest not held up); no
   `y-plore.xml` at all, then `Ctrl+D` (the file is made).
7. **Shelf** (D5): Put on shelf / Take off shelf, the section, dragging a
   folder or a tab onto it, reordering, kept by the session.
   **Built**: `state/shelf.rs` (put, take off, move, merge; same folder as
   the sidebar compares), `Session.shelf` and `shelf` lines in the state
   file, `places/` (the Shelf section last, `Kind::Shelf`, each folder
   probed on the places worker with the favourites), the registry of
   `ui/toplevel.rs` (`shelve`, `unshelve`, `reorder_shelf`), `ui/sidebar/`
   (the section, the drop zone, the reorder drag), the entries in the
   list's, tab's and sidebar's menus, `Ctrl+S` (`ToggleShelf`) in
   `ui/navbar/shortcut.rs`. Decided while building:
   * **One shelf for the whole process** (user): every window shows and
     changes the same list (`sidebar::shelf_changed` repaints them all).
   * `Ctrl+S` (user) puts the current folder on the shelf or takes it off,
     as `Ctrl+D` does for favourites. It is among y-plore's own keys, so a
     favourite's `key="Ctrl+S"` is refused with the usual warning.
   * **The shelf belongs to the session**: it is a field of `Session`, so it
     comes back with `restore="yes"` and `"pinned"` (D2: "the pinned tabs
     and the shelf"), not with `"no"` or a folder start; the session left
     behind keeps its own as a previous one, and bringing a previous session
     back **merges** its folders into the shelf (what is missing is added).
   * **Menus**: the list's menu and the tab's menu say *Put on shelf* or
     *Take off shelf* (`Ctrl+S`); the sidebar's menu says it for any place
     (so a drive or a known folder can be shelved), and offers *Add to
     favourites* on a **shelf entry** only (the other places are in the
     sidebar already, slice 11): a shelf entry can be made a favourite.
   * **Dragging**: a shelf entry dragged to another entry's place reorders
     (4 px threshold, the pointer captured, a line shows where it lands,
     kept within the shelf's rows, Esc gives up). **Folders dragged from the
     list** (or Explorer) onto the **Shelf heading** or onto **the empty
     room below the rows** are put on the shelf; the cursor is the link one,
     so nothing is copied or moved. That room is the zone when the shelf is
     empty (no heading is shown then): it lights up with a line of hint, if
     it holds a row. Dropped on an *entry*, files still go into its folder
     (D12). A **tab** dragged out of the strip and released on the same
     zone, in this window or another window of the process, puts its
     folder on the shelf and **the tab stays** (a tab dropped over another
     process's window is not taken: its shelf is its own).
   * Items dropped on the zone are told apart (folder or not) on a worker,
     as the strip's drop does (`WM_SHELF_DROP`); files are ignored, and the
     status line says what was put ("Already on the shelf", "only folders go
     there").
   * Known gaps: a dragged **tab** gives no highlight over the zone (it is
     the strip's own drag, not an OLE one; the status line says what
     happened); the shelf's order is not scrolled while dragging in a long
     sidebar; renaming a shelf entry (its name is the folder's) and folder
     looks come with slice 8.
   Live checks: `Ctrl+S` on a folder (a row under *Shelf*, the status line
   says so), again (gone, and the section with it); the list's, the tab's
   and the sidebar's menus; two windows (both sidebars follow); quit and
   restart (the shelf is back, in order); `restore="no"` and a folder
   start (empty, the old one under *Previous sessions*, whose bringing
   back adds its folders); drag entries up and down (the line, Esc);
   drag a folder from the list onto the heading, and onto the empty room
   with an empty shelf (the hint row); a file there ("only folders go
   there"); drag a tab onto the zone (shelved, the tab stays), into
   another window's zone; a folder on a shelf that is gone (greyed, opens
   with the usual failure); drop files on an entry (copied as before).
8. **Folder looks** (D11): glyph and colour, icons from a file on a worker,
   the picker, shown on tabs (pinned ones first of all), the shelf, the
   favourites; kept in `y-plore.xml` for favourites, in the session
   otherwise.
   **Part A built (glyph and colour)**: `src/look/` (24 glyphs and 8 colours
   by name, `Look`, `Looks`, the two texts `icon`/`color`; tested),
   `State.looks` and `look` lines in the state file, `<folder icon color>`
   in `settings/favourites.rs` (read, and `edit_look` rewrites the one
   line as text), the registry of `ui/toplevel.rs` (`look_for`, `set_look`,
   `set_favourite_look`, `WM_LOOKS`), `ui/lookpicker.rs` (the popup), the
   look drawn on the strip's tabs (pinned ones too), the drag ghost and the
   sidebar's rows. Decided while building:
   * **Where a look is kept**: a favourite's in `y-plore.xml`, any other
     folder's in the **state file**, at the top level like the recent
     folders (so it survives `restore="no"` and a folder start: a look is a
     habit, not part of the day's session; D7 said "the session's state
     file", this reads it as the file). At most 500, the oldest go. A
     favourite's look comes first when a folder has both.
   * **One look, wherever the folder shows**: the strip (pinned or not),
     the drag ghost, every sidebar row (a drive or a known folder can be
     dressed too). A colour is drawn in the tab's own dimming (dimmer on an
     idle tab); a greyed row dims its colour too.
   * **The texts**: `icon="star"` (a glyph's name) or the path of an
     `.ico`/`.exe`/`.dll`, `,3` for its third icon; `color="red"` (one of
     red, orange, yellow, green, teal, blue, purple, pink: each has a
     version for light and one for dark). A wrong colour is a warning and
     the icon is kept; an icon that is not a glyph's name is taken as a
     file (not looked at: the disk is the worker's, part B).
   * **The picker** (*Folder look…* in a tab's menu and in the sidebar's
     menu for any row): a grid of the 24 glyphs, a row of colours (the
     first, hollow, is none), a *Default look* button. Each click applies
     at once and the popup stays; a glyph clicked again goes back to the
     folder's; Esc, Enter or a click elsewhere closes it. It opens next to what it is about (user, 2026-11-26): under the tab's left edge, or at the sidebar's right edge level with the row (it covers the list, not the sidebar); at the pointer if the row is scrolled out of view. A favourite's
     choice shows at once and goes to the file on a worker (one edit at a
     time); the watcher then brings it back to every window.
   * An icon from a file is **not drawn yet** (the folder glyph shows
     instead, as the plan says a file that cannot be read does).
   Live checks: *Folder look…* on a tab (the glyph and the colour show on
   the tab, pinned too, and on the ghost when dragged; another tab on the
   same folder follows); on a shelf entry, a drive, a favourite (the file
   gets `icon`/`color` on that one line, comments kept; edit them by hand
   and every window follows); *Default look* and a glyph clicked twice;
   restart (the looks are back, also after `restore="no"`); light and
   dark (the colours stay readable); a favourite whose line shares its
   line with another (refused with a message, the picker still shows it
   until the next reload).
   **Part B built** (2026-11-27), redesigned in `icons.md` (it replaces
   D11's *From a file…*): the icons and colours offered are listed in
   `y-plore.xml`, no file dialog in `y-plore`; then the file list's style
   and program icons. Live checks in `icons.md`, §4.
9. **Quick jump** (D4): the matcher moved from y-pop to `y-core`, `Ctrl+P`
   and the magnifier button, the box, its sources.
   **Built** (user's choices, 2026-11-26: the go-to box reused, one row per
   folder, settings now): `core/src/matcher.rs` (moved from y-pop, which
   re-exports it from `search/matcher.rs`; its 12 tests moved too),
   `src/quickjump/` (the items, the ranking, the tags, `Sources` and
   `QuickJump`; tested), `<quick-jump>` in `settings.rs`, the jump mode of
   `ui/navbar/mod.rs`, the richer rows of `ui/popup.rs`, `Ctrl+P`
   (`Shortcut::QuickJump`), the magnifier (`Tool::QuickJump` in
   `ui/frame/layout.rs`), and `open_quick_jump`, `on_jump_chosen`,
   `go_to_tab`/`on_switch_tab` in `ui/app.rs`. Decided while building:
   * **The go-to box in a second mode** (choice A): the same edit and
     popup, no new window. While it is open the path bar is the box, with
     the hint "Jump to a tab, a folder, a favourite…" (an edit cue banner);
     Esc closes it and the path comes back. `Ctrl+P` again, or `Ctrl+L`,
     switches mode.
   * **Rows**: the folder's glyph (its own look, D11, else one per source),
     the name with the matched letters in the accent colour, the path dimmed
     after it, the tag at the right (*Tab, Favourite, Shelf, Recent, Drive,
     Closed tab, Closed window, Session*). Up/Down/PgUp/PgDn move, Enter
     goes, `Alt+Enter` opens a folder in a new tab (for a tab row: its
     folder, in a new tab), a click on a row goes. Tab, Enter and Esc are
     never typed into the box.
   * **Ranking**: words split on spaces, each must match the name or the
     path (a path match counts half), scores add; a tie goes to the better
     source, then the shorter name. Nothing typed: the sources in order
     (this window's tabs, the other windows', favourites, shelf, recent,
     drives, closed tabs, closed windows, sessions), up to `max`.
   * **One row per folder** (user: ok): the tag of the best source, tabs
     first. A closed tab, a closed window and a session are never taken
     for duplicates (they are other actions). Nothing is checked on disk: a
     folder that is gone fails when opened, as a typed path does.
   * **Going to a tab of another window** posts `WM_SWITCH_TAB` to it: it
     shows that tab (if it still exists), is restored if minimized and comes
     to the front. The tabs of other windows are those they last reported.
   * `<quick-jump sources="tabs favourites shelf recent drives history"
     max="12"/>` (user: now): `sources` any of those words, `max` 1 to 100;
     a wrong word or number is a warning and the default stays.
   * **The magnifier** is left of the chevron (the chevron stays the
     tab-list menu); in a window narrower than 300 dip it gives way, the
     key stays.
   Live checks: `Ctrl+P` and the magnifier (the bar becomes the box, rows of
   tabs then recent folders); type part of a folder name, of a path, two
   words, an accent-less spelling (the matched letters light up); Enter on a
   tab of this window and of another (it comes to the front, minimized too),
   on a favourite, a shelf entry, a recent folder, a drive; `Alt+Enter`;
   a click on a row; Esc; a closed tab, a closed window and a previous
   session brought back from the box; `Ctrl+P` with the go-to box open and
   the reverse; `sources="tabs"` and `max="3"` in `y-plore.xml`; light and
   dark; a long list (wheel, PgDn); looks on rows (a shelved folder with a
   glyph and colour).
10. **Type-to-filter** (D9): the filter box, `Ctrl+F`.
    **Built**: `Listing::set_filter` (`listing/mod.rs`, tested), the filter
    box in `ui/navbar/mod.rs`, `Shortcut::Filter` (`Ctrl+F`), `ViewMemory.filter`
    (`model/tabs.rs`), the filter of `ui/view.rs`, and the handlers in
    `ui/app.rs` (`on_filter_changed`, `on_filter_key`, `sync_filter_box`).
    Decided while building:
    * **The filter is a second view of the order, never a sort.** While it
      is on, the listing keeps the unfiltered display order beside the
      shown one (4 bytes an entry, given back when it goes), so typing,
      shortening or clearing never sorts again, even in a folder of a
      hundred thousand entries. A sort, a batch arriving while the folder is
      read, and the hidden-files setting all go through it.
    * **Plain match**: a name is shown if it *contains* the text, case
      ignored (one UTF-16 unit at a time, as the type-ahead is), anywhere in
      the name; not fuzzy (that is quick jump's).
    * **The box** is at the right of the bar (190 dip) with a magnifier and the
      cue "Filter"; its edge lights up while it has the focus. In a window
      narrower than 560 dip there is no room, the box is hidden and
      `Ctrl+F` does nothing. Typing is applied at once.
    * **Keys**: `Ctrl+F` focuses it, its text selected. In the box: Esc
      clears the text (Esc on an empty box goes back to the list), Enter,
      Down and Tab go to the list. In the **list**: Esc clears the filter
      when one is on. Letters typed in the list keep jumping to a name, as
      before.
    * **The filter belongs to the tab** (`ViewMemory.filter`): another tab
      shown, then this one again, brings it back; going to **another folder
      drops it**; reading the same folder again (F5, a change on disk, a
      rename) keeps it. It is **not** kept across a restart nor carried with
      the tab to another window (the state file is unchanged).
    * **The status line** says "12 of 340 shown (Esc clears the filter)";
      hidden files are still counted apart. The selection is cleared when
      the filter changes (its rows moved); the list goes back to the top.
    * **Globs** (user, 2026-11-26; decided: `?` is any one character, `*.md`
      means "ends with", `.md` stays "contains"): a filter text with a `*` or
      a `?` is a pattern the **whole name** must match, case ignored, as
      Explorer reads it: `*.md` the names that end with `.md`, `report*2026*`
      the ones that start with `report` and have `2026` after, `m?` a name
      of two letters starting with `m`, `*.md*` the ones that contain `.md`.
      A text with neither is "contains" as before (`.md` finds `a.mdx` too).
      Matched with a loop that gives back what a `*` took (no allocation per
      name, `Listing::filter_matches`/`glob_folded`, tested); the unfiltered
      order is the same, so nothing else changes. A `?` is one UTF-16 unit
      (half of an emoji); accents are as typed (`e` does not match `é`).
    * **To check later (user, 2026-11-26)**: look at how `glob` search and
      filtering are usually done before going beyond `*` and `?`: the
      conventions (`[abc]`, `[!abc]`, `{a,b}`, `**`) and whether to use the
      `glob`/`globset` crates or keep our own matcher (memory and size matter
      here), and whether **quick jump** (the search) should read globs too.
    Live checks: `Ctrl+F` (focus, the edge, the cue), type a few letters (the
    list narrows at once, the status line counts), shorten and clear; Esc
    in the box (clears, then goes to the list), Enter/Down/Tab; Esc in the
    list; two tabs with different filters, switching back and forth; a
    folder opened (the filter is gone, the box too); F5 and a rename with a
    filter on (kept); `Ctrl+H` with a filter on; a big folder (`C:\Windows`,
    `WinSxS`): typing stays smooth; a narrow window (no box); light and
    dark; a filter that matches nothing (empty list, "0 of N shown"); globs:
    `*.md` (only the names that end with it), `.md` (any that contain it),
    `report*2026`, `?`, `m?`, `*` alone (everything), case ignored.
11. **Fixes from a first use** (user, 2026-11-25); small, proposed to come
    before slice 7:
    * **Many tabs**: the strip's overflow is found too late, so the last
      tabs go under the minimize/maximize/close buttons, the scroll arrows
      do not show and the wheel is awkward. The tabs' room must end before
      the tools and the caption buttons, at every DPI and when maximized.
    * **Go-to box**: the wheel does not scroll the suggestions, though
      their scrollbar shows (the popup gets the wheel, not the box, or the
      other way round).
    * **Sidebar's menu**: no *Add to favourites* on a sidebar entry (the
      place is already in the sidebar). It stays in the list's and the
      tab's menus.
    **Built** (2026-11-25):
    * Strip: the cause was the mask of a scrolled row, which stopped at the
      tab-list button, so the tab cut at the right end showed under the
      chevron and the caption buttons; it now reaches the window's edge.
      And the **scroll arrows** left out in phase 2 are there: a row that
      scrolls gets `‹` and `›` at its ends (`frame/layout.rs`, `Arrow`,
      tested), each click brings the next cut tab whole into view, dimmed
      when there is nowhere to go. No repeat while held (the wheel is for
      long trips).
    * Go-to box: the popup is a top-level window, and Windows sends the
      wheel to the window under the pointer, so it was lost there; the
      popup now scrolls its rows itself (`popup.rs`). The wheel over the
      main window while the box is open goes to the suggestions before the
      sidebar or the strip can take it.
    * Sidebar's menu: Open / Open in new tab / Open in new window, and
      *Remove from favourites* only on a place that is a favourite.
    Live checks: open many tabs (row scrolls): nothing under the chevron
    or the caption buttons, maximized and not, at another DPI; the arrows
    (click, dimmed at each end, hover); the wheel over the strip; the
    go-to box on a big folder (`C:\Windows`): the wheel over the
    suggestions, and over the sidebar while the box is open; the sidebar's
    menu on a drive (no favourites entry) and on a favourite (Remove).
12. **The breadcrumb's clicks** (as the design says): **middle click** on a
    segment opens that folder in a background tab (as in the sidebar);
    **right click** opens a menu. Proposed menu: Open in new tab, Open in
    new window, Copy path, Put on shelf (after slice 7), Add to
    favourites, Properties. The same for the folded `«` segments' menu
    entries, if cheap.
    **Built**: `middle_up` and `right_up` in `ui/navbar/mod.rs` (the events
    `OpenInTab` and `Menu`), the arms of `WM_MBUTTONUP`/`WM_RBUTTONUP` and
    `crumb_menu`, `show_properties` and the commands 7 and 8 in `ui/app.rs`.
    Decided while building:
    * **Middle click** on a segment: that folder in a background tab, as in
      the sidebar. **Right click**: *Open in new tab*, *Open in new window*,
      then *Copy path*, *Put on shelf* / *Take off shelf*, *Add to
      favourites* / *Remove from favourites*, then *Properties*.
    * **The menu goes through the sidebar's plumbing**: both are now built by
      one `command_menu` (a list of commands, 0 a separator) and come back as
      `WM_SIDEBAR_COMMAND` with the folder, so a command means the same in
      both (*Copy path* and *Properties* are two new ones, 7 and 8).
    * **Copy path** puts the segment's folder on the clipboard as text and says
      so in the status line.
    * **Properties** is the shell's own dialog (`SHObjectProperties`): it
      starts a thread of its own and parses the path there, so a share that is
      away does not hold the window up (the UI thread touches no disk).
    * **The folded `«` entries do not get it** ("if cheap" was the plan's
      condition): a native menu hands no right click on an item to us, and
      replacing it with a menu of our own is more than this slice. A folded
      folder can be reached by clicking its entry, then right-clicking the
      segment it becomes.
    * Nothing happens on a click while the go-to box (or quick jump) is open:
      the segments are not there then.
    Live checks: middle click on each segment (a background tab, the tab
    strip shows it; the current tab stays); right click on a segment (the menu
    at the pointer); each command: new tab, new window, *Copy path* (paste it
    somewhere), *Put on shelf* and again (*Take off shelf*), a favourite and
    again, *Properties* on a folder, a drive and a share; the same on a
    breadcrumb with the `«` folded segments; with the go-to box open.
13. **Drive space** (D15): no free space on the row; the overlay on hover
    with the bar; `<sidebar free-space>` dropped from the settings and the
    docs.
    **Built**: `ui/drivetip.rs` (the overlay), `Drive.total` and `Drive.fs`
    in `places/drives.rs` (read with the label, on the same thread),
    `size_text`, `space_text` and `used_fraction` in `places/mod.rs` (tested),
    `Sidebar::drive_in_focus` and `drive_info` in `ui/sidebar/mod.rs`, the
    timer and `update_drive_tip`/`show_drive_tip` in `ui/app.rs`; the
    `free-space` setting, field and paint code are gone (slice 5's lines
    about it above are history). Decided while building:
    * **The rows carry no space** (they have their name's whole width, and
      the favourites' keys and "WSL 2" still show at the right).
    * **The overlay** opens beside the row, at the sidebar's right edge and
      level with it, after the pointer has rested **400 ms** on a drive (so
      moving across the list does not flash it), and goes as soon as the
      pointer leaves the row, a button is pressed or the window loses the
      focus. It has the drive's name as its row says it, a second line
      (*NTFS · Local disk*, *Optical drive · not ready*), a bar of the space
      used (accent colour, **red from 90 % used**, a sliver at least for a
      drive that is used at all) and "120 GB free of 476 GB".
    * **The keyboard mark counts too** (D15's proposal): while the sidebar has
      the keyboard and the mark rests on a drive, the same overlay comes (the
      pointer wins if it is over a row).
    * **Nothing is read on hover**: the figures are those of the last read of
      the places worker (start, a drive coming or going, the window coming to
      the front after 30 s), `GetDiskFreeSpaceExW` now gives the total too. A
      drive that did not answer shows its name and "not ready", no bar.
    * The window is click-through and never takes the focus.
    * **An old `<sidebar free-space="…"/>`** is one warning saying it is gone
      and that the space shows when the pointer rests on a drive; the rest
      of the file loads as usual.
    Live checks: rest the pointer on each drive (the overlay after a moment,
    at the row, the bar and the figures); move across the drives (no flash,
    one overlay at a time); leave the sidebar; click; a USB stick in and
    out; a DVD drive without a disc and a network drive that is away ("not
    ready"); a nearly full drive (red); the keyboard (`F6`, arrows onto a
    drive); light and dark, another monitor's DPI; an old `y-plore.xml`
    with `<sidebar free-space="no"/>` (one warning).
14. **The start page** (D14): `new-tab="start"`, the page's view in a tab
    (sections, drive tiles with space bars), `<start-page sections>`,
    clicks, keys and drops, kept by the session.
    **First version, simple (user, 2026-12-02: "something simple for the
    moment, we'll improve it later"):**
    * The page is a **location of its own**, `start:` (never a Windows path):
      a tab on it has a history, is kept by the session and carried to
      another window like any tab; Back from the first folder opened comes
      back to it. Its title is *Start*, its icon the home glyph; Up is
      greyed; the navbar shows no path (the go-to box opens empty).
    * `<tabs new-tab="start">` opens it for `Ctrl+T` and `+`.
    * What it shows: the sidebar's sections (Favourites, This PC, WSL, Shelf,
      the same values, read by the same worker) then the **recent folders**
      (8 at most), as **tiles** in rows that fill the width: icon, name, and
      a second line (the folder's path; for a drive a **space bar** and "120
      GB free of 476 GB", red when nearly full; "not ready" greyed).
    * Click opens in this tab, middle click in a background tab; the wheel
      scrolls; arrows, `Home`, `End`, `Enter` (the mark shown while the
      page has the focus); `F6` cycles to it as to the list.
    * It is a child window painted with the sidebar's painter, one tile's
      buffer at a time (no buffer of the whole page), shown where the list is
      while the tab is on `start:`. Nothing is listed, watched or asked of
      git there; what acts on "the folder shown" (favourite, shelf, filter)
      does nothing.
    * **Not in the first version:** drops on a tile, the menu of a tile,
      type-ahead and filtering, `<start-page sections>`, a scroll bar,
      previous sessions, screen reader support beyond the window's name.

    **Built (2026-12-02), live check pending.** `model::START` /
    `is_start` (no parent, title *Start*, no breadcrumb), `NewTab::Start`;
    `src/startpage.rs` (groups, layout, hit test, arrows, scroll; tested);
    `ui/startpage.rs` (the window); the app: `show_start` / `hide_start` from
    `show_folder`, `list_window` for the focus (`F6`, `Esc` from the sidebar,
    the window's focus), `WM_START_OPEN`, the page refreshed on `WM_PLACES`,
    its colours, DPI and looks followed; the sidebar and its tree are given
    no folder for the page (`folder_of`); the tab's view memory is not kept
    for it; git reads nothing there; favourite, shelf and filter shortcuts do
    nothing; the go-to box opens empty; the home glyph comes from
    `sidebar::folder_icon` (the tab, its carried ghost). The status line says
    *Start*.
    Also not done: the filter box stays in the bar (typing there filters the
    hidden list); a path typed relative in the go-to box on the page is
    taken as is.
    **Asked at the first look (user, 2026-12-02), built the same day:**
    * The tab's text and icon are configurable: `<start-page title icon
      color>` (the catalog's names, as a favourite's; unknown ones warn).
      `toplevel::set_start_page` keeps them for the process; the strip, the
      window's title and quick jump take the title (`toplevel::start_title`),
      `look_for(START)` the look (none: the home glyph).
    * No more flash on a mouse move: the hover, the mark and the focus repaint
      their tiles only, and the background is filled around the tiles and
      headings (clipped out), never under them.
    * Recent folders can be removed: a right click on a tile (or the menu
      key, `Shift+F10`) opens its menu (*Open*, *Open in a new tab*; for a
      recent folder *Remove from recent*, *Clear recent folders*, *Stop
      remembering folders*); `Shift+Delete` on a recent row of quick jump
      (its header says so on such a row). Every window's page follows
      (`WM_RECENT`).
    * Not being tracked is easy: *Stop remembering folders* forgets them at
      once and writes `<recent keep="0">` to `y-plore.xml` (as favourites
      are written: one line changed, or added); `<recent keep>` now applies
      when the file changes, not only at start (0 forgets at once).
    Live checks: `<tabs new-tab="start">`, then `Ctrl+T` and `+`;
    `<start-page title="Home" icon="star" color="blue">` (the tab, the
    window's title, quick jump), a wrong icon name (a warning); move the
    pointer over the tiles fast (no flash); each entry of a recent tile's
    menu, in two windows each showing the page; `Shift+Delete` in quick
    jump on a recent row and on another (nothing); *Stop remembering
    folders* (the file's line, the section gone, nothing recorded after);
    `keep` edited by hand while y-plore runs; the tiles
    (a narrow and a wide window, 150 %, light and dark), a drive's bar and
    "free of", a drive not ready greyed; click, middle click, the wheel, the
    arrows, `Home`/`End`, `Enter`; Back from a folder opened from it; `F6`
    and `Esc` from the sidebar reach the page; a USB stick in and out while
    it shows (the tiles follow); restart with a tab on the page; a tab on it
    dragged to another window.
15. **The folder tree** (D13): the sidebar's Folders view, its button and
    key, lazy listing on a worker, reveal with ghost entries, kept per
    window. Port from `samples/` (S8) where it fits.
    **Follow-up** (2026-11-26): where the tree's and the list's data live,
    the problems found, the proposed shared folder cache and the reveal
    change: `folder-tree.md` (Q1–Q6 to confirm).
    **Built**: `src/tree/` (the pure tree, tested), the header, the
    Folders view and the listing worker of `ui/sidebar/mod.rs`,
    `Pane.folders` and the `folders` word of the `sidebar` line
    (`state/mod.rs`), `Shortcut::SidebarView` (`Ctrl+Shift+E`),
    `Kind::Folder` in `places/`, and `toggle_sidebar_view`/`WM_TREE_LISTED`
    in `ui/app.rs`. Decided while building (the spike's semantics, rewritten
    for painted rows; it used the system tree control):
    * **A header at the top of the sidebar** with the two views' names,
      *Places* and *Folders*, the shown one underlined; a click on a name
      switches. `Ctrl+Shift+E` switches too, and brings a hidden sidebar
      back on the Folders. The header is outside the rows (they scroll
      under it); its right edge still resizes the pane. The view is **per
      window**, kept in the state file (`sidebar 220 shown folders`; the
      older lines mean Places).
    * **Roots**: Home, the drives (named as in Places) and the WSL
      distributions, from what the places worker read; a drive that comes or
      goes is added or freed, what is open under the others stays.
    * **Lazy, on a worker**: a folder is listed only when it is expanded
      (`complete::subfolders` on a thread of its own, posted back as
      `WM_TREE_LISTED`; hidden folders left out), every folder has an
      expander until a listing finds none. A listing that fails leaves the
      folder folded, to try again.
    * **Reveal with ghosts** (the spike's rule): the current folder's
      ancestors are opened **without listing anything**: a level not opened
      yet shows only the folder on the path and a grey "… show all folders"
      row that lists the rest when chosen. When a reveal goes elsewhere, the
      levels it opened and the folders it added there are folded and freed
      (a level the user opened, or took with the ghost, stays). The current
      folder's row is selected, shown, and holds the keyboard's mark when the
      sidebar is not in use.
    * **Folding frees**: closing a folder drops what was listed under it, so
      opening it again lists it fresh (the tree never stays stale long, and
      costs nothing while folded; the price is that a folder's open
      sub-folders are forgotten with it).
    * **Clicks and keys as in Places**: a click on the row opens the folder
      in the current tab, a middle click in a background tab, a right click
      the same menu (new tab, new window, shelf, favourites, folder look…);
      a click on the **expander** opens or folds without navigating. Files
      dropped on a row go into it (D12). Up/Down/PgUp/PgDn/Home/End, Enter
      or Space open the folder, **Right** opens a folded folder (or goes to
      its first folder), **Left** folds an open one (or goes to its parent),
      type-ahead jumps to a name, the menu key opens the menu.
    * **Looks apply** (D11): a folder with its own glyph and colour shows
      them in the tree.
    * **Not in the tree**: the drive overlay (Places only), the shelf's drop
      zone, a folder that is under no root (a network share typed by path:
      nothing is revealed, the tree keeps its state), and a refresh when a
      folder is created or deleted on disk (fold and open it again).
    Live checks: the header (click each name; `Ctrl+Shift+E`; the view comes
    back after a restart, per window); the Folders at the current folder
    (opened down to it, ghosts above); click a folder (the list follows, the
    tree reveals the new current); expander clicks (open, fold, a folder with
    no folder in it loses its chevron); the ghost; keyboard (arrows, Left
    and Right, Enter, type-ahead); middle and right click; drop files on a
    row; a drive coming and going (the roots follow); a WSL distribution; a
    big folder (`C:\Windows`, listed on a worker: the window stays
    responsive); a folder you cannot read (it stays folded); a very deep path
    (indentation and a narrow sidebar); looks on folders; light and dark;
    another monitor's DPI; memory with `--stats` after opening many folders
    and folding them.
16. **First version**: README, user manual, configuration reference (as for
    y-snap and y-pop), and the measures of phase 1 again (memory with the
    sidebar, start-up with a restored session).
17. **Configurable shortcuts** (proposed, user 2026-11-25: every shortcut
    should be customizable by the xml, as in the other Ypo-Lite tools; the
    goals are low memory, flexibility and speed). Today only a favourite's
    `key` is configurable; the built-ins are the `match` of `decide()` in
    `ui/navbar/shortcut.rs`. Proposed: `<keys><key action="shelf"
    keys="Ctrl+S"/></keys>`, `decide()` becoming a lookup in a small table
    (the defaults as a `const`, the file's entries over them: a few dozen
    entries, scanned once per key press, no allocation), the key syntax and
    parser of the favourites (`Keys`), and the suite's severity split (an
    unknown action or a bad combination is a warning, the rest loads). The
    conflict check of the favourites (a key that is one of y-plore's own is
    refused) then reads the same table. Keys of the list and the sidebar
    (arrows, Enter, F2...) are not part of it at first. Each shortcut added
    from now on goes in the default table with a stable action name
    (`shelf` for `Ctrl+S`).
18. **Mouse back and forward** (user, 2026-11-26): the mouse's back and
    forward buttons go back and forward in the tab's history, as in a
    browser (`Alt+Left`/`Alt+Right` already did). **Built**: one arm for
    `WM_APPCOMMAND` in `ui/app.rs` (`APPCOMMAND_BROWSER_BACKWARD` and
    `_FORWARD`): Windows turns a click on `XBUTTON1`/`XBUTTON2` into that
    message and hands it up from the window under the pointer, so the list,
    the sidebar, the strip and the bar all work with that one handler, and so
    do the browser keys of a keyboard. Nothing happens at the ends of the
    history, as with the shortcuts. Live checks: the two buttons over the
    list, the sidebar, the strip, the bar and the status line; at either end
    of the history; with the go-to box open.
19. **Cleanup** (user, 2026-11-26, from a review of the code: is it
    organized cleanly, readable, and does it put memory first, then
    flexibility, then speed). Nothing changes in behaviour; each part ends
    with the workspace compiling, `cargo clippy` clean and the tests green.
    Parts A and B can come at any time; C waits for the spikes to go; D is
    measures, run by the user. It takes in the list "To do in the cleaning
    and optimizing phase" of `docs/development.md`.
    * **A. Mechanical.** **Built** (2026-11-26) except `cargo fmt`: the typos
      and the comment, `src/msgs.rs` (every message, re-exported where it
      was), and in `y_core::window` `loword`, `hiword`, `lparam_point`,
      `client_size`, `wide`, `post_box`, `take_box` (tested); the pointer
      comes from `y_core::monitor::cursor_position`. No hand-written
      `Box::into_raw`/`from_raw` or `& 0xFFFF` left in y-plore.
      * `cargo fmt` on the crate (197 places in 23 files today).
      * Typos and a misplaced comment: "winow" (`ui/app.rs:1`), "XXompact"
        (`listing/mod.rs:1`), the `--stats` comment on `App::settings`
        instead of `App::stats` (`ui/app.rs`); `shell/popmenu.rs`'s
        "Spike simplifications" said as what the shipped menu lacks.
      * Every private message in one file (`ui/msgs.rs`, or two: the
        library's and the app's): today 35 `WM_APP + n` in 12 files, the
        next free number found with grep. The list in
        `docs/development.md` ("Messages private to the app", only 1 and
        10–14) points to that file instead.
      * To `y_core::window`, for y-plore and the other apps: `point(lparam)`,
        `cursor()`, `client_size()` (written twice, `ui/app.rs` and
        `ui/frame/mod.rs`), the low and high words of a `WPARAM`/`LPARAM`
        (31 hand-written `& 0xFFFF`), `wide()` (in `controls/list.rs`,
        `places/drives.rs` and `core/menu.rs`), and a typed pair for a
        boxed payload, `post_box::<T>()` and `unsafe take_box::<T>()`
        (16 `Box::into_raw`, 31 `Box::from_raw` in 9 files, each with its
        own SAFETY), which y-snap's messages can use too.
    * **B. Shorter files and functions.** The split of `ui/app.rs` is
      **built** (2026-11-26): `app.rs` 1 350 lines (struct, navigation,
      layout, status, paint, `handle_message`), and `app/tabs.rs`,
      `drag.rs`, `list.rs` (the list, file operations, context menu,
      watcher, filter: named for the list rather than `files.rs`),
      `side.rs` (not `sidebar.rs`, which would hide `ui::sidebar`),
      `jump.rs`; the new files formatted with rustfmt, methods used across
      files `pub(super)`.
      * `ui/app.rs` (3 100 lines, ~90 methods) split by feature into
        `impl App` blocks of their own files: `app/tabs.rs` (tabs, tab
        menu, list of tabs), `app/drag.rs` (the strip's drag and drop,
        carrying a tab, the shelf's drops), `app/sidebar.rs` (sidebar,
        favourites, looks, drive overlay), `app/jump.rs` (quick jump,
        switching to another window's tab), `app/files.rs` (file
        operations, context menu, watcher). `app.rs` keeps the struct,
        `new`, layout, navigation and `handle_message`.
      * `handle_message` stays a flat router; its long arms become
        methods: `WM_CREATE` (66 lines), `WM_COPYDATA` (34),
        `WM_MOUSEMOVE` (27).
      * The longest functions cut by what they draw or decide:
        `Frame::paint_strip` (295 lines: a tab, its close button, the
        buttons), `Sidebar::paint` (241: a section, a row),
        `popmenu::track` (223), `App::on_event` (165), `settings::parse`
        (161: one function per element), `Frame::handle` (158).
      * Comments: keep the why, drop the plan's references (78 "phase n",
        "slice n", "spike Sn", "Dn" in the code), which mean nothing once
        the plans are closed; reword the terse ones a reader cannot follow
        without the plan.
    * **C. The library and the app, once the spikes are gone.** **Built
      2026-12-05**, live check of the menu pending (below): the spikes were removed
      (`samples/`, their `[[bin]]`s and `libgit2-sys`), and with them
      `browser.rs`, `vcs/gitstatus.rs` and the `ListView` of
      `controls/list.rs` (`FileList`; its helpers stay, in
      `controls/text.rs`); the aliases of `lib.rs` are gone (every path is
      the module's own); `Method` is gone (one way of reading a folder);
      `ui/paint.rs` is `controls/paint.rs` and `shell/popmenu.rs`
      `controls/popmenu.rs`, moved as they were. `push_cell` takes a
      `Column` instead of a column number. Then (user: "let's give it a
      try") `popmenu` draws with `Gdi`: its buffer and fonts held while the
      menu is open; the text at the system message font's height
      (`text::message_font_height`), the glyphs in the app's icon face
      (Segoe Fluent Icons on Windows 11, where it used Segoe MDL2 Assets),
      the hover with anti-aliased corners (radius 4, as `RoundRect`'s 8
      gave), the separator a 1 px fill; `Align::Right` added to the painter
      for the hints and the chevron. Tested off screen (light, dark, a
      hover). **Live check**: right click a file, an empty place, a tab and
      the breadcrumb, in light and dark, at 100 % and another scaling:
      text size and places as before, the icon row's glyphs, the hover's
      corners, a disabled entry, the hints (`Ctrl+…`), "More options…" and
      its `›`, Esc, a click outside. One rule:
      the library is what has no window of its own and can be tested, the
      app the windows.
      * The aliases of `lib.rs` go (`y_plore::ui`, `lister`, `popmenu`…),
        so there is one `ui`, the app's; `controls::list` is named for
        what it is.
      * `browser.rs` (spikes only) goes; so do `listing::Method::
        FindFirstFile` (the app reads with `HandleInfo` only) and the
        `git2` dependency with `vcs::gitstatus`, until a phase uses them.
      * `ui/paint.rs` (the `Gdi` painter) moves to the library, and
        `shell/popmenu.rs` (a widget, not the shell) to the controls,
        drawing with that painter instead of its own GDI code.
    * **D. Measures** (`--stats`, run by the user).
      * The back buffers: the strip (`ui/frame`), the bar (`ui/navbar`),
        the status bar and the popups each keep one as wide as the window
        for its whole life; maximized on a 4K screen that may be a few MB
        per window against the ~10 MB target. If it shows: one buffer per
        thread, shared, or one row high as the sidebar's already is.
      * OLE and COM on the UI thread (`--no-com`), as `docs/development.md`
        says.
