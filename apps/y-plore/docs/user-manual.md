# Y-Plore — user manual

> **This manual covers the settings, the keys, two panes, git and choosing the display only, for now.** The rest
> of Y-Plore is not written up here yet.
>
> Git support is new: not all of what follows has been checked in the running
> app yet.

All the settings named here are in
[`configuration.md`](configuration.md).

## Settings

The settings are in two files, described in
[`configuration.md`](configuration.md): `y-plore.xml`, which Y-Plore only
reads, and `y-plore-folders.xml`, which it writes as you use it (favourites,
folder looks, where git may run).

The settings app, `y-plore-config.exe`, edits both. Y-Plore opens it, next to
`y-plore.exe`, on the right screen:

| From | Opens |
| --- | --- |
| *Settings…* in the window menu (right-click the title bar), or `Ctrl+,` | the general settings |
| *Manage favourites…* in a place's menu in the sidebar | the favourites |
| *Manage folder looks…* in the same menu | the looks given to folders |
| *Stop remembering folders…* in a recent folder's menu on the start page | the general settings, where `recent keep` is |

The settings app also lists the entries of `y-plore-folders.xml` whose folder
is no longer there (*Missing folders*), telling a folder gone from one on a
disk that is not plugged in, so you can remove the ones gone for good.

Without the settings app, the file is opened in the program Windows gives
`.xml` files, and the status bar says what to change in it. The settings app
saves `y-plore.xml`; Y-Plore sees the file change and takes the new settings
at once, in every window.

If the session (the tabs, the windows' places) cannot be saved, for example on
a full disk or in a read-only folder, the status bar says so, once.

## The buttons at the right of the bar

**⋯** opens a menu of what has no other button: *New window*, *Open second
pane here* (or *Close second pane*), the *Git panel*, and *Exit Y-Plore* (every
window, kept in the session). Each shows its key.

The gear right of it opens the settings app, as `Ctrl+,` and
*Settings…* in the menu of the window's icon do.

## Keys

The keys that work everywhere in the window (not only in the list) can be
changed: on the settings app's **Keys** screen, or with `<keys>` in
`y-plore.xml` ([`configuration.md`](configuration.md#keys) has every action,
its name in the file and its default keys). The menus show the key each
command has now.

| Group | Default keys |
| --- | --- |
| Navigation | the go-to box `Ctrl+L`, `Alt+D`, `F4`; back `Alt+←`, forward `Alt+→`, up `Alt+↑` |
| Tabs | new `Ctrl+T`, close `Ctrl+W`, reopen `Ctrl+Shift+T`; next `Ctrl+Tab` or `Ctrl+PageDown`, previous `Ctrl+Shift+Tab` or `Ctrl+PageUp`; `Ctrl+1` … `Ctrl+8` that tab, `Ctrl+9` the last |
| Window | new window `Ctrl+N`, exit `Ctrl+Shift+Q`, settings `Ctrl+,`, View menu `Alt+V`; next and previous part of the window `F6`, `Shift+F6` |
| Sidebar | shown or hidden `Ctrl+B`, its other view `Ctrl+Shift+E` |
| Folders | favourite `Ctrl+D`, shelf `Ctrl+S`, quick jump `Ctrl+P`, filter `Ctrl+F`, properties `Alt+Enter` |
| Git | git here `Ctrl+G`, the git panel `Ctrl+Shift+G` |
| Two panes | copy and move to the other pane `F7`, `F8`; second pane here `Ctrl+Alt+N`, another tab here `Ctrl+Alt+P`, this tab into another `Ctrl+Alt+O` (see [Two panes](#with-the-keyboard)) |

An action can have several keys, or none. A key given to an action is taken
from the one that had it. A favourite's key (`Alt+1` … by its place, or its
own) never takes one of these. The keys of the list itself (`Tab`, `Enter`,
`F2`, `Del`, `Ctrl+C`…) cannot be changed yet.

## Choosing the display

The **View button**, at the right end of the status bar, says how the tab
shows its folder; its tip gives the size and the spacing, and the sort where
there is no column header to show it. A click on it, or `Alt+V`, opens the
view menu:

| Part | What it does |
| --- | --- |
| Layout | How the items are laid out. *Details*: rows with columns, under a header. *Content*: a full-width row per item, the name large with its type (and git's state) under it, the date and the size labelled at the right. *Grid*: pictures with their names under them, across then down. *List*: small pictures and names, down then across, scrolling sideways |
| Size | How large the pictures are: details 16 to 48, list 16 to 32, content 32 to 64, grid 48 to 256. Also `Ctrl` + the wheel, or `Ctrl` `+` and `Ctrl` `-`, in the list or in the menu. The wheel never changes the layout |
| Spacing | *Compact*: the rows as tight as they have always been. *Normal*: more room between them |
| Sort by | The same as a click on a column's header; the arrow at the end turns the order over |
| Folders first | Checked (the default): the folders are listed before the files, each sorted by the key chosen. Unchecked: folders and files are sorted together. Each tab keeps its own, across restarts; a new tab starts as `folders-first` of `<list>` says |
| Show hidden files | The same as `Ctrl+H` |
| Show git here | The same as `Ctrl+G`: git shown or hidden in this repository, an untrusted one asked about first. Only in a repository, with git on in `y-plore.xml` |

Each choice applies at once and the menu stays open, so you can try them. `Esc`,
a click elsewhere or the button again close it; `Enter` chooses and closes. With
the keyboard: the arrows move, `Tab` too, `Space` chooses.

**Each tab keeps its own display**, also after a restart and when it is moved
to another window. A folder opened in a new tab from the list (middle click,
`Ctrl+Enter`) starts as its tab is shown. A new tab (`Ctrl+T`, a new window)
starts as `<list layout size spacing>` says in `y-plore.xml` (by default
compact details at 16). Each layout keeps its own size: going to another and
back finds it again. Moving to another folder keeps the display: Y-Plore never changes it
by itself.

**In the list**, the items go down then across, in columns as wide as the
longest name of the folder (up to a limit; a longer one is cut, its tip shows
it). Up and down go through the items in order, left and right a column
over; the wheel scrolls sideways, a column a notch; files dragged to the left
or right edge scroll it that way.

**In content**, the rows behave as in details (the arrows, clicks, a
rectangle from below the last row); there is no header, so the sort is chosen
in the view menu.

**In the grid**, the arrows go both ways; up and down keep the column you
were in. A click on a picture or a name picks the item; a press anywhere else,
even inside a cell, starts a rectangle. A name is written on two lines at most:
hover over it for the whole name; the selected item's opens whole, over the
cells below it. There is no header, so the sort is chosen in
the view menu. The rename box is centred on the name, on one line (a long name
scrolls in it).

## The start page

**Start page**, first under *This PC* in the sidebar's Places, shows the start
page in the current tab (`Back` returns to the folder). A middle click opens it
in a new tab; its right-click menu also offers a new window.

There the bar reads *Start page*, and the go-to box opens empty: a name typed
without a path is looked for in your home folder.

## Arranging Places

Right-click a heading of Places (*Favourites*, *This PC*, *WSL*, *Shelf*):
*Move up*, *Move down*, *Hide this group*, *Show everything*, *Places
settings…*. Right-clicking *Start page*, *Home*, *Desktop*, *Documents* or
*Downloads* also offers to hide that entry. The drives can be hidden, all
together, on the settings app's **Places** screen, where everything hidden is
switched back on.

A folder that is a favourite is not listed under *This PC* too. The start page
shows the same groups, in the same order.

## Two panes

A tab can show **a second tab beside it**: two lists side by side, for
copying and moving between two folders. The second pane *is* that other tab,
shown in another place: what it shows (a folder, or the start page), its
history, its sort and its display are that tab's own.

Two panes are **off by default**: switch them on with `<second-pane
enabled="yes"/>` in `y-plore.xml`, or *Two panes* on the settings app's File
list screen. Switched off again, every pair is split into two tabs.

### Making a pair

Right-click a tab:

| On | Entry | What it does |
| --- | --- | --- |
| Another tab | **Display as second pane** | That tab shows beside the current one, and stays in the strip |
| Another tab | **Move into second pane** | The same, and it leaves the strip: it lives in the current tab |
| The current tab | **Open second pane here** | A second pane on the same folder |
| The current tab, with a pair | **Show / Hide second pane's tab** | Puts its tab back in the strip, or takes it out |
| | **Split into two tabs** | The pair ends; both are tabs again |
| | **Close second pane** | The pair ends; the second pane's tab closes |

**Open in second pane**, in the right-click menu of one folder of the list,
opens it there (and makes the pair if there was none).

A tab has one second pane at most, and a tab shown as another's second pane
has none of its own.

### With the keyboard

| Keys | What it does |
| --- | --- |
| `Ctrl+Alt+N` | *Open second pane here*, on the tab shown |
| `Ctrl+Alt+P` | **Another tab here**: pick a tab to show in this tab's second pane |
| `Ctrl+Alt+O` | **This tab into another**: pick a tab whose second pane shows this one |

The last two open **the tab picker**: quick jump's box, listing only this
window's tabs that can make a pair with this one (not a tab that already has
a second pane or is one). Type to narrow the list, then **`Enter`** to
*display* the tab (it stays in the strip) or **`Alt+Enter`** to *move it in*
(it leaves the strip); `Esc` gives up. The pair then shows, with both panes.

*Split into two tabs*, *Close second pane* and the *Second pane* button have
no key, but can be given one (see [Keys](#keys)). With two panes off, these
keys only say so in the status bar.

### Working with two panes

- **The focus pane** has an accent border: the selection commands, the
  filter box and the View button act on it. A click in a pane, **`Tab`** in a
  list, or **`F6`** makes the other one the focus pane. The other pane's
  selection is greyed.
- Each pane works on its own folder: `Enter`, a double click, `Backspace`,
  `F5`, `F2`, `Del`, `Ctrl+C`/`X`/`V`, `Ctrl+Shift+N`, its right-click menu,
  sorting by its column headers. The **mouse's back and forward buttons** act
  on the pane under the pointer.
- The address bar, the sidebar, the back/forward/up buttons, `Alt+←`/`→`,
  the favourites and the git panel are the **main pane's**.
- **Git** is read in each pane, which may be in another repository: each has
  its badges and its status text. **`Ctrl+G`**, the menu's git entries and
  *Show git here* act on the **focus pane's** repository: click in the second
  pane, then `Ctrl+G`, to trust or show the repository it is in.
- **`F7`** and **`F8`** copy and move to the other pane (see below).
- **The divider** between the panes is dragged; a double click puts it back
  in the middle. Each pair keeps its own.
- **The status bar** has a part for each pane; the focus pane's is bright, and
  takes the messages.
- **In the strip**, the tab reads *folderA | folderB*, with both icons (the
  focus pane's in front); its tooltip has both paths. The other tab of the
  pair, when it is in the strip, is tinted with the accent colour.
- A second pane that left the strip is still in the **list of tabs** (the
  chevron) and in **quick jump**, right under its tab, as *in second pane of
  …*: choosing it shows the pair, with the focus on the second pane.
- **The *Second pane* button** of the navbar, next to the sidebar's, hides
  and shows the second pane; the pair stays, and keeps that choice.
- **The address bar and the buttons** follow the pane that has the focus:
  click in the second pane and the path, ◀ ▶ ↑ and the sidebar are its.
  `<second-pane address-bar>` (or *Two panes* in the settings app) can make
  them follow the first pane always (`main`), or show both paths in the bar
  (`split`): the focused pane's in full, the other's shortened (`C:\…\src`),
  a click on it gives it the focus and opens its path for editing, and hovering it shows the whole path. `address-min` sets the least share of the bar it keeps.
- **A narrow window** hides the sidebar first, then the second pane, and
  brings them back when it is wide again. `<second-pane narrow>` in
  `y-plore.xml` (or *Two panes* in the settings app) chooses what gives way.

Pairs come back after a restart, and travel with a tab dragged to another
window when the second pane had left the strip.

## Opening files with your own program

By default a file opens with the program Windows has for it. `<open-with>` in
`y-plore.xml` changes that: a program for some extensions, one for files
**without an extension**, and one for **extensions Windows has no program for**
— so `y-dit` can open many files. Before opening one of the last two, y-plore
asks: **Open**, **Choose program…** (Windows' own list) or **Cancel**; the
question is turned off with `confirm="no"`.

When a program of yours applies to a file, its right-click menu says **Open
with y-dit** (the program's name) and has **Open with system choice** under
it: the program Windows has for it. If the program cannot be started, the
status bar says so and nothing else opens. The settings are in the
[configuration reference](configuration.md#open-with).

A file is opened by a short-lived second y-plore, so that what Windows loads
to do it does not stay in the explorer. [`launch`](configuration.md#open-with)
on `<open-with>` changes that.

With **several files selected**, Enter and *Open* open them all, if they all
open the same way (one kind of file, or one of your program lines); otherwise
nothing opens and the status bar says so. Above 5 windows (`ask-above` in
`<open-with>`), y-plore asks first. A double-click still opens only the row you
clicked.

## Copying and moving

A paste (`Ctrl+V`) or a drop on the list's empty part **selects what arrived**
once it is there, including a copy Windows renamed because you kept both
(*notes (2).txt*). If you cancel partway, what arrived before is selected. A
drop on a folder selects nothing: the items are not in the list. The keyboard
stays where it was.

With two panes, **`F7`** copies the selection into the other pane's folder,
and **`F8`** moves it there. The right-click menu of a selection has the same,
as **Copy to other pane** and **Move to other pane**. The other pane selects
what arrived; the keyboard stays in the pane you were in. Nothing happens if
the other pane shows the start page; if both panes show the same folder, the
status bar says so.

A window closed while a copy, a move or a delete is running goes from the
screen at once, but y-plore goes on until the work is done, then closes. If
it was the only window, starting y-plore again brings it back.

Deleting to the Recycle Bin what Windows cannot recycle (on a network share
or many removable drives, or too large for the bin) asks once more, in
Windows' own words, before it is deleted for good. This holds with the
confirmation turned off too.

## Properties

**Properties** in the right-click menu opens Windows' own dialog: for the
selected item or items (their total size and shared attributes), or for the
folder shown when you right-click its empty part. `Alt+Enter` does the same for
the selection (or the folder) of the pane in use; you can give it another key.

## Git

Y-Plore shows the state of a git repository: which files changed, in the list
and in a panel. **It only reads**: it does not stage, commit or restore, and it
writes nothing into your repositories.

### What you need

* **Git 2.38 or later**, found in your `PATH` (or named by `program`). A
  build made with the `libgit2` feature can read a status without Git: see
  [Without Git](#without-git).
* A repository on a **local drive**. Network shares, mapped drives and WSL
  folders show no git.

### Switching it on

Git is off until you switch it on, in `y-plore.xml`:

```xml
<git enabled="yes"/>
```

If your file already has a `<git>` element, change that one: keep what is
inside it. The change applies as soon as you save.

`y-plore.xml` is the one given with `--config`, else the one next to the
program, else `%APPDATA%\Ypo-Lite\y-plore.xml`.

### Trusting a repository

**Why:** reading a git status can run programs that the repository's own
configuration names. A folder unpacked from an archive can carry such a
configuration. So Y-Plore reads **no** repository until you say you trust it.

In a repository that is not trusted, the status bar says
`git repository · Ctrl+G`.

1. Press **`Ctrl+G`**, or right-click the empty part of the list and choose
   **Git: trust this repository…**.
2. Y-Plore looks at the repository's configuration (this runs nothing) and
   tells you what it found.
3. Choose **This repository only** or, when it is offered, a parent folder
   **and all its subfolders**.
4. **Show Git here by default** is ticked: untick it to see git there only
   when you ask.
5. Click **Trust**. **Cancel** is the default button, so `Enter` never trusts.

What the dialog may say:

| It says | What it means |
| --- | --- |
| Nothing that needs your confirmation was found | **This does not prove the repository is safe** |
| Git can run this program when the status is read | **Trusting accepts that the program runs**, and whatever it does later: Y-Plore does not notice a change inside a script it names |
| Git reads this, outside the repository | Usual for a linked worktree, or a submodule opened by itself |
| Also set, for other Git commands | Programs your own `git` may run for other commands. Y-Plore does not run them |
| This cannot be checked, so it cannot be accepted | The repository cannot be trusted as it is |

**Trust** is also not offered when there are too many items to show, or one is
too long to show whole: nobody should accept what they were not shown.

Trusting a parent folder is offered only when nothing needs your
confirmation. It never accepts anything on behalf of the repositories under it:
each one that asks for something is asked about on its own.

**If a trusted repository's configuration later asks for something new**, git
stops there: the status bar says it is blocked. Press `Ctrl+G` to see what, and
decide again.

**What the check does not cover:** your own global and system git
configuration (it is yours), hook scripts in `.git\hooks`, and anything git may
do that the check does not know of. Trust only what you would run `git status`
in yourself.

To take trust away: right-click the empty part of the list, **Git: remove
trust**.

Your answers are kept in `y-plore-folders.xml`, next to `y-plore.xml` (see
the [configuration reference](configuration.md#y-plore-foldersxml)).

### Showing and hiding

| To | Do |
| --- | --- |
| Show or hide git in this repository | `Ctrl+G`, **Git: show** / **Git: hide** in the menu, or **Show git here** in the view menu. It lasts until Y-Plore closes, in every window |
| Change what happens next time | **Git: show by default here** / **hide by default here** |

The menu is the one of the list's empty part. A **right click on the list's
column titles** offers the same show / hide, and also:

| To | Do |
| --- | --- |
| Hide or show the Git column (and Modified, Size) | Click it in that menu; ticked when shown. The choice is the same in every window and every folder, and kept for the next start. Name is always shown |
| See the Git column in words instead of symbols | **Git column: words** (back with **symbols**). Until Y-Plore closes; `<git status-text>` in `y-plore.xml` sets it for good |
| Size a column, or all of them, to what they show | **Size "…" to fit**, **Size all columns to fit** |
| Put the columns back as at first | **Reset columns**: widths, order, all shown |

When git is off in `y-plore.xml` that menu says so.

### In the file list

Git shows only inside a trusted repository that is shown. A folder that merely
*holds* repositories shows nothing about them.

**Badges** on the icons, and a **Git column** with the same symbols:

| Symbol | Colour | Meaning |
| --- | --- | --- |
| Triangle | red | Conflict |
| Minus | red | Deleted |
| Dot | orange | Modified |
| Ring | blue | Renamed |
| Check mark | green | Staged (changed or new) |
| Question mark | teal | Untracked: git does not know it yet |
| Ring | grey | Ignored (only with `ignored="yes"`) |

* The **column** has two places: **left, staged; right, not staged**. A file
  staged and then changed again has both.
* The **badge** shows one state: the most urgent.
* A **folder** shows the most urgent state of what is inside it.
* Click the column's title to **sort** by it: the most urgent first. Outside a
  repository the tab is sorted by name, and takes this sort back when you
  return.
* The tip of a **renamed** file says what it was called.

Shapes, colours, icons and words in place of symbols are
[settings](configuration.md#how-the-states-look).

**The status bar** shows the branch, how far it is ahead (`↑`) and behind (`↓`)
its upstream, and counts: `main ↑1 · 2 staged · 3 modified · 2 untracked`, or
`main · clean`.

### Deleted files and folders

What git says was deleted, and is no longer in the folder, still has a row:
its name struck through and dimmed, with no size or date. The status bar counts
these apart.

* **It is not on disk.** Opening, copying, cutting, renaming, deleting and
  dragging leave it out, also when you select it with real files.
* You can copy its **path as text** (`Ctrl+Shift+C`, or **Copy as path** in its
  menu).
* You cannot go into a deleted folder; the panel lists the files deleted in it.

### The git panel

**`Ctrl+Shift+G`** opens and closes a panel at the right. It lists the changes
of the **whole repository**, whatever folder you are in, in four sections:
**Conflicts**, **Staged**, **Changes** (not staged) and **Untracked**. A file
staged and changed again is in two of them.

| To | Do |
| --- | --- |
| Fold or unfold a section | Click its title; or `Enter`, `←`, `→` on it |
| Go from a file to its section's title | `←` |
| Go to a file's folder and select it | `Enter` or double-click. For a deleted file, the nearest folder that is still there |
| Copy a file's full path | `Ctrl+C`, or right-click, **Copy path** |
| Read the status again | `F5`, or the arrow button |
| Go back to the file list | `Esc` |
| Move between the parts of the window | `F6`, `Shift+F6` |
| Change its width | Drag its left edge |
| Close it | `Ctrl+Shift+G`, or its cross |

Each window remembers whether its panel is open, and how wide. The panel hides
when the window is too narrow for it. Which sections are folded is not
remembered once Y-Plore closes.

### When it refreshes

While git is shown, Y-Plore **watches the whole repository**: edits deep down
in it, and what you do with git in a terminal, show by themselves.

* It waits for changes to pause (half a second), or at most 5 seconds when they
  never do. A repository that is slow to read is read less often while it keeps
  changing, up to about a minute apart.
* Coming back to the window reads again what is more than 2 seconds old.
* `F5` reads again now.
* Your **global** git configuration, and files outside the repository, are not
  watched.

If git takes too long (10 seconds, see `timeout`), Y-Plore stops it and says
so. It then reads that repository only when you press `F5` or move between its
folders, until a read succeeds.

### Without Git

Only in a Y-Plore **built with the `libgit2` feature** (the normal build has
none: [how to build it](development.md#the-libgit2-feature)). It then reads a
status itself when no Git is found, and the status bar ends with
`read by libgit2`. It asks for the same trust, and runs no program.

It does **not** do all that Git does:

* a file kept through an external filter, such as **Git LFS**, may show as
  modified when it is not;
* some repositories are **much slower** to read than with Git;
* some newer kinds of repository may not be readable;
* it cannot be stopped when it takes too long: Y-Plore stops waiting for it;
* without any Git installed there is none of Git's system settings, so line
  endings may make files look modified (not tried).

A Git that is installed but fails, or a wrong `program`, shows its error: the
fallback does not take its place.

### Troubleshooting

| You see | What to do |
| --- | --- |
| Nothing of git anywhere | Is `enabled="yes"`? Is the folder on a local drive? |
| `git repository · Ctrl+G` | The repository is not trusted, or git is hidden there: press `Ctrl+G` |
| `git blocked: its configuration needs your confirmation` | Press `Ctrl+G` to see what it asks for |
| `git: git.exe was not found in the PATH` | Install Git, or set `program` to its full path |
| `git: … is not there (<git program>)` | Correct `program`, or remove it |
| `git: git … is too old` | Install Git 2.38 or later |
| `git: git took more than … s` | Raise `timeout`, then press `F5` |
| `git: libgit2 is not built into this y-plore` | Remove `engine="libgit2"`, or build with the feature |
| A message from git about *dubious ownership* | Git's own protection for folders owned by another user. The status bar shows the first line only: run `git status` there in a terminal to read what Git proposes |
| The app does not save your trust, and says what is wrong in `y-plore-folders.xml` | Fix that line of the file: neither Y-Plore nor Y-Plore-config changes a file with a mistake in it |
| No panel with `Ctrl+Shift+G` | The status bar says why: git is off, `view="list"`, or the window is too narrow |

### Not there yet

* Staging, unstaging, committing, restoring.
* Seeing what changed in a file, or what a deleted file held.
* Columns about each file's last commit.
* Git in WSL, and on network drives.
* A folder's counts in a tip; a mark for unchanged files.
