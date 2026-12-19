# App template

A new application of this workspace: a tray icon with its menu, an icon, a
manifest and version information.

1. Copy this folder to `apps/<name>`.
2. Add `"apps/<name>"` to `members` in the root `Cargo.toml`.
3. Rename `my-app`:
   - `name` in `Cargo.toml`;
   - `FileDescription`, `InternalName`, `OriginalFilename` and `ProductName` in
     `rsc/app.rc`;
   - `name="YpoLite.App"` in `rsc/app.exe.manifest`;
   - the display name and window class (`APP`) in `src/main.rs`.
4. Replace `rsc/ypo-lite.ico` with the application's icon, and its name in
   `rsc/app.rc`.
5. Run it: `cargo run -p <name>`.

This file is for the template: replace it with the application's own.
