# Notifications

A tray icon can show a balloon, which Windows 10 and 11 display as a toast and
keep in the notification centre.

## Showing one

```rust
use y_core::tray::{Notification, Notify};

tray.notify(
    &Notification::new("Y-Snap", "Configuration reloaded")
        .level(Notify::Info)
        .silent(),
)?;
```

| Method | Effect |
| --- | --- |
| `level(Notify)` | the icon: `None` (default), `Info`, `Warning`, `Error`, `User(HICON)` |
| `large_icon()` | shows a `User` icon large |
| `silent()` | no sound |
| `respect_quiet_time()` | withheld during a full-screen app, presentation or game |

The title holds 63 UTF-16 units and the body 255 (about five short lines).
Longer text ends in `…`.

## Events

`TrayEvent::decode(wparam, lparam)` gives the event and the pointer position.

| Event | Meaning |
| --- | --- |
| `BalloonClicked` | the user clicked the notification |
| `BalloonShown` | Windows displayed it; do not rely on it |
| `BalloonClosed` | it timed out or was dismissed |

An app with several icons reads which one with `TrayEvent::icon_id(lparam)`.

To act on a click, remember what the last notification was about. Only one is
shown at a time for each icon.

## Limits

- Windows may drop a notification (Focus Assist, notifications turned off).
  Show anything important elsewhere too, such as in the tray menu.
- Windows limits how often one icon notifies: do not send them in a loop.

## Why balloons and not WinRT toasts

WinRT toasts need an application id and a Start menu shortcut for an app that
is not packaged, and bring WinRT into the program.

How it was designed: [design notes](design/notifications.md).
