# y-dit-config: development

How the settings app is built. To use it, see the
[user manual](user-manual.md); the decisions and their reasons are in
[`design/architecture.md`](design/architecture.md); what to look at in a real
window is [`todo/live-checks.md`](todo/live-checks.md). Read
[`crates/ui-kit/docs/ui-toolkit.md`](../../../crates/ui-kit/docs/ui-toolkit.md)
before adding or changing a screen, and
[`docs/design/config-apps.md`](../../../docs/design/config-apps.md) for how the
config apps are made.

```sh
cargo run -p y-dit-config
cargo test -p y-dit-config                        # no window needed
Y_DIT_SAMPLES=<folder> cargo test -p y-dit sample  # the previews, as PNG files
```

## Where things are

| File | Role |
| --- | --- |
| `src/main.rs` | `ConfigApp`, `Msg`, `update`, the shell: navigation, banner, the bar, Save, Reload, Undo |
| `src/edit.rs` | the edits of the settings, as data (`Edit`) and one function |
| `src/simple.rs` | General, Markdown, Clipboard, Tabs |
| `src/editor_view.rs`, `src/languages.rs` | Editor, Languages |
| `src/widgets.rs` | the toolkit's controls bound to edits |
| `src/colours.rs`, `src/colours_view.rs` | the `<colors>` of the settings or of a theme (`Rules`), and the swatches both screens use (`Palette`) |
| `src/themes.rs`, `src/themes_view.rs` | the themes held until Save (`ThemeEdit`), and the Themes screen |
| `src/preview.rs` | the sample picture, drawn again only when it would look different |
| `src/icons.rs`, `src/icons_view.rs` | the tab icon rules |
| `src/keys.rs`, `src/keys_view.rs` | `<keys>`, and the screen with its key picker |
| `src/problems.rs` | what is marked ⚠ |
| `src/document.rs`, `src/screens.rs`, `src/prefs.rs` | loading, the navigation entries, the last screen (`y-dit-config.ini`) |

Everything that is not window code is in `y-editor`: `config` (the reader,
the writer, themes, tab icons), `commands`, `ipc` and `sample` (the preview's
painter).

## Rules that held

- **The app never parses the XML.** `y_editor::config` reads and writes; a list is
  changed through its `List`, so comments follow their entry.
- **An unchanged value is not an edit.** Controls report a value when first set,
  the colour picker included (`ConfigApp::picked`).
- **Undo is one level**: the settings and the themes cloned before an edit that
  takes something away. A row editor's *Cancel* works the same way.
- **The preview reads no file**: it is given the themes, so it shows what is not
  saved.
- **A new setting** goes in y-editor (reader, writer) and y-dit (`rsc/y-dit.xml`, its
  configuration reference), then an `Edit`, a control, and the
  [user manual](user-manual.md). A new command needs nothing here: Keys lists
  `commands::NAMES`.

## Limits found

- `windows-reactor` has no key events: the key picker offers keys to click, it
  does not record a press.
- A `NumberBox` clamps and reports the clamped value, so its maximum is never
  under what the file says.
- A slider moved to another range reports on the way: each kind of pinned width
  has its own control.
- The font list is the monospaced faces only; a typed font that is not among
  them is marked, though y-dit may well draw it.
