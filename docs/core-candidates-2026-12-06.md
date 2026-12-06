# Common code that could move into `core` — review, 2026-12-06

Rules: `docs/coding-rules.md` (5.x design, 6.1 unsafe and Win32 plumbing live
in `y-core`). Analysis only: nothing has been changed by this review.

Method: greps across `core`, `y-snap`, `y-pop`, `y-coustic`, `y-plore`,
`y-term` and the `-config` apps (function names defined in several crates,
raw Win32 calls outside `core`, files read to confirm). Counts are
approximate; each item says where to look. Nothing was built or run.

## Summary

`core` already covers a lot: `core::window` (`set_timer`, `kill_timer`, `post`,
`show`, `set_foreground`, `capture_mouse`, `release_capture`, `client_size`,
`to_client`, `lparam_point`...), `core::overlay` (Canvas, rounded corners,
color text, opacity), `core::monitor`, `core::hotkey`, `core::xml` (now with
`Warn`). The duplication is in three places:

1. Apps (mostly y-plore, then y-snap) that still call Win32 directly where a
   `core::window` helper exists.
2. Small pure helpers written once per app (blend, ease, `%VAR%` expansion,
   UTF-16, rect conversion).
3. The shell shared by the three tray apps (settings, startup, balloons,
   About), and three or four things that `core` has no home for yet (DPI,
   child windows, the low-level mouse hook, "place near an anchor").

Proposed order: C1, then C5 to C7 and C9, then C10 and C11, then the designs
C2, C4, C8 (each changes how an app is structured, so each gets its decision
first).

Effort: S = under an hour of edits, M = a session, L = needs a plan.
Risk: low = pure or mechanical; medium = touches live behaviour (timing,
focus, capture) that only the user's live check confirms.

## Window interaction

### C1. y-plore, y-snap and y-coustic bypass the `core::window` helpers (6.1) — DONE 2026-12-06 (y-coustic, y-snap, y-plore)
- **Where**: raw calls outside `core`, by file count: `PostMessageW` y-plore
  22, y-snap 10, y-coustic 1; `SetTimer`/`KillTimer` y-plore 6/5, y-snap
  6/5; `SetCapture`/`ReleaseCapture` y-plore 10, y-coustic 3 files
  (`hud/forward.rs`, `panel/forward.rs`, `panel.rs`); `ShowWindow` y-plore
  16; `SetForegroundWindow` y-plore 11, y-snap 2, y-coustic 2. y-plore has
  about 669 `unsafe` mentions, `core` 462, y-coustic 72. y-plore already uses
  `y_core::window` in about 40 places, so part is converted.
- **What**: the same F1 sweep done for y-coustic (2026-12-06): `unsafe`
  written in the app for what `core` wraps, each with its own dropped result.
  y-coustic missed its three capture calls.
- **Proposal**: replace them with `core::window::*`, one app per step (y-coustic
  leftovers, y-snap, then y-plore by module). Keep a raw call where the helper
  does not fit (a `SendMessageW` that needs the result, `SetWindowPos` with
  specific flags) and add a helper only if three call sites want it.
- **Effort**: M (y-plore L)   **Risk**: medium for timers and capture (live
  check), low for `post`/`show`
- **Decision**: y-coustic and y-snap first, then y-plore.
- **Outcome (y-coustic, y-snap)**: 12 files; timers, posts, `ShowWindow`,
  `SetForegroundWindow`, `SetFocus` and the mouse capture (`GetCapture`,
  `SetCapture`, `ReleaseCapture`) now go through `y_core::window`. Three raw
  calls stay on purpose, because the caller reads the result: `SetTimer` in
  `y-snap/hidden.rs` (a zero id is a failure), `PostMessageW` for `WM_CLOSE`
  in `y-snap/main.rs` (the error is logged), and `PostMessageW` in the
  `y-core` helpers themselves. Clippy clean, y-snap and y-coustic tests pass;
  live checks (y-snap mouse hover and the minimize-button tiles, the finder
  timer, y-coustic panel click-to-focus and drag) are the user's.
- **Outcome (y-plore)**: 38 files, about 110 calls (`PostMessageW`, timers,
  `ShowWindow`, `SetForegroundWindow`, `SetFocus`, capture) now go through
  `y_core::window`; five `unsafe` blocks that held only those calls were
  removed with their `SAFETY` comments, and 49 `SAFETY` comments that no longer
  had an `unsafe` under them. Raw calls that stay, because the caller reads the
  result or the form is different: `PostMessageW` in `shell/menuhost.rs`
  (`posted.is_ok()`), `SetTimer(None, 0, ms, Some(tick))` and `KillTimer(None,
  ..)` in `ui/filecache.rs` (a callback timer, no window), the COM `SetFocus`
  methods in `ui/ownlist/access.rs`. Clippy clean, 1938 workspace tests pass.
  Live checks are the user's: the popup menu (timer, capture, right-click
  forward), the shell-menu helper, tab drag between windows, the list's
  rubber-band scroll and rename timers, the title-bar buttons.

### C2. DPI of a window, and child or popup window creation have no home in `core` — DONE 2026-12-06 ((a) dpi, (b) `Control`)
- **Where**: `GetDpiForWindow(hwnd) / 96` in 6 y-plore files (`ui/drivetip.rs`,
  `ui/frame.rs`, `ui/frame/carry.rs`, `ui/lookpicker.rs`, ...), each with its
  own `unsafe`; `core::monitor` has only `Monitor::scale()`.
  `CreateWindowExW` in 9 y-plore files (popmenu, drivetip, gitpanel, lookpicker,
  navbar, ownlist header, rename and tip, startpage, tabtip, toplevel, viewmenu),
  `DwmSetWindowAttribute` in 2; `core::window::create` serves message windows and
  overlays only.
- **What**: the same Win32 knowledge repeated; a wrong flag fixed in one place
  stays wrong in the others.
- **Proposal**: (a) `window::dpi_scale(hwnd) -> f32` (S, do with C1). (b) a
  small RAII child/popup window builder in `core` for the controls y-plore
  makes (edit box, popup tip, tooltip window): **needs its own plan**, it
  decides how y-plore's UI is built, so look at the 9 sites first.
- **Effort**: (a) S, (b) L   **Risk**: (a) low, (b) medium
- **Decision**:
- **Outcome (a)**: `window::dpi(hwnd)` (at least 96) and `window::dpi_scale(hwnd)`
  in `core::window`; the six y-plore sites use them (one `unsafe` each gone).
  (b), the child/popup window builder, is not started: it needs its plan.
- **Outcome (b)**: decided with you: a builder, creation only (no tooltip type).
  `core::window::Control` (`Control::child(class, parent)`,
  `Control::tooltip(owner, TTS_*)`, then `.style()`, `.id()`, `.size()`,
  `.create()`), used by the seven y-plore sites that made a system control:
  the two navbar edit boxes, the list's header, rename edit and tooltip, the
  git panel's list view, the tab tooltip. The two test helpers that make a
  hidden `STATIC` parent keep the raw call (no parent to give). A tooltip type
  (`TTM_ADDTOOL`, max width) stays open until a third tip appears.


### C3. Reading and writing a window's text — DONE 2026-12-06
- **Where**: `GetWindowTextW` into a buffer and back into a `String` in
  y-plore `ui/navbar.rs:459`, `ui/rename.rs:56`, `ui/ownlist/rename.rs:67`,
  y-snap `window.rs:106` (titles), `core/open_windows.rs:88`. `set_text` /
  `SetWindowTextW` in y-plore `navbar/gobox.rs`.
- **What**: five copies of the length, buffer and truncate dance.
- **Proposal**: `window::text(hwnd) -> String` and `window::set_text`, in
  `core::window`; `core::open_windows` and the callers use them.
- **Effort**: S   **Risk**: low
- **Decision**:
- **Outcome**: `window::text(hwnd)` and `window::set_text(hwnd, &str)` in
  `core::window`. Used by `core::open_windows`, y-snap `window::title`, and in
  y-plore by the navbar (filter and go box), the two rename edits and the
  window title of the tabs; the three private `text_of`/`text` readers are gone.

### C4. The low-level hook is installed in five places outside `core` — DONE 2026-12-06 (option A, guard and typed events)
- **Where**: `WH_MOUSE_LL` in y-coustic `mouse.rs:96` and `hud/forward.rs:185`,
  y-snap `mouse/hook.rs:141`; `WH_KEYBOARD_LL` in y-snap `finder/input.rs:93`;
  `core::hotkey` and `core::modifier_guard` have the keyboard ones.
- **What**: each repeats the `thread_local!` state, `HC_ACTION` check,
  `CallNextHookEx` and the `MSLLHOOKSTRUCT`/`KBDLLHOOKSTRUCT` casts (the
  `SAFETY` comments I added in y-coustic F12). 6.2 (a hook allocates nothing,
  takes no lock) is easy to break in a copy.
- **Proposal**: a `core::hook` with `MouseHook::install(callback)` where the
  callback takes a `&MouseEvent` (point, kind, wheel delta, injected) and
  returns pass or swallow. The unsafe casts live once, with the proof.
  **Design first**: the callback must stay allocation-free and cheap, so it
  is a plain `fn` or a `&'static` closure, not a `Box<dyn Fn>`; the apps keep
  their `thread_local!` state. Look at the four sites together.
- **Effort**: L   **Risk**: medium to high (300 ms hook timeout, live check
  by the user)
- **Decision**:

## Overlay and painting
- **Decision**: A, not a callback API: an RAII guard and typed events; the
  procedures and their `thread_local!` state stay the applications'.
- **Outcome**: `core::hook` with `Hook::mouse(procedure)` / `Hook::keyboard(
  procedure)` (removed on drop), `MouseEvent::of(code, lparam)` and
  `KeyEvent::of(...)` (`Copy`, `None` unless `code` is `HC_ACTION`; the one
  `SAFETY` cast of each lives there), `pass_on` and three tests. Used by the
  seven hooks: y-coustic `mouse.rs` and `hud/forward.rs`, y-snap `mouse/hook.rs`
  (also its watchdog's reinstall) and `finder/input.rs`, `core` `hotkey.rs`
  (and its `hotkey/hook.rs` procedure) and `modifier_guard.rs` (its state is now
  a `Cell<u32>` of armed bits and a `RefCell<Option<Hook>>`). No
  `SetWindowsHookExW`, `UnhookWindowsHookEx` or `*LLHOOKSTRUCT` cast is left
  outside `core::hook`. The procedures allocate nothing more than before
  (the events are `Copy` of five words). A callback API (option B) stays
  possible later. Live checks are the user's: y-snap's mouse gestures, the
  minimize-button popup and the watchdog (drop the hook by locking the screen),
  the finder taps and shakes, the hotkey fallback hook, the Alt/Win guard;
  y-coustic's mouse wheel bindings and the HUD and tray-icon wheel.


### C5. Pixel blending and easing are written in every app — DONE 2026-12-06 (only `over`, see Outcome)
- **Where**: `blend` in y-snap `finder/overlay.rs:24`, y-pop
  `search/look.rs:182`, y-plore `listing/fileicons.rs:189`, `vcs/badge.rs:250`,
  `controls/paint.rs:296`, `ui/ownlist/paint.rs:112`, `core/menu/preview.rs:298`;
  `ease_out` y-snap `finder/overlay.rs:19`, `fade_alpha` y-coustic `hud.rs:112`.
- **What**: some blend two `Color`s, some an ARGB `u32` over another, some a
  pixel in a slice; same arithmetic, different rounding.
- **Proposal**: in `core::color`: `blend(Color, Color, f32)` and `over(u32,
  u32) -> u32` (premultiplied-aware, with tests); a small `core::anim`
  (`lerp`, `ease_out`, `fade(from, to, elapsed, duration)`). Callers switch;
  the ones that write into a pixel slice keep that loop and call `over`.
  Check the rounding of each before replacing: a one-bit difference shows as
  a visible change only in tests, so compare with them.
- **Effort**: S to M   **Risk**: low
- **Decision**:
- **Outcome (partly, on a second reading)**: the blends are not one function.
  `y-snap` blends into a premultiplied pixel, `y-pop`'s is a colour mix,
  `core/menu/preview.rs` is a fixed quarter with its own truncation, y-plore's
  `controls/paint.rs` weighs coverage; `ease_out` and `fade_alpha` have one
  user each. Only the straight-alpha "over" was written twice, identically
  (y-plore `listing/fileicons.rs` and `vcs/badge.rs`): it is now
  `y_core::color::over`, with its test. The rest stays where it is; a shared
  `core::anim` waits for a second user (see C7).

### C6. Placing a window near an anchor, on the monitor's work area — DONE 2026-12-06 (smaller than first thought)
- **Where**: y-coustic `paint/layout.rs:315` (`place`, HUD) and `panel.rs:403`
  (above or below the tray icon, grows up), y-snap `overlay.rs` and
  `min_overlay.rs`, y-pop search window placement.
- **What**: each does "anchor point or rect + size → top-left, flipped when it
  does not fit, clamped to `work_area`, margin scaled by the monitor".
- **Proposal**: `Monitor::place_near(anchor: RECT, size, margin) -> (POINT,
  bool)` (the bool is "grows upward"), plus `Monitor::clamp(rect) -> RECT`.
  y-coustic's HUD positions (nine-grid) stay in the app: they are a setting,
  not a geometry helper.
- **Effort**: M   **Risk**: low (pure, testable)
- **Decision**:
- **Outcome**: on a second reading, only y-coustic had "beside an anchor"
  written more than once (three branches: `panel::place` for the tray icon and
  for the pointer, `paint::layout::against` for the HUD). The other apps
  already share `Monitor::keep_inside` (y-snap, y-pop and y-plore call it, 9
  sites) and place differently: centred on the window or monitor (y-snap
  overlays, the y-pop search window at the top of the monitor), or at the
  point itself (y-plore's menus and tips). Done: `Monitor::beside(anchor, size,
  gap) -> (POINT, bool)` in `core::monitor`, with four tests; the three
  y-coustic branches use it. The nine-position HUD grid stays in the app.


### C7. Overlay fade-in and fade-out is the app's own timer
- **Where**: y-coustic `hud.rs` (`Fade`, `plan_fade_in`, `HUD_FADE_TIMER`),
  y-snap `finder/overlay.rs` (`ease_out`), `core::overlay` has
  `set_opacity` only.
- **What**: the timing and the "from where it is now" rule are in the app;
  a second app that wants a fade writes it again.
- **Proposal**: look again after C5: if `fade` lives in `core::anim`, an
  `Overlay::fade_to(alpha, ms)` driven by the overlay's own timer id could
  follow. Do not start before there is a second user.
- **Effort**: M   **Risk**: medium
- **Decision**:

## App shell

### C8. The tray apps repeat the same methods and constants — DEFERRED 2026-12-06 (harmonize the tray behaviour first)
- **Where**: `open_settings` and `settings_app` in y-snap `settings_app.rs`,
  y-pop `main.rs:560,600`, y-coustic `tray_menu.rs:126`, y-plore
  `ui/app/list.rs:377`; `toggle_startup` y-snap `tray_menu.rs:105`, y-pop
  `main.rs:350`, y-coustic `tray_menu.rs:160`; `notify` (balloon, then a log
  line when it fails) y-snap `main.rs:250`, y-coustic `main.rs:233`; `report`
  (refused hotkeys, then at most N warnings, then "…and N more, see path")
  y-snap `main.rs:223`, y-pop `main.rs:479`, y-coustic `main.rs:212`;
  `CONFIG_EXE`, `STARTUP_NAME` and `ipc.rs` in each.
- **What**: about 150 lines in each of the three apps, character for
  character apart from names. The Win32 is already in `core`; this is
  application glue.
- **Proposal**: a `core::shell_app` (or `app_shell`) of free functions, not a
  trait: `settings_app(exe_name) -> Option<PathBuf>`,
  `open_settings_or_file(exe_name, file, notify)`, `toggle_startup(name) ->
  Result<bool>`, `report_lines(refused, warnings, max, path) -> Vec<String>`.
  Each app keeps its menu and its `notify`. **Needs your choice**: free
  functions (small, no coupling) or a trait the apps implement (less code, but
  a third place to read).
- **Effort**: M   **Risk**: low
- **Decision**:
- **Correction after a second reading**: the copies are not identical.
  Identical: `settings_app()`, the flip of the `Run` entry, the cap on the
  warnings. Different: a failed startup change is a balloon in y-snap and
  y-coustic but a log line in y-pop; a missing settings app is a balloon plus
  the file in y-snap and y-coustic, a log line plus the file in y-pop, which
  also launches the app with arguments (`open_settings_with`); the "taken by
  another application" hint names `steal-from-shell` in y-snap and `override`
  in y-pop; y-pop speaks from the first of several tray icons. The shared part
  is about 15 lines per app, not 150.
- **Decision**: leave it for now. The two shapes were free functions in a
  `core::shell_app` (`settings_app`, `toggle_startup -> Result`,
  `report_lines`; recommended) or a `TrayApp` trait with default methods and
  hooks for the differences. To be taken up again together with a decision to
  **harmonize the systray behaviour of the apps** (feedback by balloon or log,
  the fallback when the settings app is missing, the wording of the hints):
  once the behaviour is the same, the code can be shared without hooks, and
  C9 (the About) follows.


### C9. `about.rs` exists twice, and y-coustic builds its About inline
- **Where**: y-snap `about.rs` (150 lines) and y-pop `about.rs` (142): the
  `Facts` struct, the memory line, `shorten_middle` (public in one, private in
  the other), the tests; they differ only in the counts line and the tagline.
  y-coustic `tray_menu.rs` `show_about` does it inline.
- **Proposal**: `core::about` holding `shorten_middle`, the memory and
  config-path lines and a `balloon(app, tagline, counts, ...)`; the apps pass
  their counts. Do together with C8, since the About balloon is a tray notify.
- **Effort**: S   **Risk**: low
- **Decision**:

## Small helpers

### C10. `%VAR%` expansion in three places — DONE 2026-12-06 (y-snap, y-coustic)
- **Where**: `expand` in y-snap `config.rs:656` and y-coustic `config.rs:634`
  (identical, checked with `diff`), y-plore `model/complete.rs:29` (adds `~`
  and `/` to `\`), y-pop `variables.rs:68` (its own variables first).
- **Proposal**: `y_core::config::expand_env(text) -> String` (or in
  `core::text`); y-plore's `expand` keeps `~` and calls it; y-pop's calls it
  for the builtin fallback if its rules allow, else it stays.
- **Effort**: S   **Risk**: low
- **Decision**:
- **Outcome**: `y_core::text::expand_env` (the y-snap/y-coustic function, which
  were identical), with its test; both apps use it and lost their copy and
  their test. y-plore's `expand` and y-pop's `variables::expand` stay: they do
  other things (`~`, a stray `%` rescanned; the file's own variables), so
  sharing them would change what a path means.

### C11. Utilities written per app — DONE 2026-12-06 (only the y-plore `warn`)
- `units(&str) -> Vec<u16>` (UTF-16): y-snap `about.rs:89`, y-pop
  `about.rs:82`, y-plore `ui/clipmarks.rs:197`, `ui/ownlist/access/tests.rs:27`.
  Check what `core::text` (665 bytes) already has; add `to_wide` there.
- `rect(left, top, right, bottom) -> RECT` helpers in y-snap tests
  (`actions.rs:280`, `window.rs:553`), and the conversions between `RECT` and
  an app `Rect` in y-pop `search/look.rs:192` and y-plore `popmenu.rs:266`:
  a `RECT::from` or `core::rect` module with `rect()`, `width()`, `height()`,
  `contains()`.
- The `warn(loaded, what, line)` functions in y-plore `settings/{catalog,git,
  list,marks}.rs` (4 copies, line passed instead of an element): they could
  use `Warn` (F7) through a small adapter, or one shared function in
  `settings/`. Within y-plore, no `core` change needed.
- **Effort**: S   **Risk**: low
- **Decision**:

## Already shared (nothing to do)

`core::target` (the banished classes), `core::xml` and `Warn`,
`core::xml::kept`, `core::overlay::Canvas`, `core::menu`, `core::tray`,
`core::single_instance`, `core::startup`, `core::icon` (`IconCache`, and since 2026-12-07 the lean `locate`/`load`/`link`/`guard`: `docs/design/file-icons-core-plan.md`),
`core::file_info`, `ui-kit` (the config apps' screens and warnings banner).
The `-config` apps share their shape through `ui-kit` and
`docs/design/config-apps.md`, and need a separate plan (not covered here).
- **Outcome**: on a second reading most of it is not worth a shared function.
  `units` is a UTF-16 *count* in the two About files and a `Vec<u16>` in two
  y-plore test helpers; the `rect(...)` helpers are test-only constructors.
  Left alone. Done: the four identical `warn(loaded, what, line)` of y-plore's
  settings (`catalog`, `git`, `list`, `marks`) are one function in
  `settings.rs`. The `Warn` adapter is not needed: they take a line, not an
  element.
