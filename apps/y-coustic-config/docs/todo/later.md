# y-coustic-config: later

- **Editing comments** (they are kept and never shown).
- **A *Test the HUD* button**: an ipc request that makes the running y-coustic show a HUD with the settings on screen, saved or not.
- **Import of a VulCan `.ini`**: the design said no, so this stays a question.
- **Packaging**: `installer/ypo-lite.iss` and `scripts/release.ps1` do not list the app yet.
- **A real Tab order** through the screens (every action is a `Button`, `ToggleButton`, `ComboBox`, `NumberBox`, `Slider`, `ToggleSwitch`, `TextBox` or `ColorPicker`, so Tab and Enter reach it; the order is a live check).
- **Screenshots** of the screens for `apps/y-coustic/docs/screenshots.md` (the HUD pictures are drawn by `apps/y-coustic/examples/hud_pictures.rs`).
