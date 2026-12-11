# y-plore: what is left, sorted

From the product review of 2026-12-05 (no live check was made for it): what to close, what to finish, what is planned and not started, the first version's documents, the gaps for a daily driver, new ideas and the questions for the user. Items marked done by later work may remain; check against the code before taking one up.

## 3. The TODO list, sorted

### 3.1 Close what is open (no new feature)

| # | Item | Where |
| --- | --- | --- |
| 1 | Live checks: phase 4 slices, folder tree, icons, git 3–10, display 3 and 6, N1/N1b/N2, row drop, edge scroll | each plan's check list |
| 2 | `y-plore-config` live pass (11.4) | `apps/y-plore-config/docs/todo/live-checks.md` |
| 3 | Own-list checklist lines not yet run (`--legacy-list` removed 2026-12-05) | `own-list-checks.md` |
| 4 | ~~Remove the spikes, then slice 19 C~~ (built 2026-12-05; the popup menu's new look to check live) | phase 4, slice 19 |
| 5 | Slice 19 B: the long files above | phase 4, slice 19 |
| 6 | Slice 19 D: memory measures (run by the user) | phase 4, slice 19 |
| 7 | Out-of-date status lines (list in the roadmap, plus README and manual rows) | `roadmap.md` |
| 8 | Review of `y-plore-state.txt` now that the looks moved out | config plan D0.2 |

### 3.2 Finish the started features

| Item | Left |
| --- | --- |
| Start page (slice 14) | Drops, type-ahead, `<start-page sections>`, a scroll bar |
| Hidden files toggle | Keep the choice; then improvement 1 (look hidden) |
| Properties | Only via breadcrumb, sidebar, "More options…": add it to the list's menu and `Alt+Enter` |
| Paste | Select what was pasted |
| Header menu | `Shift+F10` on the header |
| Own menu | Tooltips on the icon buttons |
| Git | `libgit2` notices before a release with the feature; network drives, folder-count tip, cap on kept paths |
| WSL level 1 | "Open terminal here" |

### 3.3 Planned, not started

| Item | Plan | Blocking |
| --- | --- | --- |
| Configurable shortcuts `<keys>` (slice 17) | phase 4 plan | Draft; should come before more keys are added |
| Tiles | `tiles.md` | T1–T6 |
| Grouping | to write | own plan |
| Thumbnails | `display-modes.md` | S16, S17 |
| Column view | `display-modes.md` | wanted later |
| Dual pane (improvement 5) | `improvements.md` | specification |
| Open with | main design | designed |
| Resident mode, default file manager | main design | open questions |

### 3.4 First version (slice 16)

The README exists and the manual covers settings, display and git. Missing
from the manual: **tabs and windows, navigation (breadcrumb, go-to box, quick
jump, filter), the sidebar (favourites, shelf, tree), file operations, the
start page, and a full list of keys.** With these, the app can be handed to
someone else. The measures (memory, start time, 100 000 entries) against the
design's targets belong on the same page.

## 4. Gaps for a daily driver

Found by searching the source; each is small next to what is built, and each
is something one reaches for in the first hour of use.

| Gap | Today | Proposal |
| --- | --- | --- |
| **Undo** (`Ctrl+Z`) | Operations go to Explorer's undo stack (`FOF_ALLOWUNDO`), but nothing in y-plore undoes | Our own record of the last jobs (rename, move, copy, new folder, delete to bin) and `Ctrl+Z`; simpler and more predictable than Explorer's stack |
| **New file** | Only new folder | A short `<new-file>` list (`.txt`, `.md`, a few by the user), named in place as for a new folder |
| **Open with** | Designed, not built | As designed |
| **Open terminal / an editor here** | None (WSL's is planned) | See "user commands" in §5: one mechanism covers both |
| **Search below a folder** | Filter covers the current folder; quick jump covers places | See "search" in §5 |
| **A folder's size** | Never computed (by design) | On demand only, see §5 |
| **Copy path** variants | One form | Quoted, forward slashes, WSL `/mnt/c/…`, name only |

## 5. New ideas

Weighed against the rules: never open a file to show it, the UI thread never
touches the disk, nothing runs unless asked. **Fit**: how well it keeps them.

| Idea | What | Value | Cost | Fit |
| --- | --- | --- | --- | --- |
| **User commands** | `<commands>`: a name, a program, arguments with `{path}`, `{selection}`, `{folder}`, a key, where it shows (list menu, folder menu). Covers terminal here, open in an editor, `y-code` here, a diff tool, a script | High | Low–medium | Full: runs only when chosen. Best done with slice 17 (`<keys>`) |
| **Command palette** | `Ctrl+Shift+P`: every shortcut and user command by name, in quick jump's popup | High (discoverability, fewer menus) | Low: quick jump's matcher and popup exist | Full |
| **Search below a folder** | Name globs (the filter's syntax) over a folder's subtree, on a worker, results as a list in a tab (a "search tab"), cancellable, live count in the status bar; can use the folder-tree cache | High | Medium | Full if names only. Contents search: never, or through a user command (`rg`) |
| **Folder size on demand** | A command (and `Space` on a folder?) sums a subtree on a worker, shows it in the size column until the folder changes | Medium | Low–medium | Full: explicit, cancellable |
| **Select by pattern** | `+` / `-` (or a box): select or unselect by glob, as in two-pane managers | Medium | Low (glob code exists) | Full |
| **Batch rename** | Several files selected → `F2` opens a small editor: find/replace, numbering, case, with a preview of the new names before any change; one undo for all | Medium–high | Medium | Full |
| **Copy queue** | Our own progress for long copies (one line in the status bar, a list in a popup), conflicts asked once for all, a notice when done | Medium | High (replaces `IFileOperation`'s dialogs) | Full; keep as idea until the dialogs annoy |
| **Compare two folders** | With dual pane: mark names only on one side, newer on the other, by size and date (no file read) | Medium | Medium, after dual pane | Full |
| **Hash on demand** | In the list menu: SHA-256 of the selected file, copied to the clipboard | Low–medium | Low | Full (explicit read) |
| **Zip as a folder** | Browse a `.zip` read-only, extract by drag | Medium | Medium–high | Partial: it reads a file, but only when opened by the user |
| **Workspaces** | Named sets of tabs (the previous sessions, given a name and kept), opened from quick jump or the start page | Medium | Low: sessions exist | Full |
| **Tab per-folder memory** | A folder always opens in the layout and sort chosen for it the last time | Medium | Already improvement 2 | Full |
| **Suite links** | `y-snap` hotkey to bring y-plore up at a folder; `y-pop` search results opened in y-plore; y-plore's "open in `y-code`" | Medium | Low each | Full |
| **Portable mode** | Settings next to the `.exe` when a marker file is there | Low–medium | Low | Full |

### Proposed order for new work

1. **§3.1 items 1–3** (checks), then the manual of §3.4.
   Nothing new until the "to check" column is mostly "done".
2. **Slice 17 `<keys>` with user commands and the command palette**: one
   piece of work, since all three are about naming and binding commands. It
   fills the terminal/editor gap at once.
3. **The small gaps of §4**: undo, new file, open with, copy path variants,
   properties in the list menu.
4. **Search below a folder** and **folder size on demand**: both explicit
   workers over the subtree; build the walker once.
5. Then the display work already planned (tiles, grouping, thumbnails), and
   dual pane once specified.

## Questions for the user

- **Q1.** Accept the order above, in particular "no new feature before the
  checks"?
- **Q2.** A date (or a condition) to remove `--legacy-list`? **Answered: drop it** (removed 2026-12-05).
- **Q3.** User commands and the command palette: folded into slice 17, or a
  plan of their own?
- **Q4.** Which of §5 go into the roadmap as Idea rows? (Proposal: user
  commands, command palette, search below a folder, folder size, undo, batch
  rename, select by pattern.)
