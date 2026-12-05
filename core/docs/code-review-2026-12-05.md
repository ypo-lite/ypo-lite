# y-core: code review, 2026-12-05

The first analysis made with [the coding rules](../../docs/coding-rules.md),
following their section 7. Each finding has a **Decision** line, and an
**Outcome** line once it is done.

## Where it stands (2026-12-06)

Every finding is done except two, which change pixels and wait for a
before/after comparison on screen:

- **F2**: icons made by `to_bitmap` may lose a little at their soft edges
  (transparency applied twice).
- **F15**: four pixel conversions for one job; merging them may change some
  icons.

**Live checks pending** for what was done (behaviour unchanged by intent):

- an overridden `Win+…` hotkey still does not open Start (F1, `hotkey` split);
- themed menus with icons and submenu arrows (y-pop), the skin preview
  (y-pop-config), overlays (y-snap, the y-coustic HUD), icons in the config
  apps: all look as before (F11, GDI helpers);
- run at logon and the recent-files list still read and write the registry
  (F14).

Left for the apps' own reviews (seen in pass 3): their own GDI cleanup
(8 files), COM start-up (10 calls), registry keys.

## Summary

`y-core` is in good shape where it matters most:

- every file starts with a `//!` comment;
- there is no `TODO`, and no `unwrap()` outside tests;
- the keyboard hook follows rule 6.2: no allocation or lock in the hook;
- the comments explain *why* in detail, Windows quirks included.

The problems are elsewhere:

- **Four large files hold several topics each**: `hotkey`, `overlay`, `menu`,
  `icon`. Six test modules are past 200 lines.
- **GDI resources are released by hand.** The same "bitmap + memory DC" setup
  is written at least five times, each with its own early-return cleanup.
- **Small helpers are written again everywhere**: COM start-up, wide strings,
  registry keys. They are repeated inside `core` and again in the apps.
- **Two places where the code and its comments disagree** (F1, F2). Each may
  hide a real behaviour difference.

Proposed order: decide F1–F3, then the structure (F4–F10), then the shared
helpers (F11–F14), then the details.

## Map (pass 1)

39 files, 13,000 lines, of which about 3,000 are tests.

| File | Lines | of which tests | Code | Topics found |
|---|---|---|---|---|
| `menu.rs` | 1,451 | 331 | 1,120 | popup menu, menu design types, `HMENU` helpers, mnemonics |
| `overlay.rs` | 1,412 | 223 | 1,189 | overlay window, canvas, corner geometry, `Color`, `Font` |
| `icon.rs` | 1,347 | 401 | 946 | `Icon` and pixel conversions, `Bitmap`, cache, stock icons, Store logos |
| `xml.rs` | 1,196 | 318 | 878 | document, parser, writer |
| `hotkey.rs` | 1,196 | 224 | 972 | `Hotkey` and key names, manager, keyboard hook, modifier tap, foreground watch |
| `menu/paint.rs` | 1,164 | 370 | 794 | owner-drawn menu painting |
| `virtual_desktop.rs` | 954 | 0 | 954 | undocumented COM interfaces, two shapes |

- No `foo/mod.rs` in this crate. `menu.rs`, `overlay.rs` and `xml.rs` are
  code files with a folder beside them, as rule 2.1 wants.
- Functions over 100 lines: `menu/preview.rs::render_menu` (146),
  `hotkey.rs::key_from_name` (108), `menu/paint.rs::draw_normal_item` (103).
  Next longest: `key_name` (81) and `handle_draw_item` (78).
- 439 `unsafe` blocks, 25 `SAFETY` comments.
- 137 results ignored on purpose (`let _ =`, `.ok();`), 18 of them with a
  comment. Most are GDI or handle cleanup calls: `DeleteObject`, `DeleteDC`,
  `CloseHandle`, `RegCloseKey`.

## Findings

### 1. Risky for behaviour

#### F1. The hook's "our own keystrokes" check never matches (4.3)
- **Where**: `src/hotkey.rs:819`, `:846`, `:854`, `:870-873`
- **What**: `absorb_modifier_tap` stamps the keys it injects with
  `GetMessageExtraInfo()`. The intended value, `OWN_INPUT_SIGNATURE`, sits in a
  commented-out remainder on the same line (`dwExtraInfo: extra_info, //
  OWN_INPUT_SIGNATURE,`). The hook skips keys stamped with
  `OWN_INPUT_SIGNATURE`, so it never recognizes our injected Right Shift.
  The comments say the opposite: the constant is "stamped into `dwExtraInfo`
  of the keystrokes this module injects". The comment at `:846` refers to a
  function, `neutralise_win_key`, that no longer exists.
  Today the injected key passes through `on_key` and comes out `Pass`, unless
  someone registers `RShift` as a hotkey.
- **Proposal**: choose one:
  - (a) stamp `OWN_INPUT_SIGNATURE` as the comments say. This changes what
    HulK did, and HulK's sequence was "reproduced call for call", so it needs
    a live check that the Start menu tap is still cancelled;
  - (b) keep `GetMessageExtraInfo()`, remove the signature check and its
    constant, and fix the comments.
  Either way, remove the commented-out code.
- **Effort**: S   **Risk**: medium, because the modifier-tap cancelling only
  works with an exact key sequence
- **Decision** (2026-12-05): **(b)**. Keep HulK's stamp, remove the check and
  the constant, fix the comments.
- **Outcome**: done 2026-12-05. The hook now says plainly that injected
  keys, ours included, are handled like typed ones. The `skeleton/` copy
  keeps its own signature, which it does stamp.

#### F2. `to_bitmap` premultiplies pixels that are already premultiplied (5.3, 4.3)
- **Where**: `src/icon.rs:226-238`, `:246-247`, `:362-385`
- **What**: `drawn` returns pixels with alpha already premultiplied by
  `DrawIconEx`. `to_bitmap` multiplies them once more. Its own comment
  admits it ("its half-transparent pixels are darker than the icon's") and
  justifies it with "as `to_bitmap`'s callers have had it".
  `to_png` and `to_pixels` go through `to_bitmap` too. So the PNG the config
  apps show un-premultiplies once after a double multiplication: its
  half-transparent edges are darker than the real icon.
- **Proposal**: separate step, after F15. Draw once into straight,
  top-down pixels and convert from there. Compare menu icons and config-app
  icons before and after on the user's machine.
- **Effort**: M   **Risk**: medium, because it is visible in menus
- **Decision**:

#### F3. Two rules need adjusting to fit a Win32 crate (4.4, 4.5)
- **What**:
  - **4.4** asks for a `// SAFETY:` on every `unsafe` block. In `core` that
    means 439 comments, most of them on a plain FFI call with owned handles
    (`DeleteDC(dc)`), where the comment would only repeat the code (4.3).
  - **4.5** asks for a reason on every ignored error. 119 of them are cleanup
    calls whose failure nobody can act on.
- **Proposal**: amend the rules.
  - **4.4**: `// SAFETY:` is required when soundness depends on something
    the call does not show: a raw pointer or `from_raw_parts`, a buffer size,
    a lifetime, a callback, a handle someone else owns. One comment can cover
    an `unsafe fn` or a small group of calls.
  - **4.5**: ignoring the result of a release call (`Delete*`, `Close*`,
    `Release*`, `Unhook*`) in cleanup needs no comment. Every other ignored
    result keeps the rule.
  Then the cleanup work is to add the missing comments where they matter:
  `icon.rs` pixel views, `menu/preview.rs`, `overlay.rs` canvas pixels.
- **Effort**: S (rules), M (comments)   **Risk**: none
- **Decision** (2026-12-05): **yes**. Rules 4.4 and 4.5 amended; adding the
- **Outcome**: comments added 2026-12-05 where rule 4.4 asks: 17 places, in
  `clipboard`, `icon`, `menu` (the leaked `ItemData` behind every
  owner-drawn item), `menu/paint`, `modifier_guard`, `process`, `resources`,
  `startup`, `window` (the handler in `GWLP_USERDATA`). Plain calls with
  locals or checked handles were left as they are.
  missing comments is still to do.

### 2. Structure

These are moves, each done as its own step with no other edit (7.4).

#### F4. `hotkey.rs`: five topics in one file (2.3, 2.4, 2.7)
- **Where**: `src/hotkey.rs` (972 lines of code)
- **What**: it holds:
  - the `Hotkey` type;
  - the key name table (about 220 lines);
  - `HotkeyManager`;
  - the low-level keyboard hook;
  - `absorb_modifier_tap` and the foreground watch.
  The last two are general keyboard tools: `modifier_guard.rs` imports them
  from `hotkey` without being about hotkeys.
- **Proposal**:
  - `hotkey.rs`: `Hotkey`, `HotkeyManager`;
  - `hotkey/names.rs`: `key_from_name`, `key_name`;
  - `hotkey/hook.rs`: `HookState`, `Held`, `Outcome`, `keyboard_hook`;
  - `hotkey/tests.rs`;
  - a new `keyboard.rs`: `absorb_modifier_tap`, `watch_foreground`,
    `unwatch_foreground`, used by `hotkey` and `modifier_guard`.
- **Effort**: M   **Risk**: low
- **Decision** (2026-12-05): **yes**.
- **Outcome**: done 2026-12-05, moves only, 148 tests unchanged:
  `hotkey.rs` (315 lines), `hotkey/names.rs` (209), `hotkey/hook.rs` (452,
  with its own tests, 170 lines), `hotkey/tests.rs` (57), `keyboard.rs` (206).
  The old paths were updated in `modifier_guard.rs`, `y-snap/src/overlay.rs`
  and two plans. `modifiers_held` stayed in `hotkey.rs`; it repeats
  `Held::read` (to look at with F17).

#### F5. `overlay.rs`: the window, the canvas, a colour type and a font (2.3, 2.4, 2.7, 4.1)
- **Where**: `src/overlay.rs` (1,189 lines of code)
- **What**:
  - `Canvas` alone is about 500 lines, and the corner-rounding geometry
    another 100.
  - `Color` is used by `menu`, `menu/paint` and `menu/preview`, which have
    nothing to do with overlays.
  - `overlay::Font` (create, measure, caret offsets) and the `font` module
    (`has_glyphs`) are two places for fonts with confusing names.
- **Proposal**:
  - `overlay.rs`: `Overlay`, `OverlaySpec`;
  - `overlay/canvas.rs`;
  - `overlay/corners.rs`: the coverage functions;
  - `overlay/tests.rs`;
  - `Color` moves to a new `color.rs`;
  - `Font` moves to `font.rs`, next to `has_glyphs`.
  - Keep `pub use` in `overlay` so the apps' imports keep working, then
    update them.
- **Effort**: M   **Risk**: low
- **Decision** (2026-12-05): **yes**.
- **Outcome**: done 2026-12-05, moves only: `overlay.rs` (395 lines),
  `overlay/canvas.rs` (554, with `over`), `overlay/corners.rs` (96),
  `overlay/tests.rs` (220), `color.rs` (72), `Font` joined `font.rs` (202).
  `overlay` still re-exports `Color` and `Font`, so the ~35 app files that
  import them from there keep working. Changing those imports is a
  separate step. Core's own menu code now imports `crate::color::Color`.

#### F6. `menu.rs`: the design types apart (2.3, 2.4, 2.5)
- **Where**: `src/menu.rs` (1,120 lines of code, 331 of tests)
- **What**: the description of a menu's look (`MenuDesign`, `EdgeRule`,
  `SeparatorSpan`, `ColorPair`, `Border`, `Fill`, `Gradient`,
  `GradientDirection`: lines 223-370) is data that the config apps edit. It
  sits among the `HMENU` code.
- **Proposal**: `menu/design.rs` for those types; `menu/tests.rs`;
  `menu/paint/tests.rs` for paint's 370 lines of tests.
- **Effort**: S   **Risk**: low
- **Decision** (2026-12-05): **yes**.
- **Outcome**: done 2026-12-05, moves only: `menu.rs` (972 lines, of which
  about 830 are code), `menu/design.rs` (160), `menu/tests.rs` (328),
  `menu/paint/tests.rs` (367).

#### F7. `icon.rs`: the cache apart from the icon (2.3, 2.5)
- **Where**: `src/icon.rs` (946 lines of code, 401 of tests)
- **What**: two topics: an `Icon` and its pixel conversions (lines 99-485);
  finding an icon for a path (`IconCache`, `StockIcon`, Store logos, the shell
  lookups, lines 486-946).
- **Proposal**: `icon.rs` keeps `Icon` and `Bitmap`; `icon/cache.rs` takes the
  rest; `icon/tests.rs`. The 69-line module comment is split along the same
  line: sources and sizes go with the cache.
- **Effort**: S   **Risk**: low
- **Decision** (2026-12-05): **yes**.
- **Outcome**: done 2026-12-05, moves only: `icon.rs` (514 lines),
  `icon/cache.rs` (452), `icon/tests.rs` (401). The long module comment
  went with the cache, which it describes.

#### F8. `xml.rs`: parser and writer apart (2.3, 2.5)
- **Where**: `src/xml.rs` (878 lines of code, 318 of tests)
- **Proposal**: `xml.rs` keeps `Document`, `Node`, `Element`, `Error`;
  `xml/parse.rs` takes `Parser`, `decode`, `tidy_comment`; `xml/write.rs` takes
  `Writer`; `xml/tests.rs`. `xml/kept.rs` is already there.
- **Effort**: S   **Risk**: low
- **Decision** (2026-12-05): **yes**.
- **Outcome**: done 2026-12-05, moves only: `xml.rs` (294 lines),
  `xml/parse.rs` (425), `xml/write.rs` (174), `xml/tests.rs` (314).

#### F9. `lib.rs`: the module table is out of date (4.4)
- **Where**: `src/lib.rs:38-63`
- **What**: the "what an application picks" table misses `app`, `dialog`,
  `font`, `ids`, `memory`, `png`, `single_instance`, `virtual_desktop` and
  `prelude`. A reader using it as the crate's map misses a quarter of it.
- **Proposal**: complete the table, grouped (application, windows and input,
  drawing, shell and files, data formats), after F4–F8 so the new modules are
  in it.
- **Effort**: S   **Risk**: none
- **Decision**: yes (2026-12-05, "go ahead" on the small ones).
- **Outcome**: done 2026-12-05. The table in `lib.rs` lists every module, in six
  groups (the application, input, windows on screen, showing things, the shell
  and the system, text and data); the Features section names `color-text` and
  says which modules build without `win`.

#### F10. `window::wide` is in the wrong place (2.3)
- **Where**: `src/window.rs:298`
- **What**: a general text helper in the window module. See F13.
- **Decision** (2026-12-05): **yes**, with F13.
- **Outcome**: done with F13: `wide` is now in `text.rs`; `window::wide` stays as a
  re-export for y-plore's imports.

### 3. Design

#### F11. GDI resources released by hand (5.1, 5.2)
- **Where**: `icon.rs` `drawn` and `mask` (`:277-338`, `:392-433`, nearly the
  same code twice), `overlay.rs` `Canvas::new` (`:486-515`),
  `menu/preview.rs` `render_menu`, `menu/paint.rs` `blit_icon` and
  `draw_arrow`, `font.rs` `has_glyphs`.
- **What**: each site creates a DIB section and/or a memory DC, selects an
  object into it, and on each early return deletes what it created so far,
  in the right order. That is three or four cleanup paths per function, and
  most of the 119 ignored results. The same pattern is in 8 files of the apps
  (`y-plore/src/controls/paint.rs`, `controls/popmenu.rs`,
  `ui/gitcolumn.rs`, `ui/gitpanel.rs`, `ui/listimages.rs`, `ui/ownlist/paint.rs`;
  `y-snap/src/finder/overlay.rs`).
- **Proposal**: a `gdi.rs` in `core` with small RAII types:
  - `MemoryDc`, deleted on drop;
  - `Selected`, which puts the previous object back on drop;
  - `GdiObject`, deleted on drop;
  - `Dib::new(width, height, top_down)`, giving the bitmap and its pixels
    as a slice.
  Use them in `core` first, then offer them to the apps (a later finding
  in their own reviews).
- **Effort**: M   **Risk**: low (behaviour unchanged, but drawing code:
  look at menus, overlays and icons after)
- **Decision** (2026-12-05): **yes**.
- **Outcome**: done in core 2026-12-05. New `gdi.rs`: `MemoryDc`,
  `Selected`, `Dib` (with `Rows::TopDown`/`BottomUp`), and the `windows`
  crate's own `Owned` re-exported for brushes, fonts and bitmaps. Used in
  `icon.rs` (`drawn` and `mask` now share one `draw_into`), `font.rs`,
  `overlay/canvas.rs`, `menu/paint.rs` (`blit_icon`, `draw_arrow`) and
  `menu/preview.rs`. 352 lines out, 194 in. Behaviour unchanged by
  intent; **live check**: menus with icons and submenu arrows, the skin
  preview in y-pop-config, overlays (y-snap, y-coustic HUD), icons in the
  config apps. The apps' own copies (8 files) are left for their reviews.

#### F12. COM start-up written 16 times (5.1, 5.2)
- **Where**: `apps_folder.rs` (3 times), `dialog.rs`, `file_info.rs`, `icon.rs`;
  in the apps: `y-coustic/src/audio.rs`, `y-plore` (5 files), `y-plore-config`,
  `y-pop-config` (2 files).
- **What**: `let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };`
  before each COM use, result ignored, never paired with `CoUninitialize`.
- **Proposal**: `y_core::com::ensure_apartment()` initializes once per
  thread (a `thread_local!` flag) and says in its comment why it is never
  uninitialized. `virtual_desktop.rs` keeps its own `CoInitialize`, which is
  deliberate and commented.
- **Effort**: S   **Risk**: low
- **Decision** (2026-12-05): **yes**.
- **Outcome**: done in core 2026-12-05: `com.rs`, `ensure_apartment()` (once per
  thread, a `thread_local!` flag), replacing the 6 calls in `apps_folder.rs`,
  `dialog.rs`, `file_info.rs` and `icon/cache.rs`. The apps' 10 calls are left
  for their reviews.

#### F13. Wide strings converted by hand (5.1, 5.2)
- **Where**: 17 `encode_utf16()` in `core`, while `window::wide` exists;
  own `to_wide` helpers in `y-plore` (5 files) and `y-pop/src/launch.rs`.
- **What**: some uses need a NUL at the end and some do not, and each site
  decides again. `HSTRING::from` is also used for the same purpose.
- **Proposal**: a `wide.rs` (or `text.rs`) in `core` with two named
  functions, `wide_nul(&str)` for Win32 strings and `wide(&str)` for counted
  ones. State when `HSTRING` is the better choice. Replace the uses in `core`.
- **Effort**: S   **Risk**: low
- **Decision** (2026-12-05): **yes**.
- **Outcome**: smaller than the finding said, done 2026-12-05. Inside core,
  only `clipboard.rs` repeated the NUL-terminated conversion. The other
  `encode_utf16()` calls build counted strings, where the one-liner reads
  better than a helper, and the apps' "own helpers" are inline calls of the
  same kind. So: `wide` moved to a new `text.rs` (no Win32, built without the
  `win` feature too), whose doc says when to use `wide`, `HSTRING` or a plain
  `encode_utf16()`. `clipboard.rs` uses it. No second function.

#### F14. Two registry key types (5.1)
- **Where**: `recent.rs:300-324` and `startup.rs:80-92`
- **What**: two private `struct Key(HKEY)` with the same `Drop`, opened
  slightly differently. `y-plore/src/vcs/wsl.rs` opens the registry a third
  way.
- **Proposal**: a `registry.rs` with one `Key` (open under `HKEY_CURRENT_USER`,
  read value, close on drop), used by both and offered to `y-plore`.
- **Effort**: S   **Risk**: low
- **Decision** (2026-12-05): **yes**.
- **Outcome**: done 2026-12-05. The `windows` crate's `Owned<HKEY>` already closes a
  key on drop, so `registry.rs` is one function, `open_user_key(path,
  access)`. The two private `Key` types in `recent.rs` and `startup.rs` are
  gone.

#### F15. Icon pixel conversions: four paths for one job (5.1, 3.5)
- **Where**: `icon.rs` `to_bitmap`, `to_straight_pixels`, `to_pixels`,
  `to_png`, `unpremultiply_or_opaque`
- **What**: each one flips the rows (the bitmap is bottom-up) and converts
  alpha its own way.
- **Proposal**: one internal "drawn, straight, top-down" pixel buffer, and
  each public method a short conversion from it. Prepares F2.
- **Effort**: M   **Risk**: medium (visible): do with F2
- **Decision**:

#### F16. Two different types named `Bitmap` (4.1)
- **Where**: `icon::Bitmap` (an `HBITMAP` owner) and `menu::preview::Bitmap`
  (an RGBA buffer in memory)
- **Proposal**: rename the preview one `RgbaImage`.
- **Effort**: S   **Risk**: none
- **Decision**: yes (2026-12-05).
- **Outcome**: done 2026-12-05: `menu::preview::Bitmap` renamed `RgbaImage`, in core,
  y-pop (`search/preview.rs`) and y-pop-config (`skin_preview.rs`).

### 4. Detail

#### F17. Long functions (3.1, 3.5, 5.1)
- **`menu/preview.rs::render_menu`** (146 lines, one 100-line `unsafe` block
  without a `SAFETY` comment). It mixes preparing the items, setting up the
  bitmap, drawing the rows, drawing the frame, reading back the pixels and
  cleanup. With F11 the setup and cleanup shrink. Then split it into
  `item_data`, `draw_rows`, `read_rgba`.
- **`hotkey.rs::key_from_name` (108) and `key_name` (81)** are the two
  directions of one table. The names are written twice: once as `match`
  arms, once as the canonical list in `key_name`. Proposal: one static table
  `(canonical name, aliases, key)` read by both functions. Each function
  becomes about 20 lines, and a name can no longer be added on one side only.
- **`menu/paint.rs::draw_normal_item`** (103): pull out the text column and
  the shortcut column as named steps.
- **Effort**: M   **Risk**: low (tests exist for the key names and paint)
- **Decision**: yes (2026-12-06, "ok").
- **Outcome**: done 2026-12-06. Key names: one table `NAMED_KEYS` (written name,
  other accepted names, key) read by both `key_from_name` (now 40 lines) and
  `key_name` (20); two new tests check every row both ways and that no key
  has two rows. `draw_normal_item` 103 → 67: the submenu arrow column is
  `draw_submenu_column`. `render_menu` 110 → 69: `item_data`, `draw_row`,
  `opaque_rgba`. No function in core is over 100 lines now.

#### F18. `shell_icon`'s comment says the opposite of its code (4.3)
- **Where**: `src/icon/cache.rs`, the doc comment of `shell_icon`
- **What**: it says the function "always passes `SHGFI_USEFILEATTRIBUTES`"
  and "never touches the filesystem". The code passes that flag only for a
  directory, and the comment inside the function says why (the flag is
  unreliable for a regular file, see the module doc). Found while moving it.
- **Proposal**: rewrite the doc comment to match the code.
- **Effort**: S   **Risk**: none
- **Decision**: yes (2026-12-05).
- **Outcome**: done 2026-12-05: the doc of `shell_icon` now says the flag is used for
  folders only, and why a file must exist.

## Seen in other crates (pass 3)

Noted for those crates' own reviews, not to be fixed from here:

- `y-snap/src/main.rs:823` repeats `y_core::shell::open` line for line.
- `y-pop/src/launch.rs:158` reads file lists from the clipboard itself. Its
  comment says why: `core::clipboard` only does text. A
  `clipboard::file_paths()` in `core` would fit.
- `y-plore` uses `GetDpiForWindow`/`GetDpiForMonitor` directly in 6 files.
  Check against `core::monitor` during y-plore's review.
- GDI, COM and wide-string helpers in the apps: see F11–F13.

## Not findings

- `virtual_desktop.rs` (954 lines, no tests) is long. It is already
  divided by topic (`legacy`, `modern`, `ShapeOps`), and only a live
  machine can test it. Leave it.
- The long doc comments, for example `absorb_modifier_tap`'s 38 lines, record
  experiments that failed. Rule 4.3 asks for exactly that. Keep them.

#### F19. `cargo doc` warns 27 times (found 2026-12-05)

- **Where**: mostly `menu.rs`, `menu/paint.rs`, `virtual_desktop.rs`,
  `modifier_guard.rs`, `resources.rs`, `xml/write.rs`.
- **What**: public docs link to private items (`ItemData`, `ItemKind`,
  `draw_separator`, …), or to names that are not in scope. The links do not
  work in the generated docs. The four that came from this cleaning's moves
  (`lib.rs`, `keyboard.rs`, `overlay/canvas.rs`) are fixed.
- **Rule**: 4.3 (doc comments that are true).
- **Proposal**: turn a link to a private item into plain `code` text, and fix
  the paths of the others. No code change.
- **Decision**: yes (2026-12-06, "ok").
- **Outcome**: done 2026-12-06: links to private items are plain `code` now; the
  links to `Document` and `Hotkey` got their right paths. `cargo doc -p
  y-core` gives no warning.
