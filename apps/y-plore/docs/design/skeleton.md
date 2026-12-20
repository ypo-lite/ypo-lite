# Y-Plore: the skeleton

**Where the code is (since 2026-12-15).** The file list and what it stands on
are the crate `crates/y-explorer`, shared with Y-Code. A file these documents
name `src/ui/view…`, `src/ui/ownlist…`, `src/listing…`, `src/model…`,
`src/tree…`, `src/places…` or `src/look…` is there, under `src/` without
`ui/`.

How the first version of the window is built: one window with our own frame and tab strip,
the virtual list of one folder, navigation, opening, icons per extension, a status bar,
dark and light, per-monitor DPI, slow and failing locations. The reasons behind the
choices are in the [main design](../../../../docs/design/file-explorer.md); the spike
results it rests on are in [`../spikes.md`](../spikes.md). The code layout is in
[`../development.md`](../development.md).

## Scope of the base app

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

## Structure

The binary is `src/main.rs`; the library keeps the shared modules; the
spike executables stay in `samples/` until the phase that replaces them is
done (as the `y-snap` mouse probe was deleted when it was no longer needed).

```
apps/y-plore/src/
  main.rs        arguments (a folder), one window, the message loop
  app.rs         App: owns the pieces below, WindowHandler, routes messages
  model.rs       Tab { location, back/forward history, sort }, no HWND, unit tested
  frame.rs       the custom frame and the title-bar strip (GDI), caption area, system menu
  navbar.rs      back / forward / up, breadcrumb, go-to box (y_explorer::pathbox)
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

## Targets

| Target (design) | How | Reference from the spikes |
| --- | --- | --- |
| Private working set, one window, one tab, ordinary folder: **under ~10 MB** | `--stats`, after start and after F9 (trim) | 8–9 MB with a 100 000-entry listing and icons (S1) |
| Window shown → first rows painted: **under 100 ms**, warm | `--stats` log | not measured in the spikes |
| 100 000-entry folder: sorted, scrollable in **a few hundred ms**, first screenful before the end | `--stats` | read ~40 ms, sort ~11 ms (S1) |
| The UI thread never touches the disk | no synchronous disk call in `app`, `navbar`, `view`; reviewed in M3/M4 | S8's box lists synchronously: to fix in M3 |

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

## Risks that shaped it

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

## Decisions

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

## Source layout (reorganized after M5)

The flat `src/` became folders by role: library `model/`, `listing/`,
`controls/`, `shell/`, `vcs/`; app `ui/` (with `frame/` and `navbar/` split
into the pure part and the window part). See `docs/development.md`. Moving
code to `y-core` was considered (`dark.rs`, `paint.rs`, the popup menu) and
postponed until a second app needs it.