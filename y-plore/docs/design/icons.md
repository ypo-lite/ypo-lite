# y-plore — icons: the catalog, the list's style, the image cache

Status: **design agreed** (2026-11-27, the user's answers folded in); steps 1
to 4 of §4 built, live checks pending. Follows phase 4, slice 8 part B
(D11). Measured: only what spike S11 says (§2).

## 1. The catalog of icons and colours (agreed)

Choosing files is configuration: it belongs to the config app, not to
`y-plore`, which only shows what `y-plore.xml` lists. No file dialog and no
icon chooser in `y-plore`. Until the config app exists, the file is edited
by hand: `rsc/y-plore.xml` documents every setting at its default (a test
keeps it so; a new setting is added to it).

```xml
<icons>
  <icon name="star"  glyph="E734"/>
  <icon name="rust"  file="icons\rust.ico"/>
  <icon name="tools" file="%SystemRoot%\System32\imageres.dll" index="3"/>
</icons>
<colors>
  <color name="red"    light="#C42B1C" dark="#FF7B72"/>
  <color name="folder" value="#E3A21A"/>
</colors>
```

* A list **replaces** the defaults (the 25 glyphs, 8 colours); without
  it, the defaults. The picker shows the lists in their order and scrolls or
  wraps when they are long.
* A colour has `light` and `dark`, or `value` for both. It applies to
  glyphs only: a file's icon is shown as it is.
* A folder's look (favourite or state file) refers to both **by name**.
  Changing an entry changes every folder using it.
* An unknown name, or a file that cannot be read: the folder glyph (or the
  text's colour) and a warning. **The name is kept.**
* A direct path as a folder's `icon` (accepted today, never drawn) is
  dropped.
* `file` accepts `%VAR%`, and a relative path is relative to `y-plore.xml`.

In the code, `Icon::Glyph(u8)` / `Icon::File` and `tint: Option<u8>`
(`look.rs`) become names, resolved against the catalog.

## 2. The file list

Before step 2: the list used the Windows system image list by extension
(`listing/icons.rs`), with per-file icons off (`Lister::new(…, false)` in
`ui/view.rs`, still so), and folder looks did not show in it.

```xml
<list icons="windows|glyphs" folder-color="yellow" program-icons="yes|no"/>
<file-types>
  <file-type extensions="rs toml" icon="code" color="orange"/>
  <file-type extensions="*" icon="document"/>
</file-types>
```

* `icons="glyphs"`: folders and files drawn from the catalog, so the display
  is the same everywhere. Types are mapped by extension, with defaults
  (document, image, audio, video, archive, code, program, other):
  `<file-type extensions="rs toml" icon="code" color="orange"/>`.
* A folder with a look of its own shows it in the list, in both styles.
* In glyph style, folders and types are coloured by default.
* `program-icons="yes"` (a setting is agreed): `.exe`, `.lnk` and `.ico`
  show their own icon, in both styles (§3). Default `yes`. Network folders
  skipped.

### The list's image list

The control stays a virtual `SysListView32`, but with **our own** small
image list in place of the system's:

* it holds the types' images (copies of the system's, or glyphs we draw)
  and the files' own icons;
* a slot freed by the cache is used again, so the cache really gives memory
  back. The system image list is shared and we do not remove from it: a real
  per-file lookup through it would only grow it;
* its images are the size of the system list's, as the list showed them so
  far: one list per process, nothing to rebuild when a window changes DPI.
  (Following each monitor's DPI would need the types' icons from elsewhere:
  the system list has one size.)

### What the spike found (S11, `docs/spikes.md`)

* `SHDefExtractIconW` gives the icon of an `.exe` or `.ico` **as the shell
  shows it**, takes no slot of the system list and loads no DLL.
* A `.lnk` is read with `IShellLinkW`: the icon it names, else its target's
  (extracted the same way). Also no slot; 5 DLLs, once. A target that is a
  folder or a document takes **that type's** image, which the list has. What
  differs from the shell is only the **shortcut arrow** (the lower left
  quarter): step 4 draws it.
* A program with no icon of its own and a broken link give nothing: the
  type's image stays.
* `SHGetFileInfoW` (with or without the icon) and the shell's image factory
  **take slots** of the system list. The first also loaded 24 DLLs, some of
  other programs (version control overlays, file sync). Not to be used.
* The shell's icon handler (`IExtractIconW`) takes no slot either, but loads
  14 DLLs and does what the handler of the type likes. Not used.
* An image in our list costs 1.1 KB at 16 px, 1.6 at 20, 2.4 at 24, 4.2 at
  32. Replacing one in place costs nothing more; cutting the list from the
  end gives the memory back. The list keeps a copy: the `HICON` can go.

### Since 2026-12-07: the lean reading is in `y-core`

What S11 and S12 found is now `y_core::icon` (plan: `docs/design/
file-icons-core-plan.md`, measures: S21 of `docs/spikes.md`), so every app has
it, not only this one: `locate` (the place of a type's, a folder's, a stock
icon's, a known folder's icon), `link` (`of_link`, `link_arrow`), `guard`
(`is_remote`, `is_here`), `load` (`of_type`, `folder`, `stock`, `fallback`,
`of_type_by_shell`), and `IconCache` over them. `listing/fileicons.rs` keeps
what is the list's: which files may have an icon of their own, `load` (the list's
own picture for a shortcut to a folder or a document, and the arrow on it), and
`IconIndex`/the system image list, which `y-core` does not own. `y-core` also
has the system list by extension (`of_type_by_shell`), but only as the last
resort of its own cache.

## 3. The image cache (agreed)

Agreed: lazy, **only for rows that are shown**, never for a whole big
folder. The generic icon shows at once and is swapped when the real one
arrives. A loaded image stays in memory and is dropped later, when its
folder has been closed for some time. The same system is to serve image
thumbnails later (`improvements.md`, 3).

### Shape

Like the folder cache (`tree/cache.rs`): **one per process**, on the UI
thread (`thread_local!`, no lock), the bookkeeping pure and unit tested (no
window, no disk; the time is passed in).

```text
ImageCache
  folder → name → Item
  Item   stamp   the file's last-write time and size (the listing has them)
         state   Loading | Ready(image) | Generic | Failed
  folder: shown by how many lists; when it stopped being shown
  bytes  for the budget and --stats
```

* **Grouped by folder**: a folder is in use, or left, as a whole.
* `Generic` and `Failed` hold no image and are not asked for again while
  the stamp is the same.
* A changed stamp loads again. A `.lnk` whose target changes its icon is
  not seen; F5 loads again.
* The size in pixels is part of what is asked: another DPI is another image.
* What loads an image is apart from the cache (program icons now,
  thumbnails later), each kind with its own budget.

### Loading

* The list asks when it paints a row (`LVN_GETDISPINFOW`); the answer is
  the cached image or the generic one, with a request queued. Nothing is
  read on the UI thread.
* A worker takes the **newest requests first** and drops those whose row has
  left the screen: a fast scroll through a big folder reads little.
* The result is posted back, put in the image list, and only its row is
  redrawn. A result for a folder no longer shown is still cached.
* The worker ends when it has nothing left to do.
* It initialises COM, to read a `.lnk`. A link whose icon or target is on
  the network is not followed (as network folders are skipped).

### Dropping

* A folder is **in use** while a list shows it. A background tab does not
  count (it keeps no listing either), for the least memory.
* Left, it is kept for a **delay** of 60 s, then dropped. Coming
  back in time is instant. One timer, set only while something waits.
* A **budget** (to size after the spike) caps what is not in use, the
  longest left dropped first, so going through many folders within the
  delay cannot pile up.
  Agreed after the spike: 1024 images not in use, about 1 MB at 16 px and
  4 MB at 32.
* A working-set trim (F9) drops all that is not in use.

Catalog icons from files (§1), shown on tabs and in the sidebar, are not
tied to a listed folder: they are loaded the same lazy way and kept while
shown.

## 4. Steps

1. **The catalog** (§1) and its file icons on tabs, sidebar and picker, on
   a first simple form of the loader. Ends slice 8.

   **Built** 2026-11-27: `look/catalog.rs` (the lists, the defaults,
   `resolve` for `%VAR%` and relative paths), `settings/catalog.rs`
   (`<icons>`, `<colors>`, the warnings), `Look` as two names,
   `ui/looks.rs` (what to draw, the file icons), `Icon::extract` in
   `y-core` (`SHDefExtractIconW`), the picker rewritten (`ui/lookpicker.rs`).
   How it is, where §1 does not say:
   * A file's icon is read when first drawn, on a thread of its own, and
     **kept until the catalog changes**: only what the user listed, at the
     sizes drawn (16 dip; 20 in the picker). F9 does not drop them.
   * The folder glyph shows while it is read. One that cannot be read says
     so in the status line, and is tried again when `y-plore.xml` is next
     read **with a change** (the watcher posts nothing for the same bytes).
     In the picker it shows as "…", as one not read yet.
   * Only **favourites** warn about a name the catalog does not have; the
     folders of the state file do so silently.
   * A name is compared ignoring ASCII case. `folder` and `-` cannot name
     an icon, `-` a colour. Of two entries with one name, the first counts.
   * The picker: 6 rows of icons at most, then the wheel; 9 swatches a row.
     It has no keyboard but Esc and Enter, as before, and keeps the lists it
     opened with.
   * An idle tab or a greyed row dims a glyph's colour, **not a file's
     icon**.
   * A quick-jump list open while an icon arrives shows it at the next
     keystroke.

   Live checks:
   * Without `<icons>`/`<colors>`: the picker and the folders dressed before
     look as they did.
   * With both lists (an `.ico` by relative path, an icon of a `.dll` with
     an index through `%SystemRoot%`, a few glyphs): the picker shows them
     in order; chosen, they show on a tab (pinned too), the drag ghost, the
     sidebar (places and tree), quick jump; light and dark; another DPI.
   * More than 36 icons (wheel, the bar, the picker opening on the current
     one); more than 8 colours (a second row).
   * Edit the file while running: an entry changed (every folder using it
     follows), removed (folder glyph, the name still in the file), a wrong
     path (the status line), a favourite with an unknown name (warning).
2. **The spike** of §2, then **our image list** in the file list, looking as
   today; folder looks in it.

   **Built** 2026-11-27: `samples/s11-fileicons.rs` (the results are in §2);
   `ui/listimages.rs` (our list), `look::looks_in` (the looks of a folder's
   subfolders, asked once for all the rows), `Icon::from_pixels` in
   `y-core` (a glyph drawn into an icon). How it is:
   * An image is added when a row first shows it, and stays until the
     catalog changes; then the list is emptied and the rows ask again
     (removing one would move the others). Step 4 reuses slots.
   * A folder with a colour and no icon shows the **folder glyph** in that
     colour, as on a tab, not the Windows folder.
   * A glyph without a colour takes the list's text colour.
   * The Windows folder shows while a look's file icon is read, if it cannot
     be, and when the catalog has neither of the look's names.

   Live checks:
   * Without any look, the list is as before: types' icons (a `.lnk`, a
     type with no program), selection, a rename in place, typing a name to
     jump; light and dark; a second window.
   * Folders dressed with a glyph, a glyph and a colour, a colour alone, a
     file's icon: the list shows them, sharp and with clean edges on the
     background, hovered and selected; a drive's root and a favourite too.
   * Changing a look (the picker, or the file while running) updates the
     list at once, in every window showing it; changing the theme redraws
     the glyphs.
   * On a monitor of another scaling: the icons are the size they were
     before this step.
3. **Glyph style** and `<file-type>`.

   **Built** 2026-11-27: `look/list.rs` (`ListStyle`, the default rules, the
   rule of a name), `settings/list.rs` (`<list>`, `<file-types>`),
   `listimages::of_row` (what a row shows). How it is:
   * `icons="windows"` is the default.
   * `<file-types>` **replaces** the default rules, as the catalog's lists
     do. `*` is the rule of the files no other names; without it, they are a
     plain page in the text's colour. The extension is what follows the last
     dot.
   * The default rules: documents blue, images green, audio purple, video
     pink, archives red, code and scripts orange, programs and `.lnk` teal,
     the others a page without a colour. Folders: `folder-color`, yellow.
   * `app` (`ECAA`) joins the default icons, for programs: 25.
   * What the catalog does not have, and a file's icon not read (yet), leave
     the plain folder or page, in the rule's colour. Never the Windows icon.
   * Names the catalog does not have warn in glyph style only, and only
     those the file writes in `<list>` and `<file-types>`.
   * A folder with a look of its own shows it as in the Windows style; a
     glyph of it without a colour takes the text's, not `folder-color`.
   * Tabs and the sidebar are as before.

   Live checks:
   * `icons="glyphs"`, saved while running: every window's list changes at
     once; back to `windows` too.
   * The types and folders in glyph style, light and dark, hovered and
     selected; a name without an extension; a folder with a look of its own.
   * A rule changed, an extension added, `folder-color` changed or emptied;
     a rule naming a file icon.
   * The picker has `app` last.
4. **The image cache** (§3) and **program icons**.

   **Built** 2026-11-27: `imagecache.rs` (the bookkeeping), `listing/
   fileicons.rs` (what reads an icon), `ui/filecache.rs` (the cache of the
   process, its queue, worker and timer), slots freed in
   `ui/listimages.rs`, `<list program-icons>`. Checked headless with S11's
   `ours`: for its eleven files (programs, an `.ico`, six shortcuts) the
   icons are the shell's (largest difference 1 of 255), arrow included, no
   slot of the system list is taken, and no DLL of another program is
   loaded (11 of Windows', about 1.1 MB with the nine icons; one run, one
   machine). How it is, where §3 does not say:
   * **A file only online** (a cloud file's attributes) is not read, nor a
     shortcut's icon or target that is one: reading it would download it.
   * One image size per process (the list's), so the size is not part of
     what is asked.
   * The cache is told of a folder by the list that shows it; a changed
     file shows its old icon until the new one is read.
   * Requests whose rows left the screen are dropped when an icon arrives,
     and those of a list that goes to another folder at once.
   * One worker: a file slow to read (a removable disk) holds up the icons
     after it.
   * A shortcut to a folder or a document: that type's Windows icon with the
     arrow; in glyph style it keeps its glyph. One to what is no file (a
     control panel, a packaged app) with no icon named keeps its type's.
   * `.scr` is read as a shortcut's target, not as a row of its own.
   * The arrow is added from straight pixels (`Icon::to_straight_pixels`,
     new): `Icon::to_bitmap` multiplies by alpha **twice** (found here, its
     other users left as they are).
   * F9 (`--stats`) logs `file icons: …` before and after dropping.

   Live checks:
   * `C:\Windows`, and a folder of many programs and shortcuts: the type's
     icon at once, then each file's own; selection, hover, light and dark.
   * A fast scroll through a big folder (`System32`): no stall, and the
     rows where it stops get their icons.
   * Back and forth between two folders: at once within a minute; after
     more, read again.
   * Two windows on one folder; a tab switched away and back.
   * `program-icons="no"` and back, saved while running; both list styles.
   * A network drive or `\\wsl.localhost`: types' icons only. A cloud
     folder: its online files are not downloaded.
   * A program replaced (copied over): its new icon; F5.
   * With `--stats` and F9: `images` falls after leaving folders.

Each step builds, passes clippy and the tests, and is checked live.

## 5. The sidebar (agreed and built 2026-11-27, live checks pending)

Before, Places and Folders drew glyphs only. What S12 found: each Windows
icon below can be read without the system image list and without another
DLL.

```xml
<sidebar places-icons="windows|glyphs" tree-icons="windows|glyphs"/>
```

* By **what the folder is**, never by reading it: a drive by its type; a
  known folder (Desktop, Documents, Downloads, Pictures, Music, Videos),
  wherever it shows; a WSL distribution; every other folder, Home too, the
  plain folder. So nothing is read on the network.
* A folder's own look comes first, as now.
* At most about a dozen icons per size, one copy for the process.
* Not shown: a folder's icon from its `desktop.ini`, a drive's own (the
  Windows mark on `C:`, a USB stick's).
* `windows` is the default of both (agreed); favourites and the shelf take
  their folder's icon, as the other places (agreed): the headings tell the
  sections apart.
* Tabs, quick jump and the path bar are not part of it.

**Built**: `places/winicons.rs` (what a folder is, and where each icon is,
read by the places worker with the drives), `row_icon` in
`ui/sidebar.rs`, `looks::sidebar_icons`, `<sidebar places-icons
tree-icons>`, `KnownFolder::Pictures` in `y-core`. How it is:

* The icons are extracted and kept by `ui/looks.rs`, as the catalog's file
  icons are: each on a thread, at each size drawn.
* A row shows its glyph until the icon is there.
* A greyed row dims its name, not its Windows icon.

Live checks:

* Places and Folders: drives, Desktop, Documents, Downloads, Pictures,
  Music, Videos, WSL, plain folders; a favourite and a shelf entry on a
  known folder and on a plain one.
* A folder with a look of its own (a glyph, a colour alone, a file icon).
* Each setting to `glyphs` and back, saved while running.
* Another DPI; light and dark; the selected and the hovered row.

## 6. Tabs, quick jump, the go-to box (built 2026-11-27, live checks pending)

The same icons as the sidebar (§5), chosen by the same code
(`sidebar::folder_icon`): a folder's own look first, then its Windows icon,
the glyph until it is read.

```xml
<tabs icons="windows|glyphs"/>
<quick-jump icons="windows|glyphs"/>
<path-bar icons="windows|glyphs"/>
```

* `windows` by default. `tabs` covers the tab dragged out of the strip.
* The path bar itself draws no folder icon: `<path-bar>` is for the folders
  the go-to box suggests. Those now show a look of their own too (before,
  the plain glyph).
* Quick jump: in the Windows style a row of a folder, a closed tab too, has
  the folder's icon (the tag says where it comes from); a closed window and
  a previous session keep their symbol.
* The places are read when a window opens, its sidebar shown or not.

Live checks: tabs (pinned, idle, dragged, on a drive, a known folder, a
look of its own); quick jump and the go-to box (`Ctrl+L`), the first
opening too; each setting to `glyphs` and back; the sidebar hidden from the
start.
