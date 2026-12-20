# Y-View: development

How Y-View is built. To use it, see the [user manual](user-manual.md). What was
specified, planned and measured is in [`design/`](design/): the
[spec](design/spec.md), the [plan](design/plan.md), the [spikes](design/spikes.md).

```sh
cargo run -p y-view -- picture.jpg
cargo test -p y-view            # what needs no window
```

## Where things are

The library (`src/lib.rs`) holds what has no window and is tested; `y-view-config`
uses its `config`, `command` and `ipc`.

| Module | Role |
| --- | --- |
| `config`, `config/write` | `y-view.xml`: read, and write only what changed |
| `command`, `command/titles` | the actions, their names, default keys and titles |
| `ipc` | the window class and the reload message |
| `formats` | which names are taken for pictures |
| `folder`, `walk` | listing and order of a folder, and where one is in it |
| `decode/` | the decoder thread: WIC, sizes, parts, packing |
| `ahead` | what is decoded and held, the neighbours included |
| `orientation`, `view`, `zoom` | geometry: turn, fit, pan, zoom stops |
| `pages` | the tabs, as records |
| `thumbs`, `tiles` | thumbnails held, and where their cells are |
| `backdrop`, `status` | the checkerboard; the status bar's line |

The window is `src/ui/`: `window.rs` (state and messages), `paint.rs`, `menu.rs`,
`navigate.rs`, `looking.rs` (mouse and view), `gallery.rs` (strip and grid),
`tabs.rs`, `files.rs`, `renaming.rs`, `toolbar.rs`, `side.rs`, `start.rs`.

## Things to know

- **Memory first.** A picture is decoded at the size shown, a zoomed one for a
  region, and nothing is kept for a tab not shown. No codec or COM is loaded
  before there is a picture. Say what a feature costs before adding it.
- **The UI never waits.** Decoding, thumbnails, file operations and folder
  listing are on threads that post their result back.
- **A new format** goes in `formats.rs`, in the installer's list
  (`installer/ypo-lite.iss`) and, if it needs a Store extension, in
  `decode/failure.rs`.
- **A new setting** is described for the settings app in its
  [development notes](../../y-view-config/docs/development.md#adding-a-setting).
- The window, tabs, menus and settings plumbing come from `y-core`; the file
  list's sidebar, start page, path box and popups from `y-explorer`.
