# Mouse finder: what is left

The finder as built: [`../design/mouse-finder.md`](../design/mouse-finder.md). Bigger
pieces have their own file: [`finder-patterns.md`](finder-patterns.md) (modifier
sequences, held keys) and [`guard-game-mode.md`](guard-game-mode.md).

## Crosshair on every monitor: an arrow

`all-monitors` works for `monitor` and `spotlight`; **`crosshair` does not spread
yet.** Decided (2026-11-15): **an arrow** on each other monitor, pointing at the
pointer. Continuing the lines was rejected: with the pointer at a monitor's edge
the lines are hard to see, lines on every monitor would not say where the pointer
is, and on some layouts they would not reach another monitor at all.

Not designed yet:

* Where the arrow sits: at the monitor's centre, or near the edge facing the
  pointer (reusing `facing`, which already gives the side and the closest point)?
* Its direction: an exact angle from the monitor's centre (or the edge point) to
  the pointer, so it is right on diagonal layouts too.
* Its size and animation: grow in with the main crosshair, a slight pulse along
  its direction; drawn on a small surface (a square a few radii wide) rather than
  the whole monitor.

More cues (a different glow, an arrow on a spotlight...) should be new *styles*
(shapes) built from these pieces, not more options.

To judge live for the glow already built: its size and brightness, whether the
pulse is wanted, the side hysteresis (48 px + 10 %), and how it reads on diagonal
layouts.

## Smaller leftovers

* **Distances and speeds are physical pixels.** The tuned values are too; the
  plan was to store `segment` in dips and scale by the monitor.
* **`circle-speed` (1500 px/s) was never tuned**; `vertical` never fired with a
  mouse (keep it only if it ever does).
* **Shake sensitivity preset** (low / medium / high) in the settings screen,
  writing the raw values, plus a **Test area** showing live detection (kind,
  reversals, speed against the thresholds) so the sliders can be tuned the way the
  probe's log was.
* **A warning in the settings screen** for two clashing triggers (y-snap already
  reports it on load).
* **Detect the Windows pointer-location overlap** (`SPI_GETMOUSESONAR`) and warn in
  the screen; today it is only documented.
* **A keyboard-hook watchdog** (the mouse hook has one).
* **Persistent shapes cannot be dismissed early.**
* **A toggle halo** (click ripples and keystroke visualisation are out of scope:
  PowerToys' Mouse Highlighter territory).
* **Shake in a game or a warping pointer**: a shake that warps the pointer
  (`recall="center"`) must not set another trigger off; the cooldown should cover
  it, to watch.

## To look at live

`auto-color`, `negative` and `contrast` on white and dark backdrops, across
monitors and at 100 % and 150 % scaling; the tray entry and a `find-mouse` hotkey
with every shape; `recall="center"`; the Test button; the Mouse finder page of the
settings app. See [`live-checks.md`](live-checks.md).

## The guard's per-event cost (P2, noted 2026-11-15, not specified or started)

`guard::confined_cached` runs in the mouse hook (`mouse/mod.rs`) for every event, even with no finder: `GetClipCursor` plus a few `GetSystemMetrics` at most every 250 ms, otherwise a cached read. Small, but paid by someone who uses none of it. To improve now that the hook is installed only when a feature needs it: **a short specification must be written first** (what is suspended when the pointer is confined, when the check runs, whether it stays in the hook), so that it is decided, not guessed.

## More small leftovers

* A possible later setting: switching the confined suspension off.
* The settings screen has no way to reorder styles, and no `recall` choice at the time of writing (check the Mouse finder page).
* The Mouse finder page has no screenshots.
