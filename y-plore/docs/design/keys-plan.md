# Configurable keys and the pair commands — plan

Status: **decided, nothing built** (2026-12-05). It takes up roadmap slice 17
(`docs/design/phase-4-plan.md`, item 17: every shortcut customizable in the
xml, as in the other Ypo-Lite tools) and adds the pair commands of the dual
pane (`dual-pane.md`).

Decided with the user 2026-12-05:

- **Slice 17 now**: `<keys>` for every window-wide shortcut, each with a
  stable action name. The dual pane's keys are entries in it like the others.
- **Two new pair commands**, each choosing a tab with a **picker**: quick
  jump's box, listing only this window's tabs. In it, **Enter displays** (the
  tab stays in the strip) and **Alt+Enter moves in** (it leaves the strip).
- Two panes are **off by default** (`<second-pane enabled="no">`, built): off,
  every pair command does nothing but say so.

## Today

- `src/shortcuts.rs`: `Shortcut` (36 actions) and `decide()`, a `match` on
  the modifiers and the key. `ALL` lists them.
- `src/ui/navbar/shortcut.rs`: the message loop asks `decide()`, then the
  favourites' keys (a `thread_local!` table set when settings load).
- `settings/favourites.rs`: `Keys { ctrl, alt, shift, key }`, `parse_keys`,
  `Keys::label` and `Keys::text`. Only a favourite's `key` is configurable;
  `favourite_keys` refuses one that `decide()` already takes.
- List keys (`Tab` → `Event::OtherPane`, `Enter`, `F2`, `Del`…) are the
  list's own, not in the table.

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

## Progress

| Step | State |
| --- | --- |
| 1 | built 2026-12-05: `settings/keys.rs` (`Keys` moved from `favourites.rs`, which re-exports it; `parse_keys`, `parse_key_list`, `key_list_text`; every name of `y_core::hotkey`, and `,` for the comma; `Keys::label` uses `key_name`; 4 tests). Nothing visible |
| 2 | built 2026-12-05: `Shortcut::{name, from_name}` (`CancelDrag` has none), `DEFAULTS` (the keys of the former `match`), `KeyTable` (`new(given)` with `Clash`, `decide`, `find`, `keys_of`): an entry replaces all of its action's keys and takes a key from another action's default silently; a key given to two actions stays with the first. The window keeps its table in a `thread_local!` (`navbar/shortcut.rs`, defaults until step 3); `favourite_keys` takes the table. 4 tests; the former `decide` tests pass on the defaults. Nothing visible |
| 3 | built 2026-12-05: `Settings::keys: Vec<KeyEntry>` (`shortcuts::KeyEntry`), read by `settings/keys.rs::read` (warnings: unknown action, unreadable key, no action or keys, an action twice, a clash; the entry is left out), written back (`<key action keys>`, comments kept: `Kept::keys`, `keys` in `SECTIONS` and `LISTS`), the sample's `<keys>` with its comment, `navbar::set_key_table` before the favourites' keys in `apply_process_wide`, so a change of the file applies at once. Configuration reference: `<keys>` with the actions. In the settings app, a problem of `<keys>` shows on General until step 7, and the favourites' check still uses the default keys. Live check pending |
| 4 | built 2026-12-05: `navbar::{key_text, with_key}` read the table in use; the key shown follows `<keys>` in the list menu (git, favourite, shelf, copy and move to the other pane), the tab menu (close, favourite, shelf, reopen), the View menu (git) and the window menu (Settings…, Exit, changed in place with `ModifyMenuW` since the menu is added once). An action left with no key shows none. The navbar has no tooltips naming keys (the plan said so wrongly). Keys of the list's own (`Ctrl+H`, `Ctrl+Shift+C`, `Ctrl+Shift+N`, `Ctrl+Enter`) stay as written. Live check pending |
| 5 | built 2026-12-05: `Shortcut::{SecondPaneHere, PairOtherHere, PairIntoOther, SplitPair, CloseSecond}` (41 actions), defaults `Ctrl+Alt+N/P/O`; `App::pair_shortcut` runs the tab menu's command on the tab shown, or says why not (two panes off, the tab is another's second pane, a second pane already, none to split or close); `pick_tab_to_pair` says *not there yet* until step 6. The tab menu shows the keys of *Open second pane here*, *Split*, *Close second pane*. Configuration reference rows. Live check pending |
| 6 | built 2026-12-05: `App::pick_tab_to_pair` opens quick jump (`NavBar::open_jump(.., words)`: its own cue and header) over this window's tabs that `can_pair`, `App::pair_picker` remembers which way; `on_jump_chosen` hands the choice to `on_pair_picked` (`TabSet::pair`, moved in with Alt; the owner is then shown with both panes). Nothing to pick: the status bar says why. Live check pending |
| 7 | built 2026-12-05 (y-plore-config's *Keys* screen, `keys_view.rs`; decided with the user: keys as fields with ✕, *Add a key…*, ↺; a taken key warned then taken; by group). Library: `Draft::{key_table, set_action_keys, reset_action_keys}`, `ipc::Screen::Keys`. Live check: `y-plore-config/docs/ui-checklist.md`, Keys |
| 8 | built 2026-12-05: user manual (*Keys*: the defaults by group; *Two panes → With the keyboard*: the pair commands and the tab picker), development notes (*Keys*), roadmap slice 17, configuration reference (written at step 3, `<keys>` with every action) |
