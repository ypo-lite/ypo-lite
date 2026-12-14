# y-editor

The editor application: the window with its tabs, documents, the Markdown
preview, find, the command palette, sessions and settings. `y-dit` is this and
nothing else; `y-code` will add a project tree and git to it.

```rust
fn main() -> windows::core::Result<()> {
    y_editor::run(&NAMES, Box::new(y_editor::NoHost))
}
```

| | |
| --- | --- |
| `names::Names` | which application it is: its settings file, window classes, settings app and the commands it adds |
| `Host` | what an application adds: a left panel, status bar parts, its commands, tabs of its own |
| `commands`, `config`, `identity::names`, `startup::ipc`, `sample` | what a settings app shares with the editor |

The features `preview`, `bookmarks`, `hex` and `regex` are all on by default;
the workspace turns the defaults off and each application passes on its own.

How it works: [architecture](docs/architecture.md). The files and how to change
them: [development notes](docs/development.md).
