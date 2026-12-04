# y-plore — configuration reference

> **This reference covers `<git>`, `<marks>` and `y-plore-folders.xml` only,
> for now.** The other elements of `y-plore.xml` are described by the
> comments of [`rsc/y-plore.xml`](../rsc/y-plore.xml).

How to use git is in the [user manual](user-manual.md).

## Two files

| File | Holds | Written by |
| --- | --- | --- |
| `y-plore.xml` | the settings: how y-plore behaves and looks | you, or y-plore-config. **Never by y-plore** |
| `y-plore-folders.xml` | what is said about given folders: the [favourites](#favourites), the [looks](#looks) given to folders, [where git may run](#git-trust--where-git-may-run) | y-plore (`Ctrl+D`, *Folder look…*, the git dialog) and y-plore-config, each change at once |

`y-plore.xml` is the one given with `--config <path>`; else the one next to
the program; else `%APPDATA%\Ypo-Lite\y-plore.xml`. `y-plore-folders.xml` is
next to it. Both are read again whenever they change.

A `y-plore.xml` that cannot be read as XML changes nothing while y-plore runs;
at start, the defaults apply. A value that is not understood is reported and
ignored: the default stays (`program` has rules of its own, below).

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
| `deleted-fade` | `windows`, `own`, `none` | `windows` | How their icons are faded: as Windows shows a cut file; y-plore's own fading; not at all |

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
| `icon` | `normal`, `faded`, `own` | `normal` | The icon faded as Windows fades a cut file, or y-plore's own fading |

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

What is said about given folders. y-plore writes it as you use it, and so does
y-plore-config; each change is made at once, on the file as it is on disk, so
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
  are not read there: y-plore says so. They belong here.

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

### `<git-trust>` — where git may run

**Git runs nowhere unless a `<folder>` here says so.** y-plore writes these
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
