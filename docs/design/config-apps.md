# How a configuration app is made

The recipe for a settings app of the suite: a WinUI 3 editor for one
application's XML file, built on `windows-reactor`, `ui-kit` and `y_core`. It is
drawn from the ones that exist, in the order they were made:

| App | Edits | Its doc | What it taught |
| --- | --- | --- | --- |
| `y-snap-config` | `y-snap.xml` | `apps/y-snap-config/docs/todo/roadmap.md` | the toolkit (`ui-kit` grew out of its bugs); a Save that drops the comments is a poor first impression |
| `y-pop-config` | `y-pop.xml` | `apps/y-pop-config/docs/design/architecture.md` | comments kept, `xml::Writer`, the ipc reload, the WinUI traps |
| `y-coustic-config` | `y-coustic.xml` | `apps/y-coustic-config/docs/design/architecture.md` | the cleanest precedent: the phase order below, `edit.rs`, a preview drawn by the app's own painter |
| `y-plore-config` | `y-plore.xml`, `y-plore-folders.xml` | `apps/y-plore-config/docs/design/architecture.md` | two files (settings saved, folders written live), problem markers, a Missing folders check |
| `y-view-config` | `y-view.xml` | `apps/y-view-config/docs/design/plan.md` | no full writer: Save changes only the edited values in the file's text |
| `y-dit-config` | `y-dit.xml`, `themes\*.xml` | `apps/y-dit-config/docs/design/architecture.md` | files added, renamed and deleted at Save; the preview by the application's painter |

**Copy `y-coustic-config`, not `y-snap-config`.** Read this page, then
[`crates/ui-kit/docs/ui-toolkit.md`](../../crates/ui-kit/docs/ui-toolkit.md) (the screen rules
and the WinUI trap table), then
[`windows-reactor.md`](windows-reactor.md) when a control does something
unexpected.

## The principles

1. **The application owns its settings; the editor only shows and edits them.**
   Reading, defaults, ranges, validation, warnings and writing are in the
   application's *library* (`y_coustic::config`, `y_pop::settings`). The editor
   never parses the XML itself and never copies a range or a default: it calls
   the same reader the application runs, so what the editor accepts the
   application loads.
2. **Nothing in the user's file is lost silently.** Comments, blank lines,
   unknown attributes and elements the reader rejects are kept and written back
   (a rejected element as a comment holding its XML, listed in the banner). The
   shipped file is mostly explanation; the first Save must not delete it.
3. **One writer.** The library writes the file with `y_core::xml::Writer`, so the
   application (when it writes its own file) and the editor produce the same
   bytes. Saving twice gives identical bytes.
4. **Safe save.** Write a temporary file in the same folder and rename it over
   the original; keep one `<name>.xml.bak` from before the first save of a run.
5. **Every edit is data.** An `Edit` enum and one `apply(&mut Settings, Edit) ->
   bool` (in the library when the application needs it too, in the editor's
   `edit.rs` otherwise), clamped to the reader's ranges. **An unchanged value is
   not an edit**: WinUI reports a value when a control is first set, and opening
   a screen must not make the file dirty.
6. **Logic first, view second.** Edits, list operations (add, remove, move,
   duplicate), problem lookups, pickers' drafts: all tested without a window.
   Views are functions of the state and a `Viewport`.
7. **The application applies a save at once.** Either it watches its file, or the
   editor asks it to reload (`ipc::request_reload`). A broken file keeps the
   previous configuration running and says why.
8. **Warnings never block.** What the application would warn about is a banner
   above every screen and a ⚠ on the row concerned, with the message as tooltip.
   Severity follows the repository rule: malformed XML aborts the load with a
   line number; anything else recognised-but-wrong is a warning and the rest
   loads.
9. **Every action is a real control** (`Button`, `ToggleButton`, `ComboBox`,
   `NumberBox`, `Slider`, `ToggleSwitch`, `TextBox`, `ColorPicker`): no
   pointer-only `Border`. `windows-reactor` has no key events; this is how the
   app stays usable with Tab, Enter and Space.
10. **A preview is drawn by the application's own painter** when the application
    draws something (Y-Coustic's HUD, Y-Pop's skins): the painter moves into the
    library and renders to a PNG (`y_core::png`), never a second copy of the
    drawing rules. Where that is too invasive, a simpler preview and a note.
11. **Light by default, like the rest of the suite**, but it is a WinUI app: it
    needs the Windows App Runtime and costs tens of MB while open. It is started
    when needed, closed after, never resident.

## The pieces, and where each lives

| Piece | Where | Precedent |
| --- | --- | --- |
| `Settings`: the typed values, `load_from`, `parse`, `warnings` | application library | all three |
| Comment and unknown-content keeping: the pieces (`Note`, `Part`, `Section`, `walk`, `element_xml`, the writing helpers) | `y_core::xml::kept` | Y-Coustic and Y-Plore use it; Y-Pop keeps its own `Entry` tree, shaped by its menus |
| The shape of the app's file (its `Kept`: sections, lists, parts parallel to the typed lists) | application library | `apps/y-coustic/src/kept.rs`, `apps/y-plore/src/settings/kept.rs` |
| `to_xml` on `xml::Writer`, `save_to` (temp + rename + `.bak`) | application library | `y_coustic::config` |
| `DEFAULT_XML = include_str!("../rsc/<app>.xml")` | application library | `y_coustic::config::DEFAULT_XML` |
| `ipc`: `CLASS`, `CONFIG_EXE`, `CONFIG_INSTANCE`, `CONFIG_TITLE`, `reload_message`, `request_reload`, `is_running` | application library | `y_coustic::ipc`, `y_pop::ipc`, `y_snap::ipc` |
| *Settings…* entry that launches `<app>-config.exe` from next to the executable, else opens the XML with a note | application | Y-Coustic's and Y-Snap's tray menus |
| Reload on the message (or on the file changing) | application | Y-Coustic `on_message` |
| `Edit` and `apply` | editor `edit.rs`, or library | `apps/y-coustic-config/src/edit.rs` |
| Shell: navigation, banner, action bar (Save, Reload, Undo, *Start with Windows*) | editor `main.rs` on `ui_kit::shell` | `apps/y-coustic-config/src/main.rs` |
| Per-user UI state (the last screen…) | `<app>-config.ini` next to the XML, never in the XML | `apps/y-coustic-config/src/prefs.rs` |
| Pictures (glyph, icon, HUD…) | library renderer → PNG | `y_coustic::paint::render_png` |

What two editors need goes into `ui-kit` (never importing an app's `Msg`); what
two applications' libraries need goes into `y_core`. A third copy of the same
thing is the sign to lift it, as the comment-keeping pieces were (2026-12-04).

## The crate

```
<app>-config/
  Cargo.toml        windows, windows-reactor, y-core, ui-kit, <app> (path)
  build.rs          y_build::embed_resources("rsc/<app>-config.rc")
  rsc/              version info only; no .ico, no manifest (the title bar stays icon-less)
  src/main.rs       ConfigApp, Msg, update, the shell, test_app + tests
  src/edit.rs       the edits
  src/<screen>.rs   one file per screen (or a few small screens together, as simple.rs)
  src/prefs.rs      the .ini
  README.md         presentation, with the documentation table
  docs/user-manual.md
  docs/development.md   where things are, rules that held, limits found
  docs/todo/live-checks.md  one table per screen, for the user's live checks
  docs/design/architecture.md   how it is built (while building: the plan, with a status per row)
```

- A workspace member in the root `Cargo.toml`. The application crate stays free
  of `windows-reactor`.
- Single instance on `ipc::CONFIG_INSTANCE`; a second launch brings the open
  window forward. Minimum window `ui_kit::shell::MIN_WINDOW`.
- A missing file starts from `DEFAULT_XML`, so the first Save writes the
  commented default.
- Hold a `y_core::shell::ClipboardFlusher` in the main component (the exit
  crash after a copy from a `TextBox`).
- Packaging (`installer/ypo-lite.iss`, `scripts/release.ps1`, the winget
  manifests) is the user's call: the plan says what is not listed yet.

## The state and the shell

- `ConfigApp { settings, path, missing, prefs, screen, dirty, save_error,
  warnings_dismissed, applied, confirming_reload, undo, … }`; `Screen` has one
  variant per navigation entry, with a tag, a title, a symbol and a lede.
- Every message is settled in `update`. Undo is **one level**: a snapshot of
  `Settings` before a destructive edit (remove, reset, reorder of a list).
  Deleting something big may ask first; everything else offers Undo.
- Save → `save_to` → reload request → *Saved and applied* or *Saved — <app>
  isn't running*. Reload over unsaved changes asks inline.
- The navigation is labelled at wide widths and an icon rail below; the file's
  path in the pane footer; *Open folder* and *Edit XML…* on General.
- Tests drive `update` through a `test_app` with no window: tags, a missing file,
  save-then-save gives the same bytes, reload, undo, the remembered screen.

## The phase order

Each phase builds, passes `cargo clippy --workspace --all-targets` with no
warnings and `cargo test --workspace`, and can be merged on its own.

| Phase | Delivers |
| --- | --- |
| 0 | The plan: the screen table, the decisions, what is left out. A mockup only if the user wants one for a screen that is not a form |
| 1 | The library round trip: kept comments, the writer, safe save, edits. **The golden test:** the shipped file → `Settings` → `to_xml` → load gives no warnings, equal values and equal comments, and two saves give identical bytes |
| 2 | Talking to the application: `ipc`, reload, *Settings…* |
| 3 | The crate and its shell, screens as placeholders |
| 4 | The simple screens (proves the shell, dirty tracking and save) |
| 5… | The large screens, one per phase, independent of each other |
| n−1 | A painter in the library, when a screen needs a preview |
| n | Polish: problem markers, keyboard paths, docs, `todo/live-checks.md`, the live pass |

The round trip comes first because it is the hard part, tested against the real
shipped file before any UI exists.

## The docs of a config app

While it is being built, the plan is a working file with a status per row
(⬜ todo · 🔨 in progress · ✅ done · 👁 done, verify live), changed in the same
change as the work, with **As built:** notes. It opens with *What the editor has
to cover* (one row per screen: what it edits, notes), *Decisions* (numbered),
the phases, *Changes outside the new crate* and *Risks*.

When the app is built the plan becomes the technical doc
(`docs/design/architecture.md`: the decisions, the screens, what was built where,
without status or phases), the unchecked rows go to `docs/todo/live-checks.md`
and what is left to `docs/todo/later.md`. `y-coustic-config`, `y-pop-config`
and `y-plore-config` are done that way.

## Screens

The rules are `ui-toolkit.md`'s, to the letter: a `Viewport` in, no literal
sizes, `AutoGrid`/`Split`/`Table` for anything that reflows, keyed children,
`page(title, lede, body)`. The usual shapes:

| Setting | Control |
| --- | --- |
| yes / no | `setting(title, description, switch)` |
| 2–5 exclusive values | `segmented`, a disabled choice carrying its reason |
| more values | `combo`, a sentence per value when the names are not obvious |
| a bounded number | `range_input` (slider + box) in `setting_wide`; ranges are the library's constants |
| a key | `key_field` + `key_picker_with(KeyRules…)` in `editor::modal`, a draft until OK; the rules built from what the application accepts, not written twice |
| a list of records | `Table` with an inline `editor` per row, ↑ ↓ ✕, *Add* making a sensible entry to edit |
| a colour | swatch + inline `ColorPicker` in an `editor`; *inherited: #…* until set; ↺ per colour |
| a path | `text_box` + *Browse…*, a ⚠ when it does not exist |

A combo that would keep showing its last choice (an action, not a value) is a
button instead. A value that only matters while another is on is disabled with
the reason, not hidden, unless it is meaningless (a level box for an action
without a level).

## Docs to write

In the application's README and user manual, a *Settings* section; for the
editor, the README, the user manual (every screen), `development.md` and
`todo/live-checks.md`. The configuration reference stays the application's
(`<app>/docs/configuration.md`): the editor's manual links to it rather than
repeating it. Pictures that the library can render (styles, colours) are
rendered by an example program, not captured by hand.

## Session rules that apply

- The user runs the app and the live checks; a session never launches it,
  sends it input or captures the screen without asking (global rule).
- The user commits.
- A limit of `windows-reactor` found while building a screen (no key events, no
  hover, no gradients…) is noted in the code and in `development.md`.
