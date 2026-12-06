# y-snap — code review, 2026-12-06

Rules: `docs/coding-rules.md`. Analysis only: nothing has been changed.

## Summary

y-snap is in better shape than the crates cleaned so far: 22 files, 12,027
lines, about 7,030 of them code; no file is over the 1,500 limit, no dead code, no
`#[allow]`, no bare `TODO`, and clippy finds only 3 long functions and 4
missing `# Errors`. The problems are structural and concentrated in four
places: `config.rs` (reader + writer + types in one file, 1,159 code lines),
`mouse/mod.rs` (a `mod.rs` holding 361 lines of code), `main.rs` (one 734-line
file that owns the app, the menus and the dispatch), and the overlay
modules, which each redefine small helpers. One finding touches behaviour
(an allocation in a hook path, F1).

Proposed order: F1 (behaviour), then the moves F2–F6, then design F7–F9,
then detail F10–F13.

Measures (code lines = no blanks, no comments, no `tests` module):

| File | Code | Tests |
|---|---|---|
| config.rs | 1,159 | 500 |
| config/finder.rs | 756 | 367 |
| main.rs | 734 | 0 |
| finder/overlay.rs | 655 | 143 |
| overlay.rs | 549 | 139 |
| window.rs | 369 | 72 |
| mouse/mod.rs | 361 | 0 |
| finder.rs | 343 | 18 |
| finder/detect.rs | 327 | 228 |
| others (13 files) | ≤ 250 | |

Over 800 code lines: `config.rs` only. `config/finder.rs` is at 756. Tests
over 200 lines inline: `config.rs` (500), `config/finder.rs` (367),
`finder/detect.rs` (228); none is in a `tests.rs` yet.

## Findings

### F1. A hook path allocates a `String` (6.2) — DONE 2026-12-06
- **Where**: y-snap/src/mouse/hover.rs:442 (`tooltip_under`), reached from
  `Hover::update` (hover.rs:105), which runs inside the `WH_MOUSE_LL` hook on
  every mouse move over a candidate window.
- **What**: `String::from_utf16_lossy(&buffer[..n]).as_str()` allocates on
  each call just to compare with two class names. The rest of the hook path
  (gesture, shortcut, `with_state`) is allocation-free; this is the one
  exception found. The `PostMessageW` / `KillTimer` calls are fine.
- **Proposal**: compare the UTF-16 slice with two `w!`-style constant arrays
  (or `from_utf16` into a stack buffer). Same behaviour, no heap.
- **Effort**: S   **Risk**: low
- **Decision**:

### F2. `mouse/mod.rs` holds 361 lines of code (2.1, 2.2) — DONE 2026-12-06
- **Where**: y-snap/src/mouse/mod.rs (581 lines, 361 of code)
- **What**: besides the `mod` lines it holds the hook install/uninstall
  (`MouseHook`, `install_hook`, liveness check), the `HookState` and its
  event methods (`on_press`, `on_tilt`, `fire`, `on_move`, 460–575), two
  pending-gesture queues with their `thread_local!`s, and ten message and
  timer constants. The limit for a `mod.rs` is 100.
- **Proposal**: new files, no behaviour change: `mouse/hook.rs`
  (`MouseHook`, `install_hook`, `HookState`, `with_state*`, the hook proc),
  `mouse/pending.rs` (`queue_apply`/`apply_pending_gesture`/`queue_monitor`/
  `apply_pending_monitor`). `mod.rs` keeps the `//!`, `mod`s, `pub use` and
  the message constants (see F8 for where those should finally live). If
  `mod.rs` is only a map afterwards it stays `mod.rs`; the folder already has
  `hover.rs`, `gesture.rs`, `shortcut.rs` beside it.
- **Effort**: M   **Risk**: low (pure moves; the `thread_local!`s move with
  their users)
- **Decision**:

### F3. `config.rs` mixes the types, the reader and the writer (2.3, 2.4, 2.5) — DONE 2026-12-06
- **Where**: y-snap/src/config.rs: types 40–490, `Settings` load/save
  489–595, writer `write_*` 596–880, path/env 882–945, `Reader` 946–1475,
  tests 1501–2000.
- **What**: three topics in one file, 1,159 code lines (over the 800 "consider
  splitting"), and a 500-line `tests` module. `config/finder.rs` already
  shows the intended shape (it has its own reader and writer for `<finder>`).
- **Proposal**, one move per step: (a) `config/tests.rs` (tests out);
  (b) `config/write.rs` (the `write_*`, `escape_attr`, `color_hex`,
  `format_modifiers`); (c) `config/read.rs` (`Reader`, `parse_modifiers`,
  `expand`); `config.rs` keeps the types and `Settings`. `escape_attr`
  and `format_modifiers` are also used by `config/finder.rs`: they go to the
  writer module and `finder.rs` imports them from there (2.7), not through
  `super::`.
- **Effort**: M   **Risk**: low
- **Decision**:

### F4. `config/finder.rs`: tests out, and the reader/writer split (2.3, 2.5) — tests DONE 2026-12-06
- **Where**: y-snap/src/config/finder.rs (756 code, 367 tests)
- **What**: below the 800 line, but the tests pass 200 and the file has the
  same reader/writer shape as F3.
- **Proposal**: `config/finder/tests.rs` now. Splitting `read`/`write`
  later only if it grows (do after F3, so the two files end up alike).
- **Effort**: S   **Risk**: low
- **Decision**:

### F5. Other tests over 200 lines (2.5) — DONE 2026-12-06
- **Where**: `finder/detect.rs` (228 tests, 327 code).
- **Proposal**: `finder/detect/tests.rs`. Tests of `overlay.rs` (139),
  `finder/overlay.rs` (143) and the rest stay inline.
- **Effort**: S   **Risk**: low
- **Decision**:

### F6. `main.rs` is the app, the menus and the dispatch (2.3, 5.4) — DONE 2026-12-06
- **Where**: y-snap/src/main.rs (734 code lines, one `YSnap` struct of 17
  fields, 73–110; `impl YSnap` 119–813; `on_message` 871–1010)
- **What**: below the file limit, but at 734 it is close, and it holds four
  topics: the loading/reloading (`load`, `report`, `notify`), the tray menus
  (`show_menu`, `add_hidden_section`, `show_entry_menu`, `menu_label`,
  `toggle_startup`: 623–770), the action handlers (`on_*`, `perform`, `fire`)
  and the settings-app launching (`settings_app`, `open_settings`,
  `open_config`, `shell_open`). `YSnap` is the "everything" struct of 5.4:
  the overlays, the hooks, the finder, the hidden windows and the balloon
  state sit side by side, and `load` rebuilds half of them by hand
  (the doc comments on the fields say it: "dropped and rebuilt on every
  reload").
- **Proposal**: move, do not redesign. `menu.rs` (`show_menu`,
  `add_hidden_section`, `show_entry_menu`, `menu_label`, `toggle_startup`) and
  `settings_app.rs` (`settings_app`, `open_settings`, `open_config`,
  `shell_open`) as `impl YSnap` blocks in their own files (this is allowed:
  `impl` blocks can live in child modules of the crate). Grouping the
  per-configuration objects (`hotkeys`, `mouse_hook`, `min_overlay`,
  `action_overlay`, `finder_input`) into one `Armed` struct built by `load`
  and dropped as a whole is a design change (5.4): **needs your choice**,
  separate step, after the moves.
- **Effort**: M (moves) / L (the struct)   **Risk**: low / medium
- **Decision**:

### F7. `finder/overlay.rs` reimplements `y_core::gdi` and mixes plumbing with pure drawing (5.1, 5.2, 6.1, 2.3) — DONE 2026-12-06
- **Where**: y-snap/src/finder/overlay.rs:709–775 (`Capturer`)
- **What**: `Capturer` builds a memory DC and a DIB section by hand, with
  its own cleanup paths and its own `Drop`: exactly what `y_core::gdi`
  (`MemoryDc`, `Dib`, `Selected`) exists for and documents. The file is
  otherwise pure pixel code (`blend`, `draw`, `draw_glow`, luminance) that is
  tested without Windows; the Win32 part sits in the middle of it.
  It also has three `let _ = unsafe { … }` on release calls (allowed by 4.5),
  and a `GetDC`/`ReleaseDC` pair without RAII.
- **Proposal**: rewrite `Capturer` on `y_core::gdi::{MemoryDc, Dib}` (a small
  behaviour-preserving change, its own step) and move it to
  `finder/capture.rs`. `finder/overlay.rs` then has no `unsafe`.
- **Effort**: S–M   **Risk**: medium (screen capture is only checked live)
- **Decision**:

### F8. Private window messages are spread over five files (5.1, 5.3) — DONE 2026-12-06
- **Where**: `WM_APP_FIRST + n` in mouse/mod.rs (0, 2, 3, 8, 9),
  min_overlay.rs (1, 7), overlay.rs (4, 5, 6), finder/input.rs (10).
- **What**: the numbers are unique today, but nothing shows it: to add one
  you grep all the files. Same for the two timer ids (`REHOOK_TIMER_ID` 1,
  `MIN_HOVER_TIMER_ID` 2 in mouse/mod.rs, `PURGE_TIMER_ID` in hidden.rs,
  `TIMER_ID` in finder.rs): a collision is a silent bug, the dispatcher in
  `main.rs` matches on all of them.
- **Proposal**: one `messages.rs` (consts, each with its doc comment and the
  module that posts it), re-exported where the old paths were used. Note
  that the library (`finder`) cannot import a binary module: the finder's
  message stays in the lib and the table notes it.
- **Effort**: S   **Risk**: low
- **Decision**: (a question for you: central table, or leave each constant
  with its sender?)

### F9. Small helpers written twice (5.1) — DONE 2026-12-06 (see Outcomes)
- **Where**:
  - `WM_MOUSELEAVE` defined in min_overlay.rs:50 and overlay.rs:79 (check
    whether the `windows` crate already exports it);
  - `point_in(rect, pt)` in overlay.rs:637 and mouse/geometry.rs:99;
  - the tile-hover/`track_leave` plumbing and the click handler
    (`ClickHandler`, overlay.rs:812–930) next to its equivalent in
    min_overlay.rs: **to read** in the next pass, I have not compared them
    line by line.
- **Proposal**: look first in `y-core` (5.2) for a rect-contains helper, and
  use or add it there; share the leave-tracking where the code really is the
  same.
- **Effort**: S   **Risk**: low
- **Decision**:

### F10. Long functions (3.1) — DONE 2026-12-06
- `config.rs:668` `write_overlay`, 104 lines: cut by what it writes
  (palette colours, groups, items); `write_group` / `write_item` are
  already named in the body.
- `finder/overlay.rs:176` `draw`, 122 lines: a `match` on the shape; check
  whether the arms are one-liners (then it is the accepted dispatch,
  say so in place) or inline drawing (then one function per shape).
- `main.rs:871` `on_message`, 104 lines: the accepted flat dispatch;
  add `#[allow(clippy::too_many_lines)] // flat dispatch on messages` per
  the Exceptions section, or move the timer arms out.
- **Effort**: S each   **Risk**: low
- **Decision**:

### F11. Missing `# Errors` and a stale doc (4.4, 4.3) — DONE 2026-12-06
- `config.rs` `Settings::load`, `load_from`, `save`, `save_to` (506–587):
  `# Errors` section (what is fatal: malformed XML with its line; what is
  not: warnings, see 6.6).
- `main.rs:1–10` says the choice of window is in `[target]` and the actions
  in `[window]`: `target` moved to `y_core::target` (`docs/development.md`
  already says so; the `//!` and CLAUDE.md's "Target resolution" paragraph,
  which names `y-snap/src/target.rs`, do not).
- **Effort**: S   **Risk**: none
- **Decision**:

### F12. Dropped errors without a reason (4.5) — DONE 2026-12-06 (BitBlt left to F7)
About 20 `let _ =` outside the release calls and the `write!` to a `String`
(which cannot fail). The ones that need a line saying why are the calls that
can fail for a reason that matters:
- main.rs:404, 524, 578, 619: `action_overlay.show`, `min_overlay.show`,
  `set_hover` (a failed overlay is invisible to the user and nothing logs it);
- main.rs:256, 286: `tray.notify`; hidden.rs:284: `tray.restore`;
- actions.rs:58–127: virtual-desktop switches (`let _ = virtual_desktop::…`);
- finder.rs:132, 152, 231, 289, 392 and mouse/mod.rs `PostMessageW` calls.
- **Proposal**: where a failure is really harmless, a one-line comment
  ("the overlay is a courtesy; no action is lost"); where a user could be
  puzzled (virtual desktop calls on a Windows build where the COM interface
  changed), log it with `y_core::log` if the app already uses it.
  **Needs your choice** on which ones to log.
- **Effort**: S   **Risk**: low
- **Decision**:

### F13. Undocumented `unsafe` (4.4) — no action proposed — DONE 2026-12-06
The clippy lint `undocumented_unsafe_blocks` flags ~75 blocks, mostly in
`window.rs`, `mouse/` and `overlay.rs`. After the 2026-12-05 amendment of 4.4
nearly all are plain Win32 calls on handles we own or on a `HWND` that is
checked by the call (`SetWindowPos`, `GetWindowLongW`…). Candidates that
*do* depend on something the call does not show, to add a `SAFETY` to:
`finder/overlay.rs` `grab` (`from_raw_parts` over the DIB, disappears with
F7), `overlay.rs:275`, `min_overlay.rs:292/317/337` (callbacks and class
registration) and `window.rs` window properties (`take_prop`: a `usize`
stored by us in a foreign window's property list; what happens if another
program also sets the same name).
- **Effort**: S   **Risk**: none
- **Decision**:

## Not findings (checked)

- Architecture: the hook procedures (`mouse/`, `finder/input.rs`) keep their
  state in `thread_local!`, post `WM_APP` messages, and the cross-process
  `SendMessageTimeout` (`mouse/geometry.rs::hit_test`) is only called from
  `main.rs`, off the hook (6.2, 6.3). Only F1 departs.
- No `unwrap()` outside tests; no `#[allow(dead_code)]`; no commented-out
  code or bare `TODO` found by grep.
- `window.rs` has two `style`/`set_style` definitions (479/488, 507):
  they are the 32/64-bit `cfg` pair, not duplicates.
- `action.rs`, `actions.rs`, `ipc.rs`, `about.rs`, `guard.rs`, `hidden.rs`
  were not found to break a rule at the map level; a read of `hidden.rs`
  (430 lines) and `guard.rs` is still to do in pass 2.

## What is left of the analysis

This is passes 1 and 3 plus a targeted part of pass 2 (clippy lints, hook
paths, `let _`, duplication greps). Not yet read line by line: `hidden.rs`,
`guard.rs`, `min_overlay.rs`, `overlay.rs` drawing, `config/finder.rs`
reader, `finder.rs`. Findings F9 and F10 may grow from that. Pass 3 against
`y-coustic` is better done when that crate is analysed (it also uses
`y_core::target` and overlays).

## Outcomes

- **F1** done: `tooltip_under` compares with compile-time UTF-16 constants
  (`ascii_utf16`). The rule it showed was added as 4.7.
- **F2** done: `mouse/hook.rs` (hook, watchdog, `HookState`, hook procedure)
  and `mouse/pending.rs` (gesture hand-off, with its two messages); `mod.rs`
  is 98 lines. The other message and timer constants stay in `mod.rs` until
  F8. `gesture.rs` now imports `modifiers_held` from `y_core` instead of
  through `super`.
- **F3** done: `config/read.rs` (`Reader`, `parse_modifiers`, `is_minbutton_action`) and `config/write.rs` (the `write_*` and their helpers); `config.rs` is 666 lines (types, `Settings`, file location). `Reader`'s entry points are `pub(super)` because `config/finder.rs` uses them. `y-snap-config` could not be checked: `ui-kit` does not compile on its own (not touched here).
- **F3 (a)**, **F4**, **F5** done: `config/tests.rs`,
  `config/finder/tests.rs` (the former `binding_tests` module is now the
  nested `bindings`), `finder/detect/tests.rs`.
- **F8** decided: one central `messages.rs`. **F12** decided: log the
  virtual-desktop and tray failures, comment the harmless ones. Not started.
- **F6** moves done: `tray_menu.rs` (main menu, hidden window's menu, the
  `IDM_*` ids) and `settings_app.rs` (settings app and config file launching);
  `main.rs` 1,037 → 809 lines. The grouping of `YSnap`'s fields (5.4) is
  still a decision for you.
- **F8** done: `messages.rs` holds the 10 messages and 4 timer ids (the
  finder's two are re-exported from the library); two tests fail on a
  duplicate number. Old paths (`mouse::WM_*`, `overlay::WM_*`…) are gone.
- **F6** (the `YSnap` split) decided: solution 1, the `Armed` struct, after
  F8–F12.
- **F10** done: `finder::overlay::draw` is a `match` calling one `draw_*`
  per shape; `write_overlay` calls `write_overlay_{attributes,colors,groups,
  items}`; `on_message` carries the `#[allow]` with its reason.
- **F11** done: `# Errors` on the four `Settings` functions; `main.rs`
  header and CLAUDE.md name `y_core::target`.
- **F12** done, with two corrections to the review: there are ~90 `let _ =`,
  not ~20. The ones that matter are now logged to `y-snap.log` (new, next to
  `y-snap.xml`, like y-pop's; the user manual no longer says there is no log):
  virtual-desktop calls (`actions::log_failure`), balloons, tray restore,
  overlay/popup `show`, the quit post. The rest are covered by a reason in
  place: a `//!` paragraph in `window.rs`, `mouse/mod.rs` and `tray_menu.rs`,
  and short comments elsewhere. Left for F7: the `BitBlt` in `Capturer`.
- **F9** done: `WM_MOUSELEAVE` comes from `windows::Win32::UI::Controls`
  (the "not in the crate" comment was wrong); `point_in` is exported once by
  `mouse` (`mouse::point_in`); the one-shot leave request is
  `y_core::window::track_mouse_leave`, new in `core`. Not merged: the click
  handlers of `overlay.rs` and `min_overlay.rs` (similar shape, different
  grids and keys; they change for different reasons, 5.1).
  **Cross-crate**: `TrackMouseEvent` with
  `TME_LEAVE` was written by hand in 24 places; now y-plore (9 sites) and
  y-coustic (`hud/forward.rs`) use `track_mouse_leave` too (it returns whether Windows accepted the request, for those that remember it). Left as is: `y-plore/src/ui/frame/caption.rs`, which asks for `TME_NONCLIENT`, a different request.
- **F13** done: `SAFETY` on the two hook-struct dereferences, the three
  `DwmGetWindowAttribute` calls and `SetPropW`. `Capturer` is left to F7.
- **F7**: `Capturer` now lives in `finder/capture.rs`, built on `y_core::gdi`
  (`Dib`, `MemoryDc`, `Selected`). The DIB is selected into the DC only for the
  length of each `grab`, so no handle outlives a call. The ignored `BitBlt`
  has a comment; the one `unsafe` left for the pixel view is a `u32` cast of the
  DIB bytes. `finder/overlay.rs` is now pure pixel code with no `unsafe`.
  Live check needed: Negative/Contrast shapes and auto colour.
- **F6 (struct)**: solution 1 done. `Armed { _hotkeys, mouse_hook, min_overlay,
  action_overlay, _finder_input, settings }` is built at the end of `load()`;
  `YSnap` holds `armed: Option<Armed>`. The five "set or not" options and the
  `if let Some(..)` guards around them are gone; reads of the settings go
  through `YSnap::settings()`. Drop order is the field order, as before; one
  difference: `finder.stop()` now runs after the whole `Armed` is dropped
  (it used to sit between the overlays and the finder input).
  Live check needed: reload with a good and a broken config, exit with a
  hidden window.
