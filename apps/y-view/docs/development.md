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
| `current` | the tab shown, as the window works on it |
| `pasted` | the files of pasted pictures |
| `session` | the tabs kept for the next start |
| `encode` | writing a PNG |
| `file_stream` | our own file given to WIC, to read or write |
| `thumbs`, `tiles` | thumbnails held, and where their cells are |
| `backdrop`, `status` | the checkerboard; the status bar's line |

The window is `src/ui/`: `window.rs` (state and messages), `paint.rs`, `menu.rs`,
`navigate.rs`, `looking.rs` (mouse and view), `gallery.rs` (strip and grid),
`tabs.rs`, `files.rs`, `pasting.rs`, `session.rs`, `renaming.rs`, `toolbar.rs`, `side.rs`, `start.rs`,
`probe.rs`, `browser.rs` (where the grid's pictures open, and `Browser`:
what the window keeps for the grid, as `App::browser`).

## Things to know

- **Memory first.** A picture is decoded at the size shown, a zoomed one for a
  region, and nothing is kept for a tab not shown. No codec or COM is loaded
  before there is a picture. Say what a feature costs before adding it.
- **Pasting.** `y_core::clipboard::read_picture` picks the source (a PNG as it
  is, a `CF_DIBV5` with alpha, else `CF_BITMAP` in bands) and `encode.rs`
  writes it with WIC, on the window's thread. That is an exception to "the UI
  never waits", kept because it was short when measured (release build,
  2026-12-25): 22 ms for 1920 by 1032, 64 ms for 2160 by 3780, 88 ms for 1800
  by 1800 with alpha. A picture with alpha costs the most for its size;
  measure again with `cargo run --release -p y-view --example paste_timing`.
  Never read `CF_DIB`: Windows leaves the whole bitmap in the process. A copy
  that was needed is given back by opening the clipboard after its next change
  (measured: `scripts/y-view-png-spike`).
- **The tab shown** is a `CurrentTab` (`App::tab`); the list in `Pages` has a
  record of it that is stale until `Pages::keep` (`App::stash`). Call it before
  anything reads or moves the list.
- **The strip and the session** follow `App::sync_tabs`, which `App::arrive`
  calls, not `App::request`: that one runs on each step of a drag or a zoom.
  What changes the page of the tab shown ends in `arrive`.
- **An unsaved picture** is `Place::Unsaved`; `Walk::hold` shows it with no
  folder. What would give its tab something else opens a new tab, and
  `App::close_after_asking` is the one place that asks, for a tab, the other
  tabs or the window; nothing is let go before the last answer.
- **Its file** (`pasted`) has a random name, in `pasted` of the state folder;
  the name shown is the tab's (`Place::Unsaved`). Only such a file is taken
  from another window, and only such files are removed. It is an ordinary file,
  so that it outlives the process: a window holds those of its tabs open
  (`pasted::Held`), which keeps a sweep away, and removes one when no tab has it.
  A paste sweeps the files nobody holds **and no session names**; a session that
  cannot be read stops the sweep. A window taking the tab makes its own copy
  (`App::copy_in`) before the first one lets go; a new one says so on its
  standard output.
- **The session** (`session`, `ui/session.rs`). The window holding
  `session/lock` (`y_core::home`) keeps it in `session/session.txt`, one line a
  tab, as `Page::encode`. Every other window writes only its unsaved pictures,
  in a folder of `windows/`; a start takes in the folders whose lock is free.
  Written when the tabs change (`Keeper::note`, from `sync_tabs`: not on a zoom
  or on the next picture), when the window closes and when Windows ends its
  session. Nothing is written before the restored tabs are in the window
  (`WM_RESTORE`). A window started with a file does not take the session unless
  `with-file` says so.
- **The UI never waits.** Decoding, thumbnails, file operations and folder
  listing are on threads that post their result back. So is the question
  "is this a folder?" (`probe.rs`), for a path the listing does not describe:
  command line, hand-over, drop, history, places. A late answer is ignored.
  `open_file` and `open_dir` do not read the disk. Still on the window's thread:
  the settings file and its app (`ui/settings.rs`), on the local disk.
- **One limit on pixels** (`decode/wic.rs`, 200 MiB): an allocation that fails
  ends the process. A full-size read is at 24 bits when asked and the file's
  format has no transparency, else at 32.
- **A new format** goes in `formats.rs`, in the installer's list
  (`installer/ypo-lite.iss`) and, if it needs a Store extension, in
  `decode/failure.rs`.
- **A new setting** is described for the settings app in its
  [development notes](../../y-view-config/docs/development.md#adding-a-setting).
- The window, tabs, menus and settings plumbing come from `y-core`; the file
  list's sidebar, start page, path box and popups from `y-explorer`.
