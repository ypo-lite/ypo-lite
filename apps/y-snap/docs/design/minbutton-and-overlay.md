# The minimize button, the action overlay and the desktop actions

Three interactive surfaces that share the mouse hook and the action vocabulary.
Attributes: [configuration reference](../configuration.md). Hidden windows
(`iconize`, `traynize`) have their own note: [`hidden-windows.md`](hidden-windows.md).

## The minimize button (`mouse/hover.rs`, `min_overlay.rs`)

* **Position is estimated, not asked.** `hover::min_button_rect` computes the
  button from the window's frame and the caption metrics, because hit-testing
  another process with `WM_NCHITTEST` from inside a low-level hook risks the
  300 ms timeout. Detection uses a looser rectangle, and one bounded check
  against the real window (off the hook) confirms it before the popup shows.
  Both `min_button_rect` and `min_button_target` also serve the right-click.
* **Dwell before the popup.** `<minbutton hover-delay>` (ms): the popup appears
  after the pointer has been still on the button, not on entry, so it does not
  show while the pointer crosses to maximize or close. Nothing that can wait
  belongs in the hook, so the timer lives on the message loop (next to
  `REHOOK_TIMER_ID`): the hook posts `WM_MIN_HOVER` and the loop restarts the
  dwell timer (`on_min_hover_dwell` fires the popup); leaving the button, or a
  null target, kills it. A dwell timer armed just before the pointer entered the
  popup is ignored when it fires.
* **Right-click.** `right-click-action` (default `traynize`): a plain right-click
  over the button fires the action with no popup. The hook claims the press over a
  button rect, swallows the release and posts the target `HWND`
  (`on_min_rightclick` calls the same `perform` as the popup's tiles), with the
  same "armed on down, fired on up, cancelled if the pointer leaves" shape as a
  tile click. It runs before `gesture`, so a drag or resize in progress is never
  disturbed.
* The popup's geometry is mirrored by `y-snap-config` (`min_button.rs`) for its
  preview.

## The action overlay (`overlay.rs`, `Action::Overlay`)

A tile grid built from `config::Overlay` (`Palette`, `Group`, `Item`), opened by
a hotkey or a mouse shortcut. `main.rs` handles it next to `Quit`/`Reload`
because it needs application state, not just a target `HWND`.

* **Layout.** Items with no `group` fill `columns`-wide rows in declaration order
  at the `tile` size; a `group` is laid out on its own rows with its own
  `columns`/`tile_width`/`tile_height`; the window is the union.
* **`desktop-list` is expanded at open time** (desktops can come and go between
  opens) into one tile per current virtual desktop, each with a generated key
  (digits, then letters) and a `desktop` index, inert for the target's own
  desktop. The count last expanded is remembered.
* **Painting.** Per tile: a `Palette` background (`back`, `hover_back`,
  `active_back`, `disabled_back`), the icon glyph or key letter, and `label` or
  `label_on` chosen by the matching `window::is_*` query on the target
  (`is_maximized`, `is_borderless`, `is_faded`, `is_shaded`,
  `is_hidden_from_taskbar`, plus pin and always-on-top).
* **Focus border.** `focus_border`/`border_width`: a second, click-through
  overlay traced around the target window while the tiles are open, torn down with
  it.
* **Keyboard without a hook.** The popup is `OverlaySpec::focusable` (no
  `WS_EX_NOACTIVATE`) and takes real focus with `Overlay::activate()`, like
  HulK's `ShowActionOverlay`. `WM_KEYDOWN` reaches its own `ClickHandler`, and
  "click outside closes" is `WM_KILLFOCUS`, with no `WH_KEYBOARD_LL` or
  `WH_MOUSE_LL` involved. The price: after a click swallowed by the mouse hook the
  foreground is not granted; see [`mouse-shortcuts.md`](mouse-shortcuts.md#the-overlay-from-a-click).
* **Lifecycle.** The overlay is part of `Armed`, rebuilt by every `load()` and torn
  down in `on_destroy` in the documented order (hooks come down before the
  message loop stops).

## Virtual desktop actions

`desktop-next`, `desktop-prev`, `desktop-new`, `desktop-move`, `desktop-send`,
`desktop-list`, `pin-toggle`. Windows has no public API to switch, create or
enumerate desktops: only undocumented, per-build COM interfaces
(`IVirtualDesktopManagerInternal`, `IVirtualDesktopPinnedApps`,
`IApplicationViewCollection`, ...) whose GUIDs and vtables change between
releases, and pin support is missing on Windows 10 and early Windows 11.

* **Our own implementation**, not the `winvd` crate (whose published build
  targets Windows 11 24H2 and newer only, narrower than HulK's range): a GUID
  table by build in `y_core::virtual_desktop`, with runtime build detection and a
  small safe API (`switch`, `Direction`, desktop count, move a window, pin) so
  y-snap never touches raw COM. The table is ported from HulK.
* **Graceful degradation.** On a build the table does not recognise (or for pin on
  a build without the interface) the affected tiles and hotkeys are disabled and
  the reason is said in the configuration-problems balloon, instead of guessing a
  GUID. Failed calls are logged to `y-snap.log` (`actions::log_failure`).
