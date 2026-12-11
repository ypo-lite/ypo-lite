# y-coustic-config: how it works

The settings app for `y-coustic.xml`: the third WinUI 3 config app after `y-snap-config`
and `y-pop-config`, on the same stack (`windows-reactor`, [`ui-kit`](../../../../crates/ui-kit/docs/ui-toolkit.md),
`y_core`), following [`config-apps.md`](../../../../docs/design/config-apps.md). It is built
on `y-pop-config`'s model, the better precedent of the two
([architecture](../../../y-pop-config/docs/design/architecture.md)). What y-coustic does is
[`y-coustic.md`](../../../y-coustic/docs/design/y-coustic.md). What is left is in
[`../todo/`](../todo/).

## Decisions

1. **Nothing in the user's file is lost, and comments are kept.** y-coustic's shipped file
   is mostly explanation, so a Save that deleted it would be a poor first thing to do
   (`y-snap-config` rewrites the file and says so). `Settings` keeps comments, unknown
   attributes and rejected elements and writes them back; a banner above every screen lists
   what y-coustic would warn about. A comment directly above a section, `<keys>`, `<layer>`,
   `<hotkey>`, `<wheel>` or `<button>` is *attached* (it moves with it); any other is a free
   entry keeping its place in its list; comments before the root are file notes. Comments are
   not editable.
2. **The round trip lives in the library** (`y_coustic::config` and `kept.rs`), not in the
   app, so the tray application and the editor save the same bytes. `to_xml` is on
   `xml::Writer` (canonical attribute order, tabs, one blank line between sections); the
   shipped file writes every attribute, so they are all written. Golden test: the shipped
   `rsc/y-coustic.xml` → `Settings` → `to_xml` → `load` has no warnings, the same values
   and comments, and saving twice gives identical bytes. `save_to` writes a temporary file
   in the folder and renames it, keeping one `y-coustic.xml.bak` from before the first save
   of a session. A missing file starts from `config::DEFAULT_XML`, so the first Save writes
   the commented default.
3. **The HUD preview is drawn by the real painter**: `y_coustic::paint` (`paint.rs`,
   `paint/layout.rs`) and `y_coustic::look` moved out of the binary into the library;
   `paint::render` / `render_png` draw any `HudConfig`, kind, state, theme and dpi into a
   memory canvas and a PNG (`y_core::png`), no window. The window (`Hud`, the timers, the
   fade, `forward.rs`) and the mixer stay in the binary. `Skin` has `dark: Option<bool>` so a
   preview chooses its theme.
4. **`y_coustic::ipc`** (`CLASS`, `STARTUP_NAME`, `CONFIG_EXE`, `CONFIG_INSTANCE`,
   `CONFIG_TITLE`, `reload_message`, `is_running`, `request_reload`). Save writes the file and
   asks a running y-coustic to reload with the same `load` as the tray's *Reload
   configuration*; a broken file keeps the old settings and says so. It is not deferred while
   the mixer is open (the mixer takes its settings when it opens). The tray menu has
   *Settings…*, which launches the app from next to the executable, else opens the XML.
5. The window has no icon (no shipped `.ico`); the crate is its own workspace member and
   y-coustic stays free of `windows-reactor`. The installer and `scripts/release.ps1` do not
   list the app yet. There is no mockup: the screens are forms and tables the toolkit shapes.

## The shell and state

`ConfigApp { settings, path, missing, prefs, screen, dirty, save_error, warnings_dismissed,
applied, confirming_reload, undo, window width }`; `Screen` has seven variants (General, Keys,
Mouse, Tray icon, Mixer, HUD, Colours). A `NavigationView` (labelled from 1000 px, an icon
rail below, the path in the pane footer), the warnings banner, and `shell::action_bar`: Save
(accent, off when clean) → "Saved and applied" / "Saved — y-coustic isn't running", Reload with
an inline discard question, one-level Undo, *Start with Windows*. The last screen is kept in
`y-coustic-config.ini` (`prefs.rs`). Every edit is data and one tested function in `edit.rs`
(clamped to the reader's ranges; an unchanged value is not an edit, since `NumberBox` and
`Slider` report on first set). Messages are tested through `test_app`, no window.

`edit.rs` also holds: add, remove, move, duplicate for each list (a comment moves with its
entry; removing an entry removes its comments), `toggle_modifier`, the crossing warnings and
`shadowed_mouse_bindings`. `controls::expand_origins` gives every binding its origin and every
warning its place (`Origin`, `Place`, `Problem`; `Settings::expansion`).

## Screens

- **General**: *Volume step* (`range_input`, 1–30), `<watch>` for master and microphone
  (off / tray / hud as `segmented`; *Tray icon* disabled on the master with the reason),
  Open folder / Edit XML…, the file's location.
- **Keys**: a card per `<keys>` group (see
  [`keys-and-layers.md`](../../../y-coustic/docs/design/keys-and-layers.md)): up, down, mute as
  `key_field`s (✕ greyed on the last key), *Controls* as *One target* or *Layers by modifier*,
  the layers table (four modifier `chip`s, a target combo; add, move, remove with Undo; *Copy the
  layers of group N*), duplicate and delete in the header. `plain` and the *Replace the Windows
  volume indicator* switch show only while a group has a volume key. `<hotkeys>` is a table
  (key, *Does*, *On*, a *Level %* for set-volume). A read-only *What y-coustic registers: N*
  expansion says where each binding comes from; ⚠ markers with tooltips sit on group headers,
  layer rows and hotkey rows. Keys are picked in `ui_kit::key_picker_with(KeyRules::ANY)` in a
  modal (`key_edit.rs`, a draft until OK; a media key sets `hook_only` as the reader does).
- **Mouse**: one row per `<wheel>`/`<button>` (*Listens to* one combo of the seven inputs,
  modifier chips, *Does* or *Reverse direction*, *On*, ↑ ↓ ✕ with Undo). The editor
  **prevents** the bare case that would take a plain click away from every program: removing
  the last modifier of a wheel or main button is refused, and changing to such an input puts
  *Alt* back. A shadowed binding says it never fires.
- **Tray icon**: `hover-delay` (0 = off), `click`/`double-click`/`middle-click` as combos of
  the seven `TrayAction`s (the single click waits only when a double-click is set), `wheel`
  (disabled with the reason while the hover is 0), `icon` (fixed / mic-muted).
- **Mixer**: `anchor`, `max-rows` (3–20), `system-sounds`.
- **HUD**: five style cards (pictures from `paint::render_png`, drawn at 192 dpi shown at half),
  a 3 × 3 position grid plus *Follow the pointer*, `range_input`s for size, radius, border,
  opacity, stays and fade, the font as a text box (empty ignored; a missing family falls back
  silently), *interactive* (turns the tray hover off). A `Split` (minimums 440 / 300) with the
  preview of master, microphone live, microphone muted and a missing device, light/dark by a
  switch, cached by the settings that change a picture (bounded at 48).
- **Colours**: four sets (everything, master, microphone, application) of five swatches that
  read "inherited: #…" from y-coustic's own `Palette` until set, an inline `ColorPicker` (opaque,
  no alpha), ↺ per colour and *Reset all* per set with Undo; the picker's first report is not an
  edit. The microphone rule is stated: its live bar is red unless an accent is set on its own set.

## Risks that shaped it

- The round trip, not the screens, is the hard part (attaching comments to list entries and
  writing them back without moving or doubling them): it came first and is tested against the
  shipped file.
- Moving the HUD painter could change what the tray application draws by a pixel; its tests moved
  with it.
- Key rules differ between a hotkey and a media key: the picker's `KeyRules` come from
  `controls.rs` and `y_core::hotkey`, not a second list.
