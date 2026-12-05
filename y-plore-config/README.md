# Y-Plore-config

The settings app of [Y-Plore](../y-plore/README.md): a WinUI 3 editor for its two
files. `y-plore.xml` holds the settings, and only this app (or a person) writes
it, with **Save**. `y-plore-folders.xml` holds what concerns a folder (the
favourites, the looks of other folders, git trust). y-plore writes that file too,
so the folders screens change it at once. y-plore watches both files and applies
a change by itself.

**Being built:** the window, Save, Reload and Undo, watching both files, and the
eight settings screens (General, Tabs, Sidebar and navigation, File list, Cut and
copy, Icons and colours, Git, Keys) and the three folders screens (Favourites, Folder
looks, Git trust, Missing folders) are in place, with problem markers
(Phases 3 to 9 and 11 of the [plan](docs/design/plan.md)). What remains is the
live pass with y-plore running beside it, and the optional real previews. The other screens come phase by phase;
until then each one says what it will edit.

## Use it

Choose **Settings…** in y-plore's window menu or press `Ctrl+,`. The sidebar's
*Manage favourites…* and *Manage folder looks…* open it on their screen.
`y-plore-config.exe` sits next to `y-plore.exe`; only one window opens at a time,
and a second launch brings the open one forward. It also starts on its own, on the
files y-plore would use.

Saving keeps the comments of `y-plore.xml`, the attributes it does not know and
the entries it cannot use (as comments). The first save of a run keeps the old
file as `y-plore.xml.bak`. With no `y-plore.xml` yet, the first Save writes the
shipped one, explanations included. If `y-plore.xml` is changed by hand while the
app is open, it is read again, or, with changes pending, the app asks first.

## Documentation

| | |
| --- | --- |
| [User manual](docs/user-manual.md) | every screen of the app |
| [Configuration reference](../y-plore/docs/configuration.md) | every setting of both files |
| [Development notes](docs/development.md) | how the app is built, and the limits found |
| [`design/`](docs/design/plan.md) | the plan, with what was decided and why |
| [UI checklist](docs/ui-checklist.md) | what to look at in a real window |
| [UI toolkit](../ui-kit/docs/ui-toolkit.md) | the shared `ui-kit` the screens are built from |

## Build

```sh
cargo run -p y-plore-config
cargo run -p y-plore-config -- --config D:\cfg\y-plore.xml --screen favourites
```

Needs the [Windows App Runtime](https://learn.microsoft.com/windows/apps/windows-app-sdk/downloads)
2.4 or later; if it is missing, the app offers to open that page. Built on
[`windows-reactor`](../docs/design/windows-reactor.md) and `ui-kit`, part of
[Ypo-Lite](../README.md).
