# A list of our own in y-plore — plan

Status: **all steps built; ours is y-plore's list** (step 9, 2026-12-02). The
gate was passed on the user's word after daily use ("the feeling is good",
memory nearly identical); the checklist's lines not run stay to do as live
checks. Today's list and `--legacy-list` were **removed on 2026-12-05** (the
user: "we can drop `--legacy-list`"). The drop onto a folder row is
built (2026-12-02, roadmap, phase 5), its check pending. N1 (the mark on files
cut or copied) and N1b (its settings) built 2026-12-02, N2 (the header's menu)
too, their checks pending.

## In short

The spikes S18, S19 and S20 were experiments. None of their lists is in the
app. This plan says how to get **one list of our own into y-plore** in steps
that can each be tried.

* **First goal: y-plore looks and works as it does today, with our list
  underneath.** Compact details only.
* The new displays (normal spacing, content, grid, list, grouping) come
  **after**, each with its own detailed plan. This one only outlines them.
* **Today's list stays the default** until ours passes every check (step 8).
  Until then ours is asked for with a switch.
* If ours cannot pass, nothing is lost: today's list is still there, and the
  choice of one list (V26) is made again.

## Where we start from

| Spike | What it showed | What it did **not** show |
| --- | --- | --- |
| **S18** | A list of our own can give the wanted views, with grouping; look and feel approved | Memory in the app; screen readers; most file actions |
| **S19** | A lighter list of our own, compact details, is within 0.01 MB of today's in a folder of 244 and 0.1 MB at 100 000 | The missing features; the other views |
| **S20** | That list can give screen readers what today's gives; Narrator the same; at most 0.19 MB more | Everything selected at 100 000; groups; a list whose rows change |

**S19's list is the base for this plan**, S18 the source for later displays.
Neither is copied as it is: both allow **one list per process**, while y-plore
has several windows, and both read a listing that **never changes**.

## Rules for the whole plan

1. **Never act on another file than the one shown as selected.** This is the
   worst failure a file list can have: `Delete` would take other files.
2. **Memory** (agreed bar): at most **1 MB** above today's list in an ordinary
   folder; 100 000 entries judged apart. Compact details keeps: shared small
   pictures, a painting buffer **one row high**, one bit per item for the
   selection.
3. **Screen readers work from step 2 on**, and every later step keeps them
   working.
4. **A deleted (git) row is never acted on**: paths still come from
   `View::path_of_row`.
5. The app's present rules hold: the UI thread never touches the disk; a modal
   loop starts through `window::defer`; no empty text to `DrawTextW`.
6. **Each step leaves the app usable** with today's list, tests and clippy
   clean. You check it, and you commit.

## How it fits in the code

Read in the code: only `ui/view.rs` and `ui/filecache.rs` talk to the list
view for the app's file list. The rest of the app asks `View` by its own
methods, and gets back its `Event`s. So **the new list goes behind `View`**,
and most of the app does not change. Drag and drop, the context menu and the
focus only need the list's window handle.

| Part | Where (proposed) |
| --- | --- |
| What `View` asks of a list, and what a list tells it | `ui/view/control.rs` |
| Today's list behind it | `ui/view/native.rs`, over `controls/list.rs` |
| Ours: window and state | `ui/ownlist/mod.rs` |
| Ours: rows and columns' places, selection (no window, unit tested) | `ui/ownlist/geometry.rs`, `select.rs` |
| Ours: painting, header, mouse and keys, rename box | `paint.rs`, `header.rs`, `input.rs`, `rename.rs` |
| Ours: screen readers | `ui/ownlist/access/` |

Two points of design:

* **Each list window has its own state**, behind its window procedure. No
  state for the whole process. A call to Windows that sends messages is never
  made while that state is borrowed (S19's rule).
* **Ours copies nothing of the listing.** It asks `View` for what it paints:
  how many rows, and for a row its texts, picture, badge and colour. How it
  asks is settled in step 0, and must work when Windows or a screen reader
  calls in **while the app is already busy** (a menu or a drag is open).

## What our list has to match

Today's list does part of this itself, so it is **not in our code** to read.
Those lines are marked *control*: before building each, we look at what
today's does and write it down.

| Today | Who does it | Step |
| --- | --- | --- |
| Rows as a folder is read, 100 000 entries, scrolling | control, `View` | 1 |
| Name, Modified, Size; type icons | `View` | 1 |
| Selection: click, `Ctrl`, `Shift`, `Ctrl+A`; arrows, page, `Home`, `End`, `Ctrl+Space` | control | 1 |
| Type-ahead | control, `View` | 1 |
| `Enter`, double-click, `Backspace`, `F5`, `F9`, `Ctrl+H`, `Esc` | control, `View` | 1 |
| Sort by a header click, with its arrow | control, `View` | 1 |
| Selection, focus and place kept through sort, filter, hidden files, refresh; per tab and in the session | `View` (`keeping_items`, `ViewMemory`) | 1 |
| Status line: count and size of the selection | `View` | 1 |
| Screen readers | control | 2 |
| Copy, cut, paste, copy path, delete, `Ctrl+Enter` in tabs | `View`, app | 3 |
| Right click and menu key: what gets selected, where the menu opens | control, app | 4 |
| Middle click on a folder | our subclass | 4 |
| Selection by dragging a rectangle, scrolling at the edges | control | 4 |
| Drag out; drop in | control starts the drag; app | 4 |
| Rename in place with the error tip; new folder; a second click on a name (*control*, to check) | control, `View`, `ui/rename.rs` | 5 |
| Files' own icons, read for the rows on screen only | `ui/filecache.rs` | 6 |
| Folder looks, glyph style, catalog icons | `ui/listimages.rs` | 6 |
| Git: column (symbols or words), badges, name colour, deleted rows struck through and faded | `View` | 6 |
| Columns: resize, reorder, fit by a double-click on a divider (*control*), sideways scroll | control | 7 |
| Tips: long names (*control*), "Renamed from" | control, `View` | 7 |
| Light and dark, header and scroll bar included; another scaling; high contrast (*control*) | control, `View` | 7 |
| Wheel and touchpad, also sideways (*control*) | control | 7 |

## The steps

### Step 0 — make room for a second list

**Nothing changes for you.**

* Put between `View` and the list view a small interface: what `View` asks
  (selected rows, focus, scroll to a row, row under a point, start a rename,
  and so on) and what a list reports.
* Move today's list behind it.
* Rewrite the helpers of `ui/view/tests.rs` to use it. These tests check that
  the selection **stays on the same files** when rows move. They will run on
  **both** lists.
* `ui/filecache.rs` asks "is this row on screen?" through it too.

**You check:** a short run of everyday use: nothing differs.
**Done when:** all tests pass; no list view message is left outside today's
list's own files.

**Built.**

* `ui/view/control.rs`: the interface, `ListControl` (what is asked) and
  `Notice` (what is told). `ui/view/native.rs`: today's list behind it.
* **How a list asks for what it paints** (settled): `ui/view/rows.rs`, `Rows`,
  holds the listing and what decides pictures, badges, colours and tips. The
  view and its list share it (`Rc<RefCell<Rows>>`). A list reads it itself,
  never through the app's window procedure, so it works while the app is
  busy. The view borrows it mutably only around plain changes of data, never
  across a call to Windows; a list uses `try_borrow`. Today's list is fed from
  it too, so both lists will show the same.
* `ui/filecache.rs` asks with two messages every list answers
  (`WM_LIST_ROW_SHOWN`, `WM_LIST_ROW_REDRAW`): it needs only the window.
* The selection tests use only the interface (the painting test is of whatever
  answers `WM_NOTIFY`). Running them on both lists comes with ours, in step 1.
* Left for step 1: the texts of the Modified and Size columns are still made
  by `controls/list.rs` as it answers the control; ours needs them from
  `Rows`.

### Step 1 — browse with our list

**You see:** with the switch (P1), y-plore shows our list: you can move
around, select, open folders and files, sort and filter. Icons are the types'
icons. **Actions that change files do nothing yet**, and say so.

* The window, painting with the row buffer, header, vertical scroll.
* Mouse and keyboard selection, type-ahead, the keys listed above.
* The selection kept through every change of the rows.
* Dark and light in their basic form, so the app is not unpleasant to try.

**You check:** moving and selecting feel as today's; sort, filter and
`Ctrl+H` with files selected keep the same ones; tabs and a restart bring back
the place; two windows with different folders.
**Done when:** the selection tests pass on both lists; you accept the feel.

**Built.** Run with `y-plore --own-list` (a process of its own, like
`--config`).

* `ui/ownlist/`: `mod.rs` (state, `ListControl`, scrolling), `handler.rs` (the
  window procedure), `select.rs`, `geometry.rs`, `input.rs` (pure, unit
  tested), `paint.rs` (one row high), `header.rs`.
* Each window has its own state, behind its window procedure; no borrow of it is
  held across a call that sends messages.
* The notices reach the app as a `WM_NOTIFY` sent from the user's own input
  only, so the app handles them as it does today's list's. A call of the view
  never sends one.
* The selection tests run on **both** lists (`Kind`). Two more tests make our
  window paint off screen (selection, git badges, deleted rows both ways, name
  colours, scrolled past the rows, no rows) and send it real clicks, keys and
  letters, checking what the app is told.
* **Held back, as planned:** what changes files (copy, cut, paste, copy path,
  delete, rename, new folder, `Ctrl+Enter` in tabs, drag out) says *Not in the
  new list yet* and does nothing, from the keys and from the context menu
  alike (`App::refused_as_not_yet`, one place, until step 3).
* **More than the plan asked, because the shared rows already gave it:** files'
  own icons, folder looks and the glyph style (`Rows::image`), git's badges,
  deleted rows' look and name colours, the middle click on a folder.
* **Not there, and left to their steps:** the git column (step 6), the right
  click's selection (step 4; the menu opens and acts on the selection as it
  was), drag and rectangle selection (4), rename (5), column reorder, fit by
  double click and sideways scroll (7), tips (7), a screen reader's provider
  (2), the wheel's touchpad and sideways forms (7).
* **Looks:** today's, copied (P2). The first version had colours of mine
  (copied from S18's) and the user saw the selection differ (2026-12-01). The
  selection, the pointer's row and a selection while the window is not
  active are now **drawn with the list view's own visual style**
  (`Explorer::ListView`, part `LVP_LISTITEM`, as the control does), so they
  follow the system's colours, shape, dark mode and high contrast; our colours
  stay only as a fallback if the style cannot be opened. The keyboard's focus
  on a row not selected is `DrawFocusRect`. **To check again by the user**,
  light and dark.
* Dates and sizes are in the text colour, as today's list has them (the spike
  dimmed them).

### Step 2 — screen readers

**You see:** nothing, unless Narrator is on.

S20's provider, with what the app adds:

* A row is named by **its item**, not its row number, so a screen reader still
  has the right file after a sort or a filter.
* The list **says when it changes**: sorted, filtered, folder changed,
  refreshed.
* Several windows, and a window closed while a screen reader still holds
  something of its list.
* An automatic test, from S20: in windows never shown, a client gets the same
  from both lists, also **after** rows move.
* **Early test, selecting all of 100 000 rows** and asking for the selection,
  on both lists. Ours makes an object per selected row: if it costs much more
  memory or time than today's, we decide what to do **before** going on.

**You check:** Narrator on both: moving, sorting, filtering, changing folder;
and that a quiet refresh (a file changing in the folder) is not noisier than
today's. You run the memory measure.
**Done when:** Narrator is as good as with today's; memory within the bar.

**Built.** `ui/ownlist/access/` (`mod.rs` the providers and the events,
`client.rs` and `tests.rs` for the tests).

* S20's providers, as it measured them (list: Selection, Grid, Table, and
  Scroll **only when there is something to scroll**, as today's; row:
  SelectionItem, ScrollItem; cell: GridItem, TableItem; a column's heading).
* **A row is named by its item.** A provider says the *entry* of the listing,
  the row it was made at (a hint, tried first, which keeps a walk of 100 000
  rows linear) and the *generation* of the listing. After a sort the same file
  has its new row; filtered out, or of a folder shown before, it is *not
  available* (`UIA_E_ELEMENTNOTAVAILABLE`), never another file. A row's runtime
  id is the generation and the entry.
* **The list says when it changes:** the focus and the selection
  (`announce`, as S20), and **structure** (`rows_changed`): *children
  invalidated* when a folder is shown or read again, *children reordered* when
  the rows moved (sort, filter, hidden files). Only if a client listens. Rows
  added while a folder is read say nothing (to be seen at the check: does a
  reader need it?).
* **Several windows, a window closed:** a provider holds its own window's state;
  the state is emptied when the window is destroyed (and the provider cut off
  with `UiaDisconnectProvider`, not S20's *all* providers), so what a client
  holds answers *not available*.
* **Tests:** the providers called directly (items through a sort and a filter,
  another folder, two windows, a closed window, all of 100 000 selected and a
  walk through them); and **a real UI Automation client reading both lists**:
  the same list, rows, grid, cell, column headers and selection as listed,
  sorted the other way and filtered, with and without enough rows to scroll
  (said and passed if the machine has no UI Automation).
* **The early measure is a test to run by hand** (it makes 100 000 rows twice):
  `cargo test -p y-plore --release --bin y-plore everything_selected -- --ignored`
  writes, to `y-plore-everything-selected.txt` in `%TEMP%` (the test program has
  no console, so nothing shows in the terminal), for each list, how many were selected, how long the client was told,
  and the private working set before and after (the client's own thread is in
  it: compare the two lists, not the figures to S20's). Memory bar: today +
  1 MB; if ours is much dearer or slower, we decide before step 3.
* **The early measure, run by the user (2026-12-01), release build, all of
  100 000 selected, a client asking for the selection:**

  | | told in | private working set |
  | --- | --- | --- |
  | Today's | 12.74 s | 15.61 → 21.04 MB (+5.4) |
  | Ours | 1.00 s | 18.93 → 31.82 MB (+12.9) |

  Ours is 12 times faster and takes about **7.5 MB more** for the call (it makes
  an object for each of the 100 000 selected rows, as the plan foresaw). It is
  taken during the call, in the worst case (everything selected, a reader
  asking); the steady memory is not in this figure, and the bar of rule 2 judges
  100 000 entries apart.

  **Decision (user, 2026-12-01): a big selection is not sent whole** ("nobody
  will wait for the reader to say 100 000 names"). `ISelectionProvider2` says
  the first, the last and the current selected item and the item count, and
  `GetSelection` gives at most 2 000 items (`MOST_SELECTED`). Tested directly.
  The measure above no longer applies to ours (it is capped now); the memory
  of an ordinary folder is the real bar, at step 8 with `--stats`. Left to
  see by hand: whether Narrator uses the newer interface.

  **Memory of an ordinary folder, `--stats`, release build (user, 2026-12-01):
  private WS 5.1 MB with today's list, 5.2 MB with ours (+0.1 MB); WS 31 MB.**
  Within the bar of rule 2 (+1 MB). Which folder and which moment the figures
  are of was not written down; step 8 repeats it at each moment, and with
  100 000 entries.
* **Not done:** the git states in words (step 6), a rename box for screen
  readers (step 5), `ItemContainer`/`VirtualizedItem` (today's list has
  neither), groups.

### Step 3 — act on files

**You see:** copy, cut, paste, copy path, delete and open in tabs work.

* Connect these events, once the tests for each show that the paths given are
  those of the rows shown selected, also with a filter, hidden files and
  deleted rows.

**You check, in a folder of copies made for it:** each action, with one and
several items, after a sort and with a filter; delete while files change in
the folder.
**Done when:** no case acts on another file.

**Built.**

* Copy, cut, paste, copy path, delete and `Ctrl+Enter` / `Ctrl+Shift+Enter` in
  tabs work in ours, from the keys and from the context menu. They needed no
  code of the list: every one takes its paths from the view
  (`selected_paths`, `selected_folders`, `path_of_row`), as with today's. What
  changed is the hold-back, which is now only for the **names** (`F2`,
  `Ctrl+Shift+N`: step 5): `Event::edits_names`, `ListControl::edits_names`,
  *Renaming is not in the new list yet*.
* **The safety tests run on both lists** (`the_paths_given_to_the_actions_are_
  those_of_the_rows_shown_selected`): picked with a folder among them; sorted the
  other way; a filter (the selection goes, and nothing else is given; what is
  picked then is); hidden files shown, picked, hidden again. With the earlier
  ones (a sort, hidden files, deleted rows, deleted rows alone) every case of the
  plan's list is covered. Our window's own test also checks the paths after real
  clicks and a key.
* **A right click is about the row under it** (it was held to step 4): if the
  row is not selected it becomes the selection, alone, as in Explorer; on a
  selected row the selection stays; on the empty part the app clears it (as
  before). Done now because a menu that offers *Delete* must not act on other
  files than the one clicked. **Step 4 still has to compare with today's.**
* **Found by the user at the check (2026-12-01): with a menu open, a right click
  elsewhere did not change the selection.** The menu (`shell/popmenu.rs`, used
  by today's list too) captures the mouse, so a click outside closed it and was
  lost. Now a right click outside closes it **and is done again** on the window
  under it (the press and the release, so that window makes its own menu), as
  Explorer's menus do; a left click outside still only closes it. All the app's
  menus have this. Not tested by a test (it needs a window on the screen): by
  hand, on both lists.
* Not tried by a test, and not possible without touching files: the actions
  themselves (the app's file thread); delete while files change in the folder
  is for the user's check.

### Step 4 — mouse and drag

**You see:** right click, middle click, selection by rectangle, drag and drop.

* The right click's selection rules, as observed on today's; the menu's place
  from the keyboard.
* The rectangle, with scrolling past an edge.
* Drag out: our list must notice a drag starting, and pressing on a selected
  item must **not** drop the other ones before the button is released.
* Drop in: the same target as today, registered on our window.

**You check:** drags to and from Explorer and between two windows; menus;
rectangle selection with `Ctrl`.
**Done when:** as today's in these. (Dropping **onto a folder row** is not
built today; it stays a later item.)

**Built.** `ownlist/gesture.rs` (pure: what the left button is doing, the drag
distance, the rectangle, the scroll step; tested), and in `handler.rs` the press,
the release, the move and a timer.

* **A press on a selected row keeps the others until the button is up**
  (`Gesture::Press { deferred }`): up without a drag, it was a click on that row
  alone; with Ctrl or Shift it acts at once, as before. The pointer is captured
  (`SetCapture`), so a drag is followed outside the window.
* **Drag out:** a press that goes beyond the system's drag distance sends
  `Notice::DragStarted`, which the view turns into `Event::Drag` as today's
  does: the app starts the drag (`dragdrop::drag_out`) after the handler has
  returned, with `selected_paths()`, so **the files dragged are the ones shown
  selected**. A press on a row that is not selected selects it, and drags it.
* **Drop in:** needed no code: the app registers its drop target on the
  list's window handle, ours as much as today's. *Dropping onto a folder row is
  still not built* (as the plan said).
* **Rectangle selection:** a press on nothing (under the rows, or right of the
  columns) starts it; Ctrl keeps what was selected (`Picker::rubber`). It
  selects the rows it touches; it is painted over each row's bitmap (a
  translucent fill and a frame in the system's highlight colour), so it does
  not flicker. Past the top or the bottom a 50 ms timer scrolls, faster the
  further out (`scroll_step`), and the rectangle goes on to where the pointer is.
  Something taking the mouse (a menu, another window: `WM_CAPTURECHANGED`,
  `WM_CANCELMODE`) ends it and keeps what it selected.
* **Right click:** done in step 3 (the row under it, if not selected, becomes the
  selection; on a selected row it stays), and a right click with a menu open
  now acts where it was (`popmenu.rs`). The menu from the keyboard opens under the
  focused row (`name_rect`), as before.
* **Tests** (real mouse messages sent to our window, never shown): a press on a
  selected row and its release; a small and a far move (the drag, once, with
  both files, and nothing dropped); a press on an unselected row then a drag; a
  rectangle (grows, shrinks, to the top past the first row, with and without
  Ctrl, right of the columns touching nothing); the rectangle painted; the
  mouse taken. The scroll at the edge (the timer) is **not** tested by a test:
  by hand.
* **To compare with today's by the user** (the plan said *as observed on
  today's*): the right click's rules; where a rectangle starts (today's list
  starts one on empty space, on a row's right of the name too?); the look of
  the rectangle (ours is the system's highlight colour at about a quarter);
  whether a press on a selected row followed by a very small move behaves the
  same.

### Step 5 — rename and new folder

**You see:** `F2` and `Ctrl+Shift+N` work.

* S18's approved box placement, with the app's name checks and error tip.
* A row that moves while its name is edited **ends the edit without
  renaming**.
* The rename box works with a screen reader.

**You check:** each refused name; a file changing in the folder while you
type; Narrator.
**Done when:** as today's.

**Built.** `ownlist/rename.rs`.

* **A single-line box, not S18's multiline one.** S18's box was multiline because
  only that kind lets the text's place be set; but the error tip the app shows
  when a name is refused (*Can't use that name*, `EM_SHOWBALLOONTIP`) works only
  on a single-line edit control. So the box is single-line, with no margins,
  and **placed by measuring**: after it is made, the control says where its
  first letter is (`EM_POSFROMCHAR`) and the box is moved so that letter lands on
  the name's first letter, at the name's height. It is as wide as what is typed,
  at most to the end of the name's column (the plan's *as S18 approved* is kept
  for the compact details; the grid's wrapped names are for that layout).
* **The app's name checks and the tip are the same code as today's**: the view
  puts `ui/rename.rs`'s subclass on the box (`Rename` and `New folder` ask it
  through `WM_RENAME_KEY`); our own subclass is behind it. Enter ends the box
  with the name typed, Esc without, **and so does a click elsewhere (focus
  lost), as Explorer's and today's do**. What is typed is then the view's to
  check (new, valid, different): it asks the app to rename, or does nothing.
* **A row that moves ends the edit without renaming** (the view's
  `keeping_items`, which also takes the box away), and so do another folder
  (`View::show`, `set_count`) and the item no longer being there. The box
  follows its **item**, not a row number, when the rows scroll; if the row goes
  out of sight the box is taken away (it would be where the name is not), and
  the view asks the window, not a flag (`is_editing`), so the app is not kept
  waiting.
* `ListControl::edit_name` gives the box back (ours) or tells by a notice
  (today's, from inside the call): ours never notifies from inside a call of the
  view. The gate of step 1 is gone (`Event::edits_names` and the rest): every
  action works in both lists now.
* **A second click on a selected name renames it** (Explorer's, listed *to check*
  in the table): the only selected row, with the focus, pressed on its name,
  released without a drag, and no other click in the time of a double click
  (a timer): the view is told it is `F2`. A click elsewhere on the row, or a
  double click, does not.
* **Dark:** `WM_CTLCOLOREDIT` gives the box a dark background and light text.
* **Tests** (real messages, our window never shown): the first letter on the
  name's (within a pixel) and the box on the row; the name without its extension
  selected; the box grows as it is typed in and stays in the column; Enter renames
  (the app is asked); Esc, the same name, a name taken (in any case), an empty
  name and blanks rename nothing; losing the keyboard is Enter; a sort that moves
  the row ends the edit, one that does not leaves it; another folder and a row
  scrolled out of sight take the box away; a new folder is named as soon as it
  is listed; the second click and its timer.
* **Not testable without a window on the screen, left to the user:** the tip's look
  and place (*Can't use that name*) on a refused name; the box under the dark
  theme; **Narrator with the box** (the box is a standard edit control, which
  Narrator reads when it has the keyboard; our list's own tree does not list it
  as a child, which is to be seen).

### Step 6 — pictures and git

**You see:** files' own icons, folder looks, the glyph style, and git's
column, badges, colours and deleted rows.

* Reuse `ui/listimages.rs`, `ui/gitcolumn.rs` and `ui/filecache.rs`. Badges
  stay the image list's overlays at first.
* Files' own icons are asked only for rows on screen.
* Screen readers get the git column's states **in words**.

**You check:** a folder with programs and shortcuts, a repository, each git
display setting. You run the memory measure.
**Done when:** as today's; memory within the bar.

**Built.** What was left of the step was the git column; the rest was already in
ours, because the painter asks the shared rows ([`Rows`]) for it, as today's list
does.

* **Already there (since step 1):** files' own icons, **asked only for the rows
  painted** (`Rows::image` is called by the painter for each row it draws, so a
  row off screen asks for nothing), folder looks and the glyph style, git's
  badges as the image list's overlays, the name's colour, deleted rows struck
  through and faded (both ways), `Renamed from` is the tip, which comes in step 7.
* **The git column** (`columns.rs`, `header.rs`, `paint.rs`): `Columns` says
  which columns there are (Name, **Git after it when the repository shows git**,
  Modified, Size), in what order and how wide; 52 px (150 in words) at 100 %, as
  today's, scaled by the DPI. The header's items are those columns: the git item
  comes and goes with the column (`header::rebuild`, which also puts the sort
  arrow back), a click on it asks for a sort by git, and a width dragged moves
  what is after it. The cell is drawn by `Rows::draw_git`, the same code as
  today's (symbols or words, as `<git>` says), in the row's bitmap.
* **Screen readers get the git states in words** (`Rows::git_text`): the grid
  has a column more, the heading is named *Git*, and a cell says "Modified" and
  the like, nothing for a clean file. The grid and the table follow the columns
  shown (a column is known by its kind, not by a number).
* **Tests:** `Columns` (the order, the widths in words and at another DPI, a width
  dragged); the header's items before and after git, a click on its title
  (`Event::Sort(Git)`) and the sort by it, in words, and back with no git; the cell
  painted in symbols and in words, against no column; the screen reader's heading
  and cells in words, and three columns again without git. The selection test
  of the column runs on both lists.
* **Left to the user, at the check:** a folder with programs and shortcuts (their
  own icons arrive as one scrolls), a repository with each display setting of
  `<git>` (symbols, words, no column, badges, name colours, deleted rows both
  ways), and **the memory measure** (`--stats`, the same folder, both lists, and
  one with 100 000 entries). The plan asks it here.

### Step 7 — columns and finish

**You see:** the remaining details.

* Column resize, reorder, fit to content, sideways scroll; the git column
  stays after the name.
* Tips for cut-off names, and "Renamed from".
* Dark and light in full, high contrast, 100 / 150 / 200 %, a window moved
  between screens, wheel and touchpad.

**You check:** side by side with today's.
**Done when:** you see no difference that matters, or it is written down and
accepted.

**Built.** `ownlist/columns.rs` (more), `fit.rs`, `tip.rs`, and the scroll code of
`mod.rs` and `handler.rs`.

* **Sideways scroll:** a bar under the rows (there only when the columns do not
  fit), `WM_HSCROLL`, and the sideways wheel / touchpad (`WM_MOUSEHWHEEL`, as
  many characters a notch as the system says). The header goes with the columns
  (it is as wide as they are). A row is painted among the columns with the origin
  of its bitmap moved by what is scrolled, so the painter works in the columns'
  own coordinates; hit tests, the rectangle, the rename box and a screen reader's
  rectangles all count the scroll. Tested: names and header move together, a
  click lands on the same row, the wheel stops at the end of the columns, and
  nothing scrolls when they fit.
* **Resize:** the header's own dividers (`HDS_FULLDRAG`); what the user sets stays
  when git comes or goes and when the DPI changes (`Columns::set_git`, `rescale`:
  the widths follow the DPI, they are not reset as the first version did).
* **Reorder:** the header's drag and drop (`HDS_DRAGDROP`). **The name does not
  move and nothing goes before it** (refused in `HDN_BEGINDRAG` and
  `HDN_ENDDRAG`); git comes **after the name** whenever it appears. The order is
  `Columns`'; the painter, the header, the grid of a screen reader all follow it.
  The header's items are known by their column's kind (`State::items`), not by
  their place. Tested through the header's own notifications.
* **Fit to content:** a double click on a divider sizes that column to the rows **in
  view** and its title (`fit.rs`); a symbol column of git keeps its width. *A
  simplification:* measuring all of a big folder would be a pause of its own;
  to compare with today's.
* **Tips** (`tip.rs`): one tooltip, its place the hovered row's name cell, its
  text made when it is about to show: **the whole name if the column cuts it off**,
  and git's *Renamed from …*; no text, no tip. Dark and light. Tested: the text in
  each case, and the tip's own request.
* **Light and dark:** the header, its text, the scroll bars (the window's theme),
  the rename box, the tip and the selection (the visual style) all follow
  (steps 1, 5 and here). **High contrast:** when the list view's visual style
  cannot be had, the rows use **the system's own colours** (`system_palette`):
  its selection colour, its text on it, its window and button colours. *Not
  tested by a test:* it needs a high contrast theme.
* **Other scalings:** `set_dpi` rebuilds the header, scales the widths and the
  rows. Tested at 150 and 200 % and back: a row grows, the name column is about
  twice as wide at 200 %, a click still finds its row, it paints.
* **Wheel and touchpad:** the vertical wheel scrolls by pixels (so a touchpad's
  small steps are smooth), the sideways one as above.
* **To check by the user, side by side with today's:** the sideways bar and wheel;
  dragging a column (also onto the git column, and the name); a double click on
  each divider (how today's measures); the tips, on a long name and a renamed file;
  light, dark and **high contrast**; another scaling and a window moved between
  two screens of different scaling; a touchpad.

### Step 8 — the gate

No new features. We decide whether ours can take over.

* **One checklist** made from the table above, plus the list's lines in the
  pending live checks of phase 3, phase 4 and git. Several of those were never
  run, so a fault may turn out to be today's too: it is noted as such.
  **Written 2026-12-02: [own-list-checklist.md](own-list-checklist.md)** (the
  tables to fill in, the folders to use, the memory and speed figures, the
  decision), with `scripts\y-plore-gate\make-big-folder.ps1` for the 100 000
  entries.
* **Memory with the app's `--stats`**, both lists: at start, after listing,
  after scrolling, after `F9`; your ordinary folder and 100 000 entries; also
  with several windows.
* **Narrator**, the whole list of S20.
* Time to the first rows and to show everything, against the app's targets.
* You use ours **every day for a while** (as long as you want).

**Done when:** you say so. If not, the list of what failed, and either fixes
or a new decision on V26.

**Passed (user, 2026-12-02):** ours used daily, the feeling is good, memory nearly
identical (hard to compare exactly, it depends on how one navigates). The lines of
the checklist not run are not a condition any more: they stay as live checks.

### Step 9 — take over

* Ours becomes the default. `--own-list` goes, and today's stays reachable by
  `--legacy-list` for as long as you want (P1, P4).
* Later, remove today's from the app. `controls/list.rs` also serves older
  spikes, so what they need goes when they go (cleanup, slice 19).
* Update the development notes, user manual and roadmap.

**Built (2026-12-02).** `view::own_list` is true unless `--legacy-list` is given;
`--own-list` is gone (an unknown switch is ignored, so an old shortcut still
starts, with ours). `--legacy-list` keeps a process of its own, as `--stats` and
`--config` (`instance.rs`), so both lists can still be open side by side. Left
for later, when you say so: removing today's list (`view/native.rs`, and
`controls/list.rs` once the spikes go, slice 19); the tests run on both lists
until then.

**Removed (2026-12-05).** `view/native.rs`, `view::own_list`, `--legacy-list`
and what only that list needed (`Notice::EditStarted`, `has_displays`, the
`None` of `optional_columns`, the view menu's "Details only") are gone; the
tests run on ours alone (the screen reader tests check what ours says, no
longer that it says the same as the `ListView`; the painting test of git's
marks in the `ListView` went with it, ours has its own). `controls/list.rs`
stays for the spikes, slice 19.

## Noted at the checks (user, 2026-12-02)

Two improvements seen while trying ours. Both are **for our list only** (today's
gets nothing new).
Decided (user, 2026-12-02): **built after step 9**. Nothing is built yet.

### N1 — a mark on files cut or copied

**Today:** `Ctrl+X` / `Ctrl+C` put the paths on the clipboard
(`shell/clipfiles.rs`) and the list shows nothing. Explorer fades a cut file's
icon, which looks like a hidden file (and like our git deleted rows with
`deleted` faded the Windows way, `Rows::badge`). Nothing for a copy.

**Proposed:**

* **A mark of its own, not the fade.** A thin bar at the row's left edge, in
  the name cell: **dashed for cut, solid for copy**, in the accent colour
  (system colours in high contrast). The icon is not faded, so a hidden file
  (improvement 1) and a deleted git row keep their own looks. The painter is ours, so the bar itself is a few
  lines of `paint.rs`.
* **Known by path, not by row:** the marked paths are kept by the app, so the
  mark survives a refresh, a sort, a filter, leaving and coming back, and shows
  in **every window and tab** showing that folder.
* **It goes away** when the clipboard changes (`AddClipboardFormatListener`,
  `WM_CLIPBOARDUPDATE`: another copy here, in Explorer, anywhere), when a cut is
  pasted (the files have moved), and with **`Esc` in the list, which cancels the
  cut** (decided by the user 2026-12-02; Explorer has no way to): the mark goes
  and the clipboard is emptied, but only if it still holds that cut.
* **Started by another program:** files cut in Explorer and shown here are
  marked too, as the clipboard is read on change. *Leaning:* yes, it is cheap
  (the clipboard is read once per change, not per row).
* **Screen readers:** the row's state says "cut" or "copied" (the item status
  of UIA), as Explorer's does for a cut.
* The status bar says it once: "3 items to move" / "to copy".
* Also closes the roadmap's "Paste: dim cut items" (phase 3, slice 3);
  "select what was pasted" stays apart.

**Tests:** the mark by path across a refresh and a sort; cleared by a clipboard
change, by the paste of a cut, by `Esc`; a copy's mark kept after its paste; the
screen reader's state.

**Built (2026-12-02).** `ui/clipmarks.rs`, the painter, the screen reader, the app.

* **The marks** (`clipmarks`): the clipboard's files by folder, lowered, kept for
  the process (every window is on one thread). Read **once per change** of the
  clipboard (its sequence number): each window listens
  (`AddClipboardFormatListener`, `WM_CLIPBOARDUPDATE`), the first reads, the
  others find it read and repaint. Read at the start too, so files cut in
  Explorer before are marked. A clipboard held open by another program is read
  again 100 ms later (`CLIP_TIMER`), so a mark is not lost. A lookup per row
  painted, no allocation (one reused buffer); nothing when nothing is marked.
* **The bar** (`paint.rs`, `clip_mark`): 2 px at 100 %, before the picture,
  whole for a copy, dashed for a cut; the accent colour of the tabs (light and
  dark), the system's highlight in high contrast, the selection's text colour
  on a selected row there. The picture is not faded. Never on a deleted row.
* **It goes** when the clipboard changes (anything copied anywhere), after a
  cut is pasted here (the clipboard is emptied, as before), and with **`Esc`**
  in the list when no filter is on (with a filter, `Esc` clears it first): the
  clipboard is emptied only if it still holds the cut shown, and the status
  line says "Cut cancelled: nothing will move". A copy's mark stays after its
  paste, as the clipboard still holds it.
* **Screen readers:** the row's item status is "Cut" or "Copied". *Not done:* no
  event is raised when the marks change; the status is read when the row is
  reached.
* The status line already said "N items on the clipboard to move / to copy".
* **Our list only**; `--legacy-list` shows no mark (`Esc` still cancels).
* **Tests:** the marks by folder and name, case ignored, a drive's root, UNC, no
  clipboard (`clipmarks`); the bar painted only at the left edge of the marked
  row, dashed for a cut, gone with the clipboard; the screen reader's status;
  `Esc` clears the filter first, then asks to cancel. Left to the live check: the
  marks across windows and tabs, after a refresh and a sort, a cut in Explorer,
  `Esc`, a paste of a cut, high contrast, Narrator.

### N1b — how the marks look, in the settings

Asked by the user (2026-12-02): other looks than the bar (a see-through fill, a
colour for the name…). Decided: **`<marks>`** (the name leaves room for other
marks later), one `<mark kind="cut|copy">` each, **ready-made styles** that the
attributes then change; no other font for now (italic or bold names: an idea
for later).

**Built (2026-12-02).**

* **Settings** (`settings/marks.rs`): `style` = `bar` (the default: dashed for
  a cut, whole for a copy), `tint`, `text`, `explorer` (a cut's icon faded,
  nothing for a copy), `none`; then `bar` (`solid`, `dashed`, `dotted`,
  `none`), `color`, `background`, `opacity` (5 to 60 %), `text-color`, `icon`
  (`normal`, `faded`, `own`). Colours: `accent` or a name of `<colors>`; a name
  the catalog has not is reported and drawn in the accent. The style is taken
  first wherever it is written. Severity split as usual: a `<mark>` without a
  right `kind` is ignored, a wrong attribute warns and keeps its default.
* **Kept for the process** (`clipmarks::style`, `set_style`, from the settings
  watcher): a change repaints the lists at once.
* **Drawn** (`paint.rs`, `MarkLook`): the colours are found **once per paint**,
  not per row. The parts add up: the fill over the row (after the selection's
  highlight, so a selected row still looks selected), the bar, the name's
  colour (it wins over git's), the icon faded. High contrast: the system's
  highlight for the bar and the fill, the name keeps its colour.
* **Documented:** `configuration.md` (`<marks>`), and `rsc/y-plore.xml`, which
  writes both marks at their default.
* **Tests:** the defaults, a style changed by the attributes in any order, the
  ready-made styles, what is wrong (`settings/marks.rs`); painted: the fill across
  the row only, the name only, the icon only, nothing, and a copy keeping its own
  mark. The docs' examples load without a warning (the test of the examples now
  asks `enabled` of `<git>` examples only); the shipped file is still the
  defaults.

### N2 — a menu on the header

**Today:** a right click on the header does nothing in ours (in today's list,
the list view's own: nothing either). `Ctrl+G` and the list's menu show or hide
git (`git_toggle`).

**Proposed:** a right click on the header opens our own menu (the same look as
the list's, `contextmenu.rs`):

* **The columns, ticked when shown:** Git, Modified, Size. Name cannot be hidden
  (greyed, ticked). Git is there only in a repository; greyed with its reason
  when git is off in `y-plore.xml`.
* **Git: show / hide in this repository** (`Ctrl+G`), the same command as the
  list's menu, so the choice kept per repository stays one.
* **Git column: symbols / words** (`<git status-text>`), for this session or
  written? *Leaning:* for the session only; `y-plore.xml` stays the user's.
* **Size this column to fit** (the one clicked), **Size all columns to fit**,
  **Reset columns** (widths and order as at first).
* Later, with the new displays: more columns (Type, Created, Attributes), and
  the display chooser.

`Columns` gains a shown flag per column (the painter, the header, the grid of a
screen reader and the fit already follow `Columns`, so a hidden one is one
that is not in its list). Keyboard: `Shift+F10` / the menu key on the header.

**Decided (user, 2026-12-02): the columns shown are kept once, in the state file,
for all windows and folders. Never per folder** (as for the thumbnails: not too
many settings kept per folder).

**Tests:** a column hidden and shown (header items, painter, hit tests, screen
reader grid); Name refused; the git entry calling the same toggle; reset.

**Built (2026-12-02), live check pending.**

* `Columns` (`ownlist/columns.rs`) has a hidden flag per column (never the
  name); a hidden column keeps its width and its place in the order;
  `move_shown` now moves among the columns shown and leaves the others where
  they are. `reset` is `Columns::new` with git as it is.
* The header's `NM_RCLICK` (`ownlist/header.rs`) hit-tests the column under
  the pointer and tells `Notice::HeaderMenu`; the view makes it
  `Event::HeaderMenu`. `ListControl` has `optional_columns`,
  `set_hidden_columns`, `fit_column`, `reset_columns`, with defaults that do
  nothing for today's list (`optional_columns` is `None`: no menu there).
* The menu's items are `contextmenu::header_items` (ids 30 to 38, ticks as
  the glyph); it opens with `popmenu::track` as the list's does, and its choice
  comes back through `WM_MENU_DONE` to `on_menu_choice`, which gives the
  header's ids to `on_header_choice` (`app/list.rs`). The git show / hide entry
  is the list's own (`ID_GIT_TOGGLE`).
* The columns hidden are one list for the process, in `toplevel`, written to
  the state file as `hide-column <word>` lines; a change posts `WM_LOOKS` to
  every window, which applies them (`apply_hidden_columns`, also at a window's
  creation).
* Symbols / words: `gitstyle::set` with `words` turned over, for the session;
  `y-plore.xml` read again gives its own back.
* "Size all columns to fit" fits the name and each optional column shown.
* **Not done:** `Shift+F10` / the menu key on the header: the header never
  takes the focus in our list, so there is no keyboard way to it yet. The
  hidden columns are not in the screen reader test (its grid follows
  `Columns`, as the painter does).

Tests: `columns::tests` (hidden, its place and width, reset), `contextmenu`
(the ticks, Name greyed, git entries, ids apart from the list's), `state` (the
lines read back), `view::tests::the_columns_can_be_hidden_fitted_and_reset_on_our_list_only`
(header items, hit test, fit, reset; today's list has no menu).

## After: the new displays (outline only)

Each gets its own detailed plan after step 9, or after step 8 if you prefer.
Order as decided (V1), with grouping designed from the start.

1. The display kept per tab (layout, size, density, sort, grouping), and how
   it is chosen.
2. Larger sizes in details and normal spacing. **Needs S16** (larger icons).
3. Grid.
4. Content.
5. List, then tiles.
6. Grouping, with its screen reader support, **not tried** so far.
7. Thumbnails. Needs S17 and its own design.

What steps 0 to 7 do to **leave room** for them: places are worked out in one
module that other layouts can add to; the painter is chosen per layout; the
selection is by item, so it survives a change of layout. Nothing more is built
ahead. At each new display, **compact details is measured again**, also after
visiting the new one and coming back: rich things are made only when shown
and freed on leaving.

## Risks

| Risk | How the plan meets it |
| --- | --- |
| Acting on the wrong file | Rule 1; tests on both lists from step 0; file actions only in step 3 |
| A behaviour of today's list that nobody wrote down | The table's *control* lines; observe before building; daily use in step 8 |
| Screen readers with changing rows, never tried | Step 2, early |
| Everything selected at 100 000 with a screen reader | Tested in step 2, before more is built |
| Memory growing as features arrive | Measured at steps 2, 6 and 8, not only at the end |
| More code to maintain (S18's first stage alone was about 3 800 lines, with no file actions, tips or screen readers) | Accepted with V26; pure parts unit tested |
| Two lists for a long time | New features of the list wait until step 9 where they can |

## Decisions for you

Decided (user, 2026-12-01):

* **P1:** `--own-list` while ours is built; from step 9, `--legacy-list` asks
  for today's.
* **P2:** copy today's looks. The new features come after, and they change other
  parts of the window too (buttons in the status bar, for example, to choose
  the display).

| | Question | Leaning |
| --- | --- | --- |
| **P1** | How is our list asked for while it is built? | A command line switch, `--own-list`: one build to compare both. Like `--config`, it starts a process of its own. Not a cargo feature (two builds) or a setting in `y-plore.xml` (users would see an unfinished list) |
| **P2** | Looks in steps 1 to 7: **copy today's** (selection, hover, spacing) or take S18's colours? | Copy today's: any difference is then easy to see as a fault. The new looks come with the new displays |
| **P3** | Is the order right? Screen readers before file actions, mouse before rename | As written. Say if one matters more to you for daily use |
| **P4** | After step 9, how long is today's list kept? | Until you say to remove it |
| **P5** | The pending live checks (phase 3, phase 4, git): before, or folded into step 8? | Folded in for what touches the list; the rest stays apart |

V24 (where folders go) and V25 (a folded heading's selection) are not needed
before grouping.

## Before step 0

The spike work is not all committed yet. Committing it first keeps step 0's
changes easy to review.
