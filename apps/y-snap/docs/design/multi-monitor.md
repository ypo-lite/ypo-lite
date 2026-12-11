# Several monitors

How y-snap treats monitors: maximized windows in drag and resize, and the actions
that send a window to the previous or next monitor. Use: *Several monitors* in the
[user manual](../user-manual.md). Ideas not built: [`../todo/multi-monitor-ideas.md`](../todo/multi-monitor-ideas.md).

HulK had nothing to port (its only monitor code centres the overlay). AltSnap's
`hooks.c` was read for behaviour (GPLv3, no code taken): its `BLMaximized` blocks
actions on maximized windows; a drag restores a maximized window at once with one
`SetWindowPlacement`; `AutoRemaximize` re-maximizes at the **drop**, from a
restored window, which does not prove that moving a still-maximized window works.
No next/previous monitor action was found in the parts read.

## Decisions

1. **One setting covers drag and resize:** `allow-maximized` on `<mouse>`, default
   `false`, written only when true. When on, maximized windows behave as they did
   before, flag and all.
2. **The default changes for existing users**: a maximized window stops following
   an `Alt` drag. The manual says so.
3. **The window moves when the pointer crosses**, not at the drop. The move is heavy
   (the application lays itself out again), so wobble on a boundary is a known
   risk: a latest-wins cell absorbs a quick wobble (a no-op if the window is
   already there); a dwell, then moving at the drop, are the fallbacks.
4. **Four actions:**

   | Action | Window | Pointer |
   | --- | --- | --- |
   | `monitor-move-next` / `monitor-move-prev` | moves | goes with it, to the same relative spot |
   | `monitor-send-next` / `monitor-send-prev` | moves | stays |

   With `target="pointed"`, a `send` leaves the pointer over another window, so
   repeating the hotkey moves *that* one; `move` can be repeated to walk one window
   across monitors.
5. **The pointer decides the monitor**, not the window.
6. **A press on a maximized window is always claimed** with the setting off: the
   application gets no stray `Alt`+click, `modifier_guard` is armed, the release is
   swallowed; resize becomes a no-op that still owns the pointer.
7. **Only `WS_MAXIMIZE` counts.** Full-screen windows without it (F11, borderless
   games) drag as before.
8. **Monitor order is spatial:** by left edge, then top, wrapping at both ends
   (`Monitor::sort_spatially`); `EnumDisplayMonitors` order is not predictable.
9. **Placing a restored window** (`window::placed_rect`, pure): the position scales
   with the work areas, the size stays, and the result is clamped inside the
   target's work area, shrinking if it must. A snapped window (`IsWindowArranged`)
   scales position *and* size, so a left half stays a left half. DPI size
   differences are left to the window (`WM_DPICHANGED`); the clamp runs on the
   size it ends up with.
10. **A maximized window stays maximized**, and un-maximizing it lands on the new
    monitor.
11. **Nowhere to go is silent**: with one monitor the actions do nothing; a
    minimized window is left alone.

## Moving a maximized window (`window::move_maximized`)

Probed on real windows, on the author's monitors:

| Candidate | Sequence | Result |
| --- | --- | --- |
| A. In place | `SetWindowPlacement` with the moved `rcNormalPosition`, `SW_SHOWMAXIMIZED` | did not work |
| B. AltSnap's shape | `SW_RESTORE` first, then a second `SetWindowPlacement` | lands right, the restore/maximize animation shows |
| C. Plain | `ShowWindow(SW_RESTORE)`, `SetWindowPos`, `ShowWindow(SW_MAXIMIZE)` | same as B |
| B/C + `DWMWA_TRANSITIONS_FORCEDISABLED` | | less animation |
| **D. Never restore** | `SetWindowPos` while still maximized (same place on the target's work area, frame overhang included), then `SetWindowPlacement` with the moved `rcNormalPosition` and `SW_SHOWMAXIMIZED` | **no visible animation; un-maximize lands on the target. Chosen** |

D matches the shell's own `Win+Shift+Left/Right`. `rcNormalPosition` is in
workspace coordinates, shifted by a taskbar on the top or left, except for tool
windows (what `hide-taskbar` makes); the code handles the origin difference.

## The pinned gesture (`mouse/gesture.rs`)

`Pinned { button, window, monitor: Option<HMONITOR> }` is a third state beside
`drag` and `resize` (`Some` for a drag, `None` for a resize); `active()` counts it.
In `on_button_down`, after `target::at`, if `!allow_maximized` and
`window::is_maximized(window)` (a style bit, no message sent: hook-safe) it starts
instead. A pinned drag only compares `handle_at(pt)` (a bare `MonitorFromPoint`)
with the stored handle and, once per change, posts `WM_GESTURE_MONITOR` carrying
the **point** (not the handle, so a vanished monitor cannot be dereferenced). The
message loop runs `apply_pending_monitor`: `window::exists`, already there?,
`move_to_monitor`. `on_move` returns a `Step` (`Apply(HWND, RECT)`,
`Monitor(HWND, POINT)`, `Claimed`, `Idle`) because `None` meant "not mine, track
hover", which a pinned gesture must not fall into.

`y_core::monitor`: `Monitor::all()` (allocates: message loop only), a `handle`
field, `handle_at(point)`. The four actions use `actions::to_monitor(window, next,
follow)`; pointer follow is `SetCursorPos` to the same relative spot of the
target's work area.

## Risks

| Risk | Handling |
| --- | --- |
| Pointer wobble on a boundary | latest-wins cell; dwell and move-at-drop are the fallbacks |
| Hook timeout | the hook only calls `MonitorFromPoint` and reads a style bit; the move is posted |
| Target window busy or hung | same exposure as `apply_pending_gesture` and `window::maximize` |
| Monitor unplugged during a drag | the point is carried, `Monitor::all()` is re-read per action |
| Shaded window changes DPI | `y-snap.height` is in physical pixels: unrolling gives a slightly wrong height, accepted |
| Elevated window | no events, or `SetWindowPos` refused: same limit as drag and resize |
