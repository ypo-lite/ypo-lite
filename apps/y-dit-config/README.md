# Y-Dit-config

The settings app of [Y-Dit](../y-dit/README.md): a WinUI 3 editor for
`y-dit.xml` and Y-Dit's theme files. Change what you like, **Save**, and every
Y-Dit window applies it.

- **Every setting** of the file, on nine screens.
- **A preview drawn by Y-Dit's own painter**: what you see is what Y-Dit draws,
  before anything is saved.
- **Themes of your own**: duplicate a shipped one, rename it, change its colours.
- **Your file stays yours**: comments and what the app does not know are kept.

## Use it

Press `Ctrl+,` in Y-Dit. `y-dit-config.exe` sits next to `y-dit.exe`; without
it, `Ctrl+,` opens `y-dit.xml` instead. Only one window opens at a time, and a
second launch brings the open one forward.

Nothing is written until **Save**, themes included. The first save of a run
keeps the old file as `.bak`.

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | every screen of the app |
| [Configuration reference](../y-dit/docs/configuration.md) | every setting of `y-dit.xml`, and every command |
| [Development notes](docs/development.md) | where the code is, and the limits found |
| [Design](docs/design/architecture.md) | how it is built, with what was decided and why |
| [Live checks](docs/todo/live-checks.md) · [Later](docs/todo/later.md) | what is left to look at and to do |

## Build

```sh
cargo build --release -p y-dit -p y-dit-config   # both, side by side
cargo run -p y-dit-config
```

Needs the [Windows App Runtime](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads)
2.6.4 or later; Y-Dit itself does not. Built on
[`windows-reactor`](../../docs/design/windows-reactor.md) and `ui-kit`, part of
[Ypo-Lite](../../README.md).
