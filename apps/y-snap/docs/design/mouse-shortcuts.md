# Mouse shortcuts

A modifier plus a mouse trigger fires one action, the way a hotkey does:
`Win`+middle click opens the overlay, tilting the wheel right pins the window.
Attributes: [configuration reference](../configuration.md). Code:
`src/mouse/shortcut.rs` (the pure state machine), `src/mouse/hook.rs`
(`HookState::on_press`/`on_tilt`/`fire`), `src/main.rs` (`on_mouse_shortcut`),
`apps/y-snap-config/src/mouse_shortcuts.rs` (the screen).

| | Drag / resize (`<drag>`, `<resize>`) | Mouse shortcut (`<shortcut>`) |
| --- | --- | --- |
| Shape | a session: press, move, release | one event: fire and forget |
| How many | exactly two, fixed | a list, any number |
| Bound to | a built-in behaviour | any `Action`, like a hotkey |
| Triggers | left, right, middle | those, plus wheel tilt and side buttons |
| Has a release | yes | buttons yes, **wheel tilt no** |

Out of scope: wheel up/down (it belongs to the [switcher](../todo/switcher.md),
which needs notch accumulation and a session; the schema leaves room for
`wheel-up`/`wheel-down`), double clicks, press-and-hold, two-button chords,
per-application shortcuts.

## Decisions

1. **"Left/right buttons of the wheel" means tilt**, `WM_MOUSEHWHEEL`. Side
   buttons (`XBUTTON1/2`) come along because they cost almost nothing.
2. **A held tilt fires once.** Tilt is sent as repeating events with no release.
3. **It fires on the press**, not the release, so the action lands on the window
   that was clicked. The release is always swallowed.
4. **`target` defaults to `pointed`, with no fallback.** With nothing eligible
   under the pointer the click passes through untouched, as a drag does; it never
   acts on the focused window instead. `target="focused"` is available.
5. **The window is chosen in the hook, at the press**, and carried in the posted
   message: resolving it later could pick another window if the pointer moved.
6. **Modifiers match exactly**, as for gestures; left and right `Win` are one key.
7. **Plain left and right clicks cannot be taken**: `mod="none"` on those is a
   warning and the shortcut is dropped. Plain middle, tilt and side buttons are
   allowed, and the screen says what they replace.
8. **A combination can mean only one thing.** A shortcut duplicating another one,
   or a `<drag>`/`<resize>`, is a warning and is dropped (`shortcut_problem`, used
   by the reader and the settings app alike). Gestures always win.
9. **Injected events count.** Mouse software often sends a remapped tilt through
   `SendInput`; filtering on `LLMHF_INJECTED` would break exactly those mice.
10. `mod` is required, unlike `<drag>`: a missing value must not silently mean
    `none`, which can take over a whole button. Settings keep the shortcuts in
    `Settings::mouse_shortcuts`, not in `Mouse`, which is `Copy`.

## The hook

No extra hook: `WM_XBUTTONDOWN/UP` (the button is in the high word of
`mouseData`) and `WM_MOUSEHWHEEL` are handled in the existing `WH_MOUSE_LL`;
`WM_MOUSEWHEEL` stays untouched, so ordinary scrolling costs nothing.

`Shortcuts` is a pure state machine (modifiers and time are arguments):
`press`, `release`, `tilt` return `Pass`, `Swallow` or `Fire(index)`.

* **Buttons.** On press, `held` for that button is cleared first, so a release
  lost to a dropped hook does not swallow the next real one. It bails out early
  when no binding uses the trigger, so an ordinary click pays one slice scan.
* **Tilt.** "Held" is inferred from time: an event within `TILT_GAP_MS` (500) of
  the previous one is the same hold, swallowed, and refreshes the timestamp.
  Measured on the author's mouse: the first repeat comes after about 400 ms
  (391–406), then every 93–110 ms, so the gap must be above 406. `time` wraps
  (`wrapping_sub`). Any non-zero delta counts (high-resolution wheels send less
  than 120).
* **During a drag or resize** a matching press is `Swallow`, not `Fire`
  (`Gesture::active`).
* **Order in the hook:** shortcut, then hover, then gesture, for press and
  release; `shortcut.release` runs first so a claimed release cannot reach
  `gesture.on_button_up`.
* `on_press` reads the modifiers, resolves the window (`target::at(pt)` or
  `focused()`, skipped when the action does not need one), passes the click on
  when there is no window, **arms `modifier_guard` before passing on** (a
  passed-on click left a lone `Win` release that opened Start), then posts
  `WM_MOUSE_SHORTCUT` (`wParam` index, `lParam` `HWND`). `main.rs` looks the index
  up with `get` (a reload may have shortened the list) and drops the message if
  the `HWND` is no longer a window.

## The overlay from a click

A swallowed click does not give y-snap the right to take the foreground, unlike
`WM_HOTKEY`. Probed over three runs: the first attempt after start was refused
every time with nothing injected beforehand, and focused after a key had been
injected. So `ActionOverlay::show(window, grant_foreground)` sends
`absorb_modifier_tap` before `Overlay::activate` for a mouse shortcut, and closes
the popup if it still is not the foreground (a shortcut that does nothing beats a
popup that cannot be dismissed; this also protects a hotkey that loses the same
race). The grant lives in y-snap's shortcut path, not in `activate`, which y-pop's
search also calls. Fallback if refusals come back: `AttachThreadInput` with the
foreground thread.

Known limit: `Win` is still down when the overlay opens, so pressing a tile's
letter before releasing `Win` is `Win+letter`, which belongs to the shell.
Clicking a tile works either way. The filler key is Right Shift, which the overlay
ignores unless a tile is bound to Shift.

## DPI manifest

The hook's `pt` is in physical pixels, while `GetCursorPos` and `WindowFromPoint`
are scaled for a DPI-unaware process. `y-snap.exe` had no manifest, so a click on
a scaled monitor could resolve to no window (and `Win`+middle then reached the
browser). `rsc/y-snap.exe.manifest` declares per-monitor v2, which `y_core::monitor`
assumes. Why only the click failed while drag and resize already worked on that
screen was never explained. Overlay sizes are not scaled in code and may look
smaller on a scaled screen.

## The settings screen

A "Mouse shortcuts" page after Mouse (a table like Hotkeys, not cards): trigger
cell opening an editor (modifier chips, one single-choice group per kind of
trigger; `x1`/`x2` are shown as Back/Forward), action, target, desktop, and the
conflict from `shortcut_problem` shown live, with Done disabled while there is
one (`ui::editor_checked`). Adding starts with the first free combination, `Win`+Middle first. A
note says that tilt and side buttons depend on the mouse's own software.

## Risks

| Risk | Handling |
| --- | --- |
| Tilt remapped by the driver | the screen's note; injected events count |
| Repeat rate differs by mouse | `TILT_GAP_MS` measured; an attribute only if one value proves not to fit |
| Elevated window in front | no event reaches a non-elevated hook: same limit as drag and resize |
| `Reload` fired from a press | the hook reinstalls before the release, one stray button-up reaches the window: accepted |
| Hook dropped mid-press | the next press clears `held`; the watchdog reinstalls the hook |
| Hook timeout | no allocation, no window work: a slice scan, then `PostMessageW` |
