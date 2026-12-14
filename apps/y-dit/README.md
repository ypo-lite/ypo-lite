# Y-Dit

**A text editor that stays small, whatever you open.** Code, notes, logs,
Markdown and binary files, in tabs, without loading a file into memory to show
it.

## Why Y-Dit

- **Small.** One native executable. No runtime, no background service.
- **Large files.** Only what is on screen is read. A file over 10 MB opens
  read-only, one click from being editable.
- **Never loses text.** Close it with unsaved tabs: they come back, untitled
  ones included.
- **Portable.** Drop `y-dit.xml` next to `y-dit.exe` and take it with you.
- **Yours.** Keys, colours, fonts and tab icons are all settings, with a
  [settings app](../y-dit-config/README.md) if you would rather not edit XML.

## What it does

| | |
| --- | --- |
| **Code** | colours for some 25 languages, comment toggle, matching brackets, indentation detected |
| **Editing** | column selection, several carets, line commands, find and replace, undo |
| **Markdown** | a preview beside the text or alone, a toolbar, lists that continue, tables |
| **Binary files** | hex, binary and plain views, read-only |
| **Clipboard** | its own list of what you copied, in a side panel, leaving Windows' clipboard alone |
| **Logs** | follow the end of a file as another program writes it |
| **Files** | tabs you can pin, sessions, recent files, bookmarks, UTF-8, UTF-16 and ANSI |

Everything has a name in the command palette (`Ctrl+Shift+P`).

## Get it

y-dit runs on Windows 10 and 11. It is not in the installer yet: build it from
source.

```sh
cargo build --release -p y-dit
cargo build --release -p y-dit-config   # the settings app, optional
```

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | how to use y-dit |
| [Configuration reference](docs/configuration.md) | every setting of `y-dit.xml`, and every command |
| [Settings app](../y-dit-config/docs/user-manual.md) | the same, on screens |
| [Development](docs/development.md) | how the code is organised; [design notes](docs/design/) |

y-dit is part of [Ypo-Lite](../../README.md).
