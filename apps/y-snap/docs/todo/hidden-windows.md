# Hidden windows: what is left

What is built: [`../design/hidden-windows.md`](../design/hidden-windows.md).

## Crash recovery (deferred, not built)

If y-snap is killed, hidden windows are orphaned: invisible, with no icon to
restore them. Idea: an opt-in setting enabling a cache file listing the hidden
windows (`hwnd pid class`, one per line, rewritten on each registry change, deleted
when empty). At start-up, windows still matching pid + class and not visible would
be re-shown, with one info balloon; the pid and class check guards against recycled
handles. The registry (`hidden.rs`) was written with one change point so that a
persistence hook can be added without reshaping it (see its module doc).

Undecided, to settle before building:

* the setting's name and place in `y-snap.xml`;
* where the file lives: next to the configuration, `%LOCALAPPDATA%\Ypo-Lite\`, or
  `%TEMP%`. A portable copy should stay portable, which argues for next to the
  exe or the configuration.

## Left click on y-snap's own icon

It does nothing today (a double click opens the settings). A left click that pops
the same menu, or only the hidden-windows list, is the natural follow-up; the
section is built as one function so a dedicated popup can reuse it.

## Live behaviour never verified

Hiding a real window, the tray icons, menus and balloons: see
[`live-checks.md`](live-checks.md).
