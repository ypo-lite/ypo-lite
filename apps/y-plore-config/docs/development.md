# Y-Plore-config: development

How the settings app is built. To use it, see the
[user manual](user-manual.md); how it is built, with what was decided and why, is
[`design/architecture.md`](design/architecture.md); what to look at in a real window is
[`todo/live-checks.md`](todo/live-checks.md). Read
[`crates/ui-kit/docs/ui-toolkit.md`](../../../crates/ui-kit/docs/ui-toolkit.md) before adding or
changing a screen, and [`docs/design/config-apps.md`](../../../docs/design/config-apps.md)
for how the config apps are made.

```sh
cargo run -p y-plore-config      # the app, on the files y-plore uses
cargo test -p y-plore-config     # the shell's logic, no window needed
```

## Where things are

| File | Role |
| --- | --- |
| `src/main.rs` | `ConfigApp` (the `Draft`, the folders as read, the page-local state), `Msg`, `update`, the shell: navigation in two groups, banner, the bar (Save, Reload, the D2 question) |
| `src/edit.rs` | every edit the screens make, as plain data (`Edit`) and one function (`apply` on the `Draft`, so a file type keeps its comments), clamped to the reader's ranges; an unchanged value is not an edit; `undo_label` says which edits are worth an Undo; how extensions are read and which repeat an earlier line |
| `src/simple.rs` | General, Tabs, and Sidebar and navigation; the helpers the other screens share (`choice`, `switch_setting`, `name_combo`) |
| `src/list_view.rs` | File list: `<list>`, a new tab's display, the file types' table and what each line would do |
| `src/open_with_view.rs` | Open with: the programs by extension and the two fallbacks (no extension, unknown), what each line would do |
| `src/marks_view.rs` | Cut and copy: a card per mark, its preview drawn by WinUI (D5's approximation) |
| `src/catalog_view.rs` | Icons and colours: the two tables, their uses and problems, the glyph grid (`ui-kit`'s), a file's icons, the inline `ColorPicker`; `CatalogUi`, the open editors |
| `src/git_view.rs` | Git: running, where it shows, the states' table in the order of urgency; `program_problem` |
| `src/folders_view.rs` | Favourites, Folder looks, Git trust: each a list of lines (`line_button`, `line_content`, which also marks a missing folder), one line's fields open under it (`ConfigApp::open_row`, by path); Missing folders (`missing_entries`, `missing_view`); over the folders file as last read; the trust question (`trust_modal`) |
| `src/folders_edit.rs` | every change of the folders file (`FolderEdit`, by path), pure (`apply`), written at once through `folders::update` (`write`); `FolderUndo`, the before and after of the last write |
| `src/favourite_key.rs` | a favourite's key: `ui-kit`'s picker in a dialog; what Y-Plore would say of a key (`y_plore::shortcuts`) |
| `src/problems.rs` | problem markers: the settings as Save would write them, read back by Y-Plore's reader (`y_plore::settings::problems`), each warning given its screen and line (`Problems::of`, after every change) |
| `src/pickers.rs` | choosing an icon or a colour of the catalog by sight (`Pick`, the field button and the grid of choices), and the pictures every screen draws them with |
| `src/file_icons.rs` | the icons read from files, and how many a file has, on the thread pool (`ConfigApp::request_icons` after every message) |
| `src/screens.rs` | each screen's title, symbol, lede and group; the placeholders of those not built yet |
| `src/watch.rs` | `Files`, `Stamp`: both files looked at twice a second on the thread pool |
| `src/prefs.rs` | the last screen, in `y-plore-config.ini` next to `y-plore.xml` |
| `src/tests.rs` | the app driven without a window, over files in a scratch folder |

Everything that is not window code is in the `y-plore` library: the settings and
their round trip (`settings`, `settings::kept`, `settings::write`), the edits
(`settings::edit::Draft`), the folders file (`folders`), the shipped file
(`settings::DEFAULT_XML`), and the names both programs share (`ipc`: the
screens and their `--screen` words, the paths from the command line, whether
Y-Plore runs).

## Rules that held

- **Two files, two ways of saving.** The settings are a `Draft` held until Save;
  the folders are never held with changes (Y-Plore writes that file too), so the
  folders screens will write at once and the app reads the file again whenever
  it changes.
- **Save never overwrites bytes it has not seen** (D2). The app keeps the bytes
  it read or wrote last (`disk`); a stamp that changed only means *look again*,
  and the bytes decide. Its own save changes the stamp too, and is recognised
  that way.
- **No reload request** (D3): Y-Plore watches both files.
- **One level of Undo**, as in `y-coustic-config`: the whole `Draft` cloned
  before an edit that takes something away (`Edit::undo_label`). For the
  folders file, the file before and after the last write (`FolderUndo`): Undo
  writes *before* back through `folders::update`, only while the file still
  says *after* (the plan said "the entry"; the whole file is simpler and
  never wrong, at the cost of refusing an Undo after an unrelated change by
  Y-Plore). A name typed merges its writes into one Undo.
- **The folders file is never held.** Each action is one `folders::update`
  (on the UI thread: the file is small and next to `y-plore.xml`), then the file
  is read again; an entry is named by its path, since Y-Plore may have moved
  rows since the drawing. A file with any warning is written by neither
  program: the screens grey everything and say so.
- **Problem markers are what Save would write**, read back by Y-Plore's own
  reader: the warning's line finds its element, the element its screen and
  line (`problems.rs`). A screen that checks a line itself (file types, icons,
  colours) shows the reader's words only when it found nothing, so nothing is
  said twice. The banner stays about the files on disk.
- **Every action is a control** (11.2): buttons, combos, switches, check
  boxes, boxes, the colour picker; no pointer-only handler, so Tab reaches all
  of it.
- **Folders checked in the background.** `ConfigApp::request_checks` (after
  every message, as `request_icons`) sends the paths never checked to
  `y_plore::folders::check` on the thread pool, 5 s a root; the answers are
  kept by `folders_view::folder_key` until *Check again*. A path added since
  (by us or Y-Plore) is checked when it shows up. The clean-up's removals are
  one `FolderEdit::RemoveEntries`: one write, one Undo.
- **Trust asks first** (D8): a `FolderEdit` that gives trust (`trusts()`) waits
  in `confirm_trust` for the question's OK. The sentence is the one of
  Y-Plore's dialog; the repository's own configuration is not analysed here (a
  folder may hold many), Y-Plore asks for what it needs when it gets there.
- **A box whose text is not the model's.** A file type holds its extensions
  read from what is typed, so `rs ` is `rs`: given back to the box, the space
  would be eaten before the next extension. The same for a name (kept
  trimmed), a glyph's code (kept as the glyph) and an icon's path.
  `ConfigApp::typing` keeps the typed text of the one box in use
  (`edit::TextField`); a line moved, added or removed, another edit, a screen
  change or a reload drop it.
- **Nothing read from disk while drawing.** File icons and a file's icon count
  come from the thread pool (`file_icons`); a symbol stands in until then.
- **Renaming does not follow the uses.** The library reports them
  (`uses_of_icon`, `unknown_icons`); the screen shows both, and changes nothing
  else (the folders file is written at once, a settings edit waits for Save:
  following the uses would mix the two).
- The rules of `y-coustic-config` hold too: a screen is a function of the state
  and a `Viewport`; an unchanged value is not an edit; nothing is lost silently.

## Limits found

- `NavigationView` has no header item in this version of `windows-reactor`: the
  two groups are expanded parents that do not select, as in `y-pop-config`.
- The files are polled, not watched with a change notification: one `stat` per
  file per half second while the window is open, and nothing to close.
- The marks' preview is WinUI's (D5): no dashes in this `windows-reactor`, so a
  dashed or dotted bar is a column of short bars; the accent is WinUI's, which
  is the tabs' accent only when Windows' accent is.
- Git has no preview of its badges and shapes: they are Y-Plore's own painting
  (plan, Phase 10).
- A glyph cannot be drawn in a colour: `FontIcon` takes no foreground in this
  `windows-reactor`. The swatch goes beside it.
- The *Browse…* dialog's owner is the foreground window, as in `y-pop-config`
  (the reactor gives no window handle).
- The icon-file pickers of `y-pop-config` and `y-snap-config` were not lifted
  into `ui-kit` (D9): each is bound to its app's model; only the glyph grid is
  shared. To do if a fourth app needs one.
- A second launch brings the open window forward but does not change its screen
  (Y-Plore's *Manage favourites…* while the app is open on General leaves it
  there). `y-pop-config` passes such requests through a file; to do if it
  matters.
