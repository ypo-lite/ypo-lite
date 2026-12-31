# Y-Plore — configuration reference

Every element of `y-plore.xml` and of `y-plore-folders.xml`. The shipped
[`rsc/y-plore.xml`](../rsc/y-plore.xml) writes every setting at its default,
with the same explanations as comments: as shipped it changes nothing, and a
setting deleted takes its default again.

The settings app, `y-plore-config`, edits both files (its
[manual](../../y-plore-config/docs/user-manual.md) follows the same order). How
to use git is in the [user manual](user-manual.md).

## Two files

| File | Holds | Written by |
| --- | --- | --- |
| `y-plore.xml` | the settings: how Y-Plore behaves and looks | you, or y-plore-config. **Never by Y-Plore** |
| `y-plore-folders.xml` | what is said about given folders: the [favourites](#favourites), the [looks](#looks) given to folders, [where git may run](#git-trust--where-git-may-run), how [Places](#places--the-sidebars-groups) is arranged | Y-Plore (`Ctrl+D`, *Folder look…*, the git dialog) and Y-Plore-config, each change at once |

`y-plore.xml` is the one given with `--config <path>`; else the one next to
the program; else `%APPDATA%\Ypo-Lite\y-plore.xml`. `y-plore-folders.xml` is
next to it. Both are read again whenever they change.

A `y-plore.xml` that cannot be read as XML changes nothing while Y-Plore runs;
at start, the defaults apply. A value that is not understood is reported and
ignored: the default stays (`program` has rules of its own, below).

## Behaviour

### `<operations>`

```xml
<operations confirm-delete="yes" confirm-permanent-delete="yes"/>
```

| Attribute | Values | Default |
| --- | --- | --- |
| `confirm-delete` | ask before *Delete* (to the Recycle Bin): `yes`, `no` | `yes` |
| `confirm-permanent-delete` | ask before *Shift+Delete* (for good): `yes`, `no` | `yes` |

### `<instance>`

Where a folder opens when Y-Plore is started again while it runs.

| `open` | |
| --- | --- |
| `auto` (default) | a new tab if there is one window, else a new window |
| `tab` | a new tab of the window used last |
| `window` | a new window |

### `<session>` — read at start

| Attribute | Values | Default |
| --- | --- | --- |
| `restore` | what a start without a folder brings back: `yes` (every window and tab), `pinned` (the pinned tabs only), `no` (a new window) | `yes` |
| `tree` | `yes`: each tab's open folders of the tree come back too | `no` |

### `<recent>`

`keep`: how many recent folders are remembered (quick jump, the start page),
0 to 1000; default 50. `0` remembers none and forgets those remembered at
once. *Stop remembering folders…* on the start page opens the settings app
here. One folder is forgotten with its menu on the start page, or
`Shift+Delete` in quick jump.

## Tabs

### `<tabs>`

| Attribute | Values | Default |
| --- | --- | --- |
| `new-tab` | where `Ctrl+T` and the + button open: `same-folder` (the current tab's folder), `home` (your user folder), `start` (the start page), or a path (`D:\Work`; `%VAR%` is not replaced) | `same-folder` |
| `close-button` | which tabs show one: `all`, or `active` (the current tab and the one under the pointer) | `all` |
| `pinned` | what a pinned tab shows: `name` (its icon and name, narrower than the others) or `icon` (its icon only, as in web browsers) | `name` |
| `pinned-width` | how wide a pinned tab is: a percentage of another tab's width (`30%` to `100%`), or a fixed size in pixels (`44` to `220`). A percentage leaves a tab with its icon only as it is | `70%` |
| `pinned-mark` | what tells pinned tabs apart: `line` (a thin border round their top edge), `pin` (a pin after the name), `both`, `none`. A tab with its icon only has no room for a pin | `line` |
| `pinned-divider` | a thin upright line between the pinned tabs and the others: `yes` or `no` | `yes` |
| `icons` | a tab's icon: `windows` (the Windows icon of what the folder is), or `glyphs` | `windows` |

A folder given a look of its own shows it in both styles.

### `<start-page>`

The start page's tab, with `new-tab="start"`.

| Attribute | Values | Default |
| --- | --- | --- |
| `title` | its text, and the window's title while it shows | `Start` |
| `icon` | a name of [`<icons>`](#icons) | none: a house |
| `color` | a name of [`<colors>`](#colors) | none |

## Sidebar and navigation

### `<sidebar>`

| Attribute | Values | Default |
| --- | --- | --- |
| `places-icons` | the icons of Places (favourites, This PC, WSL, shelf): `windows` (a drive by its type, the known folders, a WSL distribution; any other folder the plain folder) or `glyphs` | `windows` |
| `tree-icons` | the same, for the folder tree | `windows` |
| `tree-reveal` | how the way to the current folder shows: `list` (each level shows all its folders) or `path` (only the way; nothing else is read until opened) | `list` |
| `tree-network` | the same, for shares, network drives and WSL | `list` |
| `tree-max-folders` | a folder with more subfolders than this is not listed in full; up to 10000, `0` no limit | `100` |
| `tree-dot-folders` | `hide`: a folder such as `.git` shows only when you go into it; or `show` | `hide` |

### `<quick-jump>` (`Ctrl+P`)

| Attribute | Values | Default |
| --- | --- | --- |
| `sources` | what it searches, any of `tabs favourites shelf recent drives history` (`history`: closed tabs, closed windows, previous sessions) | all six |
| `max` | how many rows it shows, 1 to 100 | `12` |
| `icons` | `windows`: a folder's row has its Windows icon; `glyphs`: a symbol of where the row comes from | `windows` |

### `<path-bar>`

`icons`: the folders suggested under the path bar (the go-to box, `Ctrl+L`),
`windows` (default) or `glyphs`.

## The file list

### `<list>`

| Attribute | Values | Default |
| --- | --- | --- |
| `icons` | `windows` (the usual Windows icons) or `glyphs` (symbols from [`<icons>`](#icons), a file's from [`<file-types>`](#file-types)) | `windows` |
| `folder-color` | with `glyphs`: the colour of folders without a look of their own, a name of [`<colors>`](#colors); empty: the text's | `yellow` |
| `program-icons` | `yes`: a program (`.exe`), an icon (`.ico`) and a shortcut (`.lnk`) show their own icon, in both styles (not on network folders, WSL, nor files only online) | `yes` |
| `layout` | how a **new** tab shows its folder: `details`, `list`, `content` or `grid` | `details` |
| `size` | the pictures' size at 100 %, for that layout: details 16, 20, 24, 32, 48; list 16, 20, 24, 32; content 32, 48, 64; grid 48, 64, 96, 128, 256 | `16` |
| `spacing` | `compact` or `normal` (more room between rows) | `compact` |
| `folders-first` | `yes`: the folders are listed before the files, each sorted the same way; `no`: folders and files are sorted together | `yes` |

`layout`, `size`, `spacing` and `folders-first` are only what a new tab starts with: each tab
is then changed with the View button of the status bar (`Alt+V`), and keeps
its own across restarts.

### `<second-pane>`

Two panes side by side (a tab with a second pane).

| Attribute | Values | Default |
| --- | --- | --- |
| `enabled` | `yes` or `no`: whether a tab can have a second pane (the tab menu's pair entries, *Open in second pane*). Off, the pairs of a session, or of a tab dragged in from another window, are split into tabs | `no` |
| `address-bar` | which pane the address bar, the back, forward and up buttons and the sidebar act on: `focus` (the pane with the focus), `split` (the same, and the bar shows both paths: the focus pane's in full, the other's shortened, a click on it focuses that pane) or `main` (always the main pane) | `focus` |
| `address-min` | with `split`: the least share of the address box the other pane's path keeps, in % from 10 to 50. It takes more when the focus pane's path is short | `20` |
| `narrow` | what gives way first when the window is too narrow for the sidebar and both panes: `sidebar` (it hides; then the second pane, if that is not enough), `second` (the second pane hides; the sidebar only shrinks), or `nothing` (both panes stop at their least) | `sidebar` |

Only for lack of room: when the window is wide again, what hid is back. The
navbar's **Second pane** button hides and shows a pair's second pane by hand;
each pair keeps that choice, across restarts.

### `<keys>`

The window-wide shortcuts. A `<key>` gives an action other keys than its own;
the actions not named keep theirs.

```xml
<keys>
  <key action="copy-to-other" keys="F5"/>
  <key action="go-box" keys="Ctrl+L, Alt+G"/>
  <key action="settings" keys=""/>
</keys>
```

| Attribute | Values |
| --- | --- |
| `action` | an action of the table below |
| `keys` | its keys, separated by commas; empty: none. Written as `Ctrl+Alt+N`, `Shift+F6`, `Ctrl+PageUp`, `Ctrl+,` (Ctrl, Alt and Shift; not the Windows key) |

A key given to an action is taken from the action that had it by default. A
key given to two actions stays with the first `<key>`; a warning says so. An
unknown action or a key that cannot be read is a warning too, and the
action keeps its own keys. The list's own keys (`Tab`, `Enter`, `F2`, `Del`…)
are not here.

| Action | Default keys | What it does |
| --- | --- | --- |
| `go-box` | `Ctrl+L`, `Alt+D`, `F4` | The go-to box |
| `back`, `forward`, `up` | `Alt+Left`, `Alt+Right`, `Alt+Up` | History and the parent folder |
| `new-tab`, `close-tab`, `reopen-tab` | `Ctrl+T`, `Ctrl+W`, `Ctrl+Shift+T` | |
| `next-tab` | `Ctrl+Tab`, `Ctrl+PageDown` | |
| `previous-tab` | `Ctrl+Shift+Tab`, `Ctrl+PageUp` | |
| `tab-1` … `tab-9` | `Ctrl+1` … `Ctrl+9` | That tab; `tab-9` the last one |
| `new-window`, `exit` | `Ctrl+N`, `Ctrl+Shift+Q` | `exit` closes every window, kept in the session |
| `sidebar`, `sidebar-view` | `Ctrl+B`, `Ctrl+Shift+E` | The sidebar shown or hidden; its other view |
| `next-part`, `previous-part` | `F6`, `Shift+F6` | The keyboard to the next part of the window |
| `favourite`, `shelf` | `Ctrl+D`, `Ctrl+S` | The folder added to the favourites or the shelf, or removed |
| `quick-jump`, `filter` | `Ctrl+P`, `Ctrl+F` | |
| `properties` | `Alt+Enter` | Windows' *Properties* of the selection, or of the folder shown; not taken from a text box |
| `git`, `git-panel` | `Ctrl+G`, `Ctrl+Shift+G` | |
| `view-menu`, `settings` | `Alt+V`, `Ctrl+,` | |
| `copy-to-other`, `move-to-other` | `F7`, `F8` | Two panes: the selection copied or moved to the other pane |
| `second-pane` | none | Two panes: the second pane hidden or shown |
| `second-pane-here` | `Ctrl+Alt+N` | Two panes: *Open second pane here* on the tab shown |
| `pair-other-here` | `Ctrl+Alt+P` | Two panes: pick a tab to show in this tab's second pane |
| `pair-into-other` | `Ctrl+Alt+O` | Two panes: pick a tab whose second pane shows this one |
| `split-pair`, `close-second` | none | Two panes: *Split into two tabs*, *Close second pane* on the tab shown |

### `<file-types>`

With `icons="glyphs"`: which symbol a file gets, by its extension. One
`<file-type>` per group of extensions:

| Attribute | |
| --- | --- |
| `extensions` | one or more, separated by spaces, without the dot; `*` is every file no other line names. Only the last part counts: `a.tar.gz` is `gz` |
| `icon` | a name of [`<icons>`](#icons) (a file's icon shows in its own colours); none: a plain page |
| `color` | a name of [`<colors>`](#colors); none: the text's colour |

A line needs an icon, a colour or both. **The list is the whole list**:
without `<file-types>`, the shipped lines are used. An extension in two lines
takes the first.

### `<open-with>`

Programs that open files in place of the ones Windows has registered (Enter,
double-click, *Open*). When one applies, the file's menu says *Open with
y-dit* (the program's name) and offers *Open with system choice* under it. Design: [`design/open-with.md`](design/open-with.md).

```xml
<open-with>
  <program extensions="rs toml md" path="y-dit"/>
  <no-extension path="y-dit" confirm="no"/>
  <unknown path="y-dit" confirm="yes"/>
</open-with>
```

| Element | Files |
| --- | --- |
| `<program extensions>` | these extensions, separated by spaces, without the dot (case does not matter); always, whatever Windows has |
| `<no-extension>` | a name with no extension (`Makefile`, `LICENSE`) |
| `<unknown>` | an extension Windows has no program for; never one it has |

| Attribute | |
| --- | --- |
| `path` | a program's path, or a bare name: `y-dit` is looked for next to `y-plore.exe`, then where Windows looks (the `PATH`, the registered applications) |
| `args` | the command line; empty: the file alone. `%1` is the file, `%*` the files opened together (as `%1` while one opens at a time), `%d` its folder, `%n` its name, all quoted; `%%` a percent sign. Any other `%` stays as written |
| `confirm` | `yes` (default): ask first — *Open*, *Choose program…* (Windows' own chooser), *Cancel*; `no`: open at once. Not read for `<program>`, which names the files it wants |

**Several files selected.** Enter and the menu's *Open* open the selection (a
double-click opens the row clicked). They must all be files that open the same
way: one `<program>` line, or one extension for `<unknown>` and Windows' own
programs, or all without an extension; else nothing opens. A line with `%*` in
`args` takes them in one start, otherwise one start each. `<open-with ask-above="5">`
(the default; 1 to 20): above that many starts, y-plore asks first.

**Which process starts the program.** `<open-with launch="helper">`:

| `launch` | |
| --- | --- |
| `helper` (default) | a second `y-plore` asks Windows, then exits: what that loads leaves with it |
| `direct` | y-plore reads the command Windows has for the extension, or takes your `path`, and starts it itself; no second process. The helper still does what this cannot: Store apps and other COM handlers, DDE, programs, scripts and shortcuts, *Choose program…*. Windows is not told of the launch (recent files, frequent programs) |
| `inside` | y-plore asks Windows itself; the DLLs this loads (about thirty, more with other programs' extensions) stay in it |

Several files for Windows' own programs use the helper in every mode.

Only the first `<no-extension>` and the first `<unknown>` count. A program
that cannot be started is said in the status bar (*y-dit could not be started:
…*); the file is not opened by another program, and *Open with system choice*
is in its menu.

## Icons and colours

### `<icons>`

The icons a folder, a file type, the start page or a git state can be given,
in the order the pickers show them. **The list is the whole list**: without
`<icons>`, the 25 shipped glyphs are used. Renaming or removing an entry does
not change the places that use it: they show the plain folder until the name
is back.

Each `<icon>` has a `name` (not `folder` nor `-`; case does not matter), then
one of:

| | |
| --- | --- |
| `glyph="E734"` | a character of the Windows icon font (Segoe Fluent Icons, or Segoe MDL2 Assets on Windows 10), by its code; it takes a colour |
| `file="…"` | the icon of a `.ico`, `.exe` or `.dll`, in its own colours. `%VAR%` is replaced; a relative path starts from the folder of `y-plore.xml`. `index="…"` picks one in an `.exe` or `.dll`: 0 is the first, a negative number a resource id |

```xml
<icon name="explorer" file="%SystemRoot%\explorer.exe"/>
<icon name="system"   file="%SystemRoot%\System32\imageres.dll" index="3"/>
```

### `<colors>`

The colours a glyph can be given, in the pickers' order. **The list is the
whole list**; without `<colors>`, the 8 shipped ones. A `name` (not `-`),
then one value for both themes, or one per theme (both needed):

```xml
<color name="amber" value="#E3A21A"/>
<color name="red" light="#C42B1C" dark="#FF7B72"/>
```

## `<git>`

```xml
<git enabled="yes"/>
```

### Running

| Attribute | Values | Default | What it does |
| --- | --- | --- | --- |
| `enabled` | `yes`, `no` | `no` | `no`: nothing of git is done |
| `program` | a full path | empty: the `git.exe` of the `PATH` | The `git.exe` to run, 2.38 or later. A path that is not full, or not there, is an error: no other git is taken in its place |
| `engine` | `auto`, `git`, `libgit2` | `auto` | What reads a status. `auto`: git; libgit2 only when no `program` is set and the `PATH` has no git. `libgit2` needs a [build with the feature](development.md#the-libgit2-feature) |
| `timeout` | 1 to 600 | `10` | Seconds a read may take |
| `ignored` | `yes`, `no` | `no` | Ask for ignored files too, and mark them |

### Where git shows

| Attribute | Values | Default | What it does |
| --- | --- | --- | --- |
| `view` | `both`, `list`, `panel` | `both` | `list`: no panel. `panel`: the file list stays as without git |
| `overlay` | `yes`, `no` | `yes` | Badges on the icons |
| `column` | `yes`, `no` | `yes` | The Git column |
| `status-text` | `symbols`, `words` | `symbols` | What the column holds. `words`: `Staged · modified`, `Untracked`… |
| `name-color` | `yes`, `no` | `no` | The name takes its state's colour |
| `folders` | `yes`, `no` | `yes` | `no`: a folder does not show what changed inside it, only what is its own (a new, untracked folder). A deleted folder's row keeps its mark |
| `show-deleted` | `yes`, `no` | `yes` | Rows for deleted files and folders |
| `deleted-fade` | `windows`, `own`, `none` | `windows` | How their icons are faded: as Windows shows a cut file; Y-Plore's own fading; not at all |

### The badges

| Attribute | Values | Default | What it does |
| --- | --- | --- | --- |
| `badge-size` | 5 to 14 | `8` | The badge's side on a 16 px icon; it grows with the icons on a scaled display |
| `badge-edge` | `window`, `white`, `black`, `disc`, `none` | `window` | Around the badge: a ring in the list's background colour, a white or black ring, a white disc, nothing |
| `folder-badge` | `smaller`, `same`, `hollow` | `smaller` | A folder's badge: three quarters of the size, the same, or its outline only |

## How the states look

The states, their symbol and their colour:

| State | Meaning | Symbol | Colour |
| --- | --- | --- | --- |
| `conflict` | unmerged | `triangle` | `red` |
| `deleted` | deleted | `minus` | `red` |
| `modified` | changed, not staged | `dot` | `orange` |
| `renamed` | renamed or copied | `ring` | `blue` |
| `staged` | changed or added in the index | `check` | `green` |
| `untracked` | not known to git | `question` | `teal` |
| `ignored` | ignored (with `ignored="yes"`) | `ring` | grey |

These apply to the badges, the column and the panel's symbols.

| Attribute of `<git>` | Values | Default | What it does |
| --- | --- | --- | --- |
| `shape` | a shape, or empty | empty | **One shape for every state**: colour alone tells them apart |
| `priority` | state names, separated by spaces | `conflict deleted modified renamed staged untracked ignored` | Which state shows where only one can, the most urgent first. Those left out follow in the default order. A wrong name keeps the default |

The shapes: `dot`, `square`, `ring`, `triangle`, `plus`, `minus`, `check`,
`question`, `diamond`, `dotted` (a ring of dots), `none` (nothing drawn).

### `<state>`

One `<state>` changes one state, and leaves the others as they are.

| Attribute | Values | What it does |
| --- | --- | --- |
| `name` | a state | Required: with another name the whole element is ignored |
| `shape` | a shape | Wins over `<git shape>` |
| `icon` | a name of `<icons>` | A glyph takes the state's colour; a file's icon shows as it is. With `shape` too, the icon is used, and it is reported |
| `color` | a name of `<colors>` | The symbol's colour, and the name's with `name-color` |
| `show` | `yes`, `no` | `no`: the list marks nothing for this state, and the next in `priority` takes its place. **The panel and the status bar still count it** |

A name that `<icons>` or `<colors>` does not have is **not reported**: the
state keeps its own shape, or takes the list's text colour.

```xml
<git enabled="yes" name-color="yes" priority="conflict modified deleted">
  <state name="modified" color="purple" shape="diamond"/>
  <state name="untracked" icon="star"/>
  <state name="ignored" show="no"/>
</git>
```

One shape, and colour alone:

```xml
<git enabled="yes" shape="dot" folders="no" status-text="symbols"/>
```

## `<marks>` — files cut or copied

While the clipboard holds files cut (`Ctrl+X`) or copied (`Ctrl+C`), the file
list marks them, wherever they were put there (Explorer too). `Esc` in the list
cancels a cut (with a filter on, the first `Esc` clears the filter). By default
a bar at the row's left edge, before the icon: **dashed for a cut, whole for a
copy**. Explorer fades a cut file's icon instead, which looks like a hidden
file: that is `style="explorer"`.

One `<mark>` for each kind:

```xml
<marks>
  <mark kind="cut" style="tint" bar="dashed"/>
  <mark kind="copy" style="text" text-color="blue"/>
</marks>
```

| Attribute | Values | Default | What it does |
| --- | --- | --- | --- |
| `kind` | `cut`, `copy` | | Required: with another value the `<mark>` is ignored |
| `style` | `bar`, `tint`, `text`, `explorer`, `none` | `bar` | A ready-made look, that the attributes below change, wherever they are written |
| `bar` | `solid`, `dashed`, `dotted`, `none` | `dashed` for a cut, `solid` for a copy | The bar at the left edge |
| `color` | `accent`, a name of `<colors>` | `accent` | The bar's colour. `accent` is the tabs' accent colour |
| `background` | `accent`, a name of `<colors>`, `none` | `none` | A see-through fill over the row |
| `opacity` | 5 to 60 | `20` | The fill's opacity, in % |
| `text-color` | `accent`, a name of `<colors>`, `none` | `none` | The name's colour; it wins over git's |
| `icon` | `normal`, `faded`, `own` | `normal` | The icon faded as Windows fades a cut file, or Y-Plore's own fading |

The ready-made styles:

| `style` | A cut | A copy |
| --- | --- | --- |
| `bar` | a dashed bar | a whole bar |
| `tint` | a fill in the accent colour | the same |
| `text` | the name in the accent colour | the same |
| `explorer` | the icon faded | nothing |
| `none` | nothing | nothing |

The parts add up: a fill, a bar, the name's colour and a faded icon together.

```xml
<marks>
  <mark kind="cut" style="explorer" bar="dotted" color="orange"/>
  <mark kind="copy" style="none"/>
</marks>
```

A colour name that `<colors>` does not have is reported, and the accent is used.
With high contrast the system's colours are used: the bar and the fill take
the selection's colour, the name keeps its own.

## `y-plore-folders.xml`

What is said about given folders. Y-Plore writes it as you use it, and so does
Y-Plore-config; each change is made at once, on the file as it is on disk, so
neither loses what the other wrote.

```xml
<?xml version="1.0" encoding="utf-8"?>
<y-plore-folders>
  <favourites>
    <folder path="C:\Dev" name="Dev" key="Alt+1" icon="code" color="blue"/>
  </favourites>
  <looks>
    <folder path="D:\Photos" icon="photo" color="orange"/>
  </looks>
  <git-trust>
    <folder path="C:\Dev" trust="yes" subfolders="yes" show="yes"/>
  </git-trust>
</y-plore-folders>
```

* The programs write the whole file each time, in their own layout:
  **comments added to it are not kept**. You can edit it by hand.
* A file with **anything wrong in it** (a mistake reported in the status bar)
  is **not changed** by either program until it is fixed: rewriting it would
  drop what could not be read. A file that cannot be read as XML gives no
  favourite, no look and no trust.
* `<favourites>`, or `<folder>` entries inside `<git>`, left in `y-plore.xml`
  are not read there: Y-Plore says so. They belong here.

### `<favourites>`

The sidebar's favourites, in order. `Ctrl+D` adds or removes the current
folder.

```xml
<favourites>
  <folder path="C:\Dev" name="Dev" icon="code" color="blue"/>
  <folder path="D:\Photos" icon="photo" color="orange" key="Ctrl+Alt+P"/>
  <folder path="D:\Music" color="purple"/>
</favourites>
```

| Attribute | What it does |
| --- | --- |
| `path` | The folder. Required |
| `name` | The name shown; by default the folder's |
| `key` | Its shortcut, as `Ctrl+Alt+D`; without one, the first nine get `Alt+1` to `Alt+9` |
| `icon` | A name of `<icons>` (in `y-plore.xml`) |
| `color` | A name of `<colors>` (only a glyph takes a colour) |

### `<looks>`

The looks given to folders that are not favourites (*Folder look…*, on a tab
or a folder of the sidebar). A folder has one look: a favourite's is on its
own line, and a folder that stops being a favourite keeps its look here.

```xml
<looks>
  <folder path="D:\Photos" icon="photo" color="orange"/>
  <folder path="E:\Music" color="purple"/>
</looks>
```

| Attribute | What it does |
| --- | --- |
| `path` | The folder. Required |
| `icon`, `color` | As for a favourite; at least one |

### `<places>` — the sidebar's groups

```xml
<places order="shelf, favourites, this-pc, wsl" hidden="wsl, desktop"/>
```

| Attribute | Values |
| --- | --- |
| `order` | the groups, top to bottom: `favourites`, `this-pc`, `wsl`, `shelf`. One left out follows those named |
| `hidden` | what is not shown: any group, and of This PC `start-page`, `home`, `desktop`, `documents`, `downloads`, `drives` |

The start page follows it. A folder of This PC that is a favourite is listed
under Favourites only. Written by Y-Plore (a heading's right-click menu) and by
y-plore-config's **Places** screen; absent, everything shows in the default
order.

### `<git-trust>` — where git may run

**Git runs nowhere unless a `<folder>` here says so.** Y-Plore writes these
entries when you answer its dialog; you can write them too.

```xml
<git-trust>
  <folder path="C:\Dev" trust="yes" subfolders="yes" show="yes"/>
  <folder path="C:\Dev\downloads" trust="no" subfolders="yes"/>
  <folder path="C:\Dev\tool" trust="yes">
    <allow in=".git/config" key="core.fsmonitor" value="watch.sh"/>
  </folder>
</git-trust>
```

| Attribute | Values | What it does |
| --- | --- | --- |
| `path` | a full path, without `..` | The folder |
| `trust` | `yes`, `no` | Left out: as the folder above says |
| `subfolders` | `yes`, `no` | `yes`: `trust` and `show` hold for the folders under it too |
| `show` | `yes`, `no` | Whether git shows there by default. Never said: `no` |

* **The closest `<folder>` wins**, for `trust` and for `show`.
* `<allow>` is something a repository's configuration asks for that you accept:
  the file that says it (`in`), the setting (`key`) and its **exact** `value`.
  It counts for the repository **at that very folder**, never for those under
  it. A new value asks again. Let the dialog write these.
* A `<folder>` with an unknown attribute, a value that is not yes or no, or a
  wrong `<allow>` is read as **not trusted**. So is a folder written twice.
* **A `<folder>` whose `path` is not a full path is ignored altogether**
  (and reported). Check the path of an entry that is there to **exclude** a
  folder: if it is wrong, a trusted parent applies.
* A repository reached through a link or junction needs the folder it really is
  in to be trusted too.
