# Several monitors: ideas not built

What is built: [`../design/multi-monitor.md`](../design/multi-monitor.md). Ranked by
fit with "do just what they need to do".

## Recommended next

| | Feature | Why | Cost |
| --- | --- | --- | --- |
| C1 | **Check the drag across DPI** | Likely an existing bug, not confirmed. `Move` keeps the size from the press and `apply_pending_gesture` sends it on every move, so after crossing to a screen with another scale y-snap may fight the window's own `WM_DPICHANGED` resize. AltSnap special-cases a DPI change here. If confirmed, drags should use `SWP_NOSIZE` | one manual check, small fix |
| C2 | **`monitor-move` / `monitor-send` with `monitor="2"`, and `monitor-list`** | The shape of the desktop actions: one tile per monitor. Better than next/prev from three monitors up | small; `Monitor::all()` gives the numbering, which follows layout rather than Windows' display numbers |
| C3 | **`cursor-monitor-next` / `-prev`** | Jump the pointer to the middle of another monitor; pairs with `center-cursor` | very small |

## Worth considering

| | Feature | Why | Cost |
| --- | --- | --- | --- |
| C4 | Directional `monitor-left/right/up/down` | For grids and stacked screens | small: nearest monitor along an axis, pure and testable |
| C5 | `focus-monitor-next` / `-prev` | Activate the topmost window over there, for keyboard users | medium: reuses `target.rs` filters; foreground rules apply |
| C6 | `monitor-gather` | Bring every window to the current monitor, after undocking or for off-screen strays | small to medium: window enumeration through the `target.rs` filters |
| C7 | Treat full-screen like maximized | F11 windows and borderless games can be dragged by accident | small: rect equals `Monitor::bounds` with no caption; exclusive full-screen stays out |
| C8 | `restore` mode for maximized drags | The Aero feel: pull a maximized window and it restores under the pointer, keeping the grab point; AltSnap's default | small to medium; its own attribute |

## Probably not

| | Feature | Why not |
| --- | --- | --- |
| C9 | Swap all windows between two monitors | rare; z-order and DPI make it fragile |
| C10 | Span a window across all monitors | rare; needs restore state on the window (easy later with a property, like `shade`) |
| C11 | Remember layouts across dock and undock | the most wanted and the costliest: a snapshot store, monitor identity, `WM_DISPLAYCHANGE` timing. Windows 11 has "Remember window locations based on monitor connection": try that first |
| C12 | Lock or slow the pointer at a monitor edge | a different product; `ClipCursor` is released by other applications |
| C13 | Snap to edges or zones while dragging | valuable but a feature of its own, not a monitor one; deserves its own plan |

## Also

A short dwell before applying a monitor change in a pinned drag, or moving at the
drop, if wobble on a boundary proves annoying in the live checks
([`live-checks.md`](live-checks.md)).
