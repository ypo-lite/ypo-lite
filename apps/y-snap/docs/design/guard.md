# The guard: when y-snap stays out of the way

`apps/y-snap/src/guard.rs`. Pure decision (`blocks`, `covers_screen`, tested) and
Win32 readers (`read`, `confined`, `confined_cached`). The measurements it rests
on are in the table of [`mouse-finder.md`](mouse-finder.md#probe-results-kept).
Not built: game mode and a cheaper per-event check,
[`../todo/guard-game-mode.md`](../todo/guard-game-mode.md).

## Signals

| Signal | Source | Where it is read | What it suspends |
| --- | --- | --- | --- |
| Confined pointer | `GetClipCursor` smaller than the virtual screen | the mouse hook, through `confined_cached` (one system call at most every 250 ms, a cell read otherwise); uncached `confined()` for hotkeys | **all of y-snap**: the hook passes everything through (a drag already under way is let finish, the watchdog's `LAST_POINT` is still fed), hotkeys are ignored except `quit` and `reload`, automatic finder triggers do nothing |
| Full-screen window on the **pointer's** monitor | the foreground window covers the monitor, has no `WS_CAPTION`, is not the shell's desktop or taskbar class | the message loop, when a finder trigger post is handled (`main.rs::on_finder_trigger`, `guard::read`); never in a hook | the **automatic finder triggers** only, when `<finder guard>` is on (the default) |
| Excluded application | the foreground process against `<exclude>` | same | the automatic finder triggers, always |

* It is the pointer's monitor that counts, so a video on monitor A does not stop
  the finder from helping with a pointer lost on B. A maximised window with an
  auto-hidden taskbar also covers its monitor, hence the "no title bar" rule.
* An explicit `find-mouse` ignores the full-screen check and `<exclude>`: if the
  user pressed a key for it, they want it.
* The Test button of the settings app goes through no guard.

## Signals rejected

* `SHQueryUserNotificationState`: "busy" for a whole game and for seconds after
  it, "app" for the Start menu. It also blocks (a shell round trip).
* "The cursor is hidden": text fields flip it too.

## Idle cost of the mouse hook

The mouse hook is installed only when something needs it:
`MouseHook::needed` (drag, resize, shortcuts, min-button tiles or right-click,
finder shakes) gates the install in `YSnap::load`, which also covers a reload,
and the hover hit test is skipped per move when neither min-button feature is on
(`Hover::enabled`). An empty `y-snap.xml` leaves no `WH_MOUSE_LL` hook and no
watchdog timer. What is left: the guard's confined check runs at the top of the
hook for every mouse event (a cached read most of the time), see the todo.
