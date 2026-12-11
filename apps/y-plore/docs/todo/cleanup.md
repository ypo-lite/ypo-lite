# y-plore: code cleaning left

From the code review of 2026-12-06 (every other finding was done: worker threads that fail to start, the `mod.rs` files, the test modules, the big files `ui/sidebar`, `ui/frame`, `ui/app`, `model/tabs.rs`, the helpers written several times, long functions, timer ids in `ui/timers.rs`).

- **`App` has 36 fields** (`ui/app.rs`): after the split of `ui/app/`, group the fields that only one file uses into that file's own struct (drag state, status state). Effort M, risk medium.
- **Plain window calls written as `unsafe`** (rule 6.1): the main window is done (`y_core::window` has `set_timer`, `kill_timer`, `invalidate`, `to_client`, `to_screen`, `show`, `focus`); the other windows of `ui/` (about 120 calls) are left, then the other apps in their own cleaning. Left as written: blocks that also call something not wrapped (`IsIconic`/`IsZoomed` with `SetForegroundWindow` or `SetWindowPos`), queries such as `GetFocus`, and `PostMessageW`.
- **Memory measures** (run by the user with `--stats`): the back buffers (the strip, the bar, the status bar and the popups each keep one as wide as the window for their whole life; maximised on 4K that may be a few MB per window against the ~10 MB target; if it shows, one shared buffer per thread, or one row high as the sidebar's already is), and OLE/COM on the UI thread (`--no-com`).
