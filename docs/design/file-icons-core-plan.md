# One lean way to get a file's, a type's or an app's icon — plan

Status: **phases 0-3 and 5 built (2026-12-07); the live checks of phase 4 are
the user's, and the optional follow-ups of §9 are open.** Draft 2 of 2026-12-06 held
the user's answers; §6 to §8 say what was decided, measured and built. Born from a question: is `y-plore`'s
way of reading icons the cheapest in memory and DLLs, and do the other apps get
it from `y-core`? Sources read: `y-plore/docs/spikes.md` (S11, S12),
`y-plore/docs/design/icons.md`, `core/src/icon/`, `y-plore/src/listing/
{fileicons,icons}.rs`, `y-plore/src/places/winicons.rs`, `y-pop-config/src/
app_icons.rs`, `y-pop/src/{menu.rs,search_window.rs}`, `y-coustic/src/look.rs`,
`y-snap/src/hidden.rs`, `y-pop/docs/design/y-pop-plan.md` (step 7).

## 1. Where things are

What S11/S12 measured (one run, one machine; *slot* = a slot of the system
image list, shared and never given back):

| Way | Slot | DLLs | Private bytes |
| --- | --- | --- | --- |
| `SHGetFileInfoW(SHGFI_ICON)` | taken | 24 (some of other programs) | +1.6 MB |
| `SHGetFileInfoW(SYSICONINDEX)` | taken | 6 | +0.6 MB |
| `IShellItemImageFactory` | taken | 8 | +0.8 MB |
| `IExtractIconW` | no | 14 | +1.3 MB |
| `IShellLinkW` + `SHDefExtractIconW` | no | 5 | +0.4 MB |
| **`SHDefExtractIconW`** (a file, or a place found by `SHGetStockIconInfo(ICONLOCATION)`, `IKnownFolderManager`, `AssocQueryStringW(DEFAULTICON)`) | no | **0** | **0** |

### Who loads icons, and how

| App | What it loads | How, today |
| --- | --- | --- |
| y-pop | menu items (`icon=` file+index, an `.exe`, folder, stock, Store logo, `@name` built-ins), search rows (files by type, history, nodes, folders' columns) | **`IconCache`, synchronously on the UI thread** (menu build, search paint for the rows on screen, kept as pixels). The async loader is planned and not built (`y-pop-plan.md` step 7: a worker pool *around* the sync functions, a message back to redraw; for shares and removable disks). |
| y-pop-config | the same icons, drawn in the screens | **background**: pool thread, COM, one `IconCache::new()` per icon, PNG bytes back as `Msg::IconLoaded`; the symbol shows meanwhile; Store logos are retried and limited to 3 at once; a mutex serialises stock and folder icons. |
| y-plore | file icons by type (our own image list), a program's or shortcut's own icon, drives, known folders, catalog files | **background** worker (newest request first, rows off screen dropped), the lean calls of S11/S12, its own cache by folder with stamps, a 60 s delay and a budget (`icons.md` §3). |
| y-plore-config | file icons of the catalog | `IconCache::new()`, PNG. |
| y-coustic | the icon of a running app's executable (HUD, mixer) | `IconCache::with_size(size).for_file(exe)` per `Look`, which the caller keeps. Above 32 px, index 0, it goes through the image factory first. |
| y-snap | the icon of a window it hides to the tray | `Icon::of_window` (`WM_GETICON`, bounded to 250 ms): already free of DLLs and slots. |

### What `y-core` offers

`Icon::extract` (`SHDefExtractIconW`), `Icon::of_window`, `Icon::from_pixels`,
`to_straight_pixels`, `to_png`, and `IconCache`, which is built on the heavy
rows:

| `IconCache` call | Does | Cost |
| --- | --- | --- |
| `for_file` of a type (`.txt`, `.pdf`) | `SHGetFileInfoW(SHGFI_ICON)` on a real file | slot, 24 DLLs |
| `for_file` of a `.lnk` with no index | the same | slot, 24 DLLs |
| `for_file` of `.exe/.dll/.ico`, or with an index | `ExtractIconExW` | **not measured** |
| `for_directory` | `SHGetFileInfoW(SHGFI_ICON \| USEFILEATTRIBUTES)` | slot, 24 DLLs |
| `for_stock` | `SHGetStockIconInfo(SHGSI_ICON)` | **not measured** |
| `for_file`, above 32 px, index 0 | `IShellItemImageFactory` | slot, 8 DLLs |
| `for_store_app` | `IShellItemImageFactory` | slot, 8 DLLs; **no alternative** (a package has no file) |

The lean code is written three times, all in `y-plore`: a `.lnk` and its arrow
(`listing/fileicons.rs`); the place of a type's icon (`listing/icons.rs::
type_icon_location`, `parse_icon_location`); the places of stock, drive and
known-folder icons (`places/winicons.rs`).

## 2. Aim and rules (decided with the user, 2026-12-06)

* **The lean way becomes `y-core`'s**, for every app: the fewest DLLs and the
  least memory, the heavy calls only where nothing else can answer (Store
  logos; a type with no icon file).
* **Background loading must not be lost, nor made harder.** y-plore's worker and
  y-pop-config's pool keep working, and y-pop's step 7 can be built on the same
  functions. So the primitives are **plain functions, usable from any thread**
  that has COM: no state of the UI thread, nothing global that needs a lock the
  UI could hold, an `Icon` that can leave by `into_raw`. `IconCache` stays the
  **synchronous** cache above them (y-pop's menu and rows, y-coustic).
* **Several functions with different behaviours, not one that guesses.** The
  caller says what it wants when there is no icon of its own (§3). That
  answers the old question of the shortcut to a folder or a document.
* **A cache in `y-core` is needed by y-plore and may help y-pop-config.** Its
  shape is open (§6).
* **No change of look**: S11 compared pixels with the shell (1 of 255 at most,
  the arrow aside); the same comparison guards every phase.

## 3. The functions (proposed shape, `core/src/icon/`)

Each one answers "this, or `None`", no hidden default:

| Function | Gives | Underneath |
| --- | --- | --- |
| `own(path, index, size)` | the icon a program, library or `.ico` carries | `SHDefExtractIconW` (exists: `Icon::extract`) |
| `of_link(path, size, LinkTarget)` | a `.lnk`'s icon (its own, else the target's), **without the arrow** | `IShellLinkW` + `own`; COM needed |
| `link_arrow(base, size)` | `base` with Windows' shortcut arrow on it, for the callers that want it | `SIID_LINK`'s place + `own` + `color::over`: no DLL; pure pixels |
| `of_type(extension, size)` | the icon of a file type, from the file's name alone | `type_location` + `own`; `None` when the type has no icon file (handler, `%1`, `@{…}`, no extension) |
| `folder(size)` | the generic folder | `folder_location` + `own` |
| `stock(StockIcon, size)` | a stock icon | `stock_location` + `own` |
| `known_folder(id, size)`, `drive(kind, size)` | the sidebar's icons | their locations + `own` |
| `store_app(app_id)` | a Store logo | image factory, retried, as today (the only heavy one kept) |
| `of_window(hwnd)` | an application's window icon | exists |
| `fallback(size)` | our own default for a type with no icon file: the plain document | `stock_location(DocNoAssoc)` + `own`: 0 DLL (new `StockIcon::Document`) |

There is **no `SHGetFileInfoW` function in `y-core`** any more. A caller that
wants the shell's system/generic icon (y-plore: its list and its system image
list) keeps its own code for it (`IconIndex`, already there and already
loaded); nobody else pays the 24 DLLs.

`LinkTarget` is what a shortcut to a folder or a document shows: `OwnOnly`
(nothing: the caller has its own picture of the type, as y-plore's list, which
then draws the arrow itself with `link_arrow`), or `TypeIcon` (that type's icon,
through `of_type`/`folder`/`fallback`). Plus the pure helpers: `type_location`,
`parse_icon_location`, `expand_env`, `is_remote`, `is_here`.

**`IconCache::for_file` etc. are kept, with the same signatures**, and built from
these: own icon first, then a link (no arrow, as the cache shows icons by what
they are), then `of_type`, then `fallback`. So y-pop, y-coustic and y-plore-config get
the lean way without a change at the call site; those that want another
behaviour call the function.

Size: `SHDefExtractIconW` takes the pixel size, so the small/large ladder of the
module doc goes, and above 32 px a program's own 48 and 256 frames come from its
file, with no image factory.

## 4. Phases

**0. Measure** (probe written 2026-12-06: `core/examples/icon_probe.rs`, builds and passes clippy, not run) what is not, in processes of their own, with S11's method
(probe rebuilt from `git show 3f6e4d5^:y-plore/samples/s11-fileicons.rs` into a
`y-core` example): DLLs and private bytes of `ExtractIconExW`,
`SHGetStockIconInfo(SHGSI_ICON)`, and of every `IconCache` call today, against
the lean ones; and **the same calls from four threads at once** (y-pop-config's
mutex says the shell failed there: is it the heavy call or any call?). **The
user runs it** (benchmarks rule); results in `spikes.md` as S21.

**1. Places into `y-core`** (`icon/locate.rs`, pure and tested): `type_location`,
`folder_location`, `stock_location`, `known_folder_location`,
`parse_icon_location`, `expand_env`. y-plore's `listing/icons.rs` and `places/
winicons.rs` call them; behaviour unchanged, tests move.

**2. Links into `y-core`** (`icon/link.rs`): `of_link` and `link_arrow`, the
`LinkTarget`. y-plore's `fileicons::load` becomes a thin call (it uses
`OwnOnly` plus its list's image for a folder/document target, or `TypeIcon`
once checked live).

**3. The functions of §3, then `IconCache` over them.** Module doc rewritten
(its reasons no longer hold); tests that name `SHGetFileInfoW` become the
pixel comparison, with a tolerance, at 16, 20, 24, 32 and 48 px.

**4. The callers.**
* y-pop: nothing to change at the calls; check the menu and the search rows on
  every kind (shares, a cloud file, a Store app, `@name`), and leave the shape
  ready for step 7 (the worker calls the §3 functions, not `IconCache`).
* y-pop-config: its loader calls the functions or one shared cache; the mutex
  goes only if the phase-0 stress test shows the failure is gone.
* y-coustic, y-plore-config: check only; y-snap untouched.
* y-plore: its `fileicons.rs`, `icons.rs`, `winicons.rs` thin or gone; its cache
  by folder stays (§6).
Live: 100 % and 150 %, light and dark; DLL counts of y-pop and y-coustic
before and after.

**5. Documents**: `core/README.md`, `icons.md` §2, `spikes.md` S21, the
y-pop manuals' notes on icons, `core-candidates`. `skeleton/` is a standalone
copy: untouched.

Each phase builds, passes clippy and the tests, and is checked live.

## 5. Risks

* A type's `DefaultIcon` can differ from what the shell paints (`%1`, handlers,
  overlays). Those types return `None` from `of_type`, and the caller picks the
  fallback; the pixel comparison is the guard.
* A negative index is a resource id: the same rule as today, kept by a test.
* Reading a remote or only-online file by mistake: the guards live in `y-core`
  with the code (`of_link`, and `own` for the callers that ask for paths on
  shares: §6).
* The shell "failing from several threads" may be about the heavy calls only:
  nothing is removed before phase 0 says so.
* COM: `of_link`, `store_app` and the shell calls need an apartment on the
  calling thread (`com::ensure_apartment` exists); the functions say so in
  their docs, and a thread of a pool must enter one, as y-pop-config does.

## 6. Decisions (the user, 2026-12-06)

* **Cache.** `IconCache` stays in `y-core` as the simple synchronous map (y-pop,
  y-coustic, y-plore-config; y-pop-config shares one instead of one per icon).
  The rich cache (by folder, stamps, delay, budget, newest first) stays in
  `y-plore`.
* **No `SHGetFileInfoW` in `y-core`.** The fallback of a type with no icon file is
  our own: the plain document, read from its place (`SIID_DOCNOASSOC`, 0 DLL),
  and likewise the folder (`SIID_FOLDER`). `y-plore` keeps its own system/generic
  icon code (`IconIndex`). To check in phase 0: the document stock icon looks
  right at 16 to 48 px, and which types fall back at all (count them).
* **The shortcut arrow is the caller's.** `of_link` returns the icon without it;
  `link_arrow` is a separate function. `y-plore` draws it itself on its own
  picture of a folder or a document target (`OwnOnly`); a caller that wants the
  type's icon asks `TypeIcon`. The arrow costs no DLL, so `y-plore` can also use
  `link_arrow` as it does today; what costs (5 DLLs, once) is reading the link.
* **No flag for remote and online files.** A setting nobody could reason about
  is worse than the problem. Instead: `of_type` reads no file (only the
  registry, by extension), so it can never touch a share. `own` and `of_link`
  read the file and say so in their docs; `is_remote` and `is_here` are public
  helpers, and the **caller that lists arbitrary folders** (y-plore does;
  y-pop's search rows for a program or shortcut on a share can) calls them
  before. Items the user wrote in a config (a menu `icon=`) are read as asked:
  the slowness of a share there is what y-pop's background loader (step 7) is for.

## 7. Phase 0 result (S21, `y-plore/docs/spikes.md`, run 2026-12-06) and what it changes

* **Confirmed, and more than expected.** `IconCache`'s shell calls cost: a `.lnk`
  23 DLLs (TortoiseGit's and a sync client's among them), +1.4 MB and a slot;
  a Store logo 35 DLLs, +4.1 MB; a stock icon (`SHGSI_ICON`) **a slot** and 2
  DLLs; a type 13 DLLs, +1.2 MB; 48 px (factory) 10 DLLs and a slot. The lean
  ways: a program, a folder, a stock icon, the plain document **0 DLL, 0 KB, no
  slot**; a `.lnk` 4 DLLs, +0.25 MB; a type 2 DLLs, +0.1 MB.
* **`ExtractIconExW` is as lean as `SHDefExtractIconW`** (0 DLL, 0 KB): programs
  need no change of call, only of size handling (`SHDefExtractIconW` also does
  48 px with no factory, 0 DLL).
* **The threads failure is the heavy family's**: `for_stock` lost 225 of 300,
  `for_directory` 14 of 100, `for_file(.txt)` 9 of 100; the lean calls 0 of
  1 000. The mutex of y-pop-config can go once its stock and folder icons are
  lean (to be shown by its live check).
* **Decision changed: the document fallback is not enough.** 20 of 68 common
  types have a package resource for their icon (`@{…ms-resource://…png}`):
  `.txt .log .ini .ps1`, the audio and video types, `.bmp .gif .ico .tif
  .webp`; `.exe` is `%1`, `.lnk` has none. User's decision (2026-12-06): those
  and only those go through the **system image list by extension**
  (`SHGFI_SYSICONINDEX | USEFILEATTRIBUTES`, then the icon of the slot, as
  y-plore's list does: S11 measured 6 DLLs, +0.6 MB once, a slot per type).
  So `of_type` returns the icon when the type has a file, else asks that call;
  the plain document (`fallback`) stays for what even that cannot give. Only an
  app that shows such a type pays; y-plore pays it already. `y-core` therefore
  **does** have one shell-list function, named for what it costs
  (`of_type_by_shell`), called by `of_type` last. §3 and the first bullet of §6
  are read with this.
* **20 and 24 px differ much from today's** (max 142 to 255; looked at on the sheets, 2026-12-06, read by Claude, to confirm by the user): today's cache takes
  the 32 px icon and scales it down; the lean call asks the shell for 20 or 24
  and the shell may draw from another frame. Same at 16, 32 and (programs) 48.
  Not decidable from numbers: the probe's `sheet` mode writes PNGs to look at
  (user's choice). Until then `IconCache` keeps its rule for sizes between the
  standard ones.
* S11's naming: this probe is **S21** (S16 is taken, by sharpness).

Next: the user runs `icon_probe -- sheet` and says which looks better at 20 and
24 px; then phase 1.

**Sheets read (2026-12-06).** At 20 and 24 px the lean icon is the shell's own
frame for that size (Explorer's folder and the program's icon have a different
small design), fills its box edge to edge and has clean pixel edges; today's is
the 32 px icon scaled down, a little smaller in its box (about 1 px of margin)
and softer. **Decision proposed: the lean call at the exact size, no scaling
rule**; `IconCache` stops taking the 32 px icon for 20 and 24. Layout
consequence: icons at 20/24 are about 1 px bigger than before. To confirm by
looking at the PNGs in `%TEMP%\y-core-s21-sheets`.

## 8. Progress

**Phase 1 built 2026-12-06** (clippy clean on the workspace, tests of `y-core`
`icon::locate` and of y-plore's `winicons`/`listing::icons` pass; live check of
y-plore's sidebar, tabs and list icons pending):
* `core/src/icon/locate.rs`: `type_location`, `folder_location`,
  `stock_location`, `known_folder_location`, `parse_icon_location`, with their
  tests (moved from y-plore, plus new ones). `expand_env` was already
  `y_core::text::expand_env`: nothing new.
* `StockIcon` gained `Folder`, `Document`, `DriveRemovable`, `DriveOptical`
  (the plain folder, the plain page, the drives the sidebar tells apart).
* y-plore: `type_icon_location` is now a 5-line call into `locate`;
  `places/winicons.rs` lost its three readers and asks `stock_location` and
  `known_folder_location`. **One change of behaviour**: the folder's place of
  the list (`type_icon_location(_, true)`) now comes from `SIID_FOLDER` instead
  of `SHGetFileInfoW(SHGFI_ICONLOCATION)`; S21 found the two folder icons equal
  (max channel difference 1 of 255 at 16 and 32 px). To look at live.

**Phase 2 built 2026-12-06** (clippy clean on the workspace; `y-core` 188 tests
pass; live check of the list's `.lnk` icons and arrows pending, see below):
* `core/src/icon/link.rs`: `of_link(path, size) -> Option<LinkIcon>` and
  `link_arrow(base, size)`. **Different from §3's sketch**: no `LinkTarget`
  parameter; `LinkIcon` says what the shortcut shows and the caller dresses
  it: `Own(Icon)` (the link's icon, or its target's when a program or an `.ico`/
  `.scr`), or `OfTarget { target, attributes }` (a folder or a document: its
  type's icon is the caller's: y-plore its list's image, and phase 3's
  `IconCache` maps it to `folder`/`of_type`/`fallback`). Makes sure of COM.
* `core/src/icon/guard.rs`: `is_remote`, `is_here` (the guards, with their
  tests), public for every caller that lists folders. y-plore's callers
  (`ui/view.rs`, `ui/view/rows.rs`, `vcs/analysis.rs`, `vcs/session.rs`) use them
  from there. y-pop's own `is_network` (`search/files.rs`, string-only: a UNC
  path) is **not** the same test and was left alone.
* y-plore `listing/fileicons.rs` shrank to `may_have_own_icon`, `load` and its
  list-bound `type_icon`; same behaviour (the code moved as it was).
* Tests: a shortcut to a program, with its own icon (pixels equal the extracted
  icon), to a folder, to a document, a broken one; the arrow only in the lower
  left quarter (read from the real shell at 32 px: x 0-12, y 19-31).
* Live check: y-plore, a folder of shortcuts (to a program, with its own icon,
  to a folder, to a document, broken, to a share): the list's icons and the
  arrow as before.

**Phase 3 built 2026-12-07** (clippy clean; `cargo test --workspace`: 1 958 passed;
live checks and the "after" numbers pending, see the end):
* `core/src/icon/load.rs`, plain functions for any thread: `of_type` (the type's
  `DefaultIcon`, extracted), `folder`, `stock`, `fallback` (the plain document),
  and `of_type_by_shell` (the system image list by extension, **the one costly
  call**: for the types with no place; its calls take turns behind a mutex
  inside `y-core`, since the shell failed that family from several threads).
  `locate::extension_of` is new: the extension of the **last part** of a path
  (`C:\a.b\readme` has none; the old code read `b\readme`).
* `IconCache` over them, **same API**: a program, library or icon file is
  extracted at the cache's size; a `.lnk` is `of_link` + `link_arrow` (**the
  cache keeps the shell's look, arrow included**: it shows what Explorer shows;
  it is the callers that want an arrow-less icon who use `of_link` directly), a
  target that is a folder takes `folder`, a document its type's; any other type
  `of_type`, then `of_type_by_shell`, then `fallback`. Folder and stock icons
  from their places. No `SHGetFileInfoW(SHGFI_ICON)`, no `SHGSI_ICON`, no
  `ExtractIconExW` for icons, no image factory for sizes above 32 (a program's
  48 and 256 px frames are in the file). Only Store logos still use the factory.
  `new()` is `SM_CXSMICON` pixels; `with_size(n)` makes the icon **at n**,
  20 and 24 px included (the S21 sheets). The module doc is rewritten.
* `for_file` of a file that does not exist no longer needs one (the type's icon is
  read from the registry): the old "first of each extension must be real" rule is
  gone, and the test for it with it. The regression test of the empty
  `SHGetFileInfoW` path left with the call.
* y-pop-config: the mutex around stock and folder icons is **removed**;
  `stock_and_folder_icons_load_from_several_threads_at_once` guards it (S21:
  0 of 1 000 lost the lean way). To confirm live.
* **Found, not changed: the cog (`StockIcon::Settings`, `imageres.dll,-121`)
  draws nothing through `Icon::to_pixels`** (0 non-transparent pixels), with the
  old `SHGSI_ICON` call as well as the new. y-pop's Settings menu entry and
  y-pop-config's Settings icon may be blank on this machine: to look at, not a
  result of this work. Probably `to_pixels` of an icon without an alpha channel
  (`unpremultiply_or_opaque` covers one path only).

To run (the user): `icon_probe` again (its `cache_*` cases now exercise the new
code: the "after" column of S21, DLLs, bytes, slot, 4 threads); `icon_probe --
compare` is no longer a comparison (the cache is lean now). Live: y-pop (menu and
search, every kind of icon, a `.txt`, an `.mp3`, a `.lnk`, a Store app, a share),
y-coustic's HUD icons, y-pop-config and y-plore-config.

**Phase 3 measured (S21, "after", 2026-12-07).** Programs, folders, stock icons
and 48 px: **0 DLL, 0 KB, no slot**; shortcuts 23 → 4 DLLs and 1.4 MB → 0.28 MB
with no slot; no icon lost from four threads in any case (stock was 75 %).
Left heavy: the types with no icon file (`.txt`, `.mp3`, `.bmp`… 20 of 68: 9 DLLs,
about 1 MB once, 4 MB when four threads ask) and Store logos (35 DLLs, 4 MB). If
the first matters, the measured alternative is reading the package's PNG
ourselves (`SHLoadIndirectString` on the `@{…}` value, then a decoder): not
measured, and only worth it for an app that shows those types a lot (y-pop's
search results); a later decision.

**Phase 5 done 2026-12-07**: `core/README.md` (the `icon` row),
`y-plore/docs/design/icons.md` (what moved to `y-core`), `y-plore/docs/spikes.md`
(S21, before and after), `y-pop/docs/{configuration,development}.md` (what an
icon is, where it is loaded, how the async step will use `y_core::icon`),
`y-pop/docs/design/y-pop-plan.md` (step 7), `docs/design/file-explorer.md`,
`docs/core-candidates-2026-12-06.md`. `skeleton/` is untouched.

## 9. Left open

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
