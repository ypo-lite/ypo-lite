# Y-View — specification (draft, to review)

Status (2026-12-18): **draft; nothing built.** Numbers are **targets or
estimates**, none measured; the spikes measure them.

**Decided** (2026-12-18, by the user): the name `y-view`; v1 is a viewer (view
rotation, delete, rename, copy), light transformations come in v2; formats are
those the Windows codecs read; the thumbnail strip is in v1; an empty window
takes about 2 MB; JPEG and PNG are decoded by WIC, no crate (spike S2). The
rest is **proposed**.

## In short

A light image viewer for Windows 10/11: open a picture at once, walk through
its folder, zoom, rotate, and do the few classical things, in a **small and
predictable memory footprint**. It is a viewer, not an editor and not a photo
library.

## Principles

1. **Memory first.** What is held depends on the size of the window, not on the
   size of the picture or of the folder.
2. **Fast to first pixel.** A double-click on a file shows it without a
   noticeable wait.
3. **Keyboard and mouse both complete.** Classical keys (arrows, +/-, Del, F11,
   Esc).
4. **Never damage a file silently.** Viewing never writes. What writes says so.
5. **No library, no database, no network, no account.**
6. **The suite's shape:** `y-core` for the window, menus, settings and
   resources; `y-view.xml` for the configuration.

## Memory budget (proposed)

A decoded pixel is 4 bytes: a 24 MP photo is 96 MB, a 100 MP scan 400 MB,
whatever the file weighs. So the picture is decoded **at the size shown**, and
full resolution is held only for the part on screen.

| State | Target (private working set) |
| --- | --- |
| Empty window | about 2 MB (decided) |
| A photo fitted, 1920×1080 window (bitmap: 8 MB) | under 15 MB |
| Same, with the previous and next decoded ahead | under 32 MB |
| Zoomed at 100 % in a 100 MP picture | under 100 MB |
| Thumbnail strip shown, on top of the above | under 10 MB more, whatever the folder |
| Minimised | working set trimmed, bitmaps given back |

The figures are **commit** (private bytes): after a trim Task Manager shows
almost nothing whatever is held.

**Chosen by the user (decided):** how many neighbours are read ahead, and 24 or
32 bits for each pixel held. Both are in the menu, saved in `y-view.xml`; the
defaults are the lightest (none, 24). The budget with neighbours is for when
they are asked for.

**Exception (decided):** a progressive JPEG cannot be read in part or in
bands. Zoomed at 100 %, it is paid for in full (about 145 MB at 24 MP, 580 MB
at 100 MP) and given back on zooming out or changing picture. Even fitted,
decoding one peaks that high for the time of the decode.

For the empty window to stay at 2 MB, nothing about pictures (COM, WIC,
Direct2D, shell) is loaded before there is a picture to show.

## Formats

Decoding is by **WIC**, the codecs of Windows: little code, nothing to ship,
security fixes come from the system. Rust crates were measured for JPEG and PNG
and not kept (see [spikes.md](spikes.md), S2). A JPEG is shrunk by WIC's scaler
as it is read; a **progressive** one needs memory for the whole picture while
decoding, whatever the size of the result.

| Formats | Source | Notes |
| --- | --- | --- |
| JPEG, PNG, BMP, GIF, TIFF, ICO, JPEG XR, DDS | built into Windows | animation and multi-page need our own frame handling |
| WebP, HEIF/HEIC, AVIF, camera RAW, JPEG XL | Store extensions, if installed | which are present varies; HEIC may need a paid one. Without it: a clear message naming what is missing |
| SVG | not WIC | Direct2D renders a subset; later, if wanted |
| PSD, TGA, PCX, PNM, QOI | no codec | a decoder each, only on demand |

## Browser toolbar and display modes (built 2026-12-19)

- A toolbar over the grid and the start page: sidebar, back, forward, up,
  breadcrumb, **Filter** (Ctrl+F).
- The status bar's **View** button (Alt+V), y-plore's popup: pictures only,
  with folders, or all files; sort order; hidden files (Ctrl+H); file names.
  It stays open while choices are tried. Saved in `<folder>`.
- File names are under the pictures when folders or files are listed too,
  unless chosen otherwise (`<folder names="yes|no">`).
- Filter: only the matching names are walked (a part of the name, or a glob
  with `*` and `?`), also in the picture view; a folder left drops it.
- Folders come first. Folders and other files are a glyph and a name, not a
  Windows icon. A file that is no picture is not opened (the viewer runs
  nothing): the status bar says it is no picture.
- Typing on the grid jumps to the next name that starts so, as in y-plore's
  list.
- Previous, next, the strip and the status bar's count go by pictures only.

**File actions** (F1–F3, built 2026-12-20): Del (recycle), Shift+Del, F2,
Ctrl+C (the file), Ctrl+Shift+C (the picture at full size, as turned),
Ctrl+Alt+C (the path). One file or folder at a time: the grid has no
multiple selection.

**Elsewhere** (F6, F7, built 2026-12-20): Open with (Ctrl+Shift+O), Show in
Explorer (Ctrl+E), Show in Y-Plore (Ctrl+Shift+E, when `y-plore.exe` is beside
Y-View or on the `PATH`; `y-plore --select <path>`). Properties (Alt+Enter, built
2026-12-20): Windows' dialog, for the file or folder; its pages are loaded in
Y-View, memory not measured.

**Browser mode** (built 2026-12-20, plan step 7b):

- Menu Tabs, **One browser tab** (`<window tabs="browsers|one-browser">`). Off,
  as before, any tab shows the grid of its folder. On, one tab is the browser:
  `Tab` shows it (made first if there is none) and, from it, goes back to the
  picture tab last shown; `+`, `Ctrl+T` and `Ctrl+O` show it too; `Esc` leaves
  it for that picture tab. Back, forward and up do nothing in a picture tab.
- On the grid, double-click or `Enter` shows the picture in the same tab (with
  one browser: in the picture tab last shown, one being made if there is none);
  middle-click or `Ctrl+Enter` opens a tab behind. Both ways configurable.
- Pinned tabs (the tab's menu): first, narrow, not closed until unpinned, never
  given another picture from the grid.
- The thumbnail strip at the bottom, the left or the right
  (`<window strip-side>`, menu View, Thumbnail strip).

**Next:** batch rename as a crate shared with y-plore.

**Also wanted:** favourites and a shelf, shared with y-plore, perhaps in groups,
and a toolbar of favourites ([note](../../../../docs/todo/favourites.md)).

**Typing a path** (built 2026-12-20; y-plore's box, `y_explorer::pathbox`):
Ctrl+L, Alt+D, F4 or a click right of the crumbs; a chevron opens the box on
its folder, which lists the subfolders. Tab completes, the arrows choose, Enter
goes, Esc leaves. Folders only, and only where the toolbar is (the grid and the
start page). The command is `go-box` in `<keys>`.

## Features

**v1** = first usable release, **v2** = next, **later** = wanted some day.

### Opening and browsing

| Id | Feature | When |
| --- | --- | --- |
| O1 | Open from the command line, Explorer, "Open with" | v1 |
| O2 | Drag and drop on the window; start page of places (no Open dialog, decided 2026-12-19) | v1 |
| O3 | Next / previous picture of the folder, first / last (natural order: 2 before 10) | v1 |
| O4 | Sort by name, date, size, type; reverse | v1 |
| O5 | Decode neighbours ahead, so that "next" is immediate: none (default), next, or both; chosen in the menu (decided) | v1 |
| O6 | Follow the folder: files added, removed, changed | v1 |
| O7 | Recent files | v2 |
| O8 | One window or one per file (setting) | v1 |
| O9 | Sub-folders included in the walk | later |
| O10 | Register as handler for chosen types | v1 (installer), v2 (from settings) |

### Display

| Id | Feature | When |
| --- | --- | --- |
| D1 | A picture opens fitted, never enlarged; "Fit" asked for shows it as large as the window allows; fit width, fill, 100 %; wheel and keys step through fixed sizes (`<picture zoom-stops>`) and the computed ones (whole picture, width, fill), free zoom on the slider | v1 |
| D2 | Zoom with the wheel at the pointer, keys; pan by dragging and arrows | v1 |
| D3 | Zoom kept or reset from one picture to the next (setting) | v1 |
| D4 | Full screen (F11, double-click), no chrome | v1 |
| D5 | EXIF orientation applied | v1 |
| D6 | Transparency on a checkerboard or a plain colour | v1 |
| D7 | Smooth scaling when reducing; square pixels when enlarging (toggle) | v1 |
| D8 | Embedded colour profiles (ICC) converted for the screen | v2 |
| D9 | Animated GIF: play, pause, frame by frame | v1 |
| D10 | Animated WebP / PNG | later (to check what WIC gives) |
| D11 | Multi-page TIFF, ICO sizes: page by page | v2 |
| D12 | Background: dark / light / system | v1 |
| D13 | Per-monitor DPI; 100 % means one picture pixel per screen pixel | v1 |
| D14 | Window sized to the picture (option) | v2 |
| D15 | HDR display | later |

### Actions on the file

| Id | Feature | When |
| --- | --- | --- |
| F1 | Delete to the recycle bin (Del), permanently (Shift+Del), with confirmation setting | v1 |
| F2 | Rename (F2) | v1 |
| F3 | Copy picture to the clipboard; copy file; copy path | v1 |
| F4 | Paste a picture from the clipboard, save it | v2 |
| F10 | The tabs back at the next start, unsaved pasted pictures with them (setting) | v2 |
| F5 | Copy / move to a folder (chosen, or a few favourites on keys) — for sorting photos | v2 |
| F6 | Show in Explorer / Y-Plore; file properties | v1 |
| F7 | Open with another program (editor) | v1 |
| F8 | Set as wallpaper | v2 |
| F9 | Print | v2 |

### Transformations

| Id | Feature | When |
| --- | --- | --- |
| T1 | Rotate and flip **the view** | v1 |
| T2 | Save the rotation, lossless for JPEG (to verify with WIC) | v2 |
| T3 | Crop a selection, to clipboard or new file | v2 |
| T4 | Resize, convert, save as (PNG, JPEG with quality, BMP, TIFF) | v2 |
| T5 | Batch convert / rename | later |
| T6 | Brightness, contrast, filters, drawing, annotations | no |

### Information and interface

| Id | Feature | When |
| --- | --- | --- |
| I1 | Status bar: name, pixels, file size, position in folder (can be hidden); on a picture a zoom button (Alt+V) opens a slider, Fit / Width / Fill / 100 % and "keep for the next picture" | v1 |
| I2 | Context menu with every action and its key; grouped in sub-menus, and without what does not apply to the view (grid: no Zoom, Turn or picture copy; picture: no Sidebar, Show or Sort by) | v1 |
| I3 | Properties panel: EXIF (camera, date, exposure, GPS) | v2 |
| I4 | Slideshow: delay, loop, random | v2 |
| I5 | Thumbnail strip of the folder (can be hidden) | v1 |
| I10 | Integrated browser: a thumbnail grid with a folder sidebar, in the window | v1 |
| I6 | Pixel colour and position under the pointer; measure | later |
| I7 | Configurable keys and mouse buttons | v2 |
| I8 | Settings app `y-view-config` | built 2026-12-20 (`apps/y-view-config`) |
| I9 | Command line: full screen, slideshow | v2 |

### The browser (decided: its shape and its turn)

One key switches between the picture and a grid of thumbnails filling the
window, with a folder sidebar; Enter or a double-click shows the picture. It
comes after viewing works (plan, steps 2 to 4), with the strip, and shares its
thumbnails. **Decided (2026-12-19):** there is no Open dialog. A tab on no
folder shows y-plore's start page (places, no recent folders yet) beside the
sidebar, and Ctrl+O goes back to it. The sidebar
is `y-explorer`'s (S7); the grid is to write, its list having no thumbnail
view. Its memory budget is set when it is spiked.

### The thumbnail strip (proposed)

- Along the bottom, the current picture marked; click to open, wheel to scroll.
  A key and the menu show or hide it, and the choice is remembered.
- Only the visible thumbnails, and a few around them, are held.
- A JPEG is not decoded in full: its EXIF thumbnail is used when there is one,
  large and faithful enough, else a reduced decode.
- We keep no cache on disk. The alternative is the shell's thumbnails
  (`IShellItemImageFactory`), which reuses Windows' cache but loads shell
  handlers into our process: S5 compares the memory of the two.
- They are read on a worker: the picture shown never waits for them.

### Not planned

Photo library, tags, ratings database, face or content recognition, cloud,
video playback, image editing beyond the above.

## Questions for the spikes

| Spike | Question |
| --- | --- |
| S1 | Memory and time to first pixel: GDI against Direct2D, on an empty window then 8 / 24 / 100 MP |
| S2 | WIC against crates for JPEG and PNG, full and reduced size, baseline and progressive: time, peak memory, memory kept after, binary size |
| S3 | Large pictures at 100 %: decode a region only, or a tile cache; what each format allows |
| S4 | Which optional codecs answer on Windows 10 and 11; animation (GIF, WebP); lossless JPEG rotation (for v2) |
| S5 | Thumbnail strip on a folder of thousands: our own (EXIF thumbnail, reduced decode) against the shell's (cold and warm cache) |

## Then

Review of this spec → plan (modules, steps) → spikes → implementation.
