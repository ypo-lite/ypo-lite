# Y-Plore: what is not built

From the former roadmap and the plans. States: **Idea** (noted, not specified), **Draft** (a plan is written, decisions open), **Designed** (decided, nothing built). Other files here: [`tiles.md`](tiles.md), [`display-later.md`](display-later.md) (grouping, thumbnails, column view), [`git.md`](git.md), [`improvements.md`](improvements.md), [`ideas.md`](ideas.md), [`cleanup.md`](cleanup.md), [`live-checks.md`](live-checks.md).

## The first version's documents

README, user manual and configuration reference cover git only (and the settings, display and git in the later manual); a README and the measures of phase 1 again (memory with the sidebar, start-up with a restored session) are left.

## The start page (`new-tab="start"`), later

The first version is simple (the places and recent folders as tiles, drives with their space; `<start-page title icon color>`; a tile's menu removes a recent folder, clears them or stops remembering them). Later: drops onto it, type-ahead, `<start-page sections>`, a scroll bar.

## Small things said "not yet" in the plans

- Tabs: scroll arrows at the ends of a long strip (the list button and the wheel cover it); the pointer leaving the strip with a tab is built, but a second instance handing its tabs to the first is not.
- File operations: tooltips on the context menu's icon buttons, customization of the menu from `y-plore.xml`, the shell menu opening at our menu's place for the keyboard.
- The list's own keys (`Tab`, `Enter`, `F2`…) in `<keys>`.
- `Shift+F10` on the list's header; columns are kept once in the state file, never per folder (improvement 2's stored per-folder preference).
- Hidden files toggle: `Ctrl+H` works, keeping the choice is left. Show hidden files as hidden (faded): improvement 1.
- Windows 10 has not been tried (the frame and the strip use no Mica).

## Shell and platform

| Feature | State | Notes |
| --- | --- | --- |
| Open with | Built, live checks pending | `<open-with>`: own programs, system choice in the menu, no-extension and unknown fallbacks ([design](../docs/design/open-with.md)); settings app: the Open with screen |
| Properties | To check | In the list, breadcrumb and sidebar menus; `Alt+Enter` |
| WSL level 1 | In progress | Listed in the sidebar and browsable; "Open terminal here" is not built |
| Git inside a WSL distribution | Idea | Needs its own plan, trust included ([`git.md`](git.md)) |
| WSL level 2 (an agent in the distribution) | Not planned | Level 1 looks enough (spike S6) |
| Resident mode (tray, hotkey) | Idea | Default not decided |
| Default file manager | Idea | Whether it is in scope is open |
| Single-file preview pane | Idea | Doubtful |
| Listing crate shared with `y-term` | Idea | When `y-term` needs it |

## Other

- **Favourites and shelf shared with Y-View**, favourites in groups, a toolbar of favourites (asked by a user): Idea ([note](../../../../docs/todo/favourites.md)).
- **`y-code`**: a small IDE for git projects, grown out of `y-dit`, using Y-Plore's git and file libraries; the git developer, fetch, pull, stash and commit rows move there ([plan](../../../y-code/docs/todo/plan.md)).
- **Git**: developer tools (differences, stage and unstage, restore, log, help to commit; maybe under a feature flag), last-commit columns, network drives, a tip with a folder's counts, a cap on kept paths, and the notices of `libgit2` and its libraries before a release with the feature.
- **Filter**: more glob syntax; globs in quick jump.
- **Spikes** S16 (larger pictures) and S17 (thumbnails): designed, not written ([`display-later.md`](display-later.md)); S15's live run is left.
- **Review of the state file** (`y-plore-state.txt`) now that folder looks live in `y-plore-folders.xml`.
- **Config tool: folders that no longer exist** (improvement 6).

## The list's columns

More columns (Type, Created, Attributes) and the display chooser's columns come with the new displays; the columns shown are kept once, in the state file, for all windows and folders, never per folder (decided 2026-12-02). Grouping with its screen-reader support has not been tried ([`display-later.md`](display-later.md)).
