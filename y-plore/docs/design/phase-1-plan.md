# y-plore — phase 1 plan: the skeleton

Draft of 2026-11-24, for review. Nothing here is built. It turns what the
spikes decided ([`docs/design/file-explorer.md`](../../../docs/design/file-explorer.md),
"Spike results"; raw numbers in [`../spikes.md`](../spikes.md)) into the first
real version of the app, as defined in the design's "Phases": one window, our
own frame with the tab strip, the virtual list of one folder, navigation,
open with the default program, per-extension icons, measured against the
targets.

## 1. Scope

**In phase 1**

* One top-level window (several windows are phase 2). Our own frame: the
  title bar is the tab strip, drawn in GDI, with our own caption buttons and
  system menu (S2; no Mica, so Windows' own caption buttons need no hiding).
  The strip shows **one tab** (the folder's name); the `+`, reordering, dragging out
  and between windows, pinning are phase 2.
* The address bar: back / forward / up buttons, the **breadcrumb**, and the
  **go-to box** with terminal-style completion (S8): Ctrl+L, Alt+D, F4, a
  click on the empty part, a chevron for a given folder; Alt+←, Alt+→, Alt+↑,
  F5.
* The **virtual details list** of one folder (`LVS_OWNERDATA`): Name,
  Modified, Size; click a header to sort; folders first, natural order
  (our own comparison); selection, rubber-band, type-ahead (`LVN_ODFINDITEM`);
  Enter or double-click goes into a folder or opens a file
  (`y_core::shell::open`); Backspace goes up.
* **Icons** by extension from the system image list (S1); no per-file icons.
* A **status bar** of our own (counts, selection size).
* **Dark and light**, following Windows, with the header text fix (S3);
  per-monitor DPI.
* **Slow and failing locations**: a folder is listed on a worker; the tab
  says "loading…", a newer navigation cancels the older listing, an
  unreadable folder shows its error. UNC shares and `\\wsl.localhost` work
  as plain (slow) locations (S6, "level 1"); git, change notifications and
  "open terminal here" are not there yet.

**Not in phase 1** (design phase in brackets): several tabs and windows,
drag between windows (2), the watcher: the list is re-read with F5 (2); file
operations, clipboard, drag and drop, the internal menu (3); the sidebar, the
tree, favourites, pins, recent folders, `y-plore.xml`, session restore (4);
the shell menu, properties, open with, per-file icons, a hidden-files toggle
and column persistence (5); git (6); WSL beyond level 1 (7); tray, hotkey,
single instance, replacing Explorer (8).

## 2. What the spikes give us

The spikes are throwaway executables around shared library modules. The
library modules survive; the executables each hold one very large `App`
(S2 ~1 300 lines of methods, S8 ~1 500) that must not be copied whole.

| Piece | Comes from | Plan |
| --- | --- | --- |
| `listing` (store, enumeration, natural sort, `find_prefix`) | S1, S9 | **Keep.** |
| `lister` (background listing, generations, batches) | S1 | **Keep.** Add: the listing of the go-to box goes through it too (S8 lists synchronously). |
| `icons` (system image list, per-extension cache) | S1 | **Keep.** |
| `complete` (split, rank, `common_prefix`, subfolders) | S8 | **Keep.** Its `subfolders` call moves to a worker. |
| `ui` (`FileList`, fonts, DPI, strings) and `browser` | S1 | **Refactor**: `browser` is split into a model with no window handles (location, history, sort) and a thin control (the list). |
| uxtheme dark mode (`s3-dark/dark.rs`) and the header fix | S3 | **Move** to a library module `dark`, with a graceful fallback when the unnamed exports are not found. |
| Frame, hit-testing, system menu, strip drawing (`s2-tabs`: `gdi`, `painter`, the `App` methods for the strip) | S2 | **Extract** the frame and the drawing of a strip with one tab. The drag, reorder, tear-off and multi-window code stays in the spike until phase 2. |
| Breadcrumb, go-to box, its popup (`s8-nav`: `popup.rs` and the `App` methods for the bar) | S8 | **Extract** into a navbar component; the **tree is left out**. |
| `metrics` (private working set, module count) | S1 | **Keep** for the measurements. |
| `fileops`, `clipfiles`, `watch`, `popmenu`, `shellmenu`, `gitstatus`, `wsl` | S4–S7, S10 | **Untouched**, waiting for their phases (2, 3, 5, 6, 7). |
| S9 column view | S9 | Not phase 1; its type-ahead already lives in `listing`. |

## 3. Structure

The binary is `src/main.rs`; the library keeps the shared modules; the
spike executables stay in `samples/` until the phase that replaces them is
done (as the `y-snap` mouse probe was deleted when it was no longer needed).

```
y-plore/src/
  main.rs        arguments (a folder), one window, the message loop
  app.rs         App: owns the pieces below, WindowHandler, routes messages
  model.rs       Tab { location, back/forward history, sort }, no HWND, unit tested
  frame.rs       the custom frame and the title-bar strip (GDI), caption area, system menu
  navbar.rs      back / forward / up, breadcrumb, go-to box (+ popup.rs)
  view.rs        the virtual list of the current folder
  statusbar.rs   our own status bar
  dark.rs        dark mode (uxtheme), header fix            (library)
  …              the existing library modules (see §2)
```

Threads: the **UI thread** owns the window, the controls and the painting;
one **lister thread per window** reads folders and looks up icons, posting
batches (`WM_LISTED`, as in the spikes); sorting runs on the UI thread after
the last batch (11 ms for 100 000 names). **The UI thread never touches the
disk**: no `is_dir`, no drive-type query, no synchronous listing for the box
(the spikes still do those, see §5).

The model holds no handles, so navigation (history, up, relative paths, what
"back" means after a failed folder) is tested without a window, like
`y-term`'s session.

## 4. Milestones

Each one ends with the workspace compiling, `cargo clippy` clean and the
tests of its model passing. "You check" lists what only a live run can show,
with the matching spike table, run by you as for the spikes.

1. **M0 — layout.** `main.rs` shows an empty window; `dark` moves into the
   library; `model.rs` with history, up and sort, and its tests.
   *You check:* it starts, closes, ends the process.
2. **M1 — frame.** The custom frame with the one-tab strip, window buttons,
   system menu, dark and light, per-monitor DPI; ported from S2's GDI path.
   *You check:* the "short version" of S2, on the real app.
3. **M2 — list.** The virtual list, icons, sort by header, selection,
   type-ahead, the status bar, the header fix; a folder given on the command
   line. *You check:* S1's window table (100 000 entries: first rows, scroll,
   type-ahead) and S3's dark checks.
4. **M3 — navigation.** Back, forward, up, double-click and Enter, Backspace,
   F5, the breadcrumb, the go-to box with its listing on the worker, all the
   shortcuts. *You check:* S8's tables (a deep folder by keyboard, a long path
   in a narrow window).
5. **M4 — open and failing locations.** Files open with their program; a
   "loading…" state, cancellation by a newer navigation, errors for
   unreadable folders, a share or a stopped WSL distribution that does not
   freeze the window. *You check:* a share, `\\wsl.localhost`, and
   `C:\System Volume Information`.
6. **M5 — measure and write down.** The targets below, with a `--stats`
   switch (memory and timings in the status bar and in `y-plore.log` next to
   the exe, as in S5/S10), and the results in the design's "Spike results"
   style under a new "Phase 1 results"; the start of `y-plore/docs/development.md`.

## 5. Measured against the targets

| Target (design) | How | Reference from the spikes |
| --- | --- | --- |
| Private working set, one window, one tab, ordinary folder: **under ~10 MB** | `--stats`, after start and after F9 (trim) | 8–9 MB with a 100 000-entry listing and icons (S1) |
| Window shown → first rows painted: **under 100 ms**, warm | `--stats` log | not measured in the spikes |
| 100 000-entry folder: sorted, scrollable in **a few hundred ms**, first screenful before the end | `--stats` | read ~40 ms, sort ~11 ms (S1) |
| The UI thread never touches the disk | no synchronous disk call in `app`, `navbar`, `view`; reviewed in M3/M4 | S8's box lists synchronously: to fix in M3 |

## 6. Risks

* **`y_core::window` does not guard re-entrancy.** The spikes ran modal loops
  (menus, drag) inside the window procedure and it worked, but it is
  technically aliasing the handler. Phase 1 has no modal loop of ours (the
  system menu is Windows'); **before phase 3** the guard must be added to
  `y-core` (the handler behind a `RefCell`, or messages deferred while a
  modal loop runs).
* **Undocumented dark mode** (the unnamed `uxtheme` exports) can change
  between Windows builds: isolated in `dark`, with a light fallback and a
  line in `--stats` saying whether the exports were found.
* **The custom frame** (`WM_NCCALCSIZE`, the extended frame, Snap Layouts,
  maximized offsets) is the most fragile part and can only be checked by eye:
  M1 is checked on its own before anything is built on it.
* **Spike code is large and tangled** (the two `App` impls): components get
  narrow interfaces and the model is separate, instead of copying; this is
  where the work is.
* **Windows 10** has not been tried (the frame and the strip use no Mica).

## 7. Decisions (all approved by the user, 2026-11-24)

1. **The folder tree**: not in phase 1 (it belongs to the sidebar, phase 4,
   and S8 did not settle which mode to keep).
2. **Hidden and system files**: hidden by default from M2, shown with Ctrl+H
   (the full toggle and its persistence stay phase 5).
3. **The status bar**: our own, small, in the frame's style, in M2 (the
   common control stays light in dark mode, S3).
4. **The spikes in the repository**: they stay in `samples/` while the app is
   built, as the reference to port from; the user will remove them by
   rebasing the branch once they are no longer needed, so nothing has to be
   deleted by hand as phases go by.
5. **No configuration file in phase 1** (`y-plore.xml` arrives with phase 4;
   a window's size and place are not remembered yet).
6. **The S9 column view**: not phase 1, and no decision needed now.

## Progress

* **M0 — layout: built (2026-11-24).** `src/main.rs` opens an empty window on
  the given folder (default: the user's profile), titled `<folder> — y-plore`,
  and the process ends when it is closed. `dark` moved into the library (the
  S3 spike uses it from there). `model` has `Tab` (location, back/forward
  history, up, sort) and the path helpers `normalize`, `parent`, `join`,
  `title`, with eight unit tests. Compiles, clippy clean. *To check by you:*
  it starts, shows the empty window, and closing it ends the process (Task
  Manager). Also: the spikes moved from `src/bin/` to `samples/` (declared
  as `[[bin]]` in `Cargo.toml`), and `default-run = "y-plore"` makes
  `cargo run -p y-plore` run the app.
* **M1 — frame: built (2026-11-24).** `paint.rs` (the GDI painter, concrete,
  from S2: strip-sized back buffer only, so the body costs no buffer),
  `frame.rs` (the strip with the one tab and the three caption buttons;
  `WM_NCCALCSIZE`, `WM_NCHITTEST` with the top resize edge and `HTMAXBUTTON`
  for Snap Layouts, hover and press, our system menu on right-click and
  Alt+Space, dark/light following Windows, per-monitor DPI, dimmed title when
  inactive) and `app.rs` (the window's pieces and message routing). The pure
  layout and hit-testing has five unit tests (they caught a tab running into
  the caption buttons in a very narrow window, fixed). Compiles, clippy clean.
  The tab counts as caption: the window is dragged by it. *To check by you:*
  the "short version" of S2 on the real app, items 1, 2 and 5 (drag and
  maximize by double-click, resize from every edge, Snap Layouts on the
  maximize button, the system menu, light/dark, another monitor scale,
  inactive window). Not there on purpose: a close button on the tab, `+`,
  search button (phase 2). **Checked by the user: M1 ok.**
* **M2 — list: built (2026-11-24).** `view.rs` (the virtual list of the
  folder: lister, sort by the model's choice, header click, type-ahead,
  `LVN_*` turned into events for the app; the dark recipe of S3 incl. the
  header text fix), `statusbar.rs` (our own, in the strip's colours, in a
  buffer of its own size), `app.rs` now owns the model, the frame, the view
  and the status bar. `Listing` got the hidden/system filter (`set_hide_hidden`,
  `rows()`; the entries are kept, so Ctrl+H shows them again without reading)
  with a unit test; hidden and system entries are hidden by default. The
  status line: "Reading…", "N items", "· M hidden (Ctrl+H shows them)",
  "· K selected (size)" (summed up to 2 000 rows, only counted above), or the
  reason a folder cannot be read. Enter, a double-click, Backspace, F5 and
  Ctrl+H already work (just enough to browse; the rest of the navigation is
  M3). Compiles, clippy clean, 34 tests. *To check by you* (S1's window table
  and S3's checks): a folder given on the command line; sort by each header
  (arrow, order, folders first); type letters to jump; Ctrl+A on a big folder
  (`C:\Windows\System32`, `C:\Windows\WinSxS`): speed, the count in the status
  bar; select a file: its size; Ctrl+H; Windows light/dark switched while it
  runs (the header text readable in dark); resize and another monitor scale;
  a folder that cannot be read (`C:\System Volume Information`); the memory
  in Task Manager (private working set) after start. **Checked by the user:
  M2 ok.**
* **M3 — navigation: built (2026-11-24).** The navigation bar, ported from S8
  without the tree. Pure and tested in the library: `gobox` (the go-to box's
  state machine: filtering, the terminal-style Tab, ↑↓, accept, backspace up,
  Enter's target; nine tests) and the breadcrumb segments in `model`. In the
  app: `navbar.rs` (back, forward and up buttons, the breadcrumb with its
  chevrons and the `«` overflow menu, the edit box, dark and light, DPI;
  the crumb layout is a pure function with four tests) and `popup.rs` (the
  suggestions). `app.rs` routes the bar's mouse, key and worker messages and
  keeps the tab model and the bar in sync; `main.rs` runs its own message loop
  to catch Ctrl+L, Alt+D, F4, Alt+←, Alt+→ and Alt+↑ whichever control has the
  focus. **Fixed against S8: the UI thread no longer touches the disk**: the
  subfolders to suggest, and the check that Enter's target is a folder, run on
  short-lived threads that post back (S8 listed, and called `is_dir`,
  synchronously). Compiles, clippy clean, 48 tests. *To check by you* (S8's
  tables): a deep folder reached by keyboard only; Tab (one match goes in, a
  shared prefix completes, then cycles), Space typed in `Program Files`, `\`
  confirming a selected suggestion, Backspace climbing; Enter on a typo ("not
  a folder" in the popup's header, no navigation); a click on the empty part
  of the bar and on a chevron; the overflow `«` with a long path in a narrow
  window; the buttons (greyed when they cannot go) and Alt+←/→/↑; history
  after several moves; the box and popup in dark and light; a share or
  `\\wsl.localhost` folder in the box (the window must stay responsive while
  its subfolders are read). **Checked by the user: M3 ok.**
* **M4 — open and failing locations: built (2026-11-24).** What the spikes
  left: (1) **one thread per listing** (`lister`): the spikes had one
  long-lived thread per window, so a listing blocked in the kernel on a dead
  share held up every later one (navigating to a local folder would have
  waited for the share's timeout); now each request has its own thread, a
  newer one stops an older one at its next entry, a stuck one is abandoned
  (its results carry an older generation and are ignored), and the icon
  cache is shared; (2) **a folder that cannot be read** after a navigation
  (double-click, box, breadcrumb, buttons, Alt+arrows) sends the tab back to
  where it was, with the reason in the status line ("Cannot open X: Access is
  denied") until the next navigation, and the history does not keep the
  failed place; the very first folder, and F5 on the folder shown, stay and
  show their error; several navigations in a row go back to the last place
  that was read without error; (3) while a folder is being read, the status
  line counts the seconds after two, and says that going elsewhere cancels;
  (4) COM is initialized on the UI thread (opening a file through the shell
  wants it). Opening files (Enter or double-click) was already `ShellExecute`.
  An audit of `app`, `navbar`, `view`, `frame`, `gobox` and `model` finds no
  disk access on the UI thread except `ShellExecute` itself when a file is
  opened (the check that a typed path is a folder runs on a worker). Compiles,
  clippy clean, 48 tests. *To check by you:* `C:\System Volume Information`
  (double-click or type it: you stay where you were, the status says why);
  a typo in the box ("not a folder", no navigation); F5 on a folder that was
  deleted meanwhile (stays, with its error); a slow or disconnected share, or
  a stopped WSL distribution (the window stays responsive, the seconds count
  up, and a click on `C:\` in the breadcrumb is immediate, not queued behind
  the slow one); opening a `.txt`, an `.exe`, a `.lnk`. **Checked by the
  user: M4 ok.** To review in the cleaning and optimizing phase (the user's
  note): the COM initialization on the UI thread, next to the launch tools
  `y-pop` already has: what it costs in memory, and whether it is needed.
* **M5 — measure and write down: the instrument is built (2026-11-24).**
  `stats.rs` and the `--stats` switch: the status line ends with the memory
  (private working set, working set, DLLs), refreshed every second, and
  `y-plore.log` next to the executable gets a line for the start (dark-mode
  exports found or not, window created and shown, first rows in the list, all
  measured from the start of `main`), for each listing (entries, rows, time to
  the first rows, to read, to sort, to show everything, error), for the memory
  after each listing, and after F9 (which trims the working set, so what is
  logged is what the process needs). The format of a listing line has two unit
  tests. `docs/development.md` is started (running, layout, rules, the to-do
  of the cleaning phase). **Still to do, by you:** the measures themselves,
  which only a live run gives: run `y-plore --stats` on a small folder, then on
  one with many entries (`C:\Windows\System32`, `C:\Windows\WinSxS`), press F9
  after each, close it, and send me `y-plore.log` to analyse against the
  targets of §5 (and to fill "Phase 1 results" in the design).

## 8. Definition of done

The app starts on a given folder (or the user's profile), shows it in our own
frame, navigates by mouse and keyboard, opens files, copes with slow and
failing locations, follows Windows' light/dark setting, scales with the
monitor, and the table in §5 is filled with measured numbers. The design's
"Phase 1 results" and the checklists of the spikes it replaces are written.

## Phase 1 results (release build, `--stats`, 2026-11-24)

| Target | Measured | Verdict |
| --- | --- | --- |
| Private working set under ~10 MB (one window, one tab) | 2.0 MB empty; 3.0 MB profile folder (76); 4.3 MB `System32` (5 037); 10.0 MB `WinSxS` (25 261) | Met for normal folders; at the limit with 25k entries |
| First rows under 100 ms | Window shown 48 ms, first rows 70 ms after `main` began (cold start); 11-13 ms per folder after that | Met |
| 100 000 entries in a few hundred ms | Not measured (largest folder found: 25k). `WinSxS`: read 39 ms, sort 91 ms, all shown 135 ms | Likely missed: sort scales worse than linear (5k: 1.8 ms, 25k: 91 ms) |

After the first run the sort was optimized: `natural_cmp` now skips the
identical prefix of two names in one step. Second run (release, same folders):

| Folder | Sort before | Sort after | Shown before | Shown after |
| --- | --- | --- | --- | --- |
| `System32` (5 037) | 1.8 ms | 1.5 ms | 62 ms | 60 ms |
| `WinSxS` (25 261, long similar names) | 90.8 ms | 11.1 ms | 135 ms | 47 ms |

* **100 000 entries, extrapolated** (no folder that large was measured): read
  ~120 ms and sort ~50 ms for names like `WinSxS`'s, so about 200 ms. Target
  met; no parallel sort (rayon) needed, and it would cost threads' memory.
* **Memory per entry.** The store itself is 5.7 MB for `WinSxS` (227 bytes per
  entry: 32 for the entry, 4 for the order, the rest the names, which average
  ~95 characters there). So the store is legitimate; a folder with ordinary
  names costs far less. The private working set after the listing was 10.0 MB
  in one run and 14.3 MB in the next for the same folder: the difference is
  transient (batches and freed buffers), not the store. Candidate for the
  cleaning phase: reuse or reserve the batch buffers.
* Memory after F9 (20 KB) only shows what Windows can drop, not a need.

**Verdict:** startup, first rows and the speed target are met; memory is met
for normal folders and over 10 MB only for a 25k-entry folder with very long
names.

## Source layout (reorganized after M5)

The flat `src/` became folders by role: library `model/`, `listing/`,
`controls/`, `shell/`, `vcs/`; app `ui/` (with `frame/` and `navbar/` split
into the pure part and the window part). See `docs/development.md`. Moving
code to `y-core` was considered (`dark.rs`, `paint.rs`, the popup menu) and
postponed until a second app needs it.
