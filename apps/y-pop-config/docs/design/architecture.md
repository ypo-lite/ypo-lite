# y-pop-config: how it works

A WinUI 3 settings app for `y-pop.xml`, built like `y-snap-config` (`windows-reactor`
plus the shared [`ui-kit`](../../../../crates/ui-kit/docs/ui-toolkit.md)); every config app follows
[`config-apps.md`](../../../../docs/design/config-apps.md). What the file can hold and
what the editor must offer is [`spec.md`](spec.md); [`mockup.html`](mockup.html) is its
static mock (the reference for layout and behaviour, not for looks). What is not built
is in [`../todo/`](../todo/). The user's view is the [user manual](../user-manual.md).

## The model: an owned tree that loses nothing

`y_pop::settings` (in the `y-pop` library, next to the reader so both apply the same
rules) is the editable form of the file. The runtime `ConfigTree` expands `%vars%`
and interns strings, so it cannot be written back; the editor inserts and moves
constantly, so the arena's "build once, never mutate" design does not apply either.

- `Settings { defaults, skin, variables, file_notes, roots, search, warnings }`;
  `Entry = Item | Comment`; `Item { id: ItemId, kind, lead (attached comments), name,
  icon, tooltip, hotkeys, flags, show_shortcuts, popup, app: Option<AppFields>,
  inner_comments, extra_attrs, children }`. Every string is **raw** (`%win%\notepad.exe`,
  never expanded). `ItemId` is a counter assigned at load, stable across moves; the UI
  keys rows and selection by it, and a screen addresses a root by id, never by index.
  Search-only items take ids from the same counter.
- **Comments are kept** (`y_core::xml` keeps comment nodes and a "blank line before"
  flag; `Element::children()` still returns elements only, so the other readers are
  untouched). A comment directly above an item with no blank line is *attached*
  (`lead`); elsewhere it is a free `Entry::Comment`; before the root it is a file note
  (`prolog`/`intro`/`epilog`). Variables and skin are written before the menus,
  whatever their order in the file.
- **Nothing is lost on save.** Unknown attributes are kept in `extra_attrs` and written
  back (still warned). An element the reader rejects (an unknown element, an `<app>`
  with no target) becomes a **disabled-item comment** holding its original XML, listed
  in the warnings banner. `Settings::load_from` takes its warnings from the real
  reader (`config::load_str` on the same text), so they are exactly y-pop's.
- **Writing** (`Settings::to_xml`, on `y_core::xml::Writer`): attributes in a fixed
  canonical order per element, defaults omitted, tri-states written only when set,
  `--` in a comment written `- -`, multi-line comments re-indented. Idempotent: saving
  twice gives the same bytes. `save_to` writes a temp file in the same folder and
  renames it over the original, and keeps one `y-pop.xml.bak` from before the first
  save of a session. Round-trip tests: the shipped `rsc/y-pop.xml` → `Settings` →
  `to_xml` → `config::load_str` with no warnings and the same raw values and comments.
- `builtins`, the `DEFAULT`/`FLAT`/`DARK` palettes and `launch` live in the library, so
  the app resolves built-ins on this PC, previews the real skins and runs "Run now"
  exactly as y-pop launches.
- **Variables**: renaming rewrites every `%old%` in items and later variables
  (`rename_variable` refuses an empty, `%`-containing or duplicate name and says why);
  deleting a used one says where; order matters (a variable only sees those above it).
  `Settings::tokenize` rewrites a target into variables (longest folder, own variable
  over a built-in, folder boundary, case-insensitive) for "Could be written … · Use it".

## Talking to y-pop

`y_pop::ipc` mirrors `y_snap::ipc`: class, config exe, instance and title names, a
registered reload message, `request_reload`, `is_running`. Save writes the file, then
requests a reload; y-pop builds the new tree and swaps it only if it loads (hotkeys and
tray icons are rebuilt after; a popup open at the time defers it), so a broken file
keeps the old configuration. Status: "Saved and applied" or "Saved — y-pop isn't
running". Going the other way, y-pop starts the app with `--select <path>` (the
positions among siblings, `2/0/5`; `s/<n>/…` for a search-only item; `search` for the
page) or `--new-app` (`--name --target --args --icon --dir`); a running app is handed
the request through `y-pop-config.request` next to `y-pop.xml`, polled twice a second.
The app is single-instance (`CONFIG_INSTANCE`) and brings the open window forward.
The `<settings/>` node kind (like `<about/>`/`<quit/>`) launches `y-pop-config.exe` from
next to `y-pop.exe`, falling back to opening the XML with a notification.

## The shell

`ConfigApp { settings, path, screen, selection (per root), show_comments, picker states,
undo: Option<Settings>, dirty, status }` with `Screen = General | Skin | Variables |
Search | Menu(ItemId) | SearchOnly(ItemId)`. The window shell is `ui-kit::shell`
(`BarStatus`, `warnings_banner`; minimum 560×472): a `NavigationView` with "Settings"
(General, Skin, Variables, Search) and "Tray menus" (one entry per root, with its first
hotkey as a hint, then "New tray menu"), "Only in search" for search-only items. These
group parents are expanded items that do not select (`NavigationView` has no header
item in `windows-reactor` 0.100). The status bar holds Save (accent, disabled when
clean), Reload (asks inline when there are unsaved changes: no `ContentDialog`), the
"Show comments" toggle (Variables and tray menus only) and the message. **One level of
Undo** (a snapshot of `Settings` before a destructive edit: move, move to, delete, turn
into a menu, a merge of file notes) shown as "Deleted X — Undo"; deleting a tray menu
asks first. Per-user UI state (last screen, show comments) is kept in `y-pop-config.ini`
(`prefs.rs`), never in `y-pop.xml`. A multi-line `TextBox` is mounted empty and filled
one render later (`notes_ready`) or WinUI keeps only its first line.

## Screens

- **General**: menu style (`segmented`), overlay layout chips (Runner and Radial
  disabled, "Coming later"), shell-execute and show-shortcuts switches, the file's
  location with "Open folder" / "Edit XML…", and the file notes as **one** multi-line
  box (the first edit merges them into one note at the top, with Undo).
- **Variables**: a `Table` (name, value, "resolves to", "used by" with the places in a
  tooltip), ↑/↓/delete always visible, spanning comment rows, hidden comments leaving a
  marker on the next variable; the built-ins as a read-only table.
- **Tray menu** (`menu_view.rs`, `inspector.rs`, `app_form.rs`, `tree.rs`,
  `menu_edit.rs`): a **custom outline, not `TreeView`** (each row a keyed `Grid` of
  expand button, the row `Button` — Accent when selected — and a hidden-comments
  button), beside an inspector in a `Split` (minimums 300 / 320; stacked, the
  inspector sits under the outline; side by side the page does not scroll, the panes
  do). New items land at an **insertion point** (after the selection, inside it if an
  expanded group, an attached comment standing for its item), shown as a keyed marker
  row. `tree.rs` is pure and unit-tested: `insertion_point`, `insert`, `move_up/down/
  out/into/to`, `duplicate` (new ids, no attached comments, no hotkeys), `delete`,
  `wrap_in_group`, `rows` (flatten for display). Moves step over *items*, never
  comments. The inspector has a move bar (each direction enabled on its own, tooltip
  saying why not), a "Move to…" box keyed by the item's place so it starts over, and a
  "Written to y-pop.xml" preview from the real writer; fields are keyed by `ItemId`
  so nothing leaks between items. A root that is not a group has no outline ("Turn
  into a menu"). The app form has a target mode (Program or file / Folder as submenu /
  Store app, the other mode's value stashed for the session), a target readout (found /
  not found / not checked for bare names, networks and addresses; the disk check never
  blocks), Insert variable, launch fields, folder fields (filter, depth with words,
  open-folder), "Run now", and hotkeys.
- **Hotkeys and keys**: one `key_modal` (`key_edit.rs`; targets `Item(id, n)`,
  `SearchHotkey`, `Action(n)`, `MenuKey`), a draft until OK (Cancel touches nothing),
  built on `ui_kit::key_picker_with` (`KeyRules`: which modifiers and keys, plus a
  problem line). Keys are never typed. A combination used twice is flagged ("Also used
  by X"), over items **and** the search hotkey, plus `keycheck::reserved_for` ("Windows
  keeps this for Search"): a warning, not a refusal. Action shortcuts are validated by
  y-pop's own `Chord::parse`.
- **Icons**: `y_core::png::encode_rgba` (a PNG written by hand, stored deflate, no WIC)
  and `Icon::to_png` feed `Image::source_data`; `app_icons.rs` loads each `IconSpec`
  (file+index, folder, stock, Store app) once on the thread pool and answers with
  `Msg::IconLoaded`, in a fixed box so rows do not move. The **icon picker** is a modal:
  sources (own program, `shell32.dll`, `imageres.dll`, `explorer.exe`, `ddores.dll`,
  Other file…), 96 icons a page, edits live, Cancel restores. `icon="@app"` is the
  reserved value for a Store app's logo (the shell's own image, 64 px).
- **Creating apps fast** (`from_file.rs`, `start_menu.rs`): any path becomes an item
  (`.exe`, `.lnk` through `IShellLinkW`, folder, document, `shell:AppsFolder`, with
  paths tokenized). Files can be dropped on any row (on a group: inside it, unfolded;
  elsewhere: after it) or on the strip under the rows; the **origin strip** ("Created
  from X") offers the one-click alternatives (keep as shortcut / use target, submenu /
  open folder, absolute path / variables) and is never saved. The "App…" panel has
  Browse… (multi-select dialog, `y_core::dialog::open_files`), Manual, and a dialog
  with **Start menu…**, **Store apps…** and **Running apps…** sources (searchable,
  ticked, "already in this menu"; scanned on the thread pool, the Start menu once per
  session, the running list each time).
- **Skin**: eight theme cards (Native, Default, Flat, Dark, Auto and y-pop's own
  Graphite, Midnight, Sand), each a picture drawn by the real painter
  (`y_core::menu::preview::render_menu` builds the `MEASUREITEMSTRUCT`/
  `DRAWITEMSTRUCT` Windows would send over a 32-bit DIB and calls
  `handle_measure_item`/`handle_draw_item`: no second copy of the drawing rules;
  `windows-reactor`'s `Brush` has no gradients). Overrides (`skin.rs`, every edit a
  function on `Settings`): five colours that read "theme: #…" until set, padding, margin,
  edge rule, and Border / Gradient fill / Icon-column gradient each written whole or not
  at all, "N overrides on top of X" and Reset all (one Undo step; comments inside
  `<skin>` survive). Colours are opaque (GDI has no alpha). A handler ignores a value
  equal to the one in effect, since `NumberBox`, `ComboBox` and `ColorPicker` report a
  value on first render. Native with an override is drawn as Auto, as the loader does.
  The search window has its own look (`y_pop::search::preview`, drawn on the window's
  own layout): five colours and Border only.
- **Search** (`search_view.rs`, `search_edit.rs`, `search_only/`): everything in
  `<search>` editable. The page follows what y-pop does, not the XML:
  Opening (hotkey with keycaps, Override only when there is a key, Open collapsed) ·
  Empty box (Recent as a switch and count — off removes `<recent>`, disabled with the
  reason while history is off — and the **Browse list** of Tray menus and search-only
  groups, the only thing that reorders) · Results · Also searched (folders, Start menu,
  plugins, no arrows; plugins are listed and removable, never edited) · Actions (a table
  with keycap shortcuts, menu key, quick pick, Reset) · Turn search off (asks when it
  would remove groups, folders or edited actions; one Undo step). With no `<search>` the
  page is a note and **Turn search on**. Sections shown are what y-pop uses
  (`sections()`, pinned to y-pop's own reading by a test), so rows y-pop drops show as
  ignored and removable; the first edit writes the implied defaults out, and *Back to
  the default sections* keeps search-only items and plugins. `<search>` is created by the
  first edit that changes something and removed **only** by `turn_off` (an empty
  `<search/>` turns search on). Renaming a tray menu follows the *menu*, not the text, in
  `<menus include>` (a `;` in a name is refused with a message); deleting one drops it
  from `include` in the same Undo step. Search-only groups and folders open the tray
  menu screen as their own pages (`Screen::SearchOnly`) with what does not apply hidden
  (default item, hotkeys, open on hover, menu style, shortcuts, "Turn into a menu"). The
  `tree` finders see both lists (`Top::Roots`/`Search`, `search_only` for the top-level
  ones, whose order is the sections list's); `Settings::all_items()` is tray plus
  search-only, `items()` stays tray-only for hotkey conflicts.

## Decisions that held

- `ui-kit` is the home of anything two graphical apps share; the generic half of
  `reorder` stayed in `y-snap-config` (it names its `Msg`). `y_core::shell::
  ClipboardFlusher` fixed an exit crash after copying from a `TextBox`.
- Logic without a window is tested without one (`tree.rs`, `search_edit.rs`, `skin.rs`,
  `from_file.rs`, `menu_tests.rs` through `test_app`); view code only maps state to
  controls. No `unsafe` in the app crate: COM and Win32 sit in `y-core`.
- Why the Search screen was redone once: its first version mirrored the XML (children of
  `<search>` as rows of one table, raw text boxes for every key), so it offered controls
  that did nothing in y-pop. The lesson kept: a screen is designed against what the
  application does, and "done" means a person can see the effect in the application.
