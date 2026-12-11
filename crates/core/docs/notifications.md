# Notifications in `y-core`

Route **A**: `NIF_INFO` balloons (which Windows 10/11 already shows as toasts and files in the notification center), made richer and actionable, in `crates/core/src/tray.rs`. No WinRT `ToastNotificationManager`: it needs an AUMID plus a Start-menu shortcut for an unpackaged app and pulls WinRT into the binary, against "low memory, fast".

What it gives: a notification can carry a custom icon, respect quiet time and be silent; the app learns when it was clicked, shown or closed; callers no longer pass positional `(title, message, level)`; callbacks say which icon they come from (an app may own several, see `apps/y-snap/docs/design/hidden-windows.md`).

## As built

* `TrayEvent::decode` keeps its `(event, position)` signature. The icon id is
  a separate `TrayEvent::icon_id(lparam)`, so single-icon apps (`y-pop`,
  `y-term`) were not touched.
* `Notify::User(HICON)` carries the icon; the builder has `.level()`,
  `.large_icon()`, `.silent()`, `.respect_quiet_time()`.
* `TrayEvent::BalloonClosed` covers both `NIN_BALLOONTIMEOUT` and
  `NIN_BALLOONHIDE`.
* Truncation lives in `resources::copy_to_buffer_ellipsis` (`…`, never splits
  a surrogate pair); the tooltip still uses the silent `copy_to_buffer`.
* `skeleton` is **not** updated: it has no `notify` at all, so it did not
  diverge, only lags. Port the builder there if/when it grows one.
* Tests: `tray::tests` (decode, icon id) and `resources::ellipsis_tests`.
* Only call site: `y-snap`'s `notify` helper.

## The API

```rust
pub struct Notification<'a> {
    title: &'a str,          // truncated to szInfoTitle (63 chars + NUL)
    body: &'a str,           // truncated to szInfo (255 chars + NUL)
    level: Notify,           // None | Info | Warning | Error | User(HICON)
    large_icon: bool,        // NIIF_LARGE_ICON, only meaningful with User
    silent: bool,            // NIIF_NOSOUND
    respect_quiet_time: bool // NIIF_RESPECT_QUIET_TIME
}

impl TrayIcon {
    pub fn notify(&mut self, n: &Notification) -> Result<()>; // replaces the old signature
}
```

* Builder-style constructors: `Notification::new(title, body).warning().silent()`.
* Truncation is **explicit and on a char boundary** with a trailing `…`; today
  `copy_to_buffer` truncates silently. Callers that build multi-line bodies
  (y-snap's configuration warnings) must still budget their own lines — 255
  UTF-16 units is about five short lines.
* `Notify::User(HICON)` sets `NIIF_USER` and `hBalloonIcon`; the handle is
  borrowed (the shell copies it), like the tray icon's own.
* The old `notify(title, message, level)` was removed, not kept as a shim.

### Events

`TrayEvent` gains:

| variant | message | meaning |
| --- | --- | --- |
| `BalloonClicked` | `NIN_BALLOONUSERCLICK` | the user clicked the notification body |
| `BalloonShown` | `NIN_BALLOONSHOW` | the shell displayed it (not sent if suppressed — do not rely on it) |
| `BalloonClosed` | `NIN_BALLOONTIMEOUT` | it timed out or was dismissed |

`decode` returns the **icon id** too (high word of `lParam` under version 4):

```rust
pub fn decode(wparam, lparam) -> (TrayEvent, POINT, /*icon id*/ u32)
```

An app that wants "click the balloon → do X" remembers *what the last balloon
was for* (a small enum in the app, cleared on `BalloonClosed`/`BalloonClicked`).
`core` stays out of that: it only delivers the events. Only one balloon is
live per icon at a time, so one remembered value is enough.

## Limits we must live with

* The shell may drop a balloon (Focus Assist, per-app notifications off).
  Nothing may depend on it being seen — keep the existing rule; anything
  important is also shown in the menu (y-snap's `problem` line already does so).
* Windows rate-limits notifications from one icon; do not fire balloons in a
  loop (e.g. one per rejected hotkey).
* `NIIF_USER` icon requires the icon be a real `HICON` that outlives the call.

## `skeleton`

`skeleton/` mirrors `tray.rs` and must keep building standalone. It has no `notify` at all, so it lags rather than diverges: port the builder there if it ever grows one.
