# Y-View — plan (draft, to review)

Status (2026-12-18): **steps 1 to 4 built**; memory is measured to step 3, the
other live checks and that of zooming are pending. What is to be
made is in [spec.md](spec.md), the measurements in [spikes.md](spikes.md).
Feature ids (O1, D5…) are the spec's.

## Shape

One process, one window per viewer, on `y-core` (window, frame, menus,
dialogs, single instance, settings, XML, clipboard, resources). Two threads:

- **UI:** input, painting, the view's geometry.
- **Decoder:** takes requests (shown, ahead, thumbnail), drops the ones that
  are out of date, posts the result back with a `WM_APP` message. COM and the
  codecs are loaded by its first request, never at start.

The UI never waits for a decode: it keeps what it shows until the new picture
is there.

```
apps/y-view/src/
  main.rs        start, command line
  lib.rs         what has no window, tested
  folder.rs      the list, natural order, sorts, following changes
  view.rs        zoom, fit, pan, rotation: geometry only
  decode/        worker, queue, WIC (and a crate if S2 says so), orientation
  config.rs      y-view.xml
  ui/            window, painting, status bar, menu, strip, actions
```

To follow `docs/coding-rules.md`. New Win32 features go in the workspace
`Cargo.toml`.

**Reuse:** `natural_cmp` of `y-explorer` (moved to `y-core` if depending on
`y-explorer` costs too much), the folder watching of `y-git/src/watch.rs` as a
model, the WIC decoding of `y-markdown/src/picture.rs` as a model. A shared
picture crate (`crates/y-picture`) is made only when `y-markdown` is moved onto
it: not part of v1.

## Decisions

| | Decision | State |
| --- | --- | --- |
| P1 | Name `y-view`, viewer only in v1, Windows codecs' formats, strip in v1, 2 MB empty | decided |
| P2 | GDI or Direct2D | S1: GDI |
| P3 | WIC alone, or a crate for JPEG / PNG | S2: WIC alone |
| P4 | How the 100 % view of a large picture is held | S3: a region larger than the window, read again by the worker near its edges; a progressive JPEG is held whole while zoomed (decided) |
| P5 | Thumbnails ours or the shell's | S5: ours, on memory; times to confirm on a real folder |
| P6 | One window reused when a file is opened from Explorer (O8 default) | proposed |
| P7 | Tray icon: none (a viewer ends with its window) | proposed |

## Steps

Each step ends with something to try, its tests, and the user's live check.
Memory is measured at steps 1, 2, 7 and 9 against the spec's budget.

| Step | Content | Features | Done when |
| --- | --- | --- | --- |
| 0 | Run the spikes, decide P2–P5, correct the budget | — | results in spikes.md |
| 1 | Skeleton: crate in the workspace, window, menu, `y-view.xml`, resources, command line, Open dialog, drag and drop | O1, O2, I2 | empty window about 2 MB |
| 2 | One picture: decoder thread, fit, orientation, transparency, background, status bar, a clear message for a missing codec | D1 (fit), D5, D6, D12, D13, I1 | a 24 MP photo is within budget |
| 3 | The folder: previous / next, sorts, following changes, decoding ahead | O3–O6 | "next" is immediate on a folder of 1000 |
| 4 | Looking: zoom, pan, fit modes, 100 %, full screen, view rotation and flip, scaling quality | D1–D4, D7, T1 | smooth at 24 MP |
| 5 | Large pictures, by P4 | — | 100 MP at 100 % within budget |
| 6 | File actions: delete, rename, copy, show in Explorer / Y-Plore, properties, open with | F1–F3, F6, F7 | each one checked on copies |
| 7 | Thumbnails: the strip, then the browser (grid and folder sidebar) | I5, I10 | 5000 files: memory as with 50 |
| 8 | Animated GIF; one window or several | D9, O8 | |
| 9 | README, user manual, configuration reference, sample `y-view.xml`; installer, file associations, winget | O10 | release candidate |

Step 9, 2026-12-20: the documents (`../../README.md`, `../user-manual.md`,
`../configuration.md`, `../development.md`), the installer's components and
"Open with" registration, and the release script are written; the installer is
not compiled or tried yet. winget needs nothing: it ships the same installer.
Step 8 (animated GIF) is left for after the release.

Order: 1 → 2 → 3 → 4, then 7, 6 and 8 in any order; 5 after 4.

### Step 7b: the browser (added 2026-12-19)

| | What | Notes |
| --- | --- | --- |
| B1 | Folders shown in the grid | opening one browses it; previous / next in the picture view still go over pictures only |
| B2 | Toolbar over the grid: show / hide the sidebar, back, forward, up | as in `y-plore`; a history per browser tab |
| B3 | Other files shown too: setting and toolbar button | their icon centred in the cell; skipped by previous / next; icons cost memory, to measure |
| B4 | Setting: **one browser and picture tabs**, or **several browsers** | replaces `tabs="folder\|picture"`. In the first, `Tab` opens or focuses the browser tab: the first one, an ordinary tab that can be closed. Built 2026-12-20, live check pending. |
| B5 | New tab: a browser with no folder chosen | with one browser, `+` and `Ctrl+T` show or focus it. Built 2026-12-20, live check pending. |
| B6 | Setting: the thumbnail strip (`T`) vertical instead of horizontal | at a side of the picture, scrolling down. Built 2026-12-20, live check pending. |
| B7 | Address bar in browser mode: built, with a path typed in it (2026-12-20); live check pending | `y_explorer::pathbar`, `pathbox` |
| B8 | Pin any tab, browser or picture | the frame's pinned tabs (narrow, first, no close button); unpin from the tab's menu. Built 2026-12-20, live check pending. |
| B9 | Opening a picture from the one browser | **double-click or `Enter`: the same picture tab; middle-click or `Ctrl+Enter`: a new tab.** Both ways configurable. Built 2026-12-20, live check pending. |

For B9, "the same picture tab" is the one last shown (one is made if there
is none); the browser tab stays a browser. A pinned picture tab is not
reused.

## Measured

Step 1, 2026-12-18, by the user, MB (commit / working set):

| State | Commit | Working set |
| --- | --- | --- |
| Empty window | 2.18 | 6.3 |
| After a file is dropped | 2.09 | 7.8 |
| After the Open dialog | 12.55 | 57.3 |

The empty window meets the budget. The Windows file dialog leaves 10 MB
behind. Releasing the heaps after it was tried: 12.27 (working set 56), no real
gain, so it was taken out.

Step 2, 2026-12-18, a large photo shown:

| Window | Commit | Working set |
| --- | --- | --- |
| Default size | 5.14 | 12.9 |
| Maximized | 9.81 | 17.6 |
| As large as a 4K screen, not maximized | 14.42 | 22.7 |

Within the 15 MB of a fitted photo. It follows the window: the picture is kept
at the size shown, 4 bytes a pixel.

The picture is now kept with 3 bytes a pixel instead of 4, a quarter less than
the figures above. With the neighbours read ahead, up to three are held.

Step 3, 2026-12-18, both neighbours read ahead:

| Window | Commit | Working set |
| --- | --- | --- |
| Default size | 8.41 | 16.2 |
| Maximized | 18.42 | 26.4 |

Within the 32 MB of a photo with its neighbours.

Step 4, by the user: memory acceptable; rotation and flip work. Two things to
do: areas blink while a zoomed picture is dragged; **later**, the wheel's zoom
is to go through fixed stops, 100 % among them, as in `y-plore`.
Built 2026-12-20 (`zoom.rs`), with a slider popup on the status bar; live check
pending.

Step 7, first part (2026-12-18): strip and grid built, both off until asked for; their memory is not measured. The folder sidebar is still to do.

Tabs (2026-12-19): the shared title bar (`y_core::frame`). A tab is a record (`pages.rs`): place, view, turn, grid. No picture or listing is kept for a tab not shown; both are read again. Settings `<window tabs="folder|picture" open="window|tab">`. Memory not measured.

Sidebar (2026-12-19): `y_explorer::sidebar` beside the grid (`ui/side.rs`), made when first shown; `<window sidebar sidebar-view sidebar-width>`. Every shortcut is in `<keys>` (`command.rs`), for `y-view-config` later. Memory not measured.

## Risks

- **2 MB** may not hold with the frame and the menus of `y-core`: seen at step
  1, before anything is built on it.
- **Large pictures:** JPEG and PNG cannot be read at random; 100 % on 100 MP
  may not fit the budget, and then the budget changes (S3).
- **Animation** needs composing GIF frames ourselves (disposal, delays).
- **Store codecs** differ from machine to machine: test what is missing too.

## Later (v2)

Crop, resize, convert, saved rotation, EXIF panel (spec I3: camera, date,
exposure, GPS), slideshow, copy / move to folder, print, wallpaper, colour
profiles; then `y-view-config`. (Configurable keys were built early, in v1.)

`y-view-config` (noted 2026-12-20): not hard, but not small. The recipe
(`docs/design/config-apps.md`, `ui-kit`) exists and `y-view.xml` is short:
folder, window, mouse and keys, among others. The existing config apps are
5,000 to 16,000 lines of Rust; expect the low end, built in the recipe's
phases (plan, reading and writing the XML, shell, screens, docs, live checks).

More image formats through crates, each behind a feature flag (candidates:
SVG, PSD, TGA, PCX, PNM, QOI, and formats that need a Store extension today).
For each: what it adds to the program's size and memory.
