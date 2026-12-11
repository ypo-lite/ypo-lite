# y-snap-config: how it behaves

What the app does beyond showing the screens (their layout is in
[`ui-mockup.md`](ui-mockup.md), the toolkit rules in
[`ui-toolkit.md`](../../../../crates/ui-kit/docs/ui-toolkit.md)). What is not
built is in [`../todo/`](../todo/).

## Saving never loses anything silently

Save regenerates the whole file from `Settings` (`Settings::to_xml`), so
anything `Settings` does not hold is gone after the first save.

- **Load warnings are shown.** `Settings::load` skips broken entries (unknown
  action, bad combo, action not allowed in `<minbutton>`, unknown attribute)
  and records a warning. A closable warning banner (`shell::warnings_banner`, an
  `InfoBar`) lists them above every screen, and while there are unsaved
  changes the status line turns red: saving drops what could not be read.
  After a successful save the list is cleared, since the file no longer
  contains those entries.
- **`theme="auto"` survives a save.** `Overlay` keeps its `theme` and the
  palette that theme produced (`theme_palette`); `to_xml` writes `theme` and
  only the colours that differ from it, so the overlay keeps following the
  light/dark mode. The Palette tab has a Theme dropdown (auto/light/dark;
  switching resets the colours to the theme) and a "N of 10 colours differ"
  note with a reset.
- **Comments and formatting are not kept.** By design (`to_xml` is a
  generator, not an XML editor); the Save button's tooltip says so.

## From the app to a running y-snap

- **Apply on save.** After a successful save the app checks whether y-snap is
  running (its single-instance mutex, `y_core::single_instance::is_running`)
  and, if so, broadcasts the registered `YpoLite.YSnap.Reload` message
  (`y_snap::ipc`); y-snap reloads on it. Status: "Saved and applied — y-snap
  is reloading it", or "Saved — y-snap isn't running; it'll use these settings
  when it starts". A broken file is still reported by y-snap's own
  notification. A y-snap running elevated would not receive the message
  (UIPI); it never runs elevated today.
- **The tray opens this app.** The y-snap tray menu "Settings…" launches
  `y-snap-config.exe` from next to `y-snap.exe` (falling back to the XML, with
  a notification saying why); "Edit y-snap.xml" keeps direct file access;
  double-clicking the icon opens Settings.
- **Single instance** (`YpoLite.YSnapConfig` mutex): a second launch brings
  the open window forward (`y_core::single_instance::bring_to_front`, found by
  title), so two editors cannot overwrite each other's saves.
- **Test button** of the Mouse finder: `ipc::request_finder_test` plays the
  look being edited, saved or not, in the running y-snap; disabled with a note
  when y-snap is not running.

## Editing rules worth knowing

- **Reorder** is a toggle beside each list's add button (shown with 2+ rows)
  that swaps the row actions for ↑/↓ (`reorder.rs`) at the same width, so
  tables do not reflow. Reordering and editing are exclusive modes, so an
  editor never points at a moved row. Hotkeys, overlay groups, overlay tiles,
  popup tiles and finder styles can be reordered; the finder default and the
  `style` of hotkeys and shortcuts follow their style (`move_style`). Mouse
  shortcuts are not ordered: order means nothing there, duplicates being
  refused.
- **A combination y-snap would refuse cannot be kept.** `shortcut_problem`
  and `style_problem` show live as a note; Done is disabled while the open
  editor has a problem and Save refuses; Cancel restores the original. A clash
  caused elsewhere (Drag changed on the Mouse gestures screen) is counted in a
  note under the shortcuts table.
- **Opening a screen never marks it "Unsaved changes".** Every `apply_*`
  returns whether the value changed; WinUI reports a value on first render
  (number boxes, combos), and those reports equal to the current value are
  ignored.
- **Finder styles:** a name must be unique and non-empty (y-snap would skip
  it); the last "kind of shake" chip cannot be switched off (a shake always
  recognises something); deleting a style remaps the indices of hotkeys,
  shortcuts and the default (`delete_style`); the exclude list is normalised as
  y-snap compares names (`normalize_process`: `Game.EXE` → `game`, no
  duplicates). A `find-mouse` hotkey or shortcut chooses its style in the
  Target cell (header "Target / style"); changing its action clears the style.
- **Only valid actions are offered** in the minimize-button popup:
  `y_snap::config::is_minbutton_action`, public, the same rule the loader uses.
- **Icons** have a shared `icon_picker` (suggestions per action, keyword
  search, categories, a Win + . hint) for the overlay and popup tiles. New
  tiles and action changes fill in a suggested icon unless one was picked by
  hand. Emoji only: nothing in `windows-reactor` can render Fluent glyphs.
- **Keys are picked, never captured** (no keyboard hook in a settings app): the
  `keys.rs` catalog covers every key including F13–F24 and media keys, with a
  search box; a test asserts every entry resolves.

## Not planned

- Live key capture.
- Preserving comments and formatting (would need an XML editor).
- Fluent icon glyphs in the icon picker.
