# Y-Plore

**Your files, without the weight.** A light file explorer for Windows, with
tabs, two panes side by side, your places in a sidebar, and git display.

> **Preview**, since version 0.6.0-rc1. It is usable, but still changing.

![Y-Plore showing a folder of a git repository](docs/images/y-plore_main.png)

## Why Y-Plore

- **Light.** One native executable. No runtime, no background service, and under
  7 MB of private memory.
- **Quick from the keyboard, fine with the mouse.** Jump to a folder by typing a
  few letters, and change the keys that do not suit you.
- **Portable.** Drop `y-plore.xml` next to `y-plore.exe` and take it with you.
- **Yours.** Layouts, icons, colors, keys and the sidebar are all settings.

## Get around

- **Tabs** you can pin and drag to another window, and that come back at the next
  start.
- **Quick jump** (`Ctrl+P`) finds a tab, a favorite, a recent folder, a drive or
  something you closed.
- **A sidebar** with your favorites, this PC, WSL and a shelf, or a folder tree.
- **A start page**, and a filter box (`Ctrl+F`) for the folder shown.

## See a folder your way

Four layouts, *Details*, *Content*, *Grid* and *List*, each with its own picture
size and compact or normal spacing. Every tab keeps its own display. A folder
can also be given its own icon and color.

## Two panes

A tab can show a second one beside it, each with its folder, history and sort.
`F7` copies the selection into the other pane, `F8` moves it there. Two panes are
off until you switch them on. See the [user manual](docs/user-manual.md#two-panes).

## Git in the file list

Badges on the icons and a Git column show what changed, the status bar shows the
branch, and a panel (`Ctrl+Shift+G`) lists the changes of the whole repository.\
Y-Plore does not stage, commit or restore, it read only.

Git is off until you switch it on, needs Git 2.38 or later and a repository on a
local drive, and reads no repository until you say you trust it. See the
[user manual](docs/user-manual.md#git).

## Set it up your way

Use **Y-Plore-config**, the settings app (`Ctrl+,`), and Y-Plore applies what you
save at once. Or edit the two files, which sit next to each other:

- **`y-plore.xml`**: how Y-Plore behaves and looks. Y-Plore only reads it.
- **`y-plore-folders.xml`**: what was said about given folders: favorites, folder
  looks and where git may run. Y-Plore writes it as you use it.

The shipped [`rsc/y-plore.xml`](rsc/y-plore.xml) explains every setting in its
comments.

## Get it

Y-Plore runs on Windows 10 and 11 (x64). It is in preview: from version
0.6.0-rc1 it comes with Ypo-Lite's installer and portable zip, on the
[releases page](https://github.com/ypo-lite/ypo-lite/releases). See
[Install](../../README.md#install). The settings app also needs the Windows App
Runtime.

Or build it from source:

```sh
cargo build --release -p y-plore
cargo build --release -p y-plore-config   # the settings app, optional
```

## Why reinvent the wheel?

Yet another rewrite of *explorer*...

Windows explorer do the job and we can see a lot of rewrites because today it's became too easy to do it.\
`Y-Plore` is not the tool that I have in mind at first, but I needed the `y-explore` crate for a future app.\
An hidden tab should not use memory, we should just keep the strict minimum to be able to re-open as it was.\
The main goal is to be light and not provide (too much) unwanted features:
* No cloud integration
* No *fast* copy or move which will avoid security and antivirus
* No direct preview of files.
* `git` integration need to stay in *read-only* because it's not an *IDE*

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | settings, keys, the display, two panes, copying and moving, git |
| [Configuration reference](docs/configuration.md) | every setting of both files |
| [Settings app](../y-plore-config/docs/user-manual.md) | the same, on screens |
| [Development](docs/development.md) | how the code is organised; [design notes](docs/design/), the [design of the whole app](../../docs/design/file-explorer.md) and [what is left to build](docs/todo/) |

Y-Plore is part of [Ypo-Lite](../../README.md). Unlike most of its tools, it has no (published) GUIPro ancestor.
