# y-plore: code review, 2026-12-06

The second analysis made with [the coding rules](../../docs/coding-rules.md),
following their section 7, after [core's](../../core/docs/code-review-2026-12-05.md).
It reviews the code, not the product: the product review is
[review-2026-12-05.md](review-2026-12-05.md). Each finding has a **Decision**
line, and an **Outcome** line once it is done.

**How deep it went.** The crate is large (145 files, 51,000 lines of code,
15,000 of tests), so pass 1 (the map) covers every file and pass 2 (reading)
went through the largest files and through targeted searches: `unsafe`,
dropped results, disk access in the window code, `allow`s, `unwrap`, helpers
defined several times. Each step of the cleaning reads its own files in full
before changing them, and may add findings here.

## Summary

The rules that matter most hold:

- **nothing on the UI thread touches the disk** (6.8): the few `std::fs`
  calls under `ui/` run on worker threads, and say so;
- **private window messages are listed once**, in `msgs.rs`, with what their
  parameters carry;
- no `TODO`, 7 `expect`s outside tests, each with a reason; Clippy is clean.

The problems are mostly size:

- **Twelve files are over the 800-line warning, three over the 1,500 limit**
  (`ui/sidebar/mod.rs` 2,196 lines of code, `ui/app.rs` 1,930,
  `ui/frame/mod.rs` 1,540). In each, one `impl` block of 1,100 to 1,500 lines
  holds every topic of the window.
- **Twelve `mod.rs` files hold code**, up to 1,745 lines, where the rule wants
  `foo.rs` for code and `mod.rs` for a table of contents.
- **Thirteen test modules are over 200 lines** and stay inside their file.
- **27 functions are over 100 lines**; the message handler of the main window
  is 961.
- Small helpers written again (`colorref` 4 times, a `SendMessageW` wrapper 4
  times) and core's chores done by hand (GDI cleanup, COM start-up).

Proposed order: the moves first (F2, F3, F4), since they only move code and
the later work then lands in the right file; then the big files one at a
time (F5 to F9); then the details.

## Map (pass 1)

145 files; 51,226 lines of code and 15,249 of tests.

**Over the size limits** (code lines, tests excluded; limit 800, must split
past 1,500):

| File | Code | Tests | What it holds |
|---|---|---|---|
| `ui/sidebar/mod.rs` | 2,196 | 21 | tree reading on workers, drives, shelf, rows, icons, `Sidebar` (one `impl` of 1,526 lines: input, paint, scrolling, drag, type-ahead) |
| `ui/app.rs` | 1,930 | 0 | `App` (36 fields), navigation, layout, status, the message handler (961 lines) |
| `ui/frame/mod.rs` | 1,540 | 28 | palette, `Frame` (one `impl` of 1,229 lines: tab strip, buttons, drag, animation, painting) |
| `ui/ownlist/mod.rs` | 1,460 | 0 | the list control |
| `ui/view.rs` | 1,348 | 0 | `View` (one `impl` of 1,100 lines) |
| `ui/navbar/mod.rs` | 1,315 | 0 | `NavBar` (one `impl` of 1,106 lines): breadcrumb, go-to box, filter, painting |
| `model/tabs.rs` | 1,138 | 795 | `TabSet` (711 lines), and the text format of tabs (encode, decode) |
| `ui/ownlist/access/mod.rs` | 1,114 | 0 | screen-reader support |
| `ui/ownlist/paint.rs` | 1,097 | 0 | painting the list |
| `ui/gitpanel.rs` | 1,029 | 110 | the git panel: state, list control, window handler, `GitPanel` |
| `tree/mod.rs` | 912 | 845 | the folder tree model |
| `ui/toplevel.rs` | 853 | 0 | what all windows share: recent, shelf, looks, sessions (about 60 free functions) |

**`mod.rs` files holding code** (rule 2.1; lines that are not `mod`/`use`):
`ui/sidebar` 1,745, `tree` 1,381, `ui/frame` 1,235, `ui/ownlist` 1,123,
`ui/navbar` 1,066, `listing` 931, `ui/ownlist/access` 847, `state` 667,
`quickjump` 397, `places` 387, `model` 297, `look` 140. The other four
(`ui`, `vcs`, `shell`, `controls`) are already tables of contents.

**Test modules over 200 lines** (rule 2.5): `tree/mod.rs` 845,
`model/tabs.rs` 795, `listing/mod.rs` 444, `state/mod.rs` 401,
`ui/frame/layout.rs` 338, `settings/git.rs` 318, `settings.rs` 317,
`ui/ownlist/place.rs` 304, `vcs/git.rs` 288, `shortcuts.rs` 251,
`vcs/session.rs` 250, `tree/cache.rs` 236, `ui/contextmenu.rs` 236.

**Functions over 100 lines** (rule 3.1): `ui/app.rs` `handle_message` 961;
`ui/frame/mod.rs` `paint_strip` 369 and `handle` 158; `settings.rs` `parse`
321; `ui/sidebar/mod.rs` `paint` 277; `controls/popmenu.rs` `track` 226;
`ui/app/list.rs` `on_event` 220; `settings/git.rs` `read` 192;
`ui/viewmenu.rs` `paint` 180; `ui/startpage.rs` `paint` 180 and
`handle_message` 170; `ui/lookpicker.rs` `paint` 159; `ui/popup.rs` `paint`
138; `ui/app/jump.rs` `quick_jump_items` 133; `ui/ownlist/header.rs`
`on_notify` 129; `ui/gitpanel.rs` `handle_message` 128; `state/mod.rs`
`decode` 119; `ui/tabmenu.rs` `context` 117; `ui/contextmenu.rs` `items` 116;
`ui/navbar/mod.rs` `paint` 113; `ui/frame/layout.rs` `with_pins` 112;
`tree/mod.rs` `rebuild` 110; `ui/app/drag.rs` `on_strip_drag` 109;
`settings/write.rs` `git_values` 107 and `entries` 101;
`settings/marks.rs` `read` 107; `ui/ownlist/paint.rs` `row` 105.

**Layers.** The library (`lib.rs`: `model`, `listing`, `tree`, `vcs`,
`settings`, `shell`, `controls`, …) has no window; the app (`main.rs`, `ui/`)
builds on it. Nothing in the library reaches into `ui/`: the split holds.

## Findings

### 1. Risky for behaviour

#### F1. Worker threads that fail to start are ignored (4.5)

- **Where**: `ui/sidebar/mod.rs:1101`, `:1145`, `:1157`,
  `places/drives.rs:129`, `places/mod.rs:147`, `ui/settings_watch.rs:98`.
- **What**: `let _ = std::thread::Builder::new()…spawn(…)`. If the thread
  cannot start, nothing says so: the tree, the drives or the settings watch
  just never answer, and the screen waits. Rare (out of memory or handles),
  but a silent wait is the worst way to fail.
- **Proposal**: one helper, `spawn_worker(name, job)`, that writes the failure
  to the log. No change when it works.
- **Effort**: S   **Risk**: low
- **Decision**: yes (2026-12-06).
- **Outcome**: done 2026-12-06: `y_plore::worker::spawn(name, job)` starts the
  thread and writes a failure to the log (the `--stats` file log of core),
  returning `false`; the six sites use it (`places/drives.rs`, `places.rs`,
  `ui/settings_watch.rs`, three in `ui/sidebar/folders.rs`). Nothing
  changes when a thread starts. The other spawns already handle the error,
  or are a worker's own (`std::thread::spawn` panics on failure, which is
  not silent). **Live check**: none beyond the usual start (sidebar,
  drives, tree, settings reload).

### 2. Structure

#### F2. Twelve `mod.rs` files hold code (2.1, 2.2)

- **Where**: the twelve listed in the map (`ui/sidebar`, `tree`, `ui/frame`,
  `ui/ownlist`, `ui/navbar`, `listing`, `ui/ownlist/access`, `state`,
  `quickjump`, `places`, `model`, `look`).
- **What**: by the rule, a folder whose main file holds code is `foo.rs` next
  to `foo/`, and `foo/mod.rs` is only a map.
- **Proposal**: rename each `foo/mod.rs` to `foo.rs` (`git mv`, no edit).
  The `mod` lines inside keep working: Rust looks for `foo/bar.rs` from
  `foo.rs` the same way.
- **Effort**: S   **Risk**: low (a pure rename)
- **Decision**: yes (2026-12-06), first step with F3.
- **Outcome**: done 2026-12-06: the twelve renamed, each byte-identical to its
  `mod.rs` at HEAD; the design docs' paths updated. The paths in this file's
  map are the old ones.

#### F3. Thirteen test modules are over 200 lines (2.5)

- **Where**: the thirteen listed in the map; the biggest, `tree/mod.rs` (845)
  and `model/tabs.rs` (795), are as long as the code they test.
- **Proposal**: move each to `foo/tests.rs`, as done in core. A move only.
- **Effort**: S   **Risk**: low
- **Decision**: yes (2026-12-06), first step with F2.
- **Outcome**: done 2026-12-06: the thirteen moved to `foo/tests.rs` (657 `#[test]`
  before and after, each file's count unchanged). rustfmt re-indented the
  moved code and joined a few lines that now fit; `settings/git/tests.rs`
  reads the docs one folder further up (`../../../docs/`).

#### F4. `ui/sidebar/mod.rs`: 2,196 lines, several topics (2.3, 2.4)

- **What**: the top of the file (lines 93–670) is what the side bar reads on
  workers (tree folders, drives, verify, the shared cache); the rest is
  `Sidebar`'s single `impl`: input, scrolling, drag and drop, type-ahead,
  painting (`paint` alone is 277 lines).
- **Proposal**: `sidebar/reading.rs` (the workers and the shared state),
  `sidebar/paint.rs`, `sidebar/input.rs` (mouse, keys, type-ahead, drag);
  `sidebar.rs` keeps `Sidebar`, its fields and what the app calls. Rust allows
  an `impl Sidebar` block in each file, so callers do not change.
- **Effort**: M   **Risk**: low (moves)
- **Decision**: yes, one window per step, the cut written here first (2026-12-06).
- **Cut** (decided on reading it in full, 2026-12-06): `sidebar.rs` keeps
  `Sidebar`, `Event`, `DropOn`, `TreeOptions`, `same_folder` and the methods
  the window calls to place it, show it, switch views (`new` … `toggle_view`,
  `places_changed`, `geometry` … `invalidate`); `sidebar/shared.rs` what every
  window lists (`SHARED`, `refresh`, `received`, favourites, shelf, drives)
  and the places' icons; `sidebar/folders.rs` the Folders view (`TreeListed`,
  `Verify`, `FOLDERS`, the workers, F5's verification, the tree methods);
  `sidebar/rows.rs` the rows on screen (`Row`, `Screen`, `shelf_range` and its
  test); `sidebar/paint.rs`; `sidebar/input.rs` (mouse, drops, keyboard,
  type-ahead). The window's calls do not change: `sidebar.rs` re-exports
  what they use.
- **Outcome**: done 2026-12-06, in two steps. (1) The move: every line of
  the old file is in one of the six, the only changes being the `impl`
  lines, imports, `pub(super)` and the new files' `//!` comments; sizes 505,
  277, 469, 237, 285, 498 (with `layout.rs` 167). (2) `paint` (277 lines) cut
  into `paint_header`, `paint_drop_hint` and a `RowPainter` (`row`,
  `heading`, `node`, `place`); the longest is now 66 lines. **Live check**:
  the side bar looks and behaves as before (both views, hover, the keyboard
  mark, a drop on a row and on the shelf, a shelf reorder).

#### F5. `ui/frame/mod.rs`: 1,540 lines, past the limit (2.4)

- **What**: `Frame`'s `impl` (1,229 lines) holds the tab strip's hit testing,
  dragging, animation, buttons and painting; `paint_strip` is 369 lines.
- **Proposal**: `frame/paint.rs` (painting, `paint_strip` cut into the tabs,
  the buttons, the second half's label), `frame/drag.rs` (tab dragging and
  the animation); `frame.rs` keeps the window side (`handle`, layout).
- **Effort**: M   **Risk**: low
- **Decision**: yes (2026-12-06), same way.
- **Cut** (decided on reading it in full, 2026-12-06): `frame.rs` keeps the
  palette, `Frame`, `TabLabel`, `StripEvent` and what the window calls (tabs,
  hover, clicks); `frame/drag.rs` holding a tab (`Drag`, `DRAGGING`,
  `ANIM_TIMER`, reorder, drag out, the slide, a tab of another window);
  `frame/caption.rs` the non-client messages (`handle`), the caption buttons
  and the system menu; `frame/paint.rs` `paint_strip` with `pair_title` and
  its test.
- **Outcome**: done 2026-12-06, in two steps. (1) The move, checked line by
  line: 564, 301, 284 and 448 lines. (2) `paint_strip` (369 lines) cut into
  `tab_places` and a `StripPainter` (`tab`, `tab_background`, `tab_icons`,
  `tab_title`, `scroll_edges`, `incoming_marker`, `tools`,
  `caption_buttons`), the longest 68 lines; `handle`'s three long arms
  became `calc_size`, `hit_test` and `dpi_changed`, the handler 87 lines of
  short arms. Left: `layout.rs::with_pins` (112), with F13. **Live check**:
  the strip looks and behaves as before (tabs active, hovered, paired, with
  two icons, pinned; scrolling arrows; a tab dragged in the strip and out of
  it, and onto another window; the caption buttons, Snap Layouts on the
  maximize button, the system menu by right click and Alt+Space).

#### F6. `ui/app.rs`: 1,930 lines, a 961-line message handler (2.4, 3.1)

- **What**: the earlier split (`app/*.rs`, 9 files) took out tabs, panes,
  git, drag, jump and the side bar. What is left is the handler, plus
  navigation, layout and status. The handler is a `match` on messages, the
  accepted exception, but several arms are not short: `WM_CREATE` 70 lines,
  `WM_MOUSEWHEEL` 41, `WM_MOUSEMOVE` 33, `WM_CHAR` 25, `WM_DESTROY` 23,
  `WM_APPCOMMAND` 23.
- **Proposal**: every arm over about 10 lines becomes a named method
  (`on_create`, `on_wheel`, …) in the `app/` file of its topic, so the
  handler reads as a table, with the `#[allow(clippy::too_many_lines)]` and
  its reason. Navigation (`navigate`, `history`, `go_up`, `show_folder`,
  `after_listing`) goes to `app/navigate.rs`.
- **Effort**: M   **Risk**: low
- **Decision**: yes (2026-12-06), same way.
- **Outcome**: done 2026-12-06, in two steps. (1) The move, checked line by
  line: `show`, `show_folder`, `begin_navigation`, `after_listing`,
  `show_start`, `hide_start`, `navigate`, `history`, `go_up`, `on_nav_event`
  to `app/navigate.rs`. (2) The 31 arms over about 10 lines became named
  methods: `app/lifecycle.rs` (new: `children_dpi`, `on_create`, `on_size`,
  focus, `on_places`, `on_looks`, `on_activate`, `on_destroy`,
  `on_copy_data`), `app/mouse.rs` (new: moves, presses, `on_wheel` for the
  three wheel arms, `size_cursor`, `on_app_command`, `on_parent_notify`),
  and `side.rs`, `list.rs`, `drag.rs`, `navigate.rs` for theirs. The handler
  is 468 lines of short arms, documented as the exception; `app.rs` is
  1,215 lines (over the 800 warning: layout, status, settings, shortcuts and
  painting are left, each short). Left for F13: `list.rs::on_event` (220),
  `jump.rs::quick_jump_items` (133), `drag.rs::on_strip_drag` (109).
  **Live check**: a window opens, resizes, maximizes, takes the DPI of
  another monitor; focus between the sidebar and the list; the wheel over
  the sidebar, the strip and an open go-to box; the resize cursor on the
  sidebar's edge and the divider; the mouse's back and forward buttons on
  each pane; a second start of y-plore opens its folder; closing the last
  window ends the process.

#### F7. The other big windows: `view.rs`, `navbar`, `gitpanel.rs`, `ownlist` (2.3, 2.4)

- **What**: the same shape each time: one type with an `impl` of 1,000 lines
  or more. `gitpanel.rs` puts four things in one file: the panel's state, the
  list control's helpers, the window handler, the public `GitPanel`.
  `navbar` holds the breadcrumb, the go-to box and the filter.
- **Proposal**: one step per file, read in full first, split by what can be
  named (`navbar/gobox.rs`, `navbar/paint.rs`; `gitpanel/list.rs`, …). The
  exact cut is written in this file before each step.
- **Effort**: L (four steps)   **Risk**: low
- **Decision**: yes (2026-12-06), same way.
- **Outcome**: done 2026-12-06, one step per file, each move checked line by
  line (only the `// ---` section markers became the new files' headers).
  - `gitpanel.rs` 1,138 → 533, with `state.rs` (224), `list.rs` (103),
    `handler.rs` (298); then the window procedure's three long arms became
    `on_set_cursor`, `on_mouse_move`, `on_button_up` (it is 60 lines).
  - `navbar.rs` 1,314 → 521, with `paint.rs`, `mouse.rs`, `jump.rs`,
    `gobox.rs`; then `paint` (113) cut into `paint_buttons`, `field`,
    `paint_crumbs` and `enabled`.
  - `ownlist.rs` 1,459 → 395, with `state.rs` (528), `scroll.rs` (191),
    `control.rs` (367, `ListControl`).
  - `view.rs` 1,347 → 652, with `git.rs`, `keep.rs`, `naming.rs`,
    `selected.rs`, `status.rs`, `notify.rs`.
  Left for F13: `ownlist/header.rs::on_notify` (129), `ownlist/paint.rs::row`
  (105). **Live check**: the git panel (resize by its edge, its buttons,
  keys, menu), the navigation bar (buttons, breadcrumb, go-to box, quick
  jump, filter), the list in each display (selection, rename, git marks and
  deleted files, the status line).

#### F8. `model/tabs.rs`: the tab set and its text format in one file (2.3)

- **What**: lines 122–833 are `TabSet` (what tabs a window has and how they
  change); lines 833–1,139 are the text a tab is written as (`encode`,
  `decode`, `EntryReader`, `write_entry`), used for drag between windows and
  for the session.
- **Proposal**: `model/tabs/text.rs` for the format. With F3, `tabs.rs` goes
  from 1,933 lines to about 700.
- **Effort**: S   **Risk**: low
- **Decision**: yes (2026-12-06), same way.
- **Outcome**: done 2026-12-06, a move checked line by line: `tabs.rs` 913
  lines (the `TabSet` and its helpers `number_read`, `display_titles`,
  `tabs_for_drop`), `tabs/text.rs` 234; the public items re-exported, so no
  caller changed. Nothing to check on screen beyond the session and tabs
  dragged between windows, which the tests cover.

### 3. Design

#### F9. `App` has 36 fields (5.4)

- **Where**: `ui/app.rs:166`.
- **What**: every concern of the window sits side by side: the panes, the
  frame, the bar, the side bar, the git panel, timers' state, the shelf tab,
  drag state, status…
- **Proposal**: not now. After F6, the fields that only one `app/` file uses
  are visible, and can be grouped into that file's own `struct` (drag state,
  status state). Written here so it is not forgotten.
- **Effort**: M   **Risk**: medium
- **Decision**:

#### F10. Small helpers written several times (5.1)

- **`colorref(Rgba) -> COLORREF`**: four copies, `controls/paint.rs:191`,
  `ui/gitpanel.rs:162`, `ui/navbar/mod.rs:85`, `ui/view/rows.rs:107`, plus
  one inline in `ui/gitcolumn.rs:169`. Two are written differently (bit
  shifts against `from_le_bytes`) for the same result.
- **`send(hwnd, message, wparam, lparam) -> isize`**, a `SendMessageW`
  wrapper: four copies, `ui/gitpanel.rs:144`, `ui/ownlist/header.rs:30`,
  `ui/ownlist/rename.rs:61`, `ui/ownlist/tip.rs:37` (`ui/filecache.rs:281`
  is a different one).
- **Proposal**: one of each, in `controls` (where the app's Win32 helpers
  are).
- **Effort**: S   **Risk**: low
- **Decision**: yes (2026-12-06).
- **Outcome**: done 2026-12-06: one `colorref` (`controls::paint`, now public),
  used by `gitpanel`, `navbar`, `ownlist/paint`, `gitcolumn` (whose inline
  copy went too); `view/rows.rs`'s copy removed. One `send`, in the new
  `controls/message.rs`, used by `gitpanel`, `ownlist/header`,
  `ownlist/rename`, `ownlist/tip`. **Live check**: the git panel's colours
  (light, dark), the navbar's field, the list header, rename box and
  tooltips.

#### F11. Core's chores done by hand (5.2)

- **What**: what core now offers (see its review, F11–F14) is still written by
  hand here: memory DCs, DIB sections and `SelectObject` pairs in 13 files
  (most in `controls/paint.rs` 13, `ui/ownlist/paint.rs` 11,
  `ui/listimages.rs` 8, `ui/gitcolumn.rs` 7); `CoInitializeEx` in
  `shell/fileops.rs`, `listing/lister.rs`, `places/winicons.rs`,
  `ui/ownlist/access/client.rs`; registry in `vcs/wsl.rs`.
- **Proposal**: use `y_core::gdi`, `y_core::com::ensure_apartment` and
  `y_core::registry`. One step per file group; the drawing ones need a live
  look afterwards.
- **Effort**: M   **Risk**: medium (drawing)
- **Decision**: yes (2026-12-06); the drawing files need a look on screen after.
- **Outcome**: done 2026-12-06, for what fits core's types.
  COM: the lister, the file cache, the file operations and the sidebar's
  icons call `y_core::com::ensure_apartment` (no `CoUninitialize` at their
  end: the apartment ends with the thread). The UI Automation client stays
  as written: it needs a multithreaded apartment, which core does not
  offer. Registry: `vcs/wsl.rs` opens `Lxss` with
  `y_core::registry::open_user_key` and closes each key through `Owned`.
  GDI: `MemoryDc`, `Dib` and `Owned` where a DC, a bitmap or a brush is
  made and freed in one function: the glyph coverage (`listimages`), the
  git picture's blend (`gitcolumn`), the selection's blend and the fill
  and frame brushes (`ownlist/paint`), the painter's measuring DC and its
  brushes (`controls/paint`), and the off-screen tests (popup menu, git
  panel, git column). Not changed: the buffers kept between paints (the
  painter's frame, the list's back buffer), whose bitmap stays selected
  across calls: core's `Selected` lives for one scope, and keeping it in
  the struct would make the struct point into itself; and the brushes
  kept for a control's life (`navbar`, `ownlist/rename`). **Live check**
  (drawing): the git symbols in the list (alpha edges), the glyph icons
  of folders and file types, a selection band and a cut/copy mark over
  rows, the frame of a focused row, the title bar and popups (text widths,
  so the tabs' titles and menu labels are not cut). Also the WSL entries
  in the sidebar.

#### F12. Plain window calls written as `unsafe` in the app's code (6.1)

- **Where**: `ui/app.rs` and `ui/app/*.rs`: `KillTimer` 12 times, `SetTimer`
  7, `InvalidateRect` 7, `ScreenToClient` 6, `ShowWindow` 5, `SetFocus` 5,
  `ClientToScreen` 5…
- **What**: rule 6.1 wants application code to be plain Rust. These calls
  cannot go wrong in a way Rust would catch, but each needs its own
  `unsafe { }` and `let _ =`.
- **Proposal**: small safe functions next to core's `client_size` and
  `loword` in `y_core::window` (`set_timer`, `kill_timer`, `invalidate`,
  `to_client`, `to_screen`), so the other apps get them too. Then `App` uses
  them. Optional; it is about reading, not safety.
- **Effort**: M   **Risk**: low
- **Decision**: yes, the main window first (2026-12-06); the rest of `ui/`
  later, file by file.
- **Outcome**: main window done 2026-12-06. `y_core::window` has
  `set_timer`, `kill_timer`, `invalidate`, `to_client`, `to_screen`, `show`
  and `focus` (listed in `core/README.md`); `ui/app.rs` and `ui/app/*.rs` use
  them: 48 calls, `unsafe` there from 113 to 65. Left as written: blocks that
  also call something not wrapped (`IsIconic`/`IsZoomed` with
  `SetForegroundWindow` or `SetWindowPos`), queries such as `GetFocus`, and
  `PostMessageW`. Still to do: the other windows of `ui/` (about 120 calls),
  then the other apps in their own cleaning. **Live check**: timers (the
  status line after a selection, the loading count, a held drag switching
  tab, the drive tip, git refresh, clipboard marks), the view menu and tab
  menus opening at the right place, the drive tip's position, the focus
  after the start page and after closing the git panel.

### 4. Detail

#### F13. Long functions (3.1, 3.5)

- **What**: the 27 listed in the map. The worst are paint functions
  (`paint_strip` 369, sidebar `paint` 277, `viewmenu`/`startpage` `paint`
  180, `lookpicker` 159, `popup` 138, `navbar` 113) and readers
  (`settings.rs` `parse` 321, `settings/git.rs` `read` 192, `state` `decode`
  119, `settings/marks.rs` `read` 107).
- **Proposal**: done with the file they live in (F4–F7), or alone for the
  rest: a paint function cut into what it paints, a reader into what it
  reads (`parse` per settings section).
- **Effort**: L   **Risk**: low
- **Decision**: yes, with the file each lives in (2026-12-06).
- **Outcome**: done 2026-12-06. Those of F4–F7 went with their files; the
  rest one by one, a reader cut per section or attribute group, a paint
  function per part painted (a small painter struct where the parts read
  the window's state), a long `match` arm made a named function:
  `settings.rs::parse` 321 → 79 (`settings/sections.rs`, a reader per
  element); `popmenu::track` 226 → `open`, `run`, `on_key` and helpers;
  `app/list.rs::on_event` 220 → 75; `settings/git.rs::read` 192 →
  `running`, `look`, `badges`; `viewmenu` `paint` (`ItemPainter`);
  `startpage` `paint` (`fill_around`, `paint_heading`, `paint_tile`,
  `paint_detail`) and its handler (`press`, `release`, `right_click`,
  `key`); `lookpicker` `paint` (`CellPainter`); `popup` `paint`
  (`paint_row`, `paint_jump_row`); `quick_jump_items` (`tab_items`,
  `history_items`); `ownlist/header.rs::on_notify`; `state::decode`
  (`window_line`, `tidy`); `tabmenu::context` (the lines as data,
  `entries`, `pair_entries`); `contextmenu::items`
  (`background_items`, `favourite_entry`, `shelf_entry`);
  `layout::with_pins` (`caption_buttons`, `close_rects`); `tree::rebuild`
  (`expand`, `Walk`); `on_strip_drag` (`drag_over_sidebar`,
  `link_effect`); `settings/write.rs` (`style_values`, `badge_values`, a
  writer per section); `marks::read` (`mark_attribute`);
  `ownlist/paint.rs::row` (`detail_cells`). No function is over 100 lines
  but `app.rs::handle_message`, the documented table. **Live check**: the
  popup menus (keys, a right click outside), the View menu, the start page
  (tiles, drive bars, keys, clicks), the look picker, the go-to box and
  quick jump's rows, the tab menu and the list's context menu (every
  entry, greyed ones), the list header (sort, resize, move a column, its
  menu, a double click on a divider), files dropped on the sidebar, the
  shelf and the tabs; a session saved and read back; the settings file
  written by the settings app unchanged in order.

#### F14. A file-wide `allow(dead_code)` for one variant (5.5)

- **Where**: `ui/ownlist/place.rs:28`, `#![allow(dead_code)]` "for the other
  layouts".
- **What**: without it, only one item is unused: the `Groups` variant (line
  102), for the grouping that is not built yet. The allow hides any dead code
  added to the file later.
- **Proposal**: the allow on `Groups` only, with its reason.
- **Effort**: S   **Risk**: low
- **Decision**: yes (2026-12-06).
- **Outcome**: done 2026-12-06: the file-wide allow is gone; `Shape::Groups`
  has its own, with the reason. No live check.

#### F15. Timer ids of the main window in two files (4.1)

- **Where**: `ui/app.rs:108–124` (1–4, 6–10) and `ui/frame/mod.rs:198`
  (`ANIM_TIMER` 5).
- **What**: they share one window, so they must never collide; today the
  only sign that 5 is taken is the gap. Messages solved this already with
  `msgs.rs`.
- **Proposal**: the main window's timer ids in one list (in `msgs.rs`, or a
  `timers.rs` next to it), with the same comment.
- **Effort**: S   **Risk**: low
- **Decision**: yes (2026-12-06).
- **Outcome**: done 2026-12-06: `ui/timers.rs` lists the main window's ten
  ids (1 to 10; next free 11), the frame's `ANIM_TIMER` with them; `app.rs`
  and `frame/drag.rs` import from it. No number changed. No live check.

#### F16. The settings app check touches the disk on the UI thread (6.8)

- **Where**: `ui/settings_app.rs:51`, `:55`, `:69`: `is_file`, `is_dir`.
- **What**: when the user asks for the settings, the app checks whether
  `y-plore-config.exe` and the settings file exist, next to our own
  executable. A local folder, on a click: harmless in practice, but the rule
  has no exception, so either the rule says so or the check moves.
- **Proposal**: write the exception where it happens (our own folder, on a
  user's click) rather than add a worker for it.
- **Effort**: S   **Risk**: low
- **Decision**: yes (2026-12-06).
- **Outcome**: done 2026-12-06: `ui/settings_app.rs` says in its module
  comment why its two checks read the disk on the UI thread (our own
  folder and the settings file's, local, on a click), and each check
  points to it. No live check.

## Not findings

- **`msgs.rs`** keeps every private message in one list, with what its
  parameters carry: the model for F15.
- **Timer ids 1 and 2 used several times** (`controls/popmenu.rs`,
  `ui/ownlist/mod.rs`, `shell/menuhost.rs`): each on its own window, so no
  collision.
- **The `std::fs` calls under `ui/`** (`app/drag.rs::classify`,
  `navbar/worker.rs`, `settings_watch.rs`) run on workers and say so.
- **`expect`** outside tests: 7, each on something that cannot fail
  (`vcs/testing.rs` is test support, the presets in `settings/marks.rs` are
  constants), with its reason.
- **`let _ =`** (485): almost all are window calls whose failure changes
  nothing (`InvalidateRect`, `ShowWindow`, `KillTimer`, releases). Only the
  thread starts (F1) matter.
