# y-coustic: open questions and unbuilt ideas

* **What the user configures per action**: which reactions exist beyond showing
  the state, and how they attach to actions. To decide later.
* **Named targets**: the panel gives a minimized player a row, so the mouse and
  keyboard case is solved. `target="app:spotify.exe"` is still useful for a
  dedicated hotkey; decide once the panel is in use.

* **Level-based tray icon rules** (`appearance.rs` is where they go: `Rule`, `Inputs`,
  `Appearance`, `decide`, tested; `refresh_tray_icon` only reads what a rule needs).
  Today `<tray icon>` has `fixed` and `mic-muted`; per-level icons and rules by master
  or microphone level are not built.
* **Icons**: `rsc/y-coustic-mic-muted.ico` (resource 102) and `rsc/y-coustic.ico` do not
  exist, so a muted microphone shows the stock red error icon and the application the
  generic system icon.
* **Screenshots**: `docs/screenshots.md` lists the 12 stills and 6 GIFs to take (name,
  place, setup); their slots are HTML comments in the README, the manual and the
  development notes, `docs/images/` is ready. Take them, then uncomment the slots.
* **Master `tray` in `<watch>`** behaves like `off` (the master has no tray icon
  variant); the alternative is to reject it with a warning.
* **A mute made outside y-coustic on the communications microphone** is not noticed
  (only the default one is watched).
* **Hardware mic mute** may not fire `OnNotify`; the fallback in the design is a
  low-rate timer only while `microphone="hud"`.
* **The main README** does not list y-coustic yet; add it once the live checks pass.
* The settings app is `apps/y-coustic-config`.
