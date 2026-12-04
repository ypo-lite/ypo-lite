# y-plore-config — plan

The settings app for y-plore: the fourth WinUI 3 config app, after
`y-snap-config`, `y-pop-config` and `y-coustic-config`, on the same stack
(`windows-reactor`, `ui-kit`, `y_core`). It follows
[`docs/design/config-apps.md`](../../../docs/design/config-apps.md), the recipe
for a config app, and copies `y-coustic-config`, its cleanest precedent. What
y-plore does is in `y-plore/docs/`; this file says how the editor is built and in
which order.

Each phase ends with something that builds, passes
`cargo clippy --workspace --all-targets` with no warnings and
`cargo test --workspace`, and can be merged on its own. The user commits and
runs the live checks; a session never launches the app (global rule). This file
is the running progress record: change a row's status in the same change as the
work.

Status: ⬜ todo · 🔨 in progress · ✅ done · 👁 done, verify live

## Where we are

**Designed, 2026-12-04. Nothing is built. Next: Phase 0** (the split, in
y-plore), useful to y-plore on its own before any editor exists.

- **Two files, decided** (the user, 2026-12-04): `y-plore.xml` for the
  settings, which only the editor (or a person) writes, and
  `y-plore-folders.xml` for what concerns a folder, which both programs write
  (D0, all its details decided).
- **D1 and D6 decided** the same day; the rest stands as proposed.
- **Noted for later:** the state file (`y-plore-state.txt`) is to be reviewed
  once the looks have left it (the user).

Why now: y-plore's schema covers most of what it will have. What still moves is
noted per screen: `<keys>` (phase 4, slice 17, a draft) and the display's tiles
(`tiles-plan.md`). Several y-plore decisions already point at this app: choosing
icon files belongs to it, not to y-plore (`icons.md` §1), and it should list the
configured folders that no longer exist (`git-plan.md` G20, `improvements.md`
6).

## How y-plore differs from the other three

Each of these is a fact of today's code.

1. **y-plore watches its own file** (`ui/settings_watch.rs`: a change in the
   folder, the bytes compared, then parsed). A save is applied without any
   message: the editor needs no reload request, only the right path.
2. **y-plore writes `y-plore.xml` itself, as text, one line at a time**, in four
   places: a favourite added or removed (`Ctrl+D`, `favourites::edit_file`), a
   favourite's look (`edit_look`), `<recent keep="0">` from the start page
   (`edit_recent_keep`), and git trust and `<allow>` from its dialog
   (`git::edit_file`). **D0 moves three of them to the folders file; the start
   page's *Stop remembering folders* opens the editor instead (D0.3).**
3. **The file can be anywhere**: `--config <path>`, else next to `y-plore.exe`,
   else `%APPDATA%\Ypo-Lite\y-plore.xml` (`settings::path()`). The state file
   and the new folders file sit next to it.
4. **It is not a tray application**: no tray menu to hold *Settings…*.
5. **The shipped file writes every setting at its default** and a test keeps it
   so (`settings.rs`, `SHIPPED`).
6. **Some of what looks like configuration is state**, in `y-plore-state.txt`:
   the looks of folders that are not favourites, the recent folders, columns,
   each tab's display.
7. **Git trust is security**: a `<folder trust="yes">` lets git run in a
   repository, and an `<allow>` accepts what that repository's own
   configuration asks to run (D8).

## Two files (D0)

| | `y-plore.xml` — the settings | `y-plore-folders.xml` — the folders |
| --- | --- | --- |
| Holds | how y-plore behaves and looks: operations, tabs, start page, session, instance, recent, sidebar, quick jump, path bar, list, file types, marks, icons, colours, every `<git>` attribute and `<state>`, later `<keys>` | what was said about **a given folder**: favourites (with their look and key), the looks of other folders (D0.2), git `<folder>` entries and their `<allow>`s |
| Written by | the editor, or a person; **never by y-plore** | y-plore **and** the editor, each change at once, never a held copy |
| Comments | kept (D1): the shipped file is mostly explanation | a header written by the program; comments a person adds are kept if `Kept` is used (D1), otherwise lost (said in the header) |
| In the editor | the usual model: edit, Save, Undo, Reload | **live**: an action (remove, reorder, trust off) is written at once, through the same library function y-plore uses; Undo writes the reverse |
| Read again by y-plore | when it changes (today's watcher) | when it changes (the same watcher, two files) |

What this gives:

* **No conflict on the settings.** y-plore never writes `y-plore.xml`, so the
  editor holds it as `y-coustic-config` holds `y-coustic.xml`: a Save with no
  surprise. A watch on it remains only for a person editing it by hand
  meanwhile (a banner, D2).
* **No unsaved copy of the folders.** Both programs change the folders file by
  one function, `folders::update(path, |folders| …)`: read, parse, change,
  check that the bytes on disk are still those read, write atomically; if they
  changed, start again. A change is never lost, whoever made the other.
* **The clean-up has one place to look.** Every entry bound to a folder that
  might be gone is in one file, and the clean-up is a list of live removals
  (D6).
* **The format can be the program's**: no "keep each `<folder>` on its own
  line" rule, since no one has to patch it as text; the model and the writer
  write it whole each time.

### D0's details — decided (the user, 2026-12-04)

1. **The name: `y-plore-folders.xml`**, next to `y-plore.xml` (as the state
   file is).
2. **The other folders' looks move to the folders file** (out of
   `y-plore-state.txt`), so that a favourite's look and any other folder's look
   are in one list, visible and cleaned the same way. A look is one entry,
   `<folder path icon color/>`; whether being a favourite is one more attribute
   or a separate list is decided in Phase 0.1. The rest of the state file is to
   be reviewed later (the user).
3. **`recent keep` stays a setting in `y-plore.xml`.** The start page's *Stop
   remembering folders* no longer writes it: it **opens the editor on General**
   (`--screen general`), or the XML with a note while there is no editor. So
   the rule "y-plore never writes `y-plore.xml`" has no exception.
4. **No compatibility layer** (y-plore has no public release yet). y-plore
   reports the old `<favourites>` and `<git><folder>` of `y-plore.xml` as
   *moved to y-plore-folders.xml* and ignores them; y-plore-config offers *Move
   them* (one Save that removes them from the settings and adds them to the
   folders file).
5. **Git trust when the folders file is missing or broken** (proposed, no
   objection): a folders file that cannot be read trusts nothing, as a wrong
   `<folder>` today, and says so; it is never written until it parses again (a
   write starts from what was read).

## What the editor has to cover

One screen per part, in the navigation pane's order. The first seven edit
`y-plore.xml` (Save); the last three edit `y-plore-folders.xml` (live).

| Screen | File | Edits | Notes |
| --- | --- | --- | --- |
| General | settings | `<operations>`, `<instance open>`, `<session restore tree>`, `<recent keep>`; where the files are (Open folder, Edit XML…) | `restore` and `tree` are read at start: said under them; `recent keep` is where the start page's *Stop remembering folders* lands (D0.3) |
| Tabs | settings | `<tabs new-tab close-button icons>`, `<start-page title icon color>` | `new-tab` as `segmented` + a path box; the start page's card disabled with the reason unless `new-tab="start"` |
| Sidebar and navigation | settings | `<sidebar>`, `<quick-jump sources max icons>`, `<path-bar icons>` | the sources as `chip`s; the five *windows / glyphs* choices possibly one table |
| File list | settings | `<list …>`, `<file-types>` | `size` offers the chosen layout's sizes (`Layout::sizes`, `nearest_size`); layout, size and spacing are what a **new** tab starts with; file types disabled with the reason while `icons="windows"` |
| Cut and copy | settings | `<marks>` | two cards; style, then the overrides; a preview per D5 |
| Icons and colours | settings | `<icons>`, `<colors>` | the catalog the other screens pick from; renaming or removing an entry says how many places use it, **in both files** |
| Git | settings | `<git>` attributes, `priority`, the seven `<state>`s | `priority` reorderable |
| Favourites | folders | favourites: path, name, key, icon, colour; order | live; each row says whether its folder is there (D6) |
| Folder looks | folders | the looks of other folders (D0.2) | live; a table: path, icon, colour, folder state, ✕ |
| Git trust | folders | `<folder path trust subfolders show>`, their `<allow>`s | live; D8; folder state per row |
| Missing folders | folders | every entry of the three screens above whose folder is not there | D6: *not found* apart from *cannot be reached*; the user removes, with Undo |

A path of the settings (`new-tab`, an icon file, `program`) is checked as any
value is: a ⚠ on its field. It is not part of the clean-up (D6).

Not in the first version: `<keys>` (until slice 17 is designed), editing
comments, the rest of the state file (recent folders, columns, displays).

## Decisions

**D0** is above. The others, updated for the split:

1. **How `y-plore.xml` is written — decided (the user, 2026-12-04): as the
   other apps.** The model round trip, as y-pop and y-coustic: `Settings` keeps
   comments and unknown content and is written whole by `xml::Writer`. Since
   y-plore no longer patches this file, there is no reason left for text
   patches. Cost: the shipped file's hand layout
   (wrapped attributes, aligned `<icon>` columns) becomes the writer's layout on
   the first Save, comments kept. `Kept` would be at its third copy (y-pop,
   y-coustic, y-plore): see D9. For the folders file, keeping comments is
   optional (D0 table).
2. **`y-plore.xml` changed by hand while the editor has it.** A watch; clean →
   read again with a note; dirty → a banner, *Reload* or *Keep mine*; Save
   checks the bytes first. Rare now, so simple.
3. **No reload request.** y-plore's watcher applies both files. *Saved* says
   *applied by y-plore if it runs*.
4. **Where *Settings…* is in y-plore**: the window menu (the one with *Exit
   y-plore*) and `Ctrl+,`, launching `y-plore-config.exe --config <the path in
   use>` from next to `y-plore.exe`, else opening the XML with a note. Started
   alone, the editor finds the files as y-plore does. Also proposed: *Manage
   favourites…* and *Folder looks…* in the sidebar's menus open the editor on
   that screen (`--screen`), as the start page's *Stop remembering folders*
   does (D0.3).
5. **Pictures without a second painter.** Glyphs are `FontIcon`s in y-plore's
   font, so exact; file icons read by y-plore's library into a PNG; the marks'
   and badges' previews an approximation first, y-plore's own painter later
   (Phase 10, optional).
6. **Missing folders — decided (the user, 2026-12-04).** The clean-up is for
   the entries of `y-plore-folders.xml`, since each is bound to a folder that
   may no longer exist. The editor shows them so they can be deleted, with an
   indication of each folder's state to help decide, because a folder that is
   not there may only be on an external disk that is not plugged in or a
   network drive that does not answer:
   - **there**;
   - **not found**: its drive or share answers, and the folder is not in it;
   - **cannot be reached**: its drive letter is not mounted, its share or WSL
     distribution does not answer within the time limit; said with what was
     tried (*drive E: is not connected*, *\\\\nas\\photos did not answer*).

   The state shows on each row of Favourites, Folder looks and Git trust, and a
   **Missing folders** screen lists every entry that is not *there*, grouped by
   state and by kind (favourite, look, trust), with *Remove* each, a selection
   to remove several, and Undo. Nothing is ever removed on its own, nor offered
   in bulk for *cannot be reached* without the user selecting it. The check
   runs on a worker, never blocks a screen, and can be run again (a drive
   plugged in since).
7. **The state file stays y-plore's**, apart from the looks if D0.2 moves them.
8. **Git trust in the editor.** Shown in full. The editor may turn `trust`,
   `subfolders` and `show` on and off, remove a `<folder>` and remove an
   `<allow>`; it does **not** add an `<allow>` (y-plore's dialog writes it
   from the value the repository really asks for). Adding a trusted folder asks
   for a confirming sentence, as y-plore's dialog does; a path that is not full
   is refused at entry.
9. **Shared code**, lifted rather than copied: `Kept` into `y_core::xml` with
   y-coustic moved onto it (asked first), or a copy and a note; the icon-file
   picker (`y-pop-config`, `y-snap-config` have one each) and a new glyph grid
   picker into `ui-kit`.
10. **The crate, the window, the docs** as `config-apps.md` says. And
    `y-plore/docs/configuration.md` completed for every element and both files
    (today it covers `<git>` and `<marks>`), since the editor's manual links to
    it.
11. **No mockup**, unless wanted for Git trust or Icons and colours.

## Phase overview

| Phase | Delivers | Depends on |
| --- | --- | --- |
| 0 | **y-plore: the split.** The folders file, `folders::update`, y-plore writing only there | D0 |
| 1 | `y_plore::settings`: comments kept, writer, safe save, edits | 0, D1 |
| 2 | y-plore: *Settings…*, `--config`, `ipc` names | 0 |
| 3 | The crate and its shell; both files watched | 1, 2 |
| 4 | General, Tabs, Sidebar and navigation | 3 |
| 5 | File list, Cut and copy | 3 |
| 6 | Icons and colours (with the pickers) | 3 |
| 7 | Git (settings) | 3, 6 |
| 8 | Favourites, Folder looks, Git trust (live) | 0, 3, 6 |
| 9 | Missing folders | 8 |
| 10 | Optional: the row painter in the library, real previews | 5, 7 |
| 11 | Polish, docs, live pass | all |

---

## Phase 0 — Two files, in y-plore

Done before the editor: y-plore stops writing its settings.

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 0.1 | The format | ⬜ | `y-plore-folders.xml`: `<favourites>` (path, name, key, icon, colour), the other looks (D0.2), `<git-trust>` with `<folder>` and `<allow>` as today. Written into `configuration.md` first. |
| 0.2 | `y_plore::folders` | ⬜ | The model, `parse`, `to_xml` (`xml::Writer`), `path()` (next to `y-plore.xml`), and `update(path, change)`: read, parse, change, compare the bytes on disk, write atomically, retry. A file that does not parse is never written (D0.5). Tests: concurrent updates lose nothing; a broken file is left alone. |
| 0.3 | y-plore writes there | ⬜ | `Ctrl+D`, a folder's look (favourite or not), the git dialog: each through `folders::update`. `favourites::add`, `remove`, `set_look`, `git::set_folder`, `remove_folder` (the text patches) are removed. |
| 0.3b | *Stop remembering folders* opens the settings | ⬜ | D0.3: `with_recent_keep` and `edit_recent_keep` are removed; the start page's item calls `open_settings(Screen::General)`: `y-plore-config.exe --config <path> --screen general` from next to `y-plore.exe`, else the XML opened with a note saying to set `<recent keep="0">`. The same `open_settings` serves *Settings…* in Phase 2. |
| 0.4 | y-plore reads there | ⬜ | `Settings` gets the favourites and the git folders from the folders file; the watcher watches both (same folder). The looks leave the state file (D0.2): an old state file's looks are moved into the folders file once, then no longer written there. |
| 0.5 | The old elements | ⬜ | D0.4: `<favourites>` and `<git><folder>` in `y-plore.xml` are reported as moved and ignored; `rsc/y-plore.xml` loses them and their comments point to the new file; a shipped `rsc/y-plore-folders.xml` is not needed (no file is no entry). |
| 0.6 | Docs | ⬜ | `configuration.md` and the user manual: the two files, who writes which. |

**Done when** y-plore runs with no write to `y-plore.xml` anywhere in its code
(a search for the writers finds only the folders file and the state file), and
the user's live check of `Ctrl+D`, a folder look, *Stop remembering folders*
and the git dialog passes.

## Phase 1 — An editable `Settings`

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 1.1 | Where `Kept` lives | ⬜ | D9. |
| 1.2 | Comments and unknown content | ⬜ | File notes, attached comments, list tails, blank lines; unknown attributes kept and still warned; a rejected element kept as a comment of its XML and listed. |
| 1.3 | `to_xml` on `xml::Writer` | ⬜ | The shipped file's attribute order; every setting written as the shipped file does. |
| 1.4 | Golden tests | ⬜ | The shipped file → `Settings` → `to_xml` → `parse`: no warnings, equal values and comments; two saves give identical bytes; unknown and rejected content survives. |
| 1.5 | Safe save | ⬜ | `store::write_atomically` and one `.bak` per run. |
| 1.6 | Edits | ⬜ | Add, remove, move, duplicate for file types, icons, colours, `<state>`s; renaming an icon or colour reports the places using it in both files; ranges and words from the reader. |

## Phase 2 — Talking to y-plore

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 2.1 | `y_plore::ipc` | ⬜ | `CONFIG_EXE`, `CONFIG_INSTANCE`, `CONFIG_TITLE` (`y-plore — Settings`), `is_running`. No reload message. |
| 2.2 | *Settings…* in y-plore | ⬜ | D4, on Phase 0.3b's `open_settings`. |
| 2.3 | The paths | ⬜ | The editor takes `--config` (and `--screen`), else `settings::path()`; the folders file next to it. |

## Phase 3 — The crate and its shell

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 3.1 | Scaffold | ⬜ | Workspace member; `windows`, `windows-reactor`, `y-core`, `ui-kit`, `y-plore` (lib); `build.rs`, `rsc/` (version info only); single instance. Installer and `release.ps1` untouched (the user's call). |
| 3.2 | App state | ⬜ | `ConfigApp` with the settings (held, Save) and the folders (read, never held dirty); `Screen` with eleven variants (seven settings, four folders); a missing settings file starts from the shipped text. |
| 3.3 | Shell | ⬜ | `NavigationView` in two groups (*Settings*, *Folders*), the banner, both paths in the pane footer, placeholders. |
| 3.4 | Action bar | ⬜ | Save, Reload, one-level Undo, on the settings screens; on the folders screens Undo only (the reverse write), and a line *changes are saved at once*. |
| 3.5 | Watching | ⬜ | Both files: the folders file read again on every change (y-plore's `Ctrl+D` shows up at once); the settings file per D2. |
| 3.6 | Prefs and tests | ⬜ | `y-plore-config.ini`; `test_app` and the usual tests, with temp folders. |

## Phase 4 — General, Tabs, Sidebar and navigation

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 4.1 | General | ⬜ | Two switches, `instance` and `restore` as `segmented`, `tree` switch, `recent keep` as `range_input` (0 to the reader's maximum) with *0: none, and those remembered are forgotten at once*; Open folder, Edit XML…. |
| 4.2 | Tabs | ⬜ | `new-tab` + path (⚠ when gone), `close-button`, `icons`; the start page card (icon and colour pickers from Phase 6, combos until then). |
| 4.3 | Sidebar and navigation | ⬜ | Tree reveal (local, network), `tree-max-folders` (0 = no limit), dot folders; quick-jump chips and `max`; the five icon styles. |

## Phase 5 — File list, Cut and copy

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 5.1 | List | ⬜ | Icons, folder colour, program icons; layout, size and spacing for a new tab. |
| 5.2 | File types | ⬜ | Table ↑ ↓ ✕; a duplicate extension marked (*the first line wins*); `*` last. |
| 5.3 | Cut and copy | ⬜ | Two cards; style, then the overrides; preview per D5. |

## Phase 6 — Icons and colours

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 6.1 | Colours | ⬜ | Name, one value or light + dark, swatches and an inline `ColorPicker`; reset to the 8 defaults with Undo. |
| 6.2 | Icons | ⬜ | Name, picture, *glyph* or *file*; a glyph grid picker or the code typed; a file with *Browse…* and its index chosen among its icons; reset to the 25 defaults with Undo. |
| 6.3 | Pickers by name | ⬜ | For Tabs, File list, Git, Favourites, Folder looks. |

## Phase 7 — Git (settings)

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 7.1 | Running | ⬜ | `enabled`, `program` (*Browse…*, ⚠ when not full or not there), `engine`, `timeout`, `ignored`. |
| 7.2 | Where it shows, badges | ⬜ | `view`, `overlay`, `column`, `status-text`, `name-color`, `folders`, `show-deleted`, `deleted-fade`, `badge-size`, `badge-edge`, `folder-badge`. |
| 7.3 | States | ⬜ | Seven rows: shape (or the one `shape`), icon, colour, show; `priority` reorderable. |

## Phase 8 — The folders screens (live)

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 8.1 | Favourites | ⬜ | Path (folder dialog), name, key (`key_field`, `KeyRules` from `favourites::Keys`; the implied `Alt+1`…`Alt+9` greyed; a key used twice marked), icon, colour; ↑ ↓ ✕, Add. Each change one `folders::update`. |
| 8.2 | Folder looks | ⬜ | D0.2: path, icon, colour, ✕. |
| 8.3 | Git trust | ⬜ | D8: path, trust (yes, no, as above), subfolders, show, *N allowed* opening the `<allow>`s with ✕ each. |
| 8.4 | Undo | ⬜ | The reverse change through `update`, one level, refused with a note if the entry changed since. |

## Phase 9 — Missing folders

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 9.1 | The check | ⬜ | In the library, no window: each path of `y-plore-folders.xml` gets *there*, *not found* or *cannot be reached* with the reason (drive letter not mounted, share or WSL not answering within the limit, access refused). The root (drive, share) is tried first and once per root, so a missing disk is one wait, not one per entry. Pure parts tested (the root of a path, the verdict from what was tried); the disk part with a temp folder. |
| 9.2 | The state on the rows | ⬜ | Favourites, Folder looks, Git trust: a state column (nothing shown when *there*; ⚠ *not found*; a distinct mark *cannot be reached*, the reason as tooltip). Filled as the worker answers; *Check again*. |
| 9.3 | Missing folders screen | ⬜ | D6: every entry not *there*, grouped by state, then by kind; *Remove* per row, a selection for several (*cannot be reached* never preselected), one Undo for the last removal. Each removal one `folders::update`. |

## Phase 10 — Optional: real previews

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 10.1 | A row's painter in the library | ⬜ | The mark and the git badge drawn by y-plore's own code into a PNG, as `y_coustic::paint::render_png`. |

## Phase 11 — Polish, docs and the live pass

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 11.1 | Problem markers | ⬜ | Every warning of either reader on its row. |
| 11.2 | Keyboard paths | ⬜ | Every action a real control. |
| 11.3 | Docs | ⬜ | The crate's README, user manual, `development.md`, `ui-checklist.md`; y-plore's README and manual get a *Settings* section; `configuration.md` complete; the roadmap. |
| 11.4 | Live pass | ⬜ | With the user: a change on each screen, Save, y-plore applies it; `Ctrl+D` and the git dialog in y-plore while the editor shows Favourites and Git trust; a removal in the editor while y-plore runs. |

## Changes outside the new crate

| Phase | Crate | Change |
| --- | --- | --- |
| 0 | `y-plore` | the folders file; three writers move there, *Stop remembering folders* opens the settings; the text patches removed; the watcher reads both; the looks out of the state file (D0.2) |
| 1 | `y-plore` (lib) | the settings keep comments; writer; safe save; edits |
| 1 | `y-core`, `y-coustic` | only if D9 lifts `Kept` (asked first) |
| 2 | `y-plore` | `ipc`; *Settings…*; `--screen` entries in the sidebar's menus |
| 6 | `ui-kit` | the glyph grid picker; the icon-file picker if lifted |
| 3 | root `Cargo.toml` | the new workspace member |

## Risks

* **Phase 0 changes y-plore's behaviour** in four user actions and in what it
  reads. Its tests move with it; the user's live check of `Ctrl+D`, a look, *Stop
  remembering* and the git dialog is the gate, before the editor builds on it.
* **Two writers on the folders file**: `update`'s compare-and-retry is the guard,
  tested with two writers in a test; the live pass tries it on purpose.
* **The settings' round trip**, as for the others. Phase 1, tested on the
  shipped file.
* **The first Save changes the layout** of a hand-formatted `y-plore.xml` (D1).
  Said in the user manual and in the first Save's status line.
* **Git trust edited by mistake** (D8): the confirming sentence, and Undo.
* **The schema still moves** (`<keys>`, tiles): each new setting goes into the
  shipped file (the test demands it) and this plan's table in the same change.
