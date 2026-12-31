# Y-Plore — development notes

For whoever works on the code (the design is in
[`docs/design/file-explorer.md`](../../../docs/design/file-explorer.md), what is
built in [`design/`](design/) (start with [`skeleton.md`](design/skeleton.md), what the
spikes found in [`spikes.md`](spikes.md)). For users:
the [user manual](user-manual.md) and the
[configuration reference](configuration.md), which cover git only so far. A
change of what a user sees goes into them with the code.

## Running it

```sh
cargo run -p y-plore                      # the app, on your profile folder
cargo run -p y-plore -- C:\Windows        # on a given folder
cargo run -p y-plore -- C:\Windows --stats  # --stats: a process of its own, even if one runs
cargo test -p y-plore                     # the library's and the app's tests
```

`--stats` puts the process's memory at the end of the status line and writes
`y-plore.log` next to the executable: the dark-mode exports found or not, the
window shown and the first rows after the start of `main`, every listing (entries,
time to the first rows, to read, to sort, to show everything), and the memory
after each one. **F9** trims the working set and logs what the process holds
then: that, not the figure at start, is what the process needs. Without the
switch nothing of this runs.

## The `libgit2` feature

The fallback that reads a git status when git is not installed
(`design/git.md`, G14) is **left out unless asked for**: it makes the
release program about twice as large and asks for two more DLLs at start.

```sh
cargo run -p y-plore --features libgit2
cargo build -p y-plore --release --features libgit2
```

Without it, `<git engine="libgit2">` says in the status bar that this Y-Plore
has none, and `auto` reports a missing git.

**Check both builds** after a change in `vcs/`: the usual commands compile and
test neither the fallback nor its comparison with git.

```sh
cargo clippy --workspace --all-targets
cargo clippy -p y-plore --all-targets --features libgit2
cargo test -p y-plore
cargo test -p y-plore --features libgit2
```

## Layout of the crate

The library (`src/lib.rs`) holds what has no window of its own and can be
tested, and the widgets the app draws with (`controls`); the app
(`src/main.rs` and `src/ui/`) is the windows. Each module is reached by its
full path (`y_plore::listing::lister`, `y_plore::controls::text`): the short
aliases written for the spikes are gone. The spikes that were in `samples/`
are gone too (removed on 2026-12-05; the last commit with them is `3f6e4d5`;
their results stay in [`spikes.md`](spikes.md)).

| Where | What |
| --- | --- |
| `model/` | A tab without any window handle (`mod.rs`: location, history, up, sort, the path helpers); `tabs.rs`, the window's list of tabs, their pairs (dual pane: an owner's `Second`, a partner displayed by id or moved in, stored inside its owner) and the text a tab travels to another window as; `names.rs`, what a new name may be; `gobox.rs`, the go-to box's state machine (text in, text out, no window, no disk); `complete.rs`, its helpers. Unit tested. |
| `listing/` | `mod.rs`: one folder's entries in a compact store, natural sort, hidden filter, type-ahead, and the type-to-filter (slice 10: `set_filter` keeps the unfiltered order beside the shown one, so typing never sorts; the filter is a view of the sort, tested); `lister.rs`: reads a folder on its own thread (one per request) and posts batches; `icons.rs`: icons by extension. |
| `controls/` | `text.rs` (was `list.rs`, with the `ListView` it held until 2026-12-05): wide strings, the message font at a DPI, times and sizes as the list shows them; `paint.rs`: the GDI painter of the parts we draw (`Gdi`, `Rect`, `Rgba`, glyphs; was `ui/paint.rs`); `popmenu.rs`: our popup menu, modal like `TrackPopupMenu`, drawn with `Gdi` (was `shell/popmenu.rs`, with GDI calls of its own); `dark.rs`: dark mode for controls (uxtheme). |
| `metrics.rs` | The process's memory figures. |
| `settings/` | The user's settings, `y-plore.xml` (see `docs/design/file-operations.md`): `mod.rs` reading the file (severity split, tested); `favourites.rs` `<favourites>` (their keys, `Alt+1…9` by default) and the two edits the app makes to the file as text, one `<folder/>` line added or removed, everything else untouched (tested). A file that cannot be parsed is never edited. |
| `state/` | The app's own state, `y-plore-state.txt` next to the `y-plore.xml` in use (phase 4, D7): `mod.rs` what it holds (the session: windows, their place and tabs, the windows closed in it, the shelf; the previous sessions; the columns of the list hidden), its text format and what a start opens, tested; `history.rs` how many sessions and closed windows are kept and how the menu names them, tested; `recent.rs` the recent folders (for quick jump), tested; `shelf.rs` the shelf's operations (put, take off, move, merge; one list for the process), tested; `store.rs` reading it at start and the thread that writes it (debounced, atomically). New things kept across starts (folder looks) go here. |
| `shell/` | The watcher of a folder and all under it, with the names that changed (`treewatch`, for git); file operations (`fileops`: a copy or a move reports the paths it made through an `IFileOperationProgressSink`, `Made`, which the list selects when they are in the folder shown), clipboard (`clipfiles`), drag and drop (`dragdrop`: `RoutedTarget`, which asks the window what a drop at the pointer does, for the list and the strip; `choose_effect`, the rules, a folder never into itself), folder watcher (`watch`), the shell menu in a helper process (`menuhost`, `shellmenu`), behind our popup menu (`controls::popmenu`); files opened in a helper process too (`openhost`, `y-plore --open`), so that what `ShellExecute` loads does not stay in the explorer. |
| `places/` | What the sidebar lists (phase 4, D2): `mod.rs` the sections (Favourites; This PC: home, Desktop, Documents, Downloads, the drives; WSL; Shelf) made from what `gather` read on a worker, tested (each favourite and each shelf folder is checked to be a folder, with the drives' time limit: `probe`); `drives.rs` the drives, each read on a thread of its own with a time limit (label, file system, free and total space; one that does not answer is greyed). The Shelf section comes last, empty it is not shown. |
| `tree/` | The sidebar's folder tree (phase 4, slice 15, D13; `docs/design/folder-tree.md`): `cache.rs` the folder cache, one per process (slots with their parent and name, no path stored; what each window holds, the sweep, the 256 KB of unused listings, tested); `mod.rs` the tree: a tab's part is `TabTree` (the folders opened by hand, the deepest only, each with its root; a folded folder of the way), on the tab's `Entry`; a window's `Tree` makes its rows of the cache, the current folder and the shown tab's part (`rebuild`, which also returns what to list: an open folder that comes to be shown), `toggle` and `failed` change the tab's part. The folders on the way to the current one are listed too; with `<sidebar tree-reveal="path">` (`tree-network` for a share, a network drive or WSL) one not opened by hand is not read and shows the way and a "… more folders" row (a ghost), as does one that could not be listed. A big folder, more subfolders than `<sidebar tree-max-folders>`, shows only the ones gone into and an "N more folders" row; the listing is `complete::subfolders_limited`, which leaves out the dot folders with `<sidebar tree-dot-folders="hide">`, the default. The sidebar tells the cache what every tab of its window refers to (`keep_tabs`, `tab_slots`). `<session tree="yes">` writes the open folders in the state file. Freshness (design §4): a folder the user opens is listed; one that comes to be shown again (`recheck`: another tab, the window activated) shows from the cache and a worker asks only its last-write time (`complete::probe`, `Ask::Check`, `after_probe`; FAT is listed instead); the list and the go-to box give the cache what they read; F5 lists what the tree shows, then verifies the rest of the cache (`to_verify`), dropping what is gone. No window, no disk, tested. The sidebar paints it and starts the listings. |
| `folders.rs`, `folders/` (library) | `y-plore-folders.xml` (the favourites, the looks, git trust): read, written whole through `update` by Y-Plore and the settings app; `check.rs` whether each folder is still there (*there*, *not found*, *cannot be reached* and why), each root (drive, share, WSL distribution) tried once with a time limit on a thread of its own; tested. |
| `look/` | A folder's own look (phase 4, D11): `mod.rs` the 24 glyphs and 8 colours by name, `Look` (an icon: the folder's, a glyph or a file's, and a tint), `Looks` (the folders that have one, kept in the state file as `look` lines), and the two texts (`icon`, `color`) a look is written and read as, in `y-plore.xml` and in the state file; no window, no disk, tested. |
| `quickjump/` | Quick jump (phase 4, slice 9): `mod.rs` the items (a tab, a favourite, the shelf, a recent folder, a drive, something to bring back), their order and tags, the removal of a folder that is in several sources, the ranking with `y_core::matcher` (a word matches the name or the path), and the `<quick-jump>` settings (`Sources`, `QuickJump`); no window, no disk, tested. The box is the go-to box in a second mode (`ui/navbar`: `open_jump`, `take_choice`, `WM_NAV_JUMP`), its rows are `y_explorer::suggest` rows with a glyph, a tag, a dimmed path and the matched letters; `ui/app/jump.rs` gathers the items (`quick_jump_items`) and acts on the choice (`on_jump_chosen`, `WM_SWITCH_TAB` for a tab of another window). |
| `vcs/` | Git, without any window (see [Git](#git)); and `wsl.rs`, from the spikes (the sidebar lists the distributions from the registry; phase 7 for the rest). |
| `ui/app.rs`, `ui/app/` | Owns the pieces and routes the window's messages; the events of the bar and the list come back to the model here. One `App` per window. `app.rs` holds the struct, navigation, layout, status line, painting and the router; `app/` the rest of `impl App` by feature: `tabs.rs`, `drag.rs` (drops on the list, into a folder row or the folder shown; the strip; the shelf), `list.rs` (the list, file operations, context menu, watcher, filter), `side.rs` (the sidebar and its menus, drive overlay, looks, shelf, favourites), `jump.rs` (quick jump), `second.rs` (dual pane: the second pane on screen, the pair commands, the divider), `pane.rs` (dual pane: `ListPane`, what each list owns, its view, watcher and drop target; `Side`, main or second, and the messages each pane's lister, watcher and drop target post: the second pane's have their own numbers, `WM_LISTED_SECOND` and the like; `WM_NOTIFY`, `WM_CONTEXTMENU` and `WM_LIST_MIDDLE` say the list's window). |
| `ui/toplevel.rs` | The windows of the process: opening one (or one of the last session, where it was), the list of them (the process ends with the last), telling ours apart (the window class). The list is the session: each `App` reports what it holds (`session_changed`, called from `sync_strip`, the end of a listing, a move or resize, `WM_DESTROY`) and the state goes to the writer; it also keeps the closed windows and the previous sessions that `tabmenu.rs` (the chevron's menu) offers, and the **shelf** (one list for the process: `shelve`, `unshelve`, `reorder_shelf`; saved with the session, a previous session's shelf is merged in when it is brought back). |
| `ui/settings_watch.rs` | `y-plore.xml` read again when it changes (phase 4, slice 6): a thread waits on its folder, parses a changed file and posts it to the most recently active window, which hands it to every window (`toplevel::settings_read`, `WM_SETTINGS_APPLY`); what is the process's (the favourites in the sidebar, their keys) is set by `apply_process_wide`. A malformed file changes nothing and is said. |
| `ui/instance.rs` | One process (phase 4, D8): a second start finds a running Y-Plore of the same executable, hands it the folder as `WM_COPYDATA` and exits; where it opens (`<instance open>`, `where_to`, tested). `--stats` and `--config` keep a process of their own. |
| `ui/sidebar/` | The docked pane with two views (Places, Folders: a header with their names), painted on the main window (no child); the Folders view paints `tree/` rows with indentation and an expander, lists folders on a worker (`WM_TREE_LISTED`) and reveals the current folder: `layout.rs` its geometry (width limits, rows, edge, scrolling by rows; tested), `mod.rs` painting, mouse, keyboard, drops (files on an entry, folders on the shelf's zone, a shelf entry dragged to reorder). The places are read once per process and shared by every window (`refresh`, `WM_PLACES`); each window keeps its small state and a back buffer one row high, reused for every row. While it has the keyboard the main window holds the focus. |
| `ui/lookpicker.rs` | The picker of a folder's look (phase 4, slice 8): a popup with a grid of glyphs, a row of colours and a *Default look* button, painted with the GDI painter; each click is applied at once (the owner gets `WM_LOOK_CHOSEN`), Esc/Enter/deactivation closes it. The geometry is pure and tested. The registry of `toplevel.rs` answers `look_for(folder)` (a favourite's look from `y-plore.xml` first), and `WM_LOOKS` tells every window to repaint its tabs and sidebar. |
| `startpage.rs` (library) | The start page's content and layout (phase 4, slice 14, D14): the sidebar's sections and the recent folders as tiles (a drive's space, a favourite's key), laid in rows the page's width, the tile under a point, the arrows' moves, the scroll that shows a tile. No window, tested. The page is the location `model::START` (`start:`), never a path (`model::is_start`). |
| `ui/startpage.rs` | The start page's window: a child in the list's place while the active tab is on `start:` (the app's `show_start` / `hide_start`; the list is hidden, nothing listed, watched or asked of git). Painted one tile's buffer at a time with the sidebar's painter and icons (`sidebar::place_icon`, `sidebar::start_page`); a click or `Enter` posts `WM_START_OPEN` to the app (middle click: a background tab). |
| `ui/drivetip.rs` | The overlay of a hovered drive (phase 4, slice 13, D15): a click-through popup beside the sidebar's row with the name, the file system and kind, a bar of the space used and "120 GB free of 476 GB", shown by a timer after the pointer (or the keyboard mark) rests on a drive; the figures are those the places worker read (`Drive.free`, `.total`, `.fs`), nothing is read on hover. |
| `ui/frame/` | The custom frame: `mod.rs` the strip (tabs, `+`, caption buttons), `WM_NCCALCSIZE`/`WM_NCHITTEST`, system menu; `layout.rs` the pure layout and hit-testing, tested; `carry.rs` a tab dragged out of the strip (the floating copy, the strip under the pointer, `WM_COPYDATA`). |
| `ui/navbar/` | `mod.rs` the bar (buttons, breadcrumb with its middle and right clicks (slice 12; the menu is `crumb_menu` in `ui/app/side.rs`), the go-to box (`y_explorer::pathbox`, shared with y-view: its edit, completion, suggestions and the worker that lists subfolders and checks a path), quick jump as its second mode in the same edit, the filter box at the right: a second edit with its own subclass, `Ctrl+F`); `crumbs.rs` the breadcrumb's layout (tested); `shortcut.rs` the window-wide keys (the keys held; their table is the library's `shortcuts.rs`, which the settings app shares). |
| `ui/statusbar.rs`, `ui/stats.rs` | Our own status bar; `--stats`. The suggestions under the bar (`y_explorer::suggest`), the View popup and button (`y_explorer::viewpop`, the rows in `ui/viewmenu.rs`) and the filter box (`y_explorer::filterbox`) are shared with y-view. |
| `ui/clipmarks.rs` | The files cut or copied, as the clipboard holds them, by path for the whole process (own list plan, N1): read once per change of the clipboard (every window listens, `WM_CLIPBOARDUPDATE`), asked by our list's painter and its screen reader for each row (no allocation), `Esc`'s cancel of a cut. |
| `ui/view.rs`, `ui/view/` | The list of the folder. `view.rs` the listing, sort, filter, selection kept by item, what the app is told; `control.rs` what the view asks of a list and what a list tells it (`ListControl`, `Notice`; one list behind it since the former `ListView` was removed, 2026-12-05); `edgescroll.rs` the scroll while files are held near the top or the bottom (time-based at each `DragOver`, no timer; tested alone); `rows.rs` what the rows show, shared by the view and its list ([own list plan](design/own-list.md)). |
| `ui/ownlist/` | The list of our own, behind `ListControl` (the default since 2026-12-02, the only one since 2026-12-05: the former `ListView` and `--legacy-list` are gone): `mod.rs` the state, scrolling and `ListControl`; `handler.rs` the window procedure; `select.rs`, `geometry.rs`, `input.rs` the selection by entry, the places, the double click and type-ahead (no window, tested); `paint.rs` one row high; `header.rs` the header control (its right click tells `Notice::HeaderMenu`: the menu of columns, `contextmenu::header_items`, handled in `app/list.rs`); `access/` what a screen reader sees (UI Automation providers that name a row by its item, the events, and a test client); `rename.rs` the rename box; `columns.rs` the columns shown, their order and widths (git's after the name; the name first; any but the name hidden by the user, one choice for the process kept in the state file as `hide-column`); `fit.rs` a column fitted to its rows; `tip.rs` the tip over a name; `gesture.rs` what the left button is doing (a press that may be a drag, a rectangle). State per window, behind its procedure; **no borrow of it across a call that sends messages**. |

Code that another app of the suite could use (`controls/dark.rs`,
`controls/paint.rs`, `controls/popmenu.rs`) is noted for `y-core` but stays
here until a second app needs it.

## Dual pane

Spec [`design/dual-pane.md`](design/dual-pane.md), build plan and what each
step made [`design/dual-pane-as-built.md`](design/dual-pane-as-built.md).

- **The model**: a pair is an owner tab's `Entry::second`, `Second::Shown(id)`
  (the partner is in the strip) or `Second::Inside(entry)` (moved in: stored
  inside its owner, so the strip, `Ctrl+Tab` and `Ctrl+1…9` never meet it).
  `split` and `second_off` are the owner's. The state file writes an inside
  partner's block just before its owner's (`inside`), and a shown one by its
  place (`second <n>`); ids are given back on reading (`number_read`,
  `TabSet::restored`).
- **Two `ListPane`s** (`ui/app/pane.rs`), `App::main` and `App::second` (made
  the first time a pair shows). A message a list's lister, watcher or drop
  target posts has a number of its own for the second pane
  (`WM_LISTED_SECOND`, …, `Side::of_*`); a message that names its window
  (`WM_NOTIFY`, `WM_CONTEXTMENU`, `WM_LIST_MIDDLE`) is routed by it
  (`App::side_of_list`).
- **What acts on which pane**: every list event goes through
  `on_event(side, …)`; menus remember the pane they were opened on
  (`menu_side`); `tab_of`/`view_of` give a pane's tab and list. The focus
  pane (`App::focus`, `focus_side`) is what the View button, the filter box,
  `F7`/`F8` and the status bar's bright part follow; navigation stays the
  main pane's. `Tab` is a list key (`Event::OtherPane`), not a window-wide
  shortcut, so the address bar keeps it.
- **On screen** (`ui/app/second.rs`): `show_second` is the one place that puts
  the partner in the second pane, or takes the pane away (no partner, hidden
  by hand, or no room: `narrow_now`, `pane::narrow`). `layout` calls it when
  the room changes what the pane can be; it calls `layout` back, which then
  agrees. What the second list showed is written into the partner before it
  goes (`remember_second_view`).
- **Git** (plan step 5b): one reader per window, a state per repository on
  screen (`vcs::onscreen::OnScreen`, tested). Each pane looks for its own
  folder, one look at a time (`Turns` per pane; `WM_GIT_READING`'s `wParam`
  and `Answered::pane` say which); the panes in one repository share its
  `Seen`, `Pace` and `Watch` (`WM_GIT_CHANGED`'s `wParam` is the repository's
  id), and a repository no pane shows goes with its watcher. `git_sync` gives
  `OnScreen` the panes' folders before rows are given (`git_rows`, both
  lists). `Ctrl+G` and the menus take the focus pane's (`menu_side` for the
  list menu); the panel the main pane's.

## Keys

Plan [`design/keys.md`](design/keys.md) (roadmap slice 17).

- **The table** (`src/shortcuts.rs`): `Shortcut` is every window-wide
  action, `name`/`from_name` its word in `<keys>` (`CancelDrag` has none:
  `Esc` during a drag is not a key one can move). `DEFAULTS` is the one list
  of default keys; `KeyTable::new(&[KeyEntry])` lays `<keys>` over it (an
  entry replaces all of its action's keys and takes a key from another
  action's default; a key two entries give stays with the first, a `Clash`).
  `decide` is a lookup in the table, done per key press without allocating.
- **Reading and writing** (`settings/keys.rs`): key names (`parse_keys`,
  `parse_key_list`, `Keys::label`/`text`), `<keys>` read with its warnings,
  written back by `settings/write.rs` with the comments kept (`Kept::keys`).
  The settings app edits it through `Draft::{key_table, set_action_keys,
  reset_action_keys}`: a key given is taken from any other `<key>`, so the
  file never says a key twice; an action back to its defaults loses its
  `<key>`.
- **In the window**: the table is a `thread_local!` of `ui/navbar/shortcut.rs`
  (the keyboard hook path reads it, never a lock), set by `set_key_table` in
  `apply_process_wide` before the favourites' keys, which are checked against
  it (`favourite_keys`). Menus write their key with `navbar::key_text` /
  `with_key`, so they follow `<keys>`; the window menu is changed in place
  (`ModifyMenuW`).
- **The pair commands** (`ui/app/second.rs`): `pair_shortcut` runs the tab
  menu's command on the tab shown or says why not; `pick_tab_to_pair` opens
  quick jump over the tabs that `can_pair` (`NavBar::open_jump`'s own words),
  `App::pair_picker` remembers which way, and `on_jump_chosen` hands the
  choice to `on_pair_picked` instead of navigating.

## Git

The design and every decision are in
[`design/git.md`](design/git.md) ("Built" says what each slice made
and where it differs). This is the map.

### From a folder to what shows

```text
App::git_look (ui/app/git.rs, UI thread)
  └ worker: session::look
      find_root            the first folder above holding .git
      trust list, choice   untrusted or hidden: stop, nothing is read
      trust::check         analysis::analyse, then the accepted findings
        └ Approved         only trust.rs can make one
      engine               git::read_status, or libgit::read_status
        └ RepoStatus
  └ posted back: Seen ──▶ the list (RowStates), the panel (panel::Model),
                          the status bar, the watcher
```

| Module | What |
| --- | --- |
| `vcs/trust.rs`, `analysis.rs`, `gitconfig.rs`, `index.rs` | Where git may run; our own reading of a repository's configuration and of its index (for the submodules). Runs nothing |
| `vcs/git.rs` | Finding `git.exe`, the status command, ending it with its processes on timeout |
| `vcs/libgit.rs` | The fallback ([feature](#the-libgit2-feature)) |
| `vcs/status.rs` | `RepoStatus`: both sides of each path, folder totals added up once, the order of urgency |
| `vcs/session.rs` | What a window knows (`Seen`), the look a worker makes, `Ctrl+G`'s choices |
| `vcs/ask.rs` | The trust dialog's words, and the settings changes of each answer |
| `vcs/marks.rs`, `badge.rs`, `style.rs` | The states of a folder's rows; shapes and badges as pixels; what `<git>` says they look like |
| `vcs/panel.rs`, `refresh.rs` | The panel's lines; which changes ask for a new read, and how soon |
| `settings/git.rs` | `<git>`, and the edits the app makes to the file |
| `settings/marks.rs` | `<marks>`: how the list marks the files cut or copied (ready-made styles, then the attributes) |
| `ui/app/git.rs` | The wiring: looks, watching, the dialog, the menu, the panel |
| `ui/gitcolumn.rs`, `gitstyle.rs` | A state's picture, the column's cell; the process's style |
| `ui/listimages.rs` | The list's images, and **git's 14 overlays** (an image list has 15: one more kind of badge does not fit) |
| `ui/gitpanel.rs`, `gitdialog.rs` | The panel's window; the task dialog |

### What must stay true

* **No engine runs before trust and analysis allow it.** Both `read_status`
  take an `Approved` and nothing else. Do not add another way in.
* **The analysis is not proved complete.** A new thing that makes git run a
  program or read elsewhere belongs in `analysis.rs`. Before Y-Plore runs any
  other git command, review what blocks (G18, G19), hooks included.
* **Nothing is written into a repository** (`--no-optional-locks`; libgit2 is
  never asked to update the index).
* **A deleted row is not a file.** Anything that acts on files takes its paths
  through `View::path_of_row` (`Listing::disk_row`); `selected_path_texts` is
  for copying text only.
* **The list knows its selection by row.** Whatever moves, adds or removes
  rows goes through `View::keeping_items`, or `Delete` may take other files.
  Only batches added at the end are exempt.
* **The shared rows are never borrowed mutably across a call to the list or to
  Windows** (`ui/view/rows.rs`): many calls send messages, and the list reads
  the rows to answer them. A list reads them with `try_borrow`.
* **Never hand `DrawTextW` an empty text.** An empty `Vec` points nowhere, and
  asking for an ellipsis reads there: it crashed the app. `Gdi::text`, the
  popup menu and the column's words check.

### Testing

* The model, trust, analysis and settings are tested without git or a window.
  Tests that need git run the installed one on small repositories in the
  temporary folder, without the user's configuration; without git they say so
  and pass.
* **A window must be painted in a test to be tested.** `ui/view/tests.rs` and
  `ui/gitpanel.rs` make the real controls in windows never shown, and have
  them paint into a bitmap. A panel that passed every test of what it says
  still crashed the app as it was first painted.
* Those tests run without the app's manifest (older common controls) and
  nobody sees the picture: looks and behaviour still need a person.
* The configuration examples of these documents are parsed by a test
  (`settings/git.rs`): a wrong one fails it.

## Rules this code lives by

* **The UI thread never touches the disk.** Folders are read on worker threads
  that post their results; the check that a typed path is a folder runs on one;
  nothing on the UI thread calls `is_dir`, `metadata` or reads a directory.
  Starting a program (`<open-with launch>`, `direct` or `inside`) is the one
  exception. The configuration
  and the state file are read once in `main`, before any window; the state
  file is written by its own thread.
* **State behind the window procedure**, as in the other apps: a boxed handler
  in `GWLP_USERDATA`. A modal loop inside a handler (a menu, a drag) re-enters
  it. A handler that starts one must do it through `y_core::window::defer`,
  which runs the work after the handler has returned (`window::nesting()` says
  how deep a call is).
* **A newer request cancels an older one** by generation number; results of an
  older generation that are still in the queue are ignored by whoever receives
  them.
* **Messages private to the app** are `WM_APP + n`, all of them in
  `src/msgs.rs` with what their `wParam` and `lParam` carry: a new one takes
  the next free number there (the module that uses it re-exports it). A
  `Box<T>` in `lParam` goes through `y_core::window::post_box` and comes back
  with `take_box`.
* **Memory targets** (under ~10 MB private working set for one window and one
  tab; first rows under 100 ms; a 100 000-entry folder in a few hundred
  milliseconds) are checked with `--stats`, not by eye.

## To do in the cleaning and optimizing phase

* **OLE on the UI thread** (since drag and drop): `OleInitialize` is COM plus
  what drag and drop and the clipboard need; check its cost with `--no-com`
  (which now skips OLE and so the drop target) when the COM review is done.
* **COM on the UI thread.** The app initializes COM (single-threaded apartment)
  at start because opening a file through the shell wants it. Check what that
  costs in memory next to the launch tools `y-pop` already has, and whether
  the call can be made without it or from a helper. Measure with
  `--stats` twice, with and without `--no-com`, and compare "memory at start"
  and after the first listing (opening a file with `--no-com` is untested).
* Dead code that only the spikes used in the library: `browser.rs`, `vcs/gitstatus.rs`, the `ListView` of `controls/list.rs` and `listing::Method::FindFirstFile` went with them (2026-12-05).
