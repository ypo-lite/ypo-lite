# Y-Dit

**A text editor that stays small, whatever you open.** Code, notes, logs,
Markdown and binary files, in tabs, without loading a file into memory to show
it.

![Y-Dit editing a Rust file](docs/images/y-dit_main.png)

## Why Y-Dit

- **Small.** One native executable. No runtime, no background service. It holds
  about 2.7 MB of private memory.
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

Y-Dit runs on Windows 10 and 11. From version 0.6.0-rc2, a pre-release, it comes with Ypo-Lite's installer and portable zip, on the [releases page](https://github.com/ypo-lite/ypo-lite/releases).\
See [Install](../../README.md#install). The settings app also needs the Windows App Runtime.

Or build it from source:

```sh
cargo build --release -p y-dit
cargo build --release -p y-dit-config   # the settings app, optional
```

## Why reinvent the wheel?

Yet another rewrite of *notepad* or *notepad++*...

The main goal of `Y-Dit` is to be a light markdown viewer and editor (without loading a web browser).\
The same kind of features that the new *notepad* but without the memory usage of `WinUI`.\
It's also a app which uses the crate `y-editor` where most of the code is. Crate that we'll be reuse in other apps.

![A Markdown file in Y-Dit, the source beside its preview](docs/images/y-dit_markdown.png)

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | how to use Y-Dit |
| [Configuration reference](docs/configuration.md) | every setting of `y-dit.xml`, and every command |
| [Settings app](../y-dit-config/docs/user-manual.md) | the same, on screens |
| [Development](docs/development.md) | how the code is organised; [design notes](docs/design/) |

Y-Dit is part of [Ypo-Lite](../../README.md).
