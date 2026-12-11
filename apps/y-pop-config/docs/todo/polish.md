# y-pop-config: what is left

- **Problem markers on the outline rows** (spec T11): target not found, hotkey used twice (the inspector already says "Also used by X"), empty group. A warning glyph with a tooltip, never blocking.
- **New items focus their first field.** Needs the same "mount, then act a render later" trick as the notes box, or an `ElementRef`. Applies to the toolbar's adds and to Manual in the app picker (Target).
- **Keyboard paths.** `windows-reactor` has no key events, so every action must be reachable by Tab + Enter/Space on buttons: check the tree rows, chevrons, the move bar and the pickers are focusable in a sensible order; Esc and Tab trapping in the modals is not done.
- **The tray-menu entries of the navigation pane keep their symbol**: the pane's icon slot takes a symbol or an image, worth trying with the real icons once the rest is verified.
- **Search page**: Edit on a section row and the free-key row (`CheckKey`) still open the app without selecting; the hotkey could be `--select search`. The live pass of the whole Search page with the user (turn search on, set a hotkey, reorder, a search-only group and folder, turn it off), at 560 px and maximised.
- **Later (spec "could")**: sort a section A→Z, wrap the selection in a group (`tree::wrap_in_group` exists; "Turn into a menu" uses it), multi-select mode.
- **Drop details**: drops resolve each path synchronously (a slow network path stalls the UI); no drop on the outline's empty space.
- **Found, not fixed**: `y-pop` ignores the global `shell-execute` for apps (the reader sets `app.shell = attr_bool("shell").unwrap_or(false)` and `launch` only looks at `app.shell`), so the General screen's switch looks broken. About one line in `apps/y-pop/src/config/reader.rs` plus a test, but it changes y-pop's behaviour: ask first. Related: `y-pop` records history only for an app with no `shell` attribute (see the search design).
- **Cosmetic**: `y-snap` has its own copy of `shell_open`; it could call `y_core::shell::open`.
- The end-to-end pass with the user: open the real file, drop a shortcut, move it into a group, change the theme, Save, check y-pop reloads and the file's comments are intact in a text editor.
