# y-coustic — code review, 2026-12-06

Rules: `docs/coding-rules.md`. Analysis only: nothing has been changed.

## Summary

y-coustic is in good shape at the level of detail: 25 `.rs` files, 12,456
lines, about 6,900 of them code; no `mod.rs`, no `#[allow]`, no bare `TODO`,
no commented-out code, and the two low-level hooks (`mouse.rs`,
`hud/forward.rs`) allocate nothing. Clippy finds only 2 long functions and 7
missing `# Errors`. The problems are structural and sit in five places:
`config.rs` (types + reader + writer + 883 lines of tests, 1,369 code lines),
`main.rs` and `panel.rs` (both over 800 code lines), six test modules over
200 lines still inline, and the Win32 plumbing that the app redoes by hand
although `y-core` offers it (timers, posting, modifiers). Nothing found touches
behaviour in a way that needs a fix first; F1 is the closest (6.1).

Proposed order: F1 (plumbing, so the later moves carry the final code), then
the moves F2–F6, then design F7–F8, then detail F9–F13.

Measures (code lines = no blanks, no comments, no test modules):

| File | Code | Tests |
|---|---|---|
| config.rs | 1,369 | 883 |
| panel.rs | 877 | 32 |
| main.rs | 846 | 0 |
| paint.rs | 486 | 309 |
| hud.rs | 462 | 17 |
| paint/layout.rs | 278 | 192 |
| controls.rs | 254 | 391 |
| panel/layout.rs | 251 | 264 |
| hud/forward.rs | 221 | 18 |
| others (15 files) | ≤ 200 | |

Over 800 code lines: `config.rs`, `panel.rs`, `main.rs` (none over 1,500).
Tests over 200 lines inline: `config.rs` (883), `controls.rs` (391),
`paint.rs` (309, in three modules), `panel/layout.rs` (264), `audio/grouping.rs`
(242), `edit.rs` (226). None is in a `tests.rs` yet.

## Findings

### F1. Win32 plumbing redone in the app instead of using `y-core` (6.1, 5.2) — DONE 2026-12-06
- **Where**: 29 `SetTimer` / `KillTimer` calls, in main.rs
  (648–773), hud.rs (340–588) and panel.rs (329, 336, 408); `PostMessageW` in
  hud/forward.rs (89, 308), hud.rs and mouse.rs:103; `SetCapture` /
  `ReleaseCapture` / `GetCapture` in panel.rs (656–1080) and hud/forward.rs
  (126, 132); `modifiers_held` in mouse.rs:289, a copy of
  `y_core::hotkey::modifiers_held` (core/src/hotkey.rs:141), used from
  hud/forward.rs:281.
- **What**: `y_core::window` already has `set_timer`, `kill_timer` and `post`
  (core/src/window.rs:329, 335, 413). The app calls the raw API with
  `let _ = unsafe { … }` each time, which is also where most of the dropped
  results of F9 come from. y-pop F2 made the same finding. `y-coustic` has
  103 lines with `unsafe` in `src`; a good part would go.
- **Proposal**: use the `y_core::window` helpers for timers and posting;
  delete the local `modifiers_held` (convert at the one place that wants a
  `u32`); keep the capture calls where they are unless `y-core` gets a small
  `MouseCapture` guard (say so in the finding's outcome). Hook-path calls
  (`PostMessageW` inside the hook procedures) keep the direct call if the
  helper does anything but post, to be checked first (6.2).
- **Effort**: M   **Risk**: low–medium (the hook paths)
- **Decision**: approved (order). Outcome: timers and posts go through `y_core::window::{set_timer, kill_timer, post}` (hook paths too: `post` is a plain `PostMessageW`); the local `modifiers_held` is gone for `y_core::hotkey::modifiers_held`. Capture calls (`SetCapture` etc.) stay as they are, no `MouseCapture` guard. Clippy clean, 184 tests pass.

### F2. `config.rs` mixes the types, the reader and the writer (2.3, 2.4, 2.5) — DONE 2026-12-06
- **Where**: y-coustic/src/config.rs (2,572 lines; 1,369 of code, 883 of tests)
- **What**: three topics in one file. Types and defaults 24–468 (settings,
  `HudConfig`, `TrayConfig`, `MixerConfig`, the enums with their
  `name`/`from_name`), `Settings` methods and the writer `to_xml`,
  `write_*` and `save*` 470–808, path and `%VAR%` expansion 810–872, the
  attribute tables and the `Reader` 874–1647 (770 lines), two colour writers
  1648–1688. Over the 800 "consider splitting" line.
- **Proposal** (the cut y-snap F3 made): `config.rs` keeps the types, the
  defaults and `Settings`; `config/read.rs` takes the attribute tables and
  `Reader`; `config/write.rs` takes `to_xml`, `write_*`, `save*`,
  `write_safely`, `color_hex`, `write_tint`, `write_kind_colors`;
  `config/path.rs` (or inside `config.rs`) takes `path`, `argument_path`,
  `expand`. Tests to `config/tests.rs` (F3), as a separate step first.
- **Effort**: M   **Risk**: low (moves)
- **Decision**:

### F3. Tests over 200 lines move out (2.5) — DONE 2026-12-06 (paint's three modules are one file with inner `colours` and `render`)
- **Where**: config.rs (883), controls.rs (391), paint.rs (309), panel/layout.rs
  (264), audio/grouping.rs (242), edit.rs (226). Under the limit and staying:
  paint/layout.rs (192), model.rs (195), input.rs (161).
- **What**: all inline at the end of the file. `paint.rs` has three test
  modules (`tests`, `colour_tests`, `render_tests`) and `hud.rs` a
  `fade_tests`; the rule is one `tests` module.
- **Proposal**: `foo/tests.rs` for each (the code keeps
  `#[cfg(test)] mod tests;`), as pure moves. `paint.rs`'s three modules
  become one file, with inner `mod`s only if the names would clash; `hud.rs`'s
  17 lines stay in the file but are renamed `tests`. Do `config.rs` first so
  F2 moves code without its 883 lines of tests in the way.
- **Effort**: S per file   **Risk**: low
- **Decision**:

### F4. `panel.rs` is 877 lines of code (2.3, 2.4) — DONE 2026-12-06 (draw.rs, forward.rs; input stays)
- **Where**: y-coustic/src/panel.rs (1,143 lines)
- **What**: four topics: the `Panel` type and its opening/closing (136–480),
  the input handlers on `Open` (480–696), drawing (`paint`, `draw_row`,
  `RowStyle`, `dimmed`, `row_name`, `look_key`, 697–960, about 260 lines) and
  the window's own handler `Forwarder` (961–1111, 150 lines). `hud.rs` already
  has its `Forwarder` in `hud/forward.rs`.
- **Proposal**: `panel/draw.rs` for the drawing and `panel/forward.rs` for
  `Forwarder` (the same name and place as the HUD's), leaving `panel.rs` at
  about 470 lines. Whether `on_key`/`on_down`/… (input, ~210 lines) also get
  `panel/input.rs` can wait: after the two moves the file is under 800.
- **Effort**: M   **Risk**: low (moves)
- **Decision**:

### F5. `main.rs` is the app, the menus and the tray-click machine (2.3, 2.4, 5.4) — DONE 2026-12-06 (tray_menu.rs, tray_clicks.rs, and the four click fields are a `TrayClicks` struct)
- **Where**: y-coustic/src/main.rs (1,078 lines, 846 of code, 38 methods on
  `YCoustic`)
- **What**: one `impl YCoustic` holding the load/reload (143–250), running
  actions (257–410), the tray menu and its commands (411–592), the HUD's
  messages (594–622), the tray hover/click/double-click machine with its
  timers and four state fields (`last_tray_click`, `click_pending`,
  `click_closed_mixer`, `last_double_click`; 623–810), the panel (811–911),
  and the window handler `on_message` (966–1065, 100 lines of flat dispatch,
  an accepted exception to 3.1). The struct has 17 fields; four of them are
  the click machine and belong together.
- **Proposal**: split as y-snap F6 did, with `impl YCoustic` blocks in
  sub-modules named for what they do: `tray_menu.rs` (menu, about, open
  settings/config, startup, replace-volume), `tray_clicks.rs` (the machine,
  its four fields moved into a `TrayClicks` struct held by `YCoustic`, 5.4).
  The second is a change of state ownership, not a move: its own step after
  the move.
- **Effort**: M   **Risk**: medium (timing code with live checks pending)
- **Decision**:

### F6. Private window messages and timer ids are spread over six files (5.1, 5.3) — DONE 2026-12-06 (messages.rs; timers renamed `HUD_HIDE_TIMER`, `HUD_FADE_TIMER`, `PANEL_REFRESH_TIMER`, `TRAY_HOVER_TIMER`, `TRAY_CLICK_TIMER`)
- **Where**: `WM_APP_FIRST + 1` (audio/watch.rs:44), `+2, +3` (mouse.rs:67, 71),
  `+16…+23` (panel.rs:84–96), `+32…+38` (hud/forward.rs:44–58); timer ids
  `0xC0_0001…0xC0_0005` in hud.rs:43, 46, panel.rs:80, main.rs:69, 84.
- **What**: the numbers are handed out by hand and nothing says that `+4…+15`,
  `+24…+31` are free or that the timers are all distinct: a collision would
  show up only as two features firing together. y-snap F8 had the same
  problem.
- **Proposal**: one `messages.rs` in the binary holding the constants of
  both kinds, grouped by owner, each with its doc line; the modules import
  them. `is_message` functions (`panel`, `hud/forward`) stay beside their
  windows and use the constants.
- **Effort**: S   **Risk**: low
- **Decision**:

### F7. The reader's scaffold is written in three crates (5.1, 5.2) — DONE 2026-12-06 (`y_core::xml::Warn`; y-snap, y-pop and y-coustic use it)
- **Where**: `Reader::warn` and `Reader::check` in y-coustic/src/config.rs:926,
  1006; the same two in y-snap/src/config/read.rs:41, 65 and
  y-pop/src/config/reader.rs:91, 98 (character for character apart from the
  comment); `flag`, `number` (clamp + warn) and "a second `<section>` is
  ignored" in y-coustic (1021, 1038, 982) and y-snap (`number`, `warn_duplicate_sections`).
- **What**: the 6.6 severity split (warnings, never an abort, with a line
  number) is implemented three times.
- **Proposal**: a small `Warnings` collector in `y_core::xml` (or
  `y_core::config`) with `warn`, `check`, `flag`, `number` and
  `warn_second`, used by the three readers (and later by the config apps, which
  share the library). Wider than y-coustic: **needs your choice** on whether
  to do it now, in which crate, or leave it until the three are done.
- **Effort**: M   **Risk**: low
- **Decision**: do it now, in all three apps.
- **Outcome**: `y_core::xml::Warn` (core/src/xml/warn.rs) is a trait: a reader
  gives `warnings_mut()` and gets `warn`, `check`, `warn_second`, `flag` and
  `number`, with tests. y-snap, y-pop (reader and `theme.rs`) and y-coustic
  implement it and lost their copies. Two choices: a repeated section now says
  the same thing everywhere (y-coustic's colon became the dash the other two
  used), and `flag`/`number` are y-coustic's (a default, a range) and only it
  uses them: y-snap's finder `flag`/`number` write into a slot and word their
  messages differently (a test asserts one), so they stay. y-plore's `warn`
  takes a line number, not an element, and is not the same scaffold.

### F8. Public items without a `///` (4.4) — DONE 2026-12-06 (all 128 documented; no item narrowed to `pub(crate)`, the settings app uses them)
- **Where**: `cargo clippy -p y-coustic -- -W missing_docs` lists 129 items of
  the library: config.rs 46 (constants, struct fields, `name`/`from_name`),
  controls.rs 19, paint.rs 18, paint/layout.rs 15, input.rs 10, kept.rs 9,
  model.rs 7, look.rs 4, appearance.rs 1.
- **What**: 4.4 asks a doc on every `pub` item. The library is the part the
  settings app links, so this is its documentation. Most are one-line fields
  and constants (`STEP_RANGE`, `Binding::hotkey`), where the comment gives the
  unit or the range's source (4.2).
- **Proposal**: one line each, in the file's own step, after the moves of
  F2–F4 so they land in the right file. Do not add comments that only repeat
  the name (`/// The step`): where the name says it all, narrow the item to
  `pub(crate)` if nothing outside uses it (2.6), and list those.
- **Effort**: M (many small)   **Risk**: none
- **Decision**:

### F9. Results dropped without a reason (4.5) — DONE 2026-12-06 (comments only; failed installs are not logged, no `y_core::log` call added; `trim_working_set` calls go through one documented `trim_memory`; `SetCapture`, `SetForegroundWindow`, `ScreenToClient` return no `Result`, so they were never dropped errors)
- **Where**: 78 `let _ =` outside the tests. Release calls (`KillTimer`, `Unhook…`,
  `ReleaseCapture`, `remove_file` in the cleanup of a failed save) are allowed
  and are most of them. The others:
  - hud.rs:193, 202 (`try_show`), 412, 430, 479 (`overlay.refresh()`), 470
    (`draw`): `show`'s doc says failures are not reported, and why; the
    others have no comment.
  - main.rs:202 (`set_standard_tooltip`), 252 and 587 (`notify`), 435–436
    (`set_icon`, `set_tooltip`), 444–473 (about 12 `menu.add_*`),
    211/267/358/368/391/485 (`trim_working_set`).
  - main.rs:631 `WheelHook::install_tray(..).ok()`, audio/watch.rs:208
    `EndpointWatch::new(..).ok()`: a failure leaves the feature off with no
    trace.
- **What**: the 4.5 exception does not cover them. None is wrong: a tray
  that cannot change its tooltip or a menu item that does not add is not
  something to act on. They need the reason, said once.
- **Proposal** (as y-snap F12): group by kind and give each group one comment
  at its first use or a tiny helper (`fn best_effort`-style is not wanted: a
  comment is enough); for the menu, a note above the block ("a failed `add_*`
  leaves the item out of this menu, the next opening tries again") covers the
  twelve lines. For `.ok()` on install, say what is lost (no wheel on the
  icon; no live update of the level) and, if you want it, log it with
  `y_core::log`: **your choice**.
- **Effort**: S   **Risk**: low
- **Decision**:

### F10. Two functions over 100 lines (3.1, 3.5) — DONE 2026-12-06 (`draw` into `draw_percentage`, `draw_glyph`, `draw_missing`, `draw_track`; `try_show` into `ensure_slot`, `refresh_look`, `position_of`, `plan_fade_in` with a test)
- **Where**: `paint::draw` (paint.rs:159, 137 lines); `Hud::try_show`
  (hud.rs:205, 140 lines).
- **What**: both tell steps and then do detail in the middle. `draw` does the
  application's name row, the style's shapes, the text and the finishing in
  one body (the order is fixed by the corner rule, so it must stay one
  function that calls the steps in that order). `try_show` rebuilds the
  window when the DPI changes, picks the monitor and the place, draws, shows
  and arms the timers.
- **Proposal**: `draw` → `draw_name_row`, `draw_shapes(style)`, `draw_text`,
  keeping `finish` last; `try_show` → `ensure_slot` (rebuild on DPI change),
  `place` (position from monitor/anchor/settings) and the show/arm tail.
  `main.rs::on_message` (100 lines, flat dispatch) stays as the accepted
  exception; note it with `#[allow(clippy::too_many_lines)]` and the reason
  only if clippy starts to flag it.
- **Effort**: S–M   **Risk**: low–medium (`try_show` is the HUD's heart)
- **Decision**:

### F11. Missing `# Errors`, stale module docs (4.4, 4.3) — DONE 2026-12-06 (the cast to `MSLLHOOKSTRUCT` is F12)
- **Where**: `# Errors` missing at config.rs:490 (`load`), 494 (`load_from`),
  506 (`parse`), 771 (`save`), 781 (`save_to`), paint.rs:159 (`draw`), 550
  (`render`). Stale: main.rs:3–4 ("Phase 1: hotkeys step and mute the master
  volume. The HUD (1.6) and the rest of the tray menu (1.7) follow…": the
  app is far past that); hud.rs:16–18 repeats the draw-order paragraph that
  now belongs to `paint` (the HUD no longer draws).
- **Proposal**: write the seven `# Errors`; replace main.rs's `//!` with what
  the app is and how its files divide the work (after F5); in hud.rs keep one
  sentence and point to [`crate::paint`].
- **Effort**: S   **Risk**: none
- **Decision**:

### F12. `unsafe` that needs a `// SAFETY:` (4.4) — DONE 2026-12-06 (two `SAFETY` comments)
- **Where**: clippy lists about 60 undocumented blocks in the binary; per
  4.4 almost all are plain calls on handles we own and need none. The ones
  whose soundness is not in the call: the `lparam` cast to a
  `*const MSLLHOOKSTRUCT` in mouse.rs:245 (`mouse_hook`) and
  hud/forward.rs:275 (`wheel_hook`); `GetModuleHandleW` + `SetWindowsHookExW`
  with a callback (mouse.rs:102–104); `SendInput` with a buffer size
  (mouse.rs:154, size of the `INPUT`).
- **Proposal**: one comment on each of the two casts ("Windows passes a valid
  `MSLLHOOKSTRUCT` for `HC_ACTION`, for the call's duration"); none elsewhere.
  After F1 many of the others are gone anyway.
- **Effort**: S   **Risk**: none
- **Decision**:

### F13. The Phase 0 probe is still in the crate (5.5, 4.3) — DONE 2026-12-06 (deleted at your word)
- **Where**: y-coustic/examples/phase0.rs (556 lines, 471 of code, 57
  `unsafe` blocks). Its own `//!` says "Throwaway: delete it once the answers
  are in `docs/design/y-coustic-plan.md`". docs/design/implementation-plan.md:39
  says it stays until you have run it during a call.
- **What**: the audio code it proved has been rewritten into `audio.rs`; what
  is left is the last check (a call application's capture session) and
  whatever else you still want to try with it. It is the largest single source
  of the clippy `unsafe` noise, and nothing reads it.
- **Proposal**: delete it (git remembers it; last commit would be noted in
  the plan as the spikes of y-plore were), after you have run the call check
  or decided to give it up. **Your choice.**
- **Decision**: delete it. The call check (a call application's capture
  session) is given up for now; the plans say so. The other example,
  `hud_pictures.rs`, is documented in `docs/development.md` and stays.
- **Effort**: S   **Risk**: low
- **Decision**:

### F14. `point_of` written twice (5.1) — DONE 2026-12-06 (both copies replaced by the existing `y_core::window::lparam_point`; their two duplicate tests dropped)
- **Where**: hud/forward.rs:66 and panel.rs:473 (a `(x, y)` read from an
  `LPARAM` with the signs kept); both have a test of the same property.
- **Proposal**: keep the one in `hud/forward.rs`, `pub(crate)`, and use it
  from the panel (or, if the panel's `shift_held`/`point_of` pair also moves
  into `y_core::window` after F1, put it there; wanted by y-snap and y-pop
  too if they have the same; **check** before moving). Delete the second
  test.
- **Effort**: S   **Risk**: none
- **Decision**:

## What was not found

Checked and clean: no `.unwrap()` outside tests; locks (none; state is in
`thread_local!`); no allocation, lock or cross-process call in
`mouse_hook` / `wheel_hook` (the `Machine` it calls only reads a slice and the
state is sized at install); no `from_utf16_lossy` or per-call rebuilt constant
(4.7); no `#[allow(dead_code)]`; test names read as sentences; `lib.rs` is the
only crate root, and `y_coustic` (library: model, controls, input, config,
paint…) imports nothing from the binary (6.4 spirit).

Not read line by line: `audio/sessions.rs` (COM, 98 lines), `mixer.rs`,
`kept.rs`, `edit.rs`, `controls.rs` and `model.rs` (checked by clippy and
greps only). They are small and pure; a second look can come during their
steps if one of the findings above touches them.

## Order of the work

1. F1 (plumbing: fewer lines and fewer `let _` in everything below).
2. Moves, each its own step: F3 for `config.rs`, then F2, then F3 for the
   other five files, F4, F5 (split), F6.
3. F7, F5's `TrayClicks` struct.
4. Detail: F8–F14.

No question is left open (F7 and F13 were decided 2026-12-06).
