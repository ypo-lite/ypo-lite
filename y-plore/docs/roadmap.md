# y-plore — roadmap

One page for **what exists, what is left and where each plan is**. Last
reviewed: **2026-11-29** (from the plans, the git history and a few searches
of the source; no live check was made for this review).

This page holds **states and links only**. Decisions and details stay in the
plans. Where this page and a plan's status line differ, this page is the more
recent one.

## States

| State | Meaning |
| --- | --- |
| **Idea** | Noted. Not specified |
| **Draft** | A plan is written; decisions are still open |
| **Designed** | Decided, nothing built |
| **In progress** | Part of it is built, part is left |
| **To check** | Built; the live checks are not done (or not all) |
| **Done** | Built and checked in the running app |

## At a glance

| Area | State | Plan |
| --- | --- | --- |
| Spikes | Done; **code removed 2026-12-05** (last in `3f6e4d5`), results kept | [spikes.md](spikes.md) |
| Phase 1: skeleton | **Done** | [phase-1-plan.md](design/phase-1-plan.md) |
| Phase 2: tabs | **Done** (some comments kept for later) | [phase-2-plan.md](design/phase-2-plan.md) |
| Phase 3: file operations | **Done** | [phase-3-plan.md](design/phase-3-plan.md) |
| Phase 4: sidebar and config | **In progress** | [phase-4-plan.md](design/phase-4-plan.md) |
| Folder tree and folder cache | To check | [folder-tree.md](design/folder-tree.md) |
| Icons | To check | [icons.md](design/icons.md) |
| Git, read only | To check | [git-plan.md](design/git-plan.md) |
| First version (README, docs, measures) | In progress (git docs only) | Phase 4, slice 16 |
| File list icon size | Draft | [icon-size-plan.md](design/icon-size-plan.md) |
| Display modes (layouts, sizes, thumbnails) | Draft | [display-modes.md](design/display-modes.md) |
| Choosing the display: View button in the status bar, then content, grid, list | Steps 1 (View button, menu, display per tab, normal spacing), 2 (S18's layout code under the list, nothing visible) and 3 (sizes 16 to 48 in details, image lists per size) built 2026-12-04, step 4 (grid, 48 to 256) built the same day and checked, its selected name opening and the View button's tip (size, spacing, sort) built after; step 5 (content, 32 to 64) built and checked; step 6 (list, 16 to 32, scrolling sideways, also when dragging files) built; checks of 3 and 6 pending; the plan's six steps done; tiles: draft plan [tiles-plan.md](design/tiles-plan.md) (2026-12-04, questions T1-T6 open, nothing built); grouping next with a plan of its own | [display-plan.md](design/display-plan.md) |
| A list of our own in the app (first: as today, compact details) | **Done**: steps 0 to 9 built; gate passed on the user's daily use 2026-12-02 (feeling good, memory nearly identical), **ours is the default**; the former list and `--legacy-list` **removed 2026-12-05** (user). Unrun lines of the [checklist](design/own-list-checklist.md) stay as live checks of ours; `controls/list.rs` stays for the spikes (slice 19) | [own-list-plan.md](design/own-list-plan.md) |
| Settings app `y-plore-config` | **In progress**: two files decided 2026-12-04 (`y-plore.xml` written by the editor only; `y-plore-folders.xml` for favourites, folder looks and git trust, written by both); **Phases 0 (the split), 1 (an editable `Settings`) and 2 (`ipc`, *Settings…*, `Ctrl+,`) built 2026-12-04 in y-plore**; **Phase 3 (the `y-plore-config` crate and its shell, both files watched) built the same day**, Phase 4 (General, Tabs, Sidebar screens) Phase 5 (File list, Cut and copy, Undo) and Phase 6 (Icons and colours, pickers by name), Phase 7 (Git) Phase 8 (Favourites, Folder looks, Git trust, written at once, Undo) and Phase 9 (Missing folders, the folder check in the library) and Phase 11 (problem markers, docs) too: every screen exists; live checks partly done; left the live pass (11.4) and Phase 10, optional | [y-plore-config plan](../../y-plore-config/docs/design/plan.md) |
| Phases 5, 7, 8 and noted improvements | Mostly Idea | [Below](#later) |

## What is next

1. **Run the pending live checks**: phase 4, the folder tree, icons, git. They
   are the largest pile of unfinished work.
2. **Phase 4**: slice 14's first version (start page) built, its check pending;
   17 (configurable shortcuts), then 16
   (first version). Slice 19 (cleanup) whenever it suits.
3. **The list of our own, after the takeover**: the drop onto a folder row and the
   mark on cut or copied files (N1, N1b) and the header's menu (N2), all built
   2026-12-02, live checks pending ([own-list-plan.md](design/own-list-plan.md), "Noted at the checks").

## Phase 4: sidebar and config

Each slice's live checks are listed under it in the plan.

| Slice | Feature | State |
| --- | --- | --- |
| 1 | State file, session restore, Exit | To check |
| 2 | Previous sessions, recently closed | To check |
| 3 | Single instance | To check |
| 4 | Recent folders | To check |
| 5 | Sidebar | To check |
| 6 | Favourites | To check |
| 7 | Shelf | To check |
| 8 | Folder looks (part B: [icons.md](design/icons.md), step 1) | To check |
| 9 | Quick jump | To check |
| 10 | Type-to-filter, with `*` and `?` | To check |
| 11 | Fixes from a first use | To check |
| 12 | Breadcrumb middle and right click | To check |
| 13 | Drive space overlay | To check |
| 14 | Start page (`new-tab="start"`) | **First version built 2026-12-02** (simple: the places and recent folders as tiles, drives with their space; `<start-page title icon color>`; a tile's menu removes a recent folder, clears them or stops remembering them (`<recent keep="0">` written); `Shift+Delete` in quick jump; live check pending); later: drops, a tile's menu, type-ahead, `<start-page sections>`, a scroll bar |
| 15 | Folder tree (then [folder-tree.md](design/folder-tree.md)) | To check |
| 16 | **First version**: README, user manual, configuration reference, measures | **In progress**: manual and reference cover git only; no README |
| 17 | Configurable shortcuts (`<keys>`) | Built 2026-12-05 ([keys-plan.md](design/keys-plan.md)): every window-wide action in `<keys>`, the menus showing the keys in use, the pair commands `Ctrl+Alt+N/P/O` with the tab picker, the settings app's *Keys* screen. The list's own keys (`Tab`, `Enter`, `F2`…) later. Live checks pending |
| 18 | Mouse back and forward | To check |
| 19 | Cleanup | In progress, see below |

**Slice 19, cleanup:**

| Part | State |
| --- | --- |
| A. Mechanical | Done (`cargo fmt --check` is clean on 2026-11-29) |
| B. Shorter files and functions | In progress: `ui/app.rs` split built; long functions and comments left |
| C. Library and app, once the spikes are gone | **To check** (built 2026-12-05): spikes removed with `browser.rs`, `vcs/gitstatus.rs`, the `ListView` (`FileList`), `libgit2-sys` and `Method::FindFirstFile`; the short aliases gone, `controls::list` named `text`; the painter and the popup menu moved to `controls`, the menu drawing with the shared painter (live check of its look in the plan) |
| D. Memory measures (back buffers, OLE and COM) | Designed; run by the user |

## Folder tree, icons, git

| Feature | Scope | State |
| --- | --- | --- |
| Folder tree | 6 steps: fixes, big folders, shared cache, per-tab state, reveal, freshness | To check (all 6 built) |
| Icons | 4 steps: icon and colour catalog, own image list, glyph style, program icons | To check (all built) |
| Icons | Sidebar (§5); tabs, quick jump, go-to box (§6) | To check |
| Git | Slices 1–2: reading, analysis and trust | Done by tests (no window) |
| Git | Slices 3–10: in the app, status column, badges, refresh, panel, deleted rows, configuration, `libgit2` fallback (cargo feature, off by default) | To check (some checks run, not all) |
| Git | Slice 11: documentation | Done |

## Later

Phase numbers are those of the
[main design](../../docs/design/file-explorer.md), "Phases". Its phase 6 is
the git work above.

### Phase 5: shell and list

| Feature | State | Notes |
| --- | --- | --- |
| Shell menu on demand | Done | Built in phase 3, in a helper process |
| Per-file icons (`.exe`, `.lnk`, `.ico`) | To check | [icons.md](design/icons.md), step 4 |
| Properties | In progress | In the breadcrumb and sidebar menus, and through "More options…" |
| Open with | Designed | |
| Drop onto a folder row in the list (move or copy into it) | **Built 2026-12-02** (then on both lists); live check pending | `RoutedTarget` on the list asks the app (`on_list_drag`, `app/drag.rs`): a folder row under the pointer takes the files and is highlighted (ours: painted selected and hot; the former list: `LVIS_DROPHILITED`); a file, a deleted row or the empty part: the folder shown, as before. `Shift` moves, `Ctrl` copies; a move into the same folder and **a folder onto itself or one of its own subfolders** are refused (`dragdrop::into_itself`, also for tabs and the sidebar). Tested: the refusals, the row under the pointer on both lists. **Scrolling while files are held near the top or the bottom** built 2026-12-02 too, both lists, live check pending (`view/edgescroll.rs`: no timer, each `DragOver` scrolls by the time gone; a 250 ms wait so a drag crossing an edge on its way in does not scroll; 5 to 20 rows a second, faster towards the border; up and down only) |
| Hidden files toggle | In progress | `Ctrl+H` works; keeping the choice is left |
| Columns and sort persistence | In progress | A tab keeps its sort; per folder: improvement 2 |

### Phase 7: WSL

| Feature | State | Notes |
| --- | --- | --- |
| Level 1: a distribution as a slow location | In progress | Listed in the sidebar and browsable; "Open terminal here" is not built |
| Git inside the distribution | Idea | Needs its own plan, trust included ([git-plan.md](design/git-plan.md), "Later work") |
| Level 2: an agent in the distribution | Not planned | S6: level 1 looks enough |

### Phase 8: optional

| Feature | State |
| --- | --- |
| Resident mode (tray, hotkey) | Idea (default not decided) |
| Default file manager | Idea (whether it is in scope is open) |
| Split view | Built 2026-12-05 ([dual-pane.md](design/dual-pane.md), plan [dual-pane-plan.md](design/dual-pane-plan.md), steps A–11); step 5b (each pane in its own repository) too; live checks pending; swap later (improvement 5) |
| Single-file preview pane | Idea (doubtful, see improvement 3) |
| Documentation set | Part of phase 4, slice 16 |

### Noted improvements ([improvements.md](design/improvements.md))

| # | Improvement | State |
| --- | --- | --- |
| 1 | Show hidden files as hidden (faded) | Idea |
| 2 | Display modes, per tab; stored per-folder preference | Draft: [display-modes.md](design/display-modes.md); steps in [display-plan.md](design/display-plan.md) |
| 3 | Image thumbnails in the list | Draft, outline only: [display-modes.md](design/display-modes.md) (needs spike S17; depends on 2) |
| 4 | Grouping in big folders | Draft: [display-modes.md](design/display-modes.md), "Grouping" |
| 5 | Dual pane | Built 2026-12-05 with step 5b, live checks pending ([dual-pane-plan.md](design/dual-pane-plan.md)) |
| 6 | Config tool: folders that no longer exist | Designed (entries of `y-plore-folders.xml`, with a folder state: there, not found, cannot be reached): phase 9 of the [y-plore-config plan](../../y-plore-config/docs/design/plan.md) |

### Other plans and follow-ups

| Feature | State | Where |
| --- | --- | --- |
| File list icon size | Draft (D1–D4 open); taken into [display-modes.md](design/display-modes.md) | [icon-size-plan.md](design/icon-size-plan.md) |
| Spike S15 (list views and grouping) | To check: written 2026-11-29, checked without a window; live run left | [spikes.md](spikes.md), "S15" |
| Spike S18 (list of our own) | Done: stage 1 feels good, stage 2 (grid, list) "globally good" (user, 2026-11-30), rename fix approved (2026-12-01); the hand checks were not recorded one by one. Accessibility: S20, compact details only | [spikes.md](spikes.md), "S18" |
| Spike S19 (memory of a light display: today's list against ours) | Done: run by the user 2026-12-01, **memory bar met** (today + 1 MB; within 0.01 MB in a folder); look and feel good, feels faster at 100 000. A light display is required (user, 2026-11-30) | [spikes.md](spikes.md), "S19" |
| Spike S20 (screen readers and our list) | Done: run by the user 2026-12-01, **same content as today's, memory within the bar** (+0.19 MB at most, 100 000 rows walked), Narrator gives the same result. Compact details only: groups and other layouts not tried | [spikes.md](spikes.md), "S20" |
| Spikes S16 (larger pictures), S17 (thumbnails) | Designed (described, not written) | [display-modes.md](design/display-modes.md), "Spikes" |
| `y-code`: a second app for git and development, one repository in each tab, sharing y-plore's UI. The git developer, fetch, pull, stash and commit rows below move there | Draft: written 2026-12-01, to review | [y-code plan](../../y-code/docs/design/plan.md) |
| Git: developer tools, maybe under a feature flag (user, 2026-11-29): differences, stage and unstage a file or part of it, restore, log, help to commit | Idea (later) | git plan, "Later work" |
| Git: last-commit columns | Idea (measure first) | git plan, "Later work" |
| Git: fetch, pull, stash, commit | Idea | Main design, "Git integration" |
| Git: network drives; tip with a folder's counts; cap on kept paths | Not built | git plan |
| Git: notices of `libgit2` and its libraries | To do before a release with the feature | git plan, slice 10 |
| Filter: more glob syntax; globs in quick jump | Idea (to check) | Phase 4, slice 10 |
| Own menu: tooltips on the icon buttons, customization | Designed | Phase 3, slice 5; main design, "Shell interop" |
| Paste: select what was pasted | Not built when phase 3 was written | Phase 3, slice 3 |
| A mark on files cut or copied (not the fade, which looks like a hidden file), and a menu on the list's header (columns shown, git show/hide, fit, reset) | **The mark (N1), its settings `<marks>` (N1b) and the header's menu (N2) built 2026-12-02**, live checks pending; `Shift+F10` on the header not done; our list only; columns kept once in the state file, never per folder; `Esc` cancels a cut | [own-list-plan.md](design/own-list-plan.md), "Noted at the checks" N1, N2 |
| Column view (spike S9) | Idea: spike results good (2026-11-29); wanted in a later phase | [display-modes.md](design/display-modes.md), "Column view" |
| Review of the state file (`y-plore-state.txt`) once the folder looks have left it for `y-plore-folders.xml` | Idea (user, 2026-12-04) | [y-plore-config plan](../../y-plore-config/docs/design/plan.md), D0.2 |
| Listing crate shared with `y-term` | Idea (when `y-term` needs it) | Main design, "Relation to y-term" |

## Documents

| Document | Role |
| --- | --- |
| [Main design](../../docs/design/file-explorer.md) | Why, architecture, spike results. **Its status line and phase list are old** |
| `design/*.md` | One plan per area: decisions, and what was built |
| [development.md](development.md) | How the code is organized, and its rules |
| [user-manual.md](user-manual.md), [configuration.md](configuration.md) | For users. **Git only** so far |
| [spikes.md](spikes.md) | How to run the spikes, and their results |
| [review-2026-12-05.md](review-2026-12-05.md) | A review of the whole app: state, risks, TODO sorted, gaps, new ideas, questions Q1–Q4 |

Status lines known to be out of date:

| Document | It says | Today |
| --- | --- | --- |
| Main design | The app is not built | See this page |
| Phase 1 plan | "Nothing here is built" (introduction) | Done |
| Phase 2 and 3 plans | Live checks pending | Done |
| Phase 4 plan | "draft" (title); `cargo fmt` left in slice 19 | In progress; `fmt` is clean |
| Git plan | "draft" (title) | All 11 slices built |
| `spikes.md` | Several headings "to run" | Several have results |
| `CLAUDE.md` (repository root) | y-plore's phase 1 is in progress | Phase 4 is in progress |

## Keeping this page up to date

Change a state here in the same piece of work that changes it: a slice built,
a check done, an idea noted, a plan written. A new plan gets a row.
