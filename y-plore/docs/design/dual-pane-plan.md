# Dual pane — build plan

Status: **written 2026-12-05, nothing built.** What the dual pane is and every
decision (DP1–DP14) are in [dual-pane.md](dual-pane.md); this plan does not
repeat them. It says **in what steps they get into the app**, each step
building, passing clippy and the tests, and checkable on its own.

The rule from the spec that settles what is not written: **the second pane is
the partner tab, shown in another place; it shows what that tab shows.**

## In short

* **Step A first, on its own:** paste and drop select what arrived (the fix
  the user asked for). It needs no second pane and is useful at once.
* **Then the plumbing, with nothing visible** (step 1): `App` stops holding
  "the" list; it holds panes, of which only the main one exists.
* **Then the model** (step 2): pairs in `TabSet`, unit tested, no window.
* **Then what is seen**, one step each: two panes, the focus pane, what acts on
  which pane, copy/move to the other pane, the status bar, the strip, the
  hidden tab in the lists, the narrow window.
* **Docs last** (step 11), the roadmap updated at each step.

## What the code is today (read 2026-12-05)

| Where | What it means for this plan |
| --- | --- |
| `ui/app.rs`, `struct App` | **One** `view`, `start`, `watcher`/`watched`/`dirty`, `drop_target`, `header_column`. About 70 uses of `self.view` (`app.rs` 28, `app/list.rs` 29, `app/display.rs` 8, others) |
| `App::layout` | Places the sidebar, the git panel, then **one** view (or the start page) in the rest |
| `WM_LISTED` | Every `View`'s `Lister` posts it to the window; `View::on_listed` drops results of an older `generation`. Two views would both receive the other's results |
| `WM_NOTIFY` | Goes to `self.view.on_notify`, which turns it into an `app::list::Event` |
| `model/tabs.rs`, `Entry`, `TabSet` | `Entry { id, tab, memory, tree, pinned }`; `closed: Vec<(Entry, usize)>`; `step`, `activate_number`, `close_others`, `close_right`, `duplicate`, `take`/`adopt`, `encode`/`decode`, `EntryReader` for the session. 1215 lines, well tested |
| `app/list.rs`, `on_file_op` | After a job, reads the folder again and selects what was **created or renamed** (`View::forget_pending` / pending names). Copy and move do not say what arrived |
| `shortcuts.rs` | The shortcut table (`Shortcut`, `decide`). Keys are **not configurable yet**: that is roadmap slice 17 (`<keys>`, a draft). The new actions go into the table, so slice 17 gets them with the rest |
| `ui/statusbar.rs` | One text, one View button |
| `sidebar::layout::width_px` | The sidebar shrinks to its minimum, never hides by itself |
| `ui/ownlist/paint.rs` | Has `selected_away`, the colour of a selection in a list without the focus |
| `ui/startpage.rs` | One start page per window, in the list's place |

## Step A — paste and drop select what arrived

Independent of the rest; can be built and checked first.

1. A copy or move job **says what it made**: the paths in the destination,
   including the names the shell chose on a conflict (*file (2).txt*). To
   read: whether `controls::fileops` already uses an `IFileOperationProgressSink`
   (`PostCopyItem`/`PostMoveItem` give the new item); else add one.
2. `on_file_op`, for a copy or move into the folder shown: those become the
   pending names, selected once the listing has them, as created/renamed
   items are today. The first one gets the keyboard focus and is scrolled to.
3. Applies to paste, drop (on the list's empty part) and, later, copy/move to
   the other pane. A drop **on a folder row** selects nothing (the items are
   not in the list).

Check: paste three files → the three are selected; paste over an existing
name and keep both → the new copy is selected; drop from Explorer → selected.

## Step 1 — panes in `App`, nothing visible

1. A `ListPane` struct (in `ui/app/pane.rs`) gathers what is per list today:
   `view`, `watcher`, `watched`, `dirty`, the drop target. (As built: the
   start page and `header_column` stay on `App` until step 3, where the
   second pane gets its own start page; the place comes with the layout.)
2. `App` holds `main: ListPane` and `second: Option<ListPane>` (made the first
   time a pair is shown, step 3), and a `Side { Main, Second }` enum.
   (`focus: Side` comes with step 4, where it is first read.)
3. Helpers replace `self.view`: `pane(side)`, `pane_mut(side)`,
   `focus_pane()`, and the tab each pane shows (`tab_of(side)`: the shown tab,
   or its partner). Each of today's uses goes to the main pane, or to the focus
   pane where the spec says so; in this step both are the main pane, so
   nothing changes.
4. **`WM_LISTED` routing**: `View::new` takes the message to post;
   `WM_LISTED` for the main pane, a new `WM_LISTED_SECOND` for the second
   (`msgs.rs`). The same for any other message a view or its watcher posts.
5. **`WM_NOTIFY` routing**: by `hwndFrom`, to the pane whose list it is.
6. The watcher timer: one id per pane.

Check: the app behaves exactly as before (the user's usual round: navigate,
tabs, file operations, start page, git, drag and drop). Clippy and tests
clean.

## Step 2 — pairs in the model (`model/tabs.rs`)

No window; everything unit tested.

1. `Entry` gets `second: Option<u64>`, `hidden: bool`, `split: f32` (0.5).
   (As built: `second: Option<Second>`, `Shown(id)` or `Inside(Box<Entry>)`,
   the moved-in partner stored inside its owner, so nothing below has to
   skip hidden tabs; `split: u16` in thousandths, `Entry` being `Eq`.)
2. `TabSet`:
   * `pair(owner, partner, hidden)`: DP1 (a tab already in a pair leaves it;
     an owner cannot become a partner and the reverse);
     `unpair(owner)`; `set_hidden(owner, bool)`; `split_pair(owner)` (both
     plain, the partner right after the owner).
   * `partner_of(index)`, `owner_of(index)`, `shown_entries()` (the strip's:
     hidden ones skipped).
   * `step`, `activate_number`, `close_others`, `close_right`: hidden tabs
     skipped; a moved-in partner goes or stays with its owner (DP4).
   * `close`: DP4. A displayed partner closed ends the pair; the owner closed
     with a moved-in partner removes both as **one closed entry**: `closed`
     becomes `Vec<(Closed entry, usize)>` holding one entry or a pair;
     `reopen` brings the pair back, partner still moved in.
   * `duplicate`: the copy has one pane (DP12). `pin`: a moved-in partner is
     pinned with its owner.
   * `take`/`adopt` and `encode`/`decode` (another window): the owner carries
     its moved-in partner; a displayed partner stays and the pair ends (DP2).
   * `activate` on a hidden partner activates its owner and says so (the
     window then puts the focus on the second pane).
3. Session (`write_entry`, `EntryReader`): `second <id>`, `hidden`, `split`;
   ids rewritten on load; a pair whose partner is missing is dropped quietly;
   `restore="pinned"` as the spec says.

Check: the unit tests; the app unchanged (no menu makes a pair yet).

## Step 3 — two panes on screen

1. **Menus** (DP3): in the tab menu on a tab not shown, *Display as second
   pane* and *Move into second pane*; on the shown tab, *Open second pane
   here*, *Show/Hide second pane's tab*, *Split into two tabs*, *Close second
   pane*; in the list's menu on a folder, *Open in second pane*.
2. **Layout**: when the shown tab has a partner, the list area is cut at
   `split`; a **divider** (a few px, the resize cursor) is dragged, double
   click puts it back in the middle; minimum width per pane. The git panel
   stays at the far right.
3. The second `ListPane` is made the first time; it shows the partner tab
   like the main pane shows its own: its folder, sort, display, filter,
   selection and scroll (from `ViewMemory`), **or the start page** if the
   partner is on `start:` (each pane has its own `start`).
4. Switching tabs saves and restores both panes' memory; a tab without a
   partner hides the second pane (its listing dropped as any tab's).
5. Session: pairs come back.

Check: make a pair each way, switch tabs back and forth, close, split,
reopen; restart and see the pairs again; the start page in either pane.

## Step 4 — the focus pane

1. `focus` changes on a click in a pane (list, header, its status section
   once step 7 exists), on `Tab` in a list (`Shortcut::OtherPane`, the
   keyboard goes too), on `F6` reaching a list (the second pane is a part of
   the `F6` round, after the main one). (As built: `Tab` is a key of the list,
   like `Backspace` or `F5`, not a window-wide shortcut, which would take it
   from the address bar; slice 17 (`<keys>`) is to make the list's keys
   configurable too.) Not on a drop, the filter box, the
   address bar, the sidebar, the git panel, menus.
2. **Border**: 2 px of the accent colour around the focus pane, only with two
   panes; greyed when the window is not active (DP5, tuned live).
3. **The other pane's selection** in `selected_away`, even when the keyboard
   is in the filter box (the focus pane keeps the normal selection colour).
4. The filter box shows and changes the focus pane's tab's filter.
5. A new pair starts on the main pane; reached through a hidden partner, on
   the second.

Check: the look in light, dark and inactive (the user tunes the colours);
`Tab` back and forth; the filter box follows.

## Step 5 — what acts on which pane

The tables of the spec, "What acts on which pane":

1. Selection commands (`Enter` on a file, `Del`, `F2`, `Ctrl+C/X`,
   `Ctrl+Shift+C`, `Ctrl+A`, `Ctrl+Enter`, the context menu), `Ctrl+V` and
   new folder, `F5`, the View button and menu, zoom: the **focus pane**.
2. Navigation (address bar, sidebar, buttons, `Alt+arrows`, go-to box, quick
   jump, favourites, `Ctrl+D`, `Ctrl+G`, the git panel's `Enter`): the **main
   pane**.
3. Inside the second pane: `Enter` / double click on a folder and
   `Backspace` navigate **its own tab**.
4. Headers and sort: the pane clicked.
5. Drop target per pane: a drop on a list's empty part goes to that pane's
   folder.
6. Mouse back/forward buttons: the pane under the pointer (its tab's
   history); elsewhere the main pane.
7. Per pane: the folder watcher, git badges (each pane may be in another
   repository), cut/copy marks.

Check: each line of the spec's tables, once.

## Step 5b — git: one reader per window, a state per repository

Decided with the user 2026-12-05:

- **One git reader per window** (as today), keeping **a state per repository
  on screen** (one or two). Two panes in the same repository share it: one
  read, one watcher, one pace.
- **`Ctrl+G` and the list menu's git entries** (trust, show/hide, untrust,
  the default) act on the **focus pane's** repository. The **git panel**
  stays the main pane's.

Today (`ui/app/git.rs`) a window's `GitPane` holds one `Seen`, one `Turns`,
one `Pace`, one `Watch`, for the main pane's folder; the second pane borrows
its rows when its folder is in the same repository.

1. **The bookkeeping, pure, in the library** (`vcs/onscreen.rs`, tested):
   each pane's folder and the root a look found for it (`None`: not looked
   yet, or no repository); the repositories on screen, each with its `Seen`,
   `Pace` and an id; which repository a pane is in; a repository no pane
   shows any more is dropped; which pane's folder a refresh of a repository
   looks from (the main pane's first); the soonest wait among the paces.
2. **Looks per pane**: a look is for a pane's folder (`Request.folder` as
   today), one at a time per pane (`Turns` per pane). Its answer
   (`WM_GIT_READING`, `WM_GIT_LOOKED`) names the folder; it goes to every
   pane still showing a folder under the root found, and the root's state
   takes what was read. A pane whose folder is under a repository already
   read takes its rows at once, before its own look ends (as the main pane
   keeps its status today while it reads again).
3. **Watch and pace per repository**: a `Watch` per repository on screen;
   `WM_GIT_CHANGED` says which (its id in `wParam`). One `GIT_TIMER`, set for
   the soonest wait; when it fires, each repository whose wait is over is
   read again, from its pane. Activation and minimized windows as today.
4. **Rows and status per pane**: `git_rows` gives each list the rows of its
   own repository (`git_rows_second` goes); each status section says its own
   repository's text (`pane_status`, `git_covers` go).
5. **The focus pane's repository**: `git_menu`, `git_switch`, `git_toggle`
   (`Ctrl+G`, the View menu's switch), the trust question and its answer,
   `git_toggle_default`, `git_untrust` take the focus pane's repository; the
   question remembers which root it is about, as now. The panel
   (`git_panel_show`, `on_git_located`) keeps the main pane's.
6. **Settings changed** (`git_forget`): every repository's state goes, each
   pane looks again.
7. **Docs**: development notes (Git, Dual pane), user manual (git in the
   second pane, `Ctrl+G` on the focus pane), the spec's Git row.

Check: two panes in one repository (one read: `--stats` says one look per
change); two repositories, each with its badges and its status; a change in
either refreshes only it; `Ctrl+G` on an untrusted repository in the second
pane asks about that one; the panel follows the main pane; one pane again:
the other repository's watcher stops.

## Step 6 — copy and move to the other pane

1. `Shortcut::CopyToOther` (`F7`) and `MoveToOther` (`F8`); with one pane
   they do nothing.
2. *Copy to other pane* / *Move to other pane* in the context menu of
   selected items, only with two panes.
3. A `Job::Copy`/`Job::Move` into the other pane's folder; the conflicts
   dialog as usual; the other pane selects what arrived (step A); the focus
   pane does not change.

Check: F7/F8 both ways, with a conflict, across drives.

## Step 7 — the status bar in two sections

1. `StatusBar` holds two texts and a split position; the View button stays at
   the far right and reads the focus pane's display.
2. The other pane's section dimmed; in a narrow section the text gives up the
   selection size, then the git text, then the selection count.
3. Notices and `--stats` in the focus pane's section.

## Step 8 — the strip

1. The owner's title *folderA | folderB*, each half cut with "…", the room
   shared as the spec says; the tooltip with *Main* and *Second* paths.
2. The **two overlapped icons**, the focus pane's in front; a pinned owner a
   little wider.
3. The **pair's colour**: the partner of the shown tab, or the owner of the
   shown partner, tinted with the accent and a bottom line (DP5, tuned live).
4. Hidden partners not drawn (`shown_entries`); dragging in the strip, drop
   positions and `Ctrl+1…9` count only shown tabs.

## Step 9 — the hidden tab in the lists

The list of tabs (`tabmenu.rs`) and quick jump list a hidden partner right
under its owner, indented, with the pair's mark and *in second pane of
folderA*; choosing it shows the owner, focus on the second pane (DP6).

## Step 10 — the narrow window and the navbar button

1. A setting in `y-plore.xml` (proposed: `<list second-pane-narrow="...">`,
   values `sidebar`, `second`, `nothing`, default `sidebar`; the name to
   settle when writing it): what hides first when the window is too narrow
   for both panes at their minimum.
2. A **Second pane** button in the navbar, next to the Sidebar button, shown
   while the tab has a pair: shows and hides the second pane by hand.
   `Shortcut::SecondPane`, no default key.
3. `y-plore-config`: the setting on its screen (with a problem marker if
   wrong), following `docs/design/config-apps.md`.

## Step 11 — docs

User manual (a *Two panes* section), configuration reference (the setting),
development notes (`ListPane`, `Side`, the routing of `WM_LISTED` and
`WM_NOTIFY`), the roadmap, the sample `y-plore.xml`, the spec's status.

## Later (not in this plan)

Swap (maybe; the tabs trade places), one pane above the other, dropping the
second view when unused (DP13), keys in `<keys>` (slice 17, which picks up the
new actions).

## Progress

| Step | State |
| --- | --- |
| A | built 2026-12-05 (`fileops::Made`, `View::select_arrived`), live check pending |
| 1 | built 2026-12-05 (`ui/app/pane.rs`: `ListPane`, `Side`, routing by pane; nothing visible), live check pending |
| 2 | built 2026-12-05 (`model/tabs.rs`: `Second`, pairs, the state file; 12 tests), nothing visible |
| 3 | built 2026-12-05 (`ui/app/second.rs`; menus, layout and divider, the partner in the second pane, its start page, the session), live check pending. Not yet: the second pane's own keys, menu and Enter/Backspace (step 5), the narrow-window rule (step 10) |
| 4 | built 2026-12-05 (`App::focus`, border, `set_emphasis` on the list, clicks by `WM_PARENTNOTIFY`, `Tab` as a list key `Event::OtherPane`, `F6`, the filter box), live check pending |
| 5 | built 2026-12-05 (`on_event(side, …)`, `menu_side`, `tab_of`/`view_of`, `second_moves`; the View button, zoom and sort per pane; mouse back/forward by `pane_under_pointer`; a file job selects in either pane), live check pending. Left over, done by step 5b: git in the second pane's own repository |
| 6 | built 2026-12-05 (`Shortcut::CopyToOther`/`MoveToOther`, `contextmenu::add_other_pane`, `App::send_to_other_pane`; refused with a notice when nothing is selected or both panes show the same folder), live check pending |
| 7 | built 2026-12-05 (`statusbar::{Piece, Section, fit}`, `View::status_parts`, `App::pane_status`; one section with one pane too, so a narrow window gives up the same pieces), live check pending |
| 8 | built 2026-12-05 (`TabLabel::{second, second_front, paired}`, `frame::pair_title`, `Layout::with_pins(.., pins: &[bool], ..)` with `PIN_WIDE`, `sync_strip_labels`; item 4 holds by the model: a moved-in partner is not among the entries), live check pending; colours, icon offset (4 px) and the back icon at 60 % to tune live |
| 9 | built 2026-12-05 (`ListMenu::seconds`, `Picked::Second`, `tabmenu::second_text`, `quickjump::Target::SecondPane`, `toplevel::other_hidden_seconds`, `WM_SWITCH_TAB` lParam 1 = the second pane, `App::show_tab_pane`). The tab list is a plain Win32 menu: the pair's mark is the character ⧉, not the two icons; in quick jump the note is part of the name |
| 10 | built 2026-12-05. Decided with the user: the hand toggle is **per pair** (`Entry::second_off`, `second-off` in the state file); the setting is **`<second-pane narrow="sidebar\|second\|nothing">`**; what hides for lack of room **comes back by itself** (the sidebar's `squeezed`, never its `shown`). `pane::narrow`, `App::{narrow_now, second_wanted, toggle_second}`, navbar `Hit::SecondPane` (glyph U+E8A1), `Shortcut::SecondPane` with no key; y-plore-config: *Two panes* on the File list screen, problems mapped there. `Ctrl+B` on a squeezed sidebar says there is no room. Live check pending |
| 5b | built 2026-12-05 (decisions: one reader per window, a state per repository; `Ctrl+G` on the focus pane). `vcs/onscreen.rs` (`OnScreen`, `Repo`, `PaneGit`; 10 tests), `session::holds`; `ui/app/git.rs`: `GitPane::screen`, `git_look(hwnd, side)`, `git_sync`, `git_rows` for both lists, `Watch` per repository, `WM_GIT_CHANGED` with the repository's id, one `GIT_TIMER` for the soonest wait; `git_menu`/`git_toggle`/`git_switch`/`git_toggle_default`/`git_untrust` take a side. `git_rows_second` and `git_covers` gone. The second pane's own change on disk looks again when its repository is not watched. Live check pending |
| 11 | built 2026-12-05: user manual *Two panes*, configuration reference `<second-pane>`, development notes *Dual pane*, roadmap, sample `y-plore.xml`, README, the spec's status |
