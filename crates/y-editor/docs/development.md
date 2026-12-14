# y-editor — development

The files, and what to hold to when changing them. How the parts work together
is in [architecture.md](architecture.md).

```sh
cargo test -p y-editor -p y-dit -p y-dit-config -p y-textedit -p y-text
cargo clippy -p y-editor --all-targets --no-default-features
cargo build -p y-dit --no-default-features   # must build too
```

The features `preview`, `bookmarks`, `hex` and `regex` are on by default; each
application passes on its own.

## Layout of `src/`

| | |
| --- | --- |
| `startup/` (`run.rs`, `instance.rs`, `location.rs`, `ipc.rs`) | start, one window or several, `file:line:column`; the window class and the message that has every window read its settings again |
| `identity.rs`, `identity/names.rs` | what the frame is given; which application is running |
| `host.rs`, `app/host_window.rs`, `app/host_input.rs` | what an application adds around the editor: the interface, then the window's side |
| `app.rs`, `app/messages.rs` | the window: its state and messages |
| `app/focus.rs` | who has the keys, who holds the mouse |
| `app/content.rs` | what a tab shows |
| `app/input.rs`, `app/paint.rs` | keys and mouse; layout and painting |
| `app/commands_window.rs`, `app/menu.rs`, `app/contextmenu.rs` | running a command; showing menus and what is on in them (`app/contextmenu.rs` (`Context::allows`) holds the conditions) |
| `app/documents.rs`, `app/dialogs.rs`, `app/watch.rs`, `app/closing.rs`, `app/tabs_window.rs`, `tabs.rs` | tabs, the open and save dialogs, reloading a changed file, closing, the tab menu |
| `session.rs`, `session/` (`recent.rs`, `transfer.rs`), `app/session_window.rs`, `app/named_sessions.rs`, `app/recent_window.rs` | sessions, named sessions, recent files, a tab on its way to another window |
| `app/moving.rs` | moving a tab to another window |
| `find.rs`, `find/` (`layout.rs`, `tips.rs`, `search.rs`), `app/find_window.rs` | find and replace: the card, and the search on a worker |
| `preview.rs`, `preview/` (`split.rs`, `off.rs`), `app/preview_window.rs` | the preview and the divider; `off.rs` stands in without the `preview` feature |
| `clipboard.rs`, `clipboard/panel.rs`, `app/clipboard_window.rs` | the internal clipboard and its panel |
| `app/access.rs` | read-only and followed files |
| `bookmarks.rs`, `app/bookmarks_window.rs`, `app/bookmarks_window/off.rs` | bookmarks, kept per file; `off.rs` stands in without the `bookmarks` feature |
| `app/settings.rs`, `app/instance_window.rs` | the settings file in the window; what a second start asks |
| `app/tip.rs`, `app/timers.rs`, `app/zoom_window.rs`, `zoom.rs` | the tabs' tooltip, the timers, the zoom and its panel |
| `app/status.rs`, `app/toolbar.rs`, `app/table_picker_window.rs`, `table_picker.rs` | the status bar, the Markdown toolbar, the table size picker |
| `palette.rs`, `palette/list.rs`, `app/palette_window.rs` | the command palette and the other list cards |
| `commands.rs`, `commands/table.rs` | every command and its default keys; its name, group and label |
| `lib.rs`, `sample.rs` | what an application and its settings app use; the sample the settings app shows |
| `config.rs`, `config/` | `y-dit.xml` and the themes: `Settings` (as written), `Config` (what runs), `SettingsFile` and `ThemeDocument` (written back, comments kept); the commented default is `apps/y-dit/rsc/y-dit.xml`, the shipped themes `crates/y-editor/rsc/themes/` |

## Rules

**Memory is the product.** A file is never read whole, and nothing as large as
the window is kept: a buffer painted into is discarded after the paint. What a
list shows is read when it is shown where possible.

**Never lose text.** Unsaved text is written beside the settings; what cannot be
put together again is left in the backup folder.

**A new command** is a variant in `commands.rs` (with its default keys, if it
has some) and a row in `commands/table.rs` (name, group, label, whether it needs
a text), is run in `app/commands_window.rs`, and gets its condition, if it has one, in
`app/contextmenu.rs` (`Context::allows`). Then each application's shipped settings file
and manuals.

See also the [coding rules](../../../docs/coding-rules.md).
