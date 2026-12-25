# Y-View-config

The settings app of Y-View, the suite's light image viewer: a WinUI 3 editor for
`y-view.xml`. One screen each for the window, the browser, the picture, the
memory it uses, the mouse wheel and the keys. When you save, every open Y-View
applies the change at once.

## Use it

Right-click in Y-View and choose **Settings ▸ All settings…**.
`y-view-config.exe` sits next to `y-view.exe`; only one window opens at a time,
and a second launch brings the open one forward. It also starts on its own, with
or without Y-View running.

Saving changes only the values you edited: comments, layout and what the app does
not know stay as they are. The first save of a run keeps the old file as
`y-view.xml.bak`. With no `y-view.xml` yet, the first Save writes the commented
default.

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | every screen of the app |
| [Development notes](docs/development.md) | how the app is built, and the limits found |
| [Plan](docs/design/plan.md) | what was decided and why, what was built |
| [`todo/`](docs/todo/) | what to look at in a real window |
| [UI toolkit](../../crates/ui-kit/docs/ui-toolkit.md) | the shared `ui-kit` the screens are built from |

The settings themselves are described in Y-View's
[configuration reference](../y-view/docs/configuration.md), and in the comments of
[`y-view.xml`](../y-view/rsc/y-view.xml).

## Build

```sh
cargo run -p y-view-config
```

Needs the [Windows App Runtime](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads)
2.6.4 or later; if it is missing, the app offers to open that page. Built on
[`windows-reactor`](../../docs/design/windows-reactor.md) and `ui-kit`, part of
[Ypo-Lite](../../README.md).
