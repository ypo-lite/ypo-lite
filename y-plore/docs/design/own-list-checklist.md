# The own list — the gate (step 8): the checklist

Status: **the gate is passed** (user, 2026-12-02: daily use, the feeling is good,
memory nearly identical); ours is now the default, and today's list with
`--legacy-list` was removed on 2026-12-05. The lines not filled in stay as live
checks of ours (plain `y-plore`); "today's" can no longer be run. Was: ready to fill
in (2026-12-02). Part of
[own-list-plan.md](own-list-plan.md), step 8. The question it answers: *can our
list become y-plore's list?* The plan says: **done when you say so.**

## How to use it

Two lists, one build: today's is `y-plore`, ours is `y-plore --own-list` (a
process of its own each, so both can be open together). **Do each line with
both and write what you saw**, in the two columns:

| Write | Meaning |
| --- | --- |
| `ok` | as it should be |
| `differs` | ours is not as today's: say how in *Notes* |
| `today's too` | the fault is in today's list as well (several checks of the earlier phases were never run, so this happens): it is **not** a reason to refuse ours |
| `-` | not tried |

**Done when:** every line is `ok` or `today's too`, or what differs is written
down and accepted. A `differs` you do not accept is a fix, or a new decision on
V26 (one list or two).

## 0. Set up

Build once, release (the size-optimized profile the app ships with):

```text
cargo build -p y-plore --release
```

Run it from `target\release`. **Folders:**

| Folder | For | Made how |
| --- | --- | --- |
| `C:\Windows\System32` | a big folder, programs, scroll | already there |
| A folder of **copies** | everything that changes files | make it, **never real files** |
| A git repository of yours, with changed, new, staged, deleted and renamed files | the git column | yours |
| A folder with **100 000 entries** | speed and memory | `scripts\y-plore-gate\make-big-folder.ps1 <where>` (a minute or two; **it writes 100 000 empty files**; delete it after) |
| A folder with some programs and shortcuts (`.exe`, `.lnk`, `.ico`) | own icons | yours |

## 1. Browsing and selecting

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 1.1 | Open a folder: rows come as it is read; the status line counts | | | |
| 1.2 | `C:\Windows\System32`: scroll with the wheel, the bar, `PgUp`/`PgDn`, `Home`/`End`, the bar's thumb dragged: smooth, no stall | | | |
| 1.3 | Click, `Ctrl`+click, `Shift`+click, `Ctrl+A`, `Ctrl+Space`, arrows with and without `Shift`/`Ctrl` | | | |
| 1.4 | Type letters: the list jumps to the name; a pause starts again; a space first does nothing | | | |
| 1.5 | `Enter` and a double click open a folder and a file; `Backspace` goes up; `F5` reads again; `Ctrl+H` shows/hides hidden; `Esc` clears the filter | | | |
| 1.6 | Click each header: sorts, the arrow is on it, a second click reverses; files selected **stay the same files** | | | |
| 1.7 | Filter (`Ctrl+F`) with files selected, then `Ctrl+H`, then `F5`: selection and place kept as today's | | | |
| 1.8 | Tabs: select, scroll, change tab and back; **restart**: the place and the selection come back | | | |
| 1.9 | Two windows on different folders | | | |
| 1.10 | The status line: count and size of the selection (several, one, a folder only) | | | |

## 2. Acting on files (in the folder of copies)

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 2.1 | `Ctrl+C` / `Ctrl+V` one file, several, a folder; in Explorer too, both ways | | | |
| 2.2 | `Ctrl+X` / `Ctrl+V` moves once; a second paste has nothing | | | |
| 2.3 | `Ctrl+Shift+C`: the paths as text, one a line | | | |
| 2.4 | `Delete` (Recycle Bin) and `Shift+Delete`, one and several, after a sort, with a filter on: **exactly the files highlighted go** | | | |
| 2.5 | `Delete` while files change in the folder (copy a big file in at the same time) | | | |
| 2.6 | `Ctrl+Enter` and `Ctrl+Shift+Enter` on selected folders: tabs | | | |
| 2.7 | Right click: on a selected row (selection stays), on another (it becomes the selection), on nothing (about the folder); `Shift+F10` and the menu key open under the focused row | | | |
| 2.8 | Right click while a menu is open elsewhere: the menu moves there, the selection follows | | | |
| 2.9 | Middle click on a folder: a background tab | | | |
| 2.10 | Every entry of the menu does what its key does; "More options…" | | | |

## 3. Names

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 3.1 | `F2`: the box is on the name, its first letter where the name's was; the name but for `.ext` selected | | | |
| 3.2 | Enter renames; Esc cancels; a click elsewhere renames | | | |
| 3.3 | Each refused name: taken (also other capitals), empty, with `\ / : * ? " < > \|`, ends with a dot or a space: the **tip** and where it shows | | | |
| 3.4 | A long name: the box grows as typed and stays in the column | | | |
| 3.5 | `Ctrl+Shift+N`: the folder is named at once, selected; Esc leaves it as it is | | | |
| 3.6 | A second slow click on the selected name renames; a double click opens; a click on the date does neither | | | |
| 3.7 | A file changing in the folder while the box is open (no refresh under it; the name typed is kept) | | | |
| 3.8 | Scroll away while the box is open: it goes without renaming | | | |

## 4. The mouse

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 4.1 | Press on one of several selected files and release: only it stays | | | |
| 4.2 | Drag several selected files to Explorer, another y-plore window, a tab of the same window: the right files arrive; `Shift` moves, `Ctrl` copies | | | |
| 4.3 | Drag files in from Explorer into the list | | | |
| 4.4 | Rectangle: from under the rows, from the right of the columns; with `Ctrl` it adds | | | |
| 4.5 | Rectangle past the top and the bottom: the list scrolls, faster the further | | | |
| 4.6 | The look of the rectangle (colour, border) | | | |
| 4.7 | Hover: the row under the pointer | | | |

## 5. Pictures

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 5.1 | A folder with programs and shortcuts: the type's icon at once, then each file's own | | | |
| 5.2 | A fast scroll through `System32`: no stall; where it stops, the icons come | | | |
| 5.3 | Back and forth between two folders: icons at once within a minute | | | |
| 5.4 | Folder looks (a favourite with a glyph and colour); the glyph style | | | |
| 5.5 | Selection, hover and not-focused selection, light and dark | | | |

## 6. Git (a repository of yours)

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 6.1 | The git column after the name; each state on each side: modified, staged then modified, new, deleted, renamed, conflict | | | |
| 6.2 | Each `<git>` setting: symbols, words, no column, badges on the icons, name colours | | | |
| 6.3 | Deleted rows: struck through and faded, both ways; alone and with others selected; `Delete`, copy and a drag **never act on them** | | | |
| 6.4 | Sort by the git column; the sort when the column goes (back to the name) | | | |
| 6.5 | The tip of a renamed file: *Renamed from …* | | | |
| 6.6 | A file changed in the repository while shown: the column follows | | | |

## 7. Columns and the window

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 7.1 | Drag a divider; the width stays when git comes and goes | | | |
| 7.2 | Drag a column to another place; **try the name**; try to drop one before it; git is after the name when it comes | | | |
| 7.3 | Double click a divider: the width it makes (today's measures all rows?) | | | |
| 7.4 | A narrow window: the bar under the rows, the header goes with the columns; the sideways wheel and touchpad | | | |
| 7.5 | Tips: a long name cut off by its column shows all of it; a name that fits shows none | | | |
| 7.6 | Light, dark: the header, its text, the scroll bars, the box, the tips | | | |
| 7.7 | **High contrast** (a high contrast theme): the selection, the text on it, the window | | | |
| 7.8 | 100 %, 150 %, 200 %, and a window dragged between two screens of different scaling | | | |
| 7.9 | A touchpad: scrolling both ways, smooth | | | |
| 7.10 | N2, ours only: right click the header. Name ticked and greyed; hide Size, then Modified: gone in **every window**, still gone after a restart (`hide-column` in `y-plore-state.txt`); shown again at its old width and place | — | | |
| 7.11 | N2 in a repository: Git ticked and hideable (stays hidden when you leave and come back); **Git column: words / symbols**; **Git: hide** = `Ctrl+G`. With `<git enabled="no">`: the menu says git is off | — | | |
| 7.12 | N2: **Size "…" to fit** on the column clicked (and from the empty part of the header: no such entry); **Size all columns to fit**; **Reset columns** brings back widths, order and every column | — | | |
| 7.13 | Drag files from Explorer, then from the list itself, and hold them near the bottom, then the top: the rows scroll after a short wait, faster nearer the border; the folder row under the pointer is lit as they pass; crossing the top edge on the way in does not scroll | | | |

## 8. Screen readers (Narrator, the whole list of S20)

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 8.1 | Focus the list: it says the list and the row; arrows move and say each name | | | |
| 8.2 | Select several: what it says of the selection | | | |
| 8.3 | Sort, filter, change folder: it says what changed and where it is | | | |
| 8.4 | A quiet refresh (a file appears in the folder): **not noisier than today's** | | | |
| 8.5 | The columns: its table reading (name, modified, size; **git in words**) | | | |
| 8.6 | The rename box: it reads the name, and what is typed | | | |
| 8.7 | Two windows, one closed while Narrator is on it | | | |
| 8.8 | Select everything in `System32` and in the 100 000 folder with Narrator on: it does not hang | | | |

## 9. What the earlier phases left to check, for the list

These were never run for today's list either; a fault is probably `today's too`.
Phase 3's file operations are lines 2.x and 3.x above; the rest:

| # | Check | Today's | Ours | Notes |
| --- | --- | --- | --- | --- |
| 9.1 | Type-to-filter with `*` and `?` (`*.md`, `.md`, `report*2026`, `m?`): the list narrows, the status line counts, a filter that matches nothing says *0 of N shown* | | | |
| 9.2 | Two tabs with different filters, switching back and forth; a folder opened drops the filter | | | |
| 9.3 | Session: close and restart: windows, tabs, **selection and scroll** | | | |
| 9.4 | Hidden files: `Ctrl+H` with files selected, with a filter, after a refresh | | | |
| 9.5 | The watcher: the folder read again quietly (selection and place kept), waiting while a name is edited | | | |
| 9.6 | Git, while y-plore is open: your own git commands never fail on the index lock | | | |
| 9.7 | Git off, a wrong `program`, git not installed: the list works, no column | | | |

## 10. Memory (`--stats`)

Run **each list alone**, one after the other, on the **same** folder. The
number is `private WS` at the end of the status line. (The log, `y-plore.log`
next to the program, has the same in bytes, and the timings; **copy it away
after each run**: every run writes the same file.)

```text
target\release\y-plore.exe <folder> --stats
target\release\y-plore.exe <folder> --stats --own-list
```

The bar (plan, rule 2): **at most 1 MB more than today's** in an ordinary
folder; 100 000 entries are judged apart. Targets of the design: **under about
10 MB** with one window and three tabs over ordinary folders.

| Folder | Moment | Today's `private WS` | Ours | Difference |
| --- | --- | --- | --- | --- |
| An ordinary folder | At start (the window just shown) | | | |
| | After the folder has listed | | | |
| | After scrolling through all of it | | | |
| | After `F9` (trims what start-up left) | | | |
| `C:\Windows\System32` | After listing | | | |
| | After scrolling through all of it (own icons) | | | |
| | After `F9` | | | |
| A repository, git on | After listing and after `F9` | | | |
| 100 000 entries | After listing | | | |
| | After scrolling to the end and back | | | |
| | After `Ctrl+A` | | | |
| | After `F9` | | | |
| One window, **three tabs** over ordinary folders | After `F9` | | | |
| **Three windows**, a folder each | After `F9` | | | |

## 11. Speed

From `y-plore.log` (the `list dir=…` lines: `first_rows_ms`, `shown_ms`), and by
eye for the rest. Targets of the design: **window shown → first rows under
100 ms** (warm start); **100 000 entries listed, sorted and scrollable in a few
hundred ms**, the first screenful before the end; **the UI never touches the
disk** (a slow drive or share says *loading…*, never freezes).

| What | Target | Today's | Ours |
| --- | --- | --- | --- |
| Window shown → first rows (warm start), an ordinary folder | < 100 ms | | |
| 100 000 entries: first rows | before the end | | |
| 100 000 entries: shown, sorted | a few hundred ms | | |
| 100 000 entries: scrolling, `Ctrl+A`, a sort click | feels instant | | |
| A sleeping drive or a network share: the window stays alive | never frozen | | |

## 12. Using it every day

Use `y-plore --own-list` for your ordinary work **for as long as you want**. Write
down each thing that bothers you, as it happens:

| Date | What happened | Today's too? | Fixed |
| --- | --- | --- | --- |
| | | | |

## The decision

| | |
| --- | --- |
| Lines `differs`, not accepted | |
| What was found and is to be fixed | |
| Memory within the bar | yes / no |
| Narrator as good as today's | yes / no |
| **Ours becomes the default** (step 9) | **yes, 2026-12-02** (user: "the feeling is good", memory nearly identical) |
