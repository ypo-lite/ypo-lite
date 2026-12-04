---
name: config-app
description: Plan, build or extend a WinUI 3 settings app of this repository (y-snap-config, y-pop-config, y-coustic-config, y-plore-config, or a new <app>-config). Use before writing a config app's plan, adding a screen, or changing how an app's XML is read, written or reloaded for its editor.
---

# Making a configuration app

1. Read `docs/design/config-apps.md`: the principles, where each piece lives,
   the crate layout, the phase order and the plan format.
2. Read `ui-kit/docs/ui-toolkit.md` before any screen: the rules, the recipes,
   the WinUI trap table and the new-screen checklist.
3. Open the app's own `docs/design/plan.md` and resume at its *Where we are*.
   For a new app, copy the shape of `y-coustic-config/docs/design/plan.md`.
4. Model new code on `y-coustic-config` (shell in `main.rs`, edits in
   `edit.rs`, `prefs.rs`, `test_app` tests), not on `y-snap-config`.

Rules that are easy to forget:

- Settings logic (parse, defaults, ranges, writer, comments kept) is in the
  application's library; the editor never parses XML itself.
- An unchanged value is not an edit (controls report their first value).
- Update the plan's status rows, `ui-checklist.md` and the docs in the same
  change as the work.
- Never launch the app or drive the desktop; the user runs the live checks and
  commits.
