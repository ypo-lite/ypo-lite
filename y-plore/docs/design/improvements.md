# y-plore — noted improvements

Ideas to take up later. **None is specified or planned yet**: each needs what
its "The analysis should say" or "Before building" says. Noted by the user on
2026-11-26. "Decided" is what the user said; "What is known" and the open
questions are input to the work, not decisions.

**Rule for all of them (user): y-plore never changes how a folder is displayed
by itself.** Explorer switches to thumbnails when it finds many images in a
folder; we do not want that. How a folder shows is the user's choice only.

## 1. Show which files and folders are hidden

When hidden files and folders are displayed, they should **look hidden**.
Explorer draws their icon faded.

* Today the list shows them like the others once `Ctrl+H` is on (the status
  line only says that hidden files are shown). The go-to box already dims the
  names of hidden folders in its suggestions.
* To check: the list view's *cut* item state (`LVIS_CUT`) draws an icon
  blended, which in an owner-data list would be answered per row
  (`LVM_SETCALLBACKMASK`). Not tried here; verify it in light and dark.

Before building:

* Faded icon only, or the text dimmed too?
* Does it cover system entries too (`Ctrl+H` shows both)?
* Other places: tabs, the sidebar and the folder tree. The tree always leaves
  Windows-hidden folders out of its listings, but shows one that is on the way
  to the current folder or was opened by hand. Dot folders shown by
  `tree-dot-folders="show"` are not hidden for Windows unless they carry the
  attribute.
* How it looks beside a **cut** file (to be moved), which Explorer also draws
  faded.

## 2. Display modes for the file list

We should be able to **change how the list is displayed**. Today there is
only the detailed list. Other modes are wanted, such as **tiles**, maybe with
**bigger icons**.

Decided (user):

* The display is **per tab**.
* We might want a **button that stores how we prefer to see a specific
  folder** (sorting and so on), and a way to **remove** a folder's stored
  preference.
* The **configuration tool** should let the user edit and manage these
  preferences, in particular **purge those of folders or disks that do not
  exist any more**.

What is known:

* The list is a virtual `SysListView32`, which has icon, small icon, list and
  tile views besides details. To check: which of them work well with
  owner-data and the dark theme.
* Bigger icons come from the system image lists of larger sizes. Icons are by
  extension today.
* The column view of spike S9 is another candidate mode; whether to keep it
  is still open (`docs/design/file-explorer.md` at the repository root).
* y-plore has **no configuration tool yet** (y-snap and y-pop have theirs):
  managing the preferences there needs one first.

Before building:

* Which modes, which icon sizes, and what a tile shows.
* What a preference holds: mode, icon size, sort, columns and their widths,
  grouping (4), hidden files shown? (Columns and sort persistence is also
  listed in phase 5.)
* Which wins: what does a tab show when it leaves a folder with a stored
  preference for one without (what it had before, or the default)? When the
  user changes the view in a folder that has one, is the change kept only
  after the button?
* For that folder only, or its subfolders too.
* Where preferences are stored (the state file, `y-plore.xml`, a file of
  their own), who writes it while both the app and the tool are open, and a
  limit on their number. Folder looks are kept per folder too: should the
  tool manage them the same way?
* Purging: a drive taken out, or a share or WSL distribution that does not
  answer, is **not** known to be gone (F5 in the folder tree keeps what is
  open on them for that reason). The tool should tell "gone" from "not
  reachable now" and let the user decide. Drive letters can change.
* A folder renamed or moved: is its preference lost, or does it follow?
* How the mode is chosen (menu, shortcut, `y-plore.xml`).
* Memory per mode, against the targets.

## 3. Image thumbnails in the list

With a **big icon** display (2), an image would show a **thumbnail** of itself.
**Needs analysis and a specification before any implementation work.**

Decided (user):

* The idea is **thumbnails in the listing, not a "peek" feature**.
* A **preview pane is not part of this idea**. Whether we would ever want one
  is not clear: it would use more RAM and need more crates.

What is known (from general knowledge of the formats and of Windows; none of
it tried or measured here):

* **JPEG** helps: many files, camera photos especially, carry a small
  thumbnail in their EXIF data, readable without decoding the image; and the
  format can be decoded directly at a reduced size (1/2, 1/4, 1/8). An
  embedded thumbnail may be too small for the larger icon sizes.
* **PNG** usually has no embedded thumbnail: the whole image has to be
  decoded to scale it down, which is more work and, unless it is scaled row by
  row, needs memory for the full image.
* Windows Imaging Component decodes both and is part of Windows. To check:
  how far it does each of the points above, what it loads into our process,
  and whether any new crate is needed.
* The main design has a rule this changes: *`y-plore` never opens a file to
  show it*; reading file contents is an explicit, asynchronous, cancellable
  feature. Choosing a display with thumbnails could be that explicit choice,
  and the design should then say so. It also rules out the shell's thumbnail
  providers (`IThumbnailProvider`: "Never"), which run other programs' code
  in our process. It allows an optional single-file preview pane (also in
  phase 8).

The analysis should say:

* The formats (JPEG first?), and what shows for the others.
* In which modes and from what icon size.
* What decodes them, in our process or a helper: decoders read untrusted
  files, and what they load stays in memory.
* What it costs (memory, CPU, disk), the size limits, whether only visible
  rows are read, how reading is cancelled, and the cache (in memory only, or
  on disk).
* The EXIF orientation, and an embedded thumbnail that no longer matches an
  edited image.
* Slow places (network, WSL) and files that are only online (cloud sync),
  which reading would download.

## 4. Grouping in big folders

In a big folder, **grouping** the entries in sections would make files easier
to find. Explorer does it for *Downloads*, by date ranges (today, last week,
and so on). **Needs more analysis and specification.**

Decided (user): grouping is **the user's decision**; nothing is guessed.

What is known:

* The listing already has what grouping by name, type, size or date needs:
  nothing more to read from disk.
* Sorting and type-to-filter work on one shown order (`Listing`); sections
  have to work with both.
* To check: whether a virtual list view can show native groups, or the
  headings have to be rows of our own that we draw.

The analysis should say:

* What to group by, and the ranges (for dates: which, in which time zone,
  where a week starts).
* How the user turns it on: for the tab, as part of a folder's stored
  preference (2), or by a rule they set for some folders.
* Whether sections can be folded, and how selection, keyboard moves and
  type-ahead cross them.
* Whether it exists in every display mode (2).
* Its cost on very large folders (100 000 entries).

## 5. Dual pane

A **second section** in the window, with **only the file listing**.
**Specified in [dual-pane.md](dual-pane.md)** (draft, 2026-12-05), which
answers the questions below with proposals to decide.

The goal (user): help **copy and move** files, or keep a specific folder at
hand while working in another. So a "folder" of its own for the second pane
might not be required.

The idea (user):

* **One tab is used as the second pane.**
* The second pane **belongs to a tab**, not to the window: it is shown when
  that tab is. For something that stays whatever the tab, two windows do the
  job.
* Chosen by a right click on a tab (**not the one with the focus**):
  *Display as second panel*.
* A tab takes a **specific colour** when the tab that uses it as its second
  pane has the focus, **and the reverse**: the two tabs of the pair are seen
  as such whichever of them has the focus. The exact colours and states are to
  be designed.
* A tab with two panes **shows both names**, *folderA | folderB*, so it is
  seen to be in two-pane mode.
* **Opening folderB's own tab shows it normally**, in one pane. Its content is
  also the second pane of the tab that took it: the point is to have it
  there for that specific tab. It is a **shared view**: it is one tab seen in
  two places, so what changes in one changes in the other.
* What the second pane shows is **the list of files only**: no folder pane
  (sidebar, tree) and no address bar. **The address bar is for the main pane
  only.**
* We might need more commands, such as ***Move into second pane***: folderB's
  tab is then **hidden** from the strip, and the main tab's menu has entries
  such as ***Split second pane*** and ***Close second pane***. So there would
  be two ways: *display as second panel* (the tab stays) and *move into
  second pane* (it lives in the main tab only).
* A **hidden tab is not lost**: the list of tabs and quick jump still find it,
  and restoring a session brings it back.
* **Long titles**: a **specific icon** for a dual-pane tab and **"..."** in its
  title, with the **details in a tooltip or overlay**.
* The icon may be **the two tabs' icons, very slightly overlapped**, so each
  folder's **custom icon stays**.
* Choosing a **hidden tab** (list of tabs, quick jump) shows **its main tab,
  with the focus on the second pane**.

The **focus pane** (user): with two panes, one of them is the focus pane.

* It has a **border colour** that says it has the focus.
* The **selected items of the other pane have a different background
  colour**, so the two selections are not mixed up.
* What acts on selected items, and the tools to come, act on **those of the
  focus pane**.

What acts on which pane (user):

| What | Acts on |
| --- | --- |
| Navigation (bar, sidebar; see below for the list) | the **main pane** only: otherwise it is too confusing |
| The address bar | the main pane only |
| The sidebar (folder tree included) | the main pane only |
| The filter box | the **focus pane** |
| A toolbar, if one is added | the focus pane |
| The status bar | **both** are shown: two bars, or one split in two sections (to be chosen) |

**Inside the second pane's own list** one can navigate (user): **Enter or a
double-click opens a folder** there, **Backspace goes up**. So a destination
subfolder can be chosen. It is the shared view, so that tab changes too, its
own tab and the title *folderA | folderB* with it. The address bar, the
navigation buttons and the sidebar still act on the main pane only.

What is known:

* The main design lists a *split view* among the optional features (phase 8).
* A window has one list and one listing today. A second pane adds a list, a
  listing, a folder watcher and their memory, while it is shown only.
* The focus pane is not the keyboard focus: typing in the filter box, or
  using the sidebar, must leave it as it is. So the window has to remember
  it.
* Each tab has its own filter today, so the filter box would show the focus
  pane's and change when the focus pane does.

The analysis should say:

* **Displayed** (the tab stays): can one tab be the second pane of several?
  What happens when folderB's tab is closed?
* The shared view is the list: its folder, sort, filter, display mode,
  selection and scroll position follow from it being one view. A window shows
  one tab at a time, so its two places are not on screen together in one
  window. If folderB's own tab is in **another window**, can they be, and
  what then (or is the pair only within one window)?
* **Moved** (the tab is hidden): *Split* presumably gives folderB its own tab
  back, and *Close* closes it; to confirm, with where the tab returns and
  whether *Reopen closed tab* brings it back. What does closing the main tab
  do to the hidden one?
* The menu entries of each way, and whether one can be turned into the other.
* The title: how each name is shortened with "...", what the tooltip says, a
  pinned tab (icon only: room for the two icons?), how the overlapped icons
  look at small sizes and when both are alike, and how the title or icons
  show which pane has the focus.
* How a hidden tab is marked in the list of tabs and quick jump.
* Whether the two panes can be swapped.
* What happens when a tab with two panes is pinned, duplicated, moved or
  dragged to another window.
* With the focus in the second pane, what the other ways of navigating do:
  `Alt+Left`/`Alt+Right` and the mouse's back and forward buttons (the one
  under the pointer?), `Alt+Up`, the go-to box and quick jump by their keys.
  By the rule above they act on the main pane; then the second pane has no
  Back.
* The shortcuts: which follow the focus pane (the file operations, as they act
  on selected items?), which are the main pane's.
* Where *paste*, *new folder* and a drop on empty space go (the focus pane's
  folder, or the pane under the pointer for a drop).
* The focus pane: how it is changed (click, a key), the border and the two
  selection colours in light and dark, and with the window not active.
* The status bar: two bars or two sections, and what each shows in a narrow
  pane.
* Copy and move between the panes: drag and drop between folders exists
  already; perhaps also commands such as *copy to the other pane*, and a key
  to change pane.
* The layout: side by side or one above the other, the divider, a narrow
  window.
* The second pane's display mode (2): it is per tab, so the second pane would
  show its tab's.
* How the session keeps the pairs, and what `restore="pinned"` does with a
  tab hidden in a pinned one.

## 6. Config tool: folders that no longer exist

Noted by the user on 2026-11-28 (`git-plan.md`, G20). The configuration holds
folder paths (git trust entries, favourites and others) that may stop
existing. The future config tool should **list the ones that no longer
exist**, to help clean them up.

What is known:

* As for the stored preferences of (2): a drive taken out, or a share or WSL
  distribution that does not answer, is **not** known to be gone. The tool
  should tell "gone" from "not reachable now" and let the user decide.
* y-plore itself removes no entry on its own.
* A git trust entry left behind **still grants trust** to whatever is later
  put at that path, which is one more reason to list it.

Before building:

* Which paths are covered (settings, and what the state file keeps).
* Whether y-plore should treat a trust entry whose folder was gone and came
  back differently.
