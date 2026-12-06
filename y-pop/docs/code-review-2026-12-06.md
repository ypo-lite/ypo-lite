# y-pop: code review, 2026-12-06

The third analysis made with [the coding rules](../../docs/coding-rules.md),
following their section 7, after [core's](../../core/docs/code-review-2026-12-05.md)
and [y-plore's](../../y-plore/docs/code-review-2026-12-06.md). Each finding has
a **Decision** line for the user, and an **Outcome** line once it is done.

**How deep it went.** Pass 1 (the map) covers every file. Pass 2 (reading)
went through the `unsafe` sites, dropped results, hand-written message
decoding and the function sizes. Each cleaning step reads its own files in
full before changing them, and may add findings here.

**Limits of this pass.**

- `y-core` does not compile at the moment (`HRESULT::from_win32` not found in
  windows-core 0.101, at `core/src/dialog.rs:100` and `core/src/window.rs:160`),
  so the Clippy lints (`too_many_lines`, `undocumented_unsafe_blocks`, the
  `# Errors`/`# Panics` docs) could not be run. The long-function list below
  comes from a rough script and misses some. Run
  `cargo clippy -p y-pop --all-targets -- -W clippy::too_many_lines -W clippy::undocumented_unsafe_blocks`
  once core builds again. This is not a y-pop problem and is not touched here.
- Sizes below are approximate (first `#[cfg(test)]` to end of file counts as
  tests).

## Summary

y-pop is mostly pure Rust: of its ~47 lines mentioning `unsafe`, 13 are in
`menu.rs`'s tests, the rest in four files (`launch.rs` 20, `search_window.rs`
10, `tooltip.rs` 3, `main.rs` 1). The window code has no hook, so the rules of
6.2 and 6.3 are not at stake. The `unsafe` is nearly all stuff `y-core` now
offers, or could offer after one small addition.

The problems are size and the `unsafe` that is still written by hand:

- **`search_window.rs` is 2,284 lines of code**, over the 1,500 limit with no
  note in its `//!`: one `impl` of 1,000 lines (`Open`), a painter of 1,100,
  and the window procedure in one file. `search/state.rs` is 1,474.
- **Twelve inline test modules are over 200 lines**, the largest 2,130
  (`search/state.rs`) and 994 (`config.rs`, where the code is 149 lines).
- **Nine functions over 100 lines** in the rough count, the longest is
  `Open::paint` with 370.
- **`unsafe` that `y-core` covers or could cover**: timers, the packed mouse
  point, posting a message, the clipboard, COM start-up (F2).
- Four `PostMessageW` results and a few more are dropped without a reason (F1).

Proposed order: F1 and F2 first (behaviour and the shared helpers, the user's
question), then the moves (F3, F4, F5), then the rest.

## Map (pass 1)

41 files in `y-pop/src`, about 15,000 lines of code and 9,000 of tests.

| File | Code | Tests | Note |
|---|---|---|---|
| `search_window.rs` | 2,284 | 0 | the window: open, messages, painting, `Forwarder` |
| `search/state.rs` | 1,474 | 2,130 | the box's behaviour |
| `search/layout.rs` | 904 | 715 | geometry and hit-testing |
| `config/reader.rs` | 881 | 0 | reads one document |
| `model.rs` | 859 | 77 | the config tree |
| `main.rs` | 819 | 0 | tray, hotkeys, menu, search glue |
| `settings/load.rs` | 782 | 0 | |
| `theme.rs` | 437 | 305 | |
| `menu.rs` | 388 | 779 | two test modules |
| `config.rs` | 149 | 994 | loading pipeline, almost all tests |

- No `mod.rs` holds code: `search/mod.rs` is a good table of contents (2.2).
- Files over 800 code lines: the first six; over 1,500: `search_window.rs`.
- Test modules over 200 lines still inline: `search/state.rs`, `config.rs`,
  `menu.rs`, `search/layout.rs`, `search/files.rs`, `search/display.rs`,
  `search/history.rs`, `theme.rs`, `skins.rs`, `search/query.rs`,
  `settings/vars.rs` (settings.rs and its `tests.rs` are already split).
- `y-pop-config/src/menu_tests.rs` is the one sibling test file of the
  workspace, in another crate (its own review).
- No `TODO`; one `#[allow]` (`settings.rs:92`, `large_enum_variant`, to check
  that it has its reason); `expect` is used six times outside tests, each
  with a message.

## Findings

### F1. Results dropped without a reason (4.5)
- **Where**: `search_window.rs:461, 788, 812, 2176, 2249, 2252, 2253`,
  `main.rs:396, 504, 590, 652`, `menu.rs:238`, `search/history.rs:342`.
- **What**: `let _ = PostMessageW(..)`, `SetCapture`, `SetForegroundWindow`,
  `SetFocus`, `tray.notify`, `tray.restore`, with no comment saying why
  ignoring the failure is right. Most are (a posting to a window that is gone
  is not an error to act on), but 4.5 wants it said once. Release calls
  (`CloseHandle`, `CloseClipboard`, `KillTimer`) are exempt.
- **Proposal**: when F2 moves these calls into `y_core::window`, the helper
  documents the case once and the callers just call it. What stays gets a
  one-line comment.
- **Effort**: S   **Risk**: low
- **Decision**:
- **Outcome**: the `PostMessageW` and `SetCapture`-family drops went into
  `y_core::window` with F2 (the reason is written once, on `post`). Left:
  `main.rs` `tray.notify`/`restore`, `menu.rs:238`, `search/history.rs:342`,
  `search_window.rs:742`.
  Finished 2026-12-06: the five `trim_working_set` calls are one
  `trim_memory` helper that says why a refusal is dropped; `main.rs`'s
  balloons, `restore` and log start-up, `history.rs`, `search_window.rs`,
  `tooltip.rs` and `settings/save.rs` each have a comment at the drop;
  `menu.rs` has one paragraph ("Dropped results") in its `//!` for all its
  `add_*`/`append_*` calls.

### F2. Use the `y-core` helpers instead of `unsafe` in the app (6.1, 5.2)
The user's question. Site by site:

| Site | Today | Use |
|---|---|---|
| `tooltip.rs:70, 77, 90` | `SetTimer`/`KillTimer` in `unsafe` | `y_core::window::set_timer` / `kill_timer`, exist now |
| `search_window.rs:767, 2246` | `(lparam.0 & 0xFFFF) as i16 as i32` twice | `y_core::window::lparam_point`, exists now |
| `search_window.rs:2207, 2219` | `wparam.0 as isize & 0xFFFF` | `y_core::window::loword`, exists now |
| `search_window.rs:788, 812, 2176`, `main.rs:397` | `PostMessageW` in `unsafe` (4 times) | **new** `y_core::window::post(hwnd, msg, wparam, lparam)` |
| `search_window.rs:2188` | `GetKeyState` | **new**, or existing in `y_core::keyboard` if public (to check) |
| `search_window.rs:457, 461, 2245-2253` | `GetForegroundWindow`, `SetCapture`, `GetCapture`, `ReleaseCapture`, `SetForegroundWindow`, `SetFocus` | `y_core::window::focus` exists; **new** `capture`, `release_capture`, `has_capture`, `foreground` |
| `launch.rs:159-195` | clipboard read by hand: `CF_UNICODETEXT` and `CF_HDROP` | `y_core::clipboard::text` exists for the text; **new** `clipboard::files()` for the dropped file paths |
| `launch.rs:209-236` | `ShellExecuteExW` by hand, `elevate` and `logged` as two `bool`s (3.2) | **new** in `y_core::shell`: an `execute` with a small options struct |
| `launch.rs:239-276` | `CreateProcessW` by hand | **new** `y_core::process::spawn` (or in `shell`) |
| `launch.rs:287-299` | `CoInitialize` / `CoUninitialize` paired in one call | `y_core::com::ensure_apartment` (see the question below) |
| `menu.rs` tests (13) | `GetMenuItemCount`, `GetMenuItemID`, `GetMenuString`, `GetMenuItemInfo` | `y_core::menu::item_count`, `item_rect`, `position_of` exist; the rest stay in the tests, and `y-plore`'s tests use the same helpers |

After this, `y-pop` has no `unsafe` in `tooltip.rs`, `main.rs`, `launch.rs`
and nearly none in `search_window.rs`. The `windows` imports of those files
shrink with them.

**One choice for the user**: `launch_packaged` pairs `CoInitialize` with
`CoUninitialize` on purpose (its doc comment says why). `ensure_apartment`
never uninitializes, so it keeps the apartment for the life of the thread.
That costs nothing, but it changes behaviour. Options: switch (smaller code,
one way to do it across the apps), or keep it and note it in the `core`
docs. I would switch.

- **Proposal**: three steps. (a) add the missing helpers to `core`, with
  tests where they can be tested, in one commit; (b) move y-pop's call sites,
  `launch.rs` last; (c) the same sweep for `y-snap` and `y-coustic`, each in
  its own review (see F9).
- **Effort**: M   **Risk**: low for (a) and the simple sites; medium for
  `launch.rs`, whose clipboard and process code has no tests (a live check of
  a launch with `%clipboard%` and an elevated launch)
- **Decision**:
- **Outcome** (2026-12-06): (a) and (b) done, except the COM start-up.
  `y_core::window` gained `post`, `is_foreground`, `set_foreground`,
  `capture_mouse`, `release_capture`, `has_capture`; `keyboard::is_down`;
  `clipboard::files`; `shell::execute` (with `Execute` and `Usage`) and
  `shell::spawn`. y-pop's `tooltip.rs`, `main.rs` and `search_window.rs` have
  no `unsafe` left; `launch.rs` keeps the 4 of `launch_packaged`, waiting for
  the COM question. Tests and Clippy pass; live checks pending: a launch with
  `%clipboard%` and `%clipboards%`, an elevated launch, a launch by
  `CreateProcess`, the search window taking the focus by click.
  (c) is F9.
  COM: decided 2026-12-06, `launch_packaged` now uses
  `y_core::com::ensure_apartment` (never uninitialized); its 3 `unsafe` calls
  (`CoCreateInstance`, `ActivateApplication`) stay, with `// SAFETY:`.

### F3. `search_window.rs` is 2,284 lines of code (2.4, 2.3, 2.1)
- **Where**: `y-pop/src/search_window.rs`
- **What**: three topics in one file: the window and its `open`/`on_message`
  (lines 275-1340), the row painter `ItemPainter` (1340-2100, four `impl`
  blocks), and the window procedure `Forwarder` (2164-2284). The file is over
  the 1,500 limit and says nothing about it in its `//!`.
- **Proposal**: stays `search_window.rs`; the sub-modules go in
  `search_window/`: `paint.rs` (`Open::paint` and `ItemPainter`, itself maybe
  split rows / sections / scrollbar), `forwarder.rs` (`Forwarder`, with the
  `WM_SEARCH_*` messages it posts). A move only, no edits to the moved code.
- **Effort**: M   **Risk**: low
- **Decision**:
- **Outcome** (2026-12-06): done. `search_window.rs` 969 lines (the window and
  `Open`), `search_window/paint.rs` 394 (`Open::paint`),
  `search_window/paint/rows.rs` 827 (`ItemPainter`, the scroll bar),
  `search_window/forwarder.rs` 161 (`Poster`, `Forwarder`). Moved as they
  were; only visibilities (`pub(super)`) and imports changed. 426 + 34 tests
  pass, Clippy clean. `rows.rs` is just over the 800 warning; `Open` (one
  `impl` of 570 lines) is the next thing to cut, with F6.

### F4. `search/state.rs`: 1,474 lines of code, 2,130 of tests (2.4, 2.5)
- **Where**: `y-pop/src/search/state.rs`
- **What**: over the 800 warning; the tests are 59 % of the file.
- **Proposal**: tests to `search/state/tests.rs` (a move). Then read the code
  for a second cut (query state, results/ranking, the actions menu); the
  split is decided after that reading, not before.
- **Effort**: S for the tests, M for the rest   **Risk**: low
- **Decision**:
- **Outcome** (2026-12-06): tests moved to `search/state/tests.rs` (2,128
  lines). The reading for a second cut of the 1,474 lines of code is still
  to do.
  Second cut done 2026-12-06 after reading the outline and the three
  topics: `search/state.rs` 822 lines (state, selection, keys),
  `state/menu.rs` 210 (the action menu), `state/browsing.rs` 185 (columns and
  the details pane), `state/listing.rs` 292 (`refresh` and the `list_*`
  functions). Moved as they were; methods the others call are `pub(super)`.
  426 + 34 tests pass, Clippy clean.

### F5. Large inline tests move out (2.5)
- **Where**: `config.rs` (994, for 149 lines of code), `menu.rs` (779),
  `search/layout.rs` (715), `search/files.rs` (420), `search/display.rs`
  (370), `search/history.rs` (311), `theme.rs` (305), `skins.rs` (295),
  `search/query.rs` (264), `settings/vars.rs` (251).
- **Proposal**: each to `foo/tests.rs`, one step per file, pure moves.
  `menu.rs` first checks its two `#[cfg(test)]` blocks (a helper module and
  the tests?); shared helpers go to a `test_support.rs`.
- **Effort**: S each   **Risk**: low
- **Decision**:
- **Outcome** (2026-12-06): done for all ten files, in one pass (a script, pure
  moves, the same 426 + 34 tests pass, Clippy clean). `menu.rs` has one test
  module; its other `#[cfg(test)]` is a test-only `build` function, which
  stays.

### F6. Functions over 100 lines (3.1, 3.5)
| Lines | Function | Note |
|---|---|---|
| 370 | `search_window.rs` `Open::paint` | steps to name: background, input box, rows, columns, scrollbar |
| 183 | `ItemPainter::item` | one row; text, icon, chips, second line |
| 155 | `SearchWindow::on_message` | a dispatch: probably the accepted exception, to confirm |
| 148 | `config/reader.rs` `read_search` | one block per attribute group |
| 144 | `main.rs` `on_message` | dispatch, same |
| 142 | `SearchWindow::open` | create, size, show, take the focus |
| 110 | `ItemPainter::section` | |
| 104 | `search/preview.rs` `item` | |
| 101 | `search/state.rs` `refresh` | |

- **Proposal**: do these after F3 so the work lands in `paint.rs`; the two
  dispatch functions get the `#[allow(clippy::too_many_lines)]` with its
  reason, if flat.
- **Effort**: M   **Risk**: medium for `paint` (live check: the window must
  look the same)
- **Decision**:
- **Outcome** (2026-12-06): done; `cargo clippy -p y-pop -- -W clippy::too_many_lines`
  reports nothing. `Open::paint` (346) is `paint` over `input_row` (with
  `Chips`), `list`, `draw_footer`, `action_menu`, with a small `Scene` of
  shared borrows. `ItemPainter::item` (154) is the row's setup over
  `item_icon`, `item_shortcut`, `item_title`, `item_subtitle`, `item_buttons`.
  `SearchWindow::on_message` (137) is a flat dispatch to `on_focused`,
  `on_char`, `on_key`, `on_move`, `on_click`, `on_context`, `on_wheel`.
  `SearchWindow::open` (123) uses `spec_for`, `start_state` and
  `Open::present`. `read_search` (140) uses `search_hotkey`, `search_monitor`,
  `search_results` and `read_search_children`. The bodies are the old code;
  tests and Clippy pass. Live check: the window must look the same, and every
  mouse and key path of the search window must still work.

### F7. The window handle sent to a thread as an `isize`, twice (5.1)
- **Where**: `search_window.rs:782-791` (`start_files`) and `:804-815`
  (`list_column`)
- **What**: the same four lines, each with the `HWND` to `isize` and back, the
  closure, the `PostMessageW`.
- **Proposal**: one small `Poster` value (owner, generation) with `post(msg)`,
  also used by `Forwarder::post`; with F2 it needs no `unsafe`. A type that is
  `Send` by construction also removes the comment about handles.
- **Effort**: S   **Risk**: low
- **Decision**: yes
- **Outcome** (2026-12-06): done. `Poster` in `search_window.rs`, used by the two
  threads and by `Forwarder`; `Open` no longer holds `owner`/`generation`.

### F8. Docs, visibility, `unsafe` comments (4.4, 2.6)
- **Visibility**: every top-level module of the library is used from outside it
  (the `y-pop` binary, `y-pop-config`, the other config apps), so `lib.rs`
  keeps them `pub`: for a library with a binary, the binary counts as
  outside. Inside `search`, three modules have no user outside the crate:
  `actions`, `input` and `results`.
- **`unsafe`**: `launch.rs` has two blocks left (the COM calls), both with a
  `// SAFETY:`; `menu.rs` has 13 in its tests, plain calls on handles the
  test owns, which need none (4.4). Clippy's `undocumented_unsafe_blocks`
  therefore still lists them; by the amended rule that is expected.
- **`#[allow(clippy::large_enum_variant)]`** in `settings.rs` has its reason.
- **Docs**: 14 functions returning `Result` lacked `# Errors`, and about 60
  `pub` structs, functions, methods and constants lacked a `///`. The 177
  struct fields and 96 enum variants still lack one: their names say what they
  are, and a comment repeating the name is what 4.3 rules out. Left as they
  are unless you want them.
- **Effort**: S   **Risk**: low
- **Decision**:
- **Outcome** (2026-12-06): `actions`, `input` and `results` are
  `pub(crate)` (the module doc of `search` marks them); the 14 `# Errors`
  sections and the item docs are written; Clippy with `missing_errors_doc`,
  `missing_panics_doc` and `missing_docs` (but fields and variants) reports
  nothing. 426 + 34 tests pass.

### F9. The other apps (5.2)
`y-snap` has about 109 lines with `unsafe` (`window.rs` 34, `mouse/` 37) and
`y-coustic` 104 (`audio/` 34, `hud` and `panel` 50). The same helpers apply
(timers, `lparam_point`, `post`, capture, foreground). Each gets its own
review; adding the helpers to `core` in F2(a) with these two in mind avoids
adding them twice. `y-term` has none.
- **Decision**:

## Proposed order

1. F2(a): the missing `core` helpers (once core builds again).
2. F2(b), F1, F7: the call sites in y-pop.
3. F3, F4, F5: the moves, each its own step.
4. F6: the long functions, then F8.

Cleaning follows 7.4: no change of behaviour, one finding per step, tests and
Clippy after each. The live checks (a launch with `%clipboard%`, an elevated
launch, the search window painting and taking the focus by click) are for the
user to run.
