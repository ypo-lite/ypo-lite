# Hidden windows: iconize, traynize, About

Port of HulK's `iconize.cpp`, `menu.cpp` and `ShowAbout`. Code: `src/hidden.rs`
(the registry), `src/about.rs`, `src/tray_menu.rs`, `src/window.rs`
(`hide_window`/`show_window`), `main.rs` (the callbacks). The balloon and icon-id
plumbing is in [`crates/core/docs/design/notifications.md`](../../../../crates/core/docs/design/notifications.md).
Not built: [`../todo/hidden-windows.md`](../todo/hidden-windows.md).

## The two modes

* **`iconize`**: the window is hidden and gets **its own tray icon** (the window's
  icon, tooltip = its title cut to 127 characters, the `szTip` limit). Left click
  or double click restores it; the context menu is a titled separator with the
  application name, then **Open** and **Close** (Close restores, then sends
  `SC_CLOSE`: a hidden window may not process `WM_CLOSE`).
* **`traynize`**: the same hiding, no icon of its own; the window is listed in a
  "Hidden windows" section at the top of Y-Snap's tray menu (title cut to about 50
  characters, the window's icon, hide order). A click restores it. It is the
  default `right-click-action` of the minimize button. The section is one function,
  reusable by a dedicated popup.
* Names follow HulK (`ICONIZE_OPT_SYSTRAY` / `_INTERNAL`). The taskbar button is
  not hidden: a multi-window application would lose buttons of windows still
  visible; hiding is `SC_MINIMIZE` then `SW_HIDE`, so a later `SC_RESTORE` returns
  the window to its previous (normal or maximized) state.
* **Restoring**: `uniconize` restores the *last* hidden window, `uniconize-all`
  every one, in reverse hide order (`ShowWindow(SW_SHOW)`, `SC_RESTORE`, then the
  foreground, which Y-Snap holds because the trigger was a click or a hotkey).
  Neither needs a target window.

## The registry (`hidden.rs`)

A `Vec` of at most `MAX_HIDDEN` (48, asserted ≤ 64) entries in hide order: window,
mode, title, application name (exe stem), icon, pid, and `Option<TrayIcon>` (RAII:
dropping it removes the icon). At the cap, a balloon says "Too many hidden windows
(48)". A window already in the registry is not hidden twice. Tray ids: `1` is
Y-Snap's own, hidden windows take the next free slots from a bitmap; menu ids:
`IDM_FIRST + 4..7` for About, Restore all and an entry's Open and Close,
traynized entries from `IDM_FIRST + 100`.

* **Icons.** The window's icon is *copied* (`Icon::of_window`, `CopyIcon`), so it
  stays valid if the window dies. `WM_GETICON` goes through `SendMessageTimeoutW`
  (`SMTO_ABORTIFHUNG`, 250 ms) so a hung target cannot freeze the message loop,
  then falls back to `ICON_SMALL2`/`ICON_BIG`, the class icon (shared, never
  destroyed) and Y-Snap's own.
* **Elevation.** A window of an elevated process is refused with a balloon (UIPI
  would make `ShowWindow` fail silently). It is read from the target's token
  (`y_core::process::can_drive`); "cannot read" counts as elevated: it errs toward
  refusing.
* **Dead windows.** A five-second timer (`PURGE_TIMER_ID`) runs only while the
  registry is non-empty; entries are also re-checked when the menu opens and an
  icon is clicked. The purge validates the pid with `GetWindowThreadProcessId`
  (a recycled handle value is a theoretical risk), and also drops an entry whose
  window is **visible again** (a program re-showing its own window).
  `SetWinEventHook(EVENT_OBJECT_DESTROY)` was rejected: a permanent system-wide
  cost for a rare case.
* **Quit and exit.** `Quit` and the *Exit* item post `WM_CLOSE` (`YSnap::quit`), not
  `PostQuitMessage`, which would skip `WM_DESTROY`; `on_destroy` then calls
  `Hidden::restore_all`. `Reload` leaves the registry alone.
* **Explorer restart** (`TaskbarCreated`): every iconized window's icon is re-added
  (`TrayIcon::restore` per entry), not only Y-Snap's.
* **No balloon per hide**, only refusals.

## About

A tray menu item before *Exit*, shown as a balloon (`Notify::User` with the large
application icon; a click opens the settings app, a no-op if it is not installed).
Title `Y-Snap <version>`, the version read from the executable's `VERSIONINFO`
(`y_core::resources::product_version`, falling back to `CARGO_PKG_VERSION`). The
body is built to 255 UTF-16 units (`about.rs`): one line each for what Y-Snap
does, the counts of hotkeys and overlay actions, the configuration path
(middle-ellipsised: the drive and the file name matter, the middle does not), the
working set (`memory::working_set_bytes`, untrimmed: the honest number), and
whether the settings app is installed. A project line is the first thing dropped
when the budget is exceeded. A balloon can be suppressed by Focus Assist; the
menu's disabled summary line keeps the counts.
