# y-dit — development

How y-dit is built. To use it, see the [user manual](user-manual.md) and the
[configuration reference](configuration.md). Building the workspace is on the
[main page](../../../README.md#build-from-source).

```sh
cargo run -p y-dit
cargo test -p y-dit -p y-editor -p y-textedit -p y-text
cargo build -p y-dit --no-default-features   # must build too
```

## Features

All on by default; each can be left out to measure what it costs.

| Feature | Holds |
| --- | --- |
| `preview` | the Markdown preview (`y-markdown`) |
| `bookmarks` | lines marked, kept per file |
| `hex` | binary files shown as bytes |
| `regex` | regular expressions in find and replace (about 900 KB of the exe) |

## Crates

`y-dit` itself is only its names and its `main`: the application is
[`y-editor`](../../../crates/y-editor/README.md), and the features are passed on
to it.

| | |
| --- | --- |
| [`y-editor`](../../../crates/y-editor/README.md) | the application: window, tabs, documents, palette, sessions, settings |
| [`y-text`](../../../crates/y-text) | text of any size without loading it: windowed reads, the piece table and undo, the line index, saving, search, the lexer |
| [`y-textedit`](../../../crates/y-textedit/README.md) | the editor as a control: a document's view, painting, keys and mouse |
| [`y-markdown`](../../../crates/y-markdown) | the preview, reading only the segments shown |
| [`y-core`](../../../crates/core/README.md) | the window with title bar and tabs, menus, keys, clipboard, XML |

## How the editor is built

The code is `y-editor`'s, and so are its notes:
[how it works](../../../crates/y-editor/docs/architecture.md) (the path of a key
and of a click) and [its development notes](../../../crates/y-editor/docs/development.md)
(the files, how to add a command, the rules).

A new command also goes in `rsc/y-dit.xml`, the
[configuration reference](configuration.md) and the
[user manual](user-manual.md).

See also the [coding rules](../../../docs/coding-rules.md) and the design notes
in [`design/`](design/).
