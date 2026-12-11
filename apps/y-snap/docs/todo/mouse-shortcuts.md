# Mouse shortcuts: what is left

What is built: [`../design/mouse-shortcuts.md`](../design/mouse-shortcuts.md). The manual checks are in [`live-checks.md`](live-checks.md).

## Out of scope when it was designed (not built)

Wheel up/down (`Win`+scroll), double clicks, press-and-hold, chords of two mouse buttons, per-application shortcuts. Wheel up/down belongs with the switcher, which needs notch accumulation and a session ([`switcher.md`](switcher.md)); the schema leaves room for `wheel-up` and `wheel-down`.

A held tilt fires once (Windows sends tilt as repeating events with no release, so it would otherwise fire `close` several times); an opt-in `repeat="true"` can be added later to step through desktops by holding.

## To check in the code

Whether `target::at` refuses y-snap's own overlay: a shortcut clicked over the open overlay must not target the overlay itself. If it does not refuse, handle it in the shortcut code.
