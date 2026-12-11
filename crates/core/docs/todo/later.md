# y-core: what is left

From the code review of 2026-12-05 (every other finding was done: the hook's own-keystroke check, the splits of `hotkey`, `overlay`, `menu`, `icon` and `xml`, the shared GDI, COM, wide-string and registry helpers, the `Bitmap` rename, the key-name table).

## Pixel conversions of icons (F2 and F15), one step

Both change pixels, so they wait for a before/after comparison on screen.

- **F2**: `icon::to_bitmap` premultiplies pixels that are already premultiplied by `DrawIconEx`; its own comment admits half-transparent pixels come out darker. `to_png` and `to_pixels` go through `to_bitmap`, so the PNG the config apps show un-premultiplies once after a double multiplication, and its soft edges are darker than the real icon. Proposal: draw once into straight, top-down pixels and convert from there. Effort M, risk medium (visible in menus).
- **F15**: four pixel conversions for one job (each flips the rows, the bitmap being bottom-up, and converts alpha its own way). Proposal: one internal "drawn, straight, top-down" pixel buffer, and each public method a short conversion from it. Do it with F2. Effort M, risk medium.

Compare menu icons (y-pop), the skin preview (y-pop-config) and the config apps' icons before and after.

## Live checks pending (behaviour unchanged by intent)

- An overridden `Win+…` hotkey still does not open Start (the `hotkey` split).
- Themed menus with icons and submenu arrows (y-pop), the skin preview (y-pop-config), overlays (y-snap, the y-coustic HUD) and the config apps' icons all look as before (the GDI helpers).
- Run at logon and the recent-files list still read and write the registry.

## Left for the apps' own cleaning

- Their own GDI cleanup (8 files), COM start-up (10 calls) and registry keys.
- `apps/y-snap/src/main.rs` repeats `y_core::shell::open` line for line.
- `apps/y-pop/src/launch.rs` reads file lists from the clipboard itself, because `core::clipboard` only does text: a `clipboard::file_paths()` in core would fit.
- `y-plore` uses `GetDpiForWindow`/`GetDpiForMonitor` directly in 6 files: check against `core::monitor`.

## Icons: left open

* **Live checks (phase 4, the user)**: y-pop's menu and search with a `.txt`, an
  `.mp3`, a `.lnk`, a folder, a Store app and a share; y-coustic's HUD; y-pop-config
  and y-plore-config (the removed mutex); y-plore's list, tabs and sidebar. The 20
  and 24 px icons are about 1 px bigger than before.
* **The Settings cog** (`imageres.dll,-121`) draws nothing through
  `Icon::to_pixels`: to look at (y-pop's Settings entry, y-pop-config).
* **y-pop-config** still makes one `IconCache` per icon (Q1: share one).
* **y-pop's async icons** (step 7) can now be built on the plain functions.
* **The package-resource types** (20 of 68 common types) could be read as PNG
  ourselves instead of by the system list: only if measures say it matters.
