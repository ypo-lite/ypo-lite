# y-plore: noted improvements

Ideas to take up later. Improvement 2 (display modes) and 5 (dual pane) are built: [`../design/display-views.md`](../design/display-views.md), [`../design/dual-pane.md`](../design/dual-pane.md); 3 and 4 are in [`display-later.md`](display-later.md). **None is specified or planned yet**: each needs what
its "The analysis should say" or "Before building" says. Noted by the user on
2026-11-26. "Decided" is what the user said; "What is known" and the open
questions are input to the work, not decisions.

**Rule for all of them (user): y-plore never changes how a folder is displayed
by itself.** Explorer switches to thumbnails when it finds many images in a
folder; we do not want that. How a folder shows is the user's choice only.

## 1. Show which files and folders are hidden

When hidden files and folders are displayed, they should **look hidden**.
Explorer draws their icon faded.

* Today the list shows them like the others once `Ctrl+H` is on (the status
  line only says that hidden files are shown). The go-to box already dims the
  names of hidden folders in its suggestions.
* To check: the list view's *cut* item state (`LVIS_CUT`) draws an icon
  blended, which in an owner-data list would be answered per row
  (`LVM_SETCALLBACKMASK`). Not tried here; verify it in light and dark.

Before building:

* Faded icon only, or the text dimmed too?
* Does it cover system entries too (`Ctrl+H` shows both)?
* Other places: tabs, the sidebar and the folder tree. The tree always leaves
  Windows-hidden folders out of its listings, but shows one that is on the way
  to the current folder or was opened by hand. Dot folders shown by
  `tree-dot-folders="show"` are not hidden for Windows unless they carry the
  attribute.
* How it looks beside a **cut** file (to be moved), which Explorer also draws
  faded.

## 3. Image thumbnails in the list

With a **big icon** display (2), an image would show a **thumbnail** of itself.
**Needs analysis and a specification before any implementation work.**

Decided (user):

* The idea is **thumbnails in the listing, not a "peek" feature**.
* A **preview pane is not part of this idea**. Whether we would ever want one
  is not clear: it would use more RAM and need more crates.

What is known (from general knowledge of the formats and of Windows; none of
it tried or measured here):

* **JPEG** helps: many files, camera photos especially, carry a small
  thumbnail in their EXIF data, readable without decoding the image; and the
  format can be decoded directly at a reduced size (1/2, 1/4, 1/8). An
  embedded thumbnail may be too small for the larger icon sizes.
* **PNG** usually has no embedded thumbnail: the whole image has to be
  decoded to scale it down, which is more work and, unless it is scaled row by
  row, needs memory for the full image.
* Windows Imaging Component decodes both and is part of Windows. To check:
  how far it does each of the points above, what it loads into our process,
  and whether any new crate is needed.
* The main design has a rule this changes: *`y-plore` never opens a file to
  show it*; reading file contents is an explicit, asynchronous, cancellable
  feature. Choosing a display with thumbnails could be that explicit choice,
  and the design should then say so. It also rules out the shell's thumbnail
  providers (`IThumbnailProvider`: "Never"), which run other programs' code
  in our process. It allows an optional single-file preview pane (also in
  phase 8).

The analysis should say:

* The formats (JPEG first?), and what shows for the others.
* In which modes and from what icon size.
* What decodes them, in our process or a helper: decoders read untrusted
  files, and what they load stays in memory.
* What it costs (memory, CPU, disk), the size limits, whether only visible
  rows are read, how reading is cancelled, and the cache (in memory only, or
  on disk).
* The EXIF orientation, and an embedded thumbnail that no longer matches an
  edited image.
* Slow places (network, WSL) and files that are only online (cloud sync),
  which reading would download.

## 4. Grouping in big folders

In a big folder, **grouping** the entries in sections would make files easier
to find. Explorer does it for *Downloads*, by date ranges (today, last week,
and so on). **Needs more analysis and specification.**

Decided (user): grouping is **the user's decision**; nothing is guessed.

What is known:

* The listing already has what grouping by name, type, size or date needs:
  nothing more to read from disk.
* Sorting and type-to-filter work on one shown order (`Listing`); sections
  have to work with both.
* To check: whether a virtual list view can show native groups, or the
  headings have to be rows of our own that we draw.

The analysis should say:

* What to group by, and the ranges (for dates: which, in which time zone,
  where a week starts).
* How the user turns it on: for the tab, as part of a folder's stored
  preference (2), or by a rule they set for some folders.
* Whether sections can be folded, and how selection, keyboard moves and
  type-ahead cross them.
* Whether it exists in every display mode (2).
* Its cost on very large folders (100 000 entries).

## 6. Config tool: folders that no longer exist

Noted by the user on 2026-11-28 (`design/git.md`, G20). The configuration holds
folder paths (git trust entries, favourites and others) that may stop
existing. The future config tool should **list the ones that no longer
exist**, to help clean them up.

What is known:

* As for the stored preferences of (2): a drive taken out, or a share or WSL
  distribution that does not answer, is **not** known to be gone. The tool
  should tell "gone" from "not reachable now" and let the user decide.
* y-plore itself removes no entry on its own.
* A git trust entry left behind **still grants trust** to whatever is later
  put at that path, which is one more reason to list it.

Before building:

* Which paths are covered (settings, and what the state file keeps).
* Whether y-plore should treat a trust entry whose folder was gone and came
  back differently.
