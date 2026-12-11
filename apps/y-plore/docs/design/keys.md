# Configurable keys and the pair commands

`<keys>` for every window-wide shortcut, each with a stable action name, and the two pair commands of the dual pane. The list's own keys (`Tab`, `Enter`, `F2`…) are not part of it.

Decided with the user 2026-12-05:

- **Slice 17 now**: `<keys>` for every window-wide shortcut, each with a
  stable action name. The dual pane's keys are entries in it like the others.
- **Two new pair commands**, each choosing a tab with a **picker**: quick
  jump's box, listing only this window's tabs. In it, **Enter displays** (the
  tab stays in the strip) and **Alt+Enter moves in** (it leaves the strip).
- Two panes are **off by default** (`<second-pane enabled="no">`, built): off,
  every pair command does nothing but say so.

## The file

```xml
<keys>
  <key action="copy-to-other" keys="F5"/>
  <key action="go-box" keys="Ctrl+L, Alt+D"/>
  <key action="second-pane-here" keys="Ctrl+Alt+N"/>
  <key action="settings" keys=""/>
</keys>
```

- An entry **replaces every default key** of its action; `keys=""` leaves the
  action with none. Actions not named keep their defaults.
- Warnings, the rest loads (the suite's severity split): an unknown action, a
  key that cannot be read, a key given to two actions (the later entry loses
  it), a key that a favourite also has (the favourite loses it, as today).

## Actions

| Action | Default keys | Notes |
| --- | --- | --- |
| `go-box` | `Ctrl+L`, `Alt+D`, `F4` | |
| `back`, `forward`, `up` | `Alt+Left`, `Alt+Right`, `Alt+Up` | |
| `new-tab`, `close-tab`, `reopen-tab` | `Ctrl+T`, `Ctrl+W`, `Ctrl+Shift+T` | |
| `next-tab`, `previous-tab` | `Ctrl+Tab`, `Ctrl+PageDown`; `Ctrl+Shift+Tab`, `Ctrl+PageUp` | |
| `tab-1` … `tab-9` | `Ctrl+1` … `Ctrl+9` | `tab-9`: the last tab |
| `new-window`, `exit` | `Ctrl+N`, `Ctrl+Shift+Q` | |
| `sidebar`, `sidebar-view` | `Ctrl+B`, `Ctrl+Shift+E` | |
| `next-part`, `previous-part` | `F6`, `Shift+F6` | |
| `favourite`, `shelf` | `Ctrl+D`, `Ctrl+S` | |
| `quick-jump`, `filter` | `Ctrl+P`, `Ctrl+F` | |
| `git`, `git-panel` | `Ctrl+G`, `Ctrl+Shift+G` | |
| `view-menu`, `settings` | `Alt+V`, `Ctrl+,` | |
| `copy-to-other`, `move-to-other` | `F7`, `F8` | dual pane |
| `second-pane` | none | the navbar's *Second pane* button: hide/show |
| `second-pane-here` | `Ctrl+Alt+N` | **new**: *Open second pane here* |
| `pair-other-here` | `Ctrl+Alt+P` | **new**: picker; the tab picked goes into this tab's second pane |
| `pair-into-other` | `Ctrl+Alt+O` | **new**: picker; this tab goes into the second pane of the tab picked |
| `split-pair`, `close-second` | none | **new**: the tab menu's *Split into two tabs*, *Close second pane* |

`Esc` while a tab is dragged (`CancelDrag`) stays fixed: it is not a
shortcut, it cancels a drag.

## Steps

1. **Key names** (`settings/favourites.rs` → a `keys.rs` of its own,
   tested): `parse_keys` and `Keys::label`/`text` learn every key a default
   uses (`Tab`, `PageUp`, `PageDown`, arrows, `,`, `F1`–`F24`), and a list of
   them (`keys="Ctrl+L, Alt+D"`). Favourites use the same.
2. **The table** (`src/shortcuts.rs`): each `Shortcut` gets its action name
   (`Shortcut::name`, `Shortcut::from_name`); the defaults become a `const`
   table of `(Keys, Shortcut)`; `decide()` becomes a lookup in the table in
   use (defaults with the file's entries over them: a few dozen entries,
   scanned once per key press, no allocation). The tests of `decide()` keep
   passing on the defaults. `favourite_keys` checks against the table in use.
3. **`<keys>` in `y-plore.xml`** (`settings.rs`, `settings/write.rs`,
   `kept.rs`, the sample): read with its warnings, written back by the
   settings app. The window sets its table when settings load (as the
   favourites' keys), so a change applies at once.
4. **Menus and tooltips say the key in use**: the tab menu, the list's
   menu (`F7`/`F8`), the navbar's tooltips read their key from the table
   instead of a fixed text.
5. **The new pair commands**: `Shortcut::{SecondPaneHere, PairOtherHere,
   PairIntoOther, SplitPair, CloseSecond}` call what the tab menu calls.
   With two panes off they say *Two panes are off: <second-pane enabled> in
   y-plore.xml*.
6. **The tab picker**: quick jump opens in a *pick a tab* mode (its own
   placeholder, *Second pane: pick a tab — Enter: display · Alt+Enter: move
   in*), listing only the tabs of this window that can pair (`can_pair`);
   the choice goes back to the command that opened it instead of
   navigating.
7. **y-plore-config**: a *Keys* screen (the config-app recipe,
   `docs/design/config-apps.md`): every action, its keys, a field to type
   them, the conflicts marked; problems of `<keys>` mapped there.
8. **Docs**: configuration reference (`<keys>`, the action names), user
   manual (keys table, the pair commands and the picker), development
   notes, roadmap slice 17, this plan's progress.

## Decided after the draft

| | Decision |
| --- | --- |
| **K-Q1** | The new pair commands have default keys: `Ctrl+Alt+N` (second pane here), `Ctrl+Alt+P` (another tab here: a picker, as `Ctrl+P`), `Ctrl+Alt+O` (this tab into another) |
| **K-Q2** | The list's own keys (`Tab` to the other pane, `Enter`, `F2`, `Del`…) stay out of `<keys>` for now: a later step |
