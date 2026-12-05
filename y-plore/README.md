# y-plore

**A light file explorer for Windows**, part of Ypo-Lite: tabs, two panes side
by side (`F7`/`F8` copy and move between them), a sidebar with your places and
a folder tree, quick jump (`Ctrl+P`), the start page, and git in the file
list. Unlike the other Ypo-Lite apps, it has no GUIPro ancestor.

> **In development.** Built phase by phase; what exists and what is left is in
> the [roadmap](docs/roadmap.md).

## Settings

Two files, next to each other:

- **`y-plore.xml`**: how y-plore behaves and looks. y-plore only reads it, and
  applies a change as soon as the file is saved.
- **`y-plore-folders.xml`**: what was said about given folders: the favourites,
  the looks given to folders, and where git may run. y-plore writes it as you
  use it (`Ctrl+D`, *Folder look…*, the git question).

The settings app, **y-plore-config**, edits both: *Settings…* in the window
menu or `Ctrl+,` opens it (see its [manual](../y-plore-config/docs/user-manual.md)).
Without it, every setting is in the [configuration reference](docs/configuration.md),
and the shipped [`rsc/y-plore.xml`](rsc/y-plore.xml) explains each one in its
comments.

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | the settings, choosing the display, git |
| [Configuration reference](docs/configuration.md) | every element of both files |
| [Development notes](docs/development.md) | how the code is laid out |
| [Roadmap](docs/roadmap.md) | what exists, what is left, where each plan is |
| [Design](docs/design/file-explorer.md) | the design of the whole app |

## Building

```sh
cargo run -p y-plore
cargo build --release -p y-plore
```
