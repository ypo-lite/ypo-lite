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

**Phases 0, 1 and 2 built 2026-12-04**, in y-plore: the split, an editable
`Settings` (comments kept, the writer, safe save, edits), and what y-plore
and the editor share (`ipc`, *Settings…*, `Ctrl+,`); tests and clippy pass. Phase 0's live check is partly done (the user's: the first
start wrote the folders file; Ctrl+D, a look, the git dialog and *Stop
remembering folders* remain). Phase 1 has no live check: its golden tests
are the check. Phase 2's live check is the user's (row 2.2). **Phase 3 built
2026-12-04**: the `y-plore-config` crate, its shell (two navigation groups,
banner, bar, both paths), the D2 handling of a hand edit, both files watched,
the placeholders; 14 tests. Its live check is the user's (`ui-checklist.md`,
Shell). **Phase 4 built the same day**: General, Tabs, and Sidebar and
navigation edit their settings (`edit.rs`, `simple.rs`); 20 tests; live check
the user's (`ui-checklist.md`, General, Tabs, Sidebar). **Phase 5 built the same
day**: File list and Cut and copy (`list_view.rs`, `marks_view.rs`), and the
bar's one-level Undo; 28 tests; live check the user's (`ui-checklist.md`, File
list, Cut and copy). **Phase 6 built the same day**: Icons and colours
(`catalog_view.rs`), the pickers by name on Tabs and File list (`pickers.rs`),
file icons read in the background (`file_icons.rs`), the glyph grid in
`ui-kit` over `y_core::font`; 36 tests; live check the user's
(`ui-checklist.md`, Icons and colours, Pickers by name). **Phase 7 built the
same day**: Git (`git_view.rs`); 39 tests; live check the user's
(`ui-checklist.md`, Git). Every settings screen is built. **Phase 8 built the
same day**: Favourites, Folder looks, Git trust, written at once with Undo
(`folders_view.rs`, `folders_edit.rs`, `favourite_key.rs`); y-plore's shortcut
table moved into its library (`y_plore::shortcuts`) to judge a favourite's key;
46 tests; live check the user's (`ui-checklist.md`, Favourites, Folder looks,
Git trust). The three screens reworked as lists of lines that open on a click
(the user, 2026-12-05). **Phase 9 built 2026-12-05**: the check in the library
(`y_plore::folders::check`), the marks on the lines, the Missing folders screen;
every screen exists, the placeholders are gone; 50 tests; live check the
user's (`ui-checklist.md`, Missing folders). **Phase 11 built 2026-12-05**,
but its live pass (11.4), which is the user's: problem markers (`problems.rs`
over `y_plore::settings::problems`), the keyboard audit, the docs (y-plore's
`configuration.md` complete, a README for y-plore); 53 tests. **Left: 11.4**,
the live pass, and Phase 10 (real previews), optional.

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
9. **Shared code**, lifted rather than copied: `Kept`'s pieces into
   `y_core::xml::kept` with y-coustic moved onto it (**decided** by the user,
   2026-12-04, built); the icon-file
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
| 0.1 | The format | ✅ | `y-plore-folders.xml`: `<favourites>` (path, name, key, icon, colour), the other looks (D0.2), `<git-trust>` with `<folder>` and `<allow>` as today. Written into `configuration.md` first. **As built:** two lists, `<favourites>` (a favourite keeps its look on its line) and `<looks>` (the other folders'), then `<git-trust>`; root `<y-plore-folders>`, a header comment saying who writes it. |
| 0.2 | `y_plore::folders` | ✅ | The model, `parse`, `to_xml` (`xml::Writer`), `path()` (next to `y-plore.xml`), and `update(path, change)`: read, parse, change, compare the bytes on disk, write atomically, retry. A file that does not parse is never written (D0.5). Tests: concurrent updates lose nothing; a broken file is left alone. **As built:** `src/folders.rs` (`Folders`, `parse`, `to_xml`, `load_from`, `path`, `update`), 8 tests in `src/folders/tests.rs`: round trip and the same bytes twice; a second writer between the read and the write (its change kept); a file with a mistake, or not parsing, left alone. **Stricter than planned:** `update` refuses a file with *any* warning, not only one that does not parse (rewriting would drop what could not be read, and a wrong trust entry would lose its `<allow>`s); the error says what to fix. What would be written is parsed back and must equal the model. The edits are methods: `add_favourite` (takes the folder's look from `<looks>`), `remove_favourite` (gives it back: a folder keeps its look), `set_look`, `change_trust` (all or none). |
| 0.3 | y-plore writes there | 👁 | `Ctrl+D`, a folder's look (favourite or not), the git dialog: each through `folders::update`. `favourites::add`, `remove`, `set_look`, `git::set_folder`, `remove_folder` (the text patches) are removed. **As built:** `ui/app/side.rs` (`toggle_favourite`, `on_look_chosen`: every look now goes to the file, a non-favourite's too; the window shows it at once), `ui/app/git.rs` (`git_write`); `settings::git::apply` replaces the text patches; `favourites.rs` lost its text functions and gained `Keys::text` (any key written so that it reads back). **Live check:** `Ctrl+D` on and off; a look on a favourite and on another folder, then the default look; trusting a repository, *show by default*, *remove trust*. |
| 0.3b | *Stop remembering folders* opens the settings | 👁 | D0.3: `with_recent_keep` and `edit_recent_keep` are removed; the start page's item calls `open_settings(Screen::General)`: `y-plore-config.exe --config <path> --screen general` from next to `y-plore.exe`, else the XML opened with a note saying to set `<recent keep="0">`. The same `open_settings` serves *Settings…* in Phase 2. **As built:** `ui/settings_app.rs` (`open(Screen, hint)`, `CONFIG_EXE`; Phase 2 moves the name to `ipc`); the menu item reads *Stop remembering folders…*; nothing is forgotten until `<recent keep="0">` is saved. Without the app: the XML opens (or its folder, if there is no file), with the note in the status bar. **Live check:** the item, with no `y-plore-config.exe` next to `y-plore.exe`. |
| 0.4 | y-plore reads there | 👁 | `Settings` gets the favourites and the git folders from the folders file; the watcher watches both (same folder). The looks leave the state file (D0.2): an old state file's looks are moved into the folders file once, then no longer written there. **As built:** `Settings::load`, `load_from`, `parse_both` read both files; `Settings` gained `looks`; `settings_watch` compares both files' bytes and posts one result; `toplevel` takes the looks from the settings (`set_folder_looks`) and writes none to the state file. A folders file that does not parse gives no favourite, look or trust, and says so (D0.5). A one-time move of the old entries into the folders file was built, run once by the user (2026-12-04), then **removed at the user's request**: no code reads the old places any more. The state file no longer has `look` lines (an old one's are skipped as unknown lines). |
| 0.5 | The old elements | 👁 | D0.4: `<favourites>` and `<git><folder>` in `y-plore.xml` are reported as moved and ignored; `rsc/y-plore.xml` loses them and their comments point to the new file; a shipped `rsc/y-plore-folders.xml` is not needed (no file is no entry). **As built:** one warning for `<favourites>`, one for all the `<folder>`s of a `<git>`; `rsc/y-plore.xml`'s header says who writes which file. **By hand, once checked:** remove `<favourites>` and the `<folder>`s of `<git>` from your `y-plore.xml` to silence the warnings. |
| 0.6 | Docs | ✅ | `configuration.md` and the user manual: the two files, who writes which. **As built:** `configuration.md` ("Two files", and "`y-plore-folders.xml`" with `<favourites>`, `<looks>`, `<git-trust>`), the user manual (where trust is kept, the troubleshooting row); the docs' examples test reads a folders example as that file. |

**Done when** y-plore runs with no write to `y-plore.xml` anywhere in its code
(a search for the writers finds only the folders file and the state file), and
the user's live check of `Ctrl+D`, a folder look, *Stop remembering folders*
and the git dialog passes.

## Phase 1 — An editable `Settings`

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 1.1 | Where `Kept` lives | ✅ | D9. **As built (the user chose to lift it):** the pieces are `y_core::xml::kept` (`Note`, `Part`, `Section`, `walk`, `notes_of`, `inner_notes`, `element_xml`, `open_entry`, `write_extra`, `write_notes`), with a doc example; y-coustic's `kept.rs` keeps only its shape (`Kept`, `GroupPart`) and re-exports them, its reader uses `kept::walk`; its 141 tests pass unchanged. **Found on the way, fixed in `y_core::xml`:** a comment opened by `<!--` alone on its line lost the extra indentation of its later lines (the first line did not count in the shared indentation); y-pop and y-coustic had it too. Test `a_comment_opened_alone_keeps_the_step_of_its_later_lines`. **Live check for y-coustic:** a Save in y-coustic-config looks as before, a comment with indented lines keeping them. |
| 1.2 | Comments and unknown content | ✅ | File notes, attached comments, list tails, blank lines; unknown attributes kept and still warned; a rejected element kept as a comment of its XML and listed. **As built:** `settings/kept.rs` (`Kept` in `Loaded`, **not** in `Settings`: the running y-plore never writes the file, so its windows do not carry the comments); `keep()` in `settings.rs` for the root (an unknown section, a second copy, a `<favourites>` that moved: a comment); the list readers (`<icons>`, `<colors>`, `<file-types>`, `<marks>`, `<git>`'s `<state>`s and old `<folder>`s) on `kept::walk`. **Simplification:** `<mark>`s and `<state>`s are written in a fixed order (cut then copy; the states' order of urgency), each with its comments. |
| 1.3 | `to_xml` on `xml::Writer` | ✅ | The shipped file's attribute order; every setting written as the shipped file does. **As built:** `settings/write.rs`. The attributes the shipped file writes are always written; the rest of `<git>` only when not the default; a `<state>` if the file had it or it changes something; a `<mark>` as the ready-made style it differs least from plus its changes. An enum's word is found by asking the reader which word gives the value (`word()`): one table of words. The shipped file's hand wrapping and aligned columns become plain on the first Save (D1's known cost). |
| 1.4 | Golden tests | ✅ | The shipped file → `Settings` → `to_xml` → `parse`: no warnings, equal values and comments; two saves give identical bytes; unknown and rejected content survives. **As built:** `settings/write/tests.rs`: the shipped file (values, every comment, `Kept` equal, the blank lines, a comment's inner indentation); two saves, same bytes (shipped, empty, every setting changed); every setting away from its default; what y-plore does not read or cannot use. |
| 1.5 | Safe save | ✅ | `store::write_atomically` and one `.bak` per run. **As built:** `settings::save` (`y-plore.xml.bak` on the first save of a process, as y-coustic), tested. |
| 1.6 | Edits | ✅ | Add, remove, move, duplicate for file types, icons, colours, `<state>`s; renaming an icon or colour reports the places using it in both files; ranges and words from the reader. **As built:** `settings/edit.rs`: `Draft` (settings + kept, `From<Loaded>`, `to_xml`, `save`); insert, remove, move, duplicate for `List::{FileTypes, Icons, Colors}` (a copy gets a free name, `star 2`; a file type's copy starts with no extension); `set_state` (the default one removes the `<state>`); `rename_icon`/`rename_color` change the entry only, `uses_of_icon`/`uses_of_color` list the places in both files. Ranges shared with the readers: `QUICK_JUMP_MAX`, `GIT_TIMEOUT`, `MARK_OPACITY`; words: `SHAPE_WORDS`, `STATE_WORDS`. Whether a rename also changes the uses is for Phase 6 (the screen) to decide. |

## Phase 2 — Talking to y-plore

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 2.1 | `y_plore::ipc` | ✅ | `CONFIG_EXE`, `CONFIG_INSTANCE`, `CONFIG_TITLE` (`y-plore — Settings`), `is_running`. No reload message. **As built:** `src/ipc.rs`, with `CLASS` (y-plore's window class, moved from `ui::toplevel`, which now takes it from here): `is_running` looks for a window of it, as y-plore has no mutex. `Screen` (the eleven, `word`, `parse`, `is_folders`) is here too, so `--screen` has one table. |
| 2.2 | *Settings…* in y-plore | 👁 | D4, on Phase 0.3b's `open_settings`. **As built:** *Settings…* `Ctrl+,` in the window menu, above *Exit y-plore* (`SC_SETTINGS`); `Shortcut::Settings` (`Ctrl+,`, tested); *Manage favourites…* and *Manage folder looks…* at the end of a place's menu in the sidebar (`--screen favourites`, `looks`); all through `App::open_settings`, the status bar saying what happened. Without the app, `settings_app::open` opens the file the screen edits (`y-plore-folders.xml` for the folders screens). User manual: a *Settings* section. **Live check:** each of the four entries with no `y-plore-config.exe`: the right file opens, the status bar says so. |
| 2.3 | The paths | ✅ | The editor takes `--config` (and `--screen`), else `settings::path()`; the folders file next to it. **As built:** `ipc::ConfigArgs` (`parse`, `files`), tested; the editor calls it in Phase 3. |

## Phase 3 — The crate and its shell

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 3.1 | Scaffold | 👁 | Workspace member; `windows`, `windows-reactor`, `y-core`, `ui-kit`, `y-plore` (lib); `build.rs`, `rsc/` (version info only); single instance. Installer and `release.ps1` untouched (the user's call). **As built:** no `.ico` in `rsc/` (version info only, as `config-apps.md` says). `y_plore::settings::DEFAULT_XML` added for a missing file. |
| 3.2 | App state | ✅ | `ConfigApp` with the settings (held, Save) and the folders (read, never held dirty); `Screen` with eleven variants (seven settings, four folders); a missing settings file starts from the shipped text. **As built:** the `Screen` is `y_plore::ipc::Screen` itself (one table with `--screen`); titles, symbols and ledes in `screens.rs`. The settings come from `Settings::parse` alone, so the cross-file checks (a favourite's icon missing from the catalog) are not in the banner yet: with the problem markers (Phase 11). |
| 3.3 | Shell | 👁 | `NavigationView` in two groups (*Settings*, *Folders*), the banner, both paths in the pane footer, placeholders. **As built:** a group is an expanded parent that does not select (no header item in `windows-reactor`), as in `y-pop-config`. General already has *Open folder* and *Edit XML…*. |
| 3.4 | Action bar | 👁 | Save, Reload, one-level Undo, on the settings screens; on the folders screens Undo only (the reverse write), and a line *changes are saved at once*. **As built:** one bar on every screen (Save stays, since settings changed on another screen can be saved from anywhere); on a folders screen the status says changes are written at once. **Undo is not wired yet:** nothing removes anything before Phase 5 (file types); the folders' reverse write comes with Phase 8's first edit. **Wired in Phase 5** for the settings: a file type removed, a mark set to a ready-made style over its own parts. |
| 3.5 | Watching | 👁 | Both files: the folders file read again on every change (y-plore's `Ctrl+D` shows up at once); the settings file per D2. **As built:** `watch.rs` polls the two files' size and write time every 500 ms on the thread pool; the bytes decide. D2: clean → read again (*read again* in the status); dirty → the bar offers *Reload* or *Keep mine*, and Save refuses while the disk differs from what was read. A second launch brings the window forward but does not change its screen (noted in `development.md`). |
| 3.6 | Prefs and tests | ✅ | `y-plore-config.ini`; `test_app` and the usual tests, with temp folders. **As built:** 14 tests (a missing file, two saves equal, not XML, folders read again, the hand edit cases, reload, status, screen from `--screen` or prefs, navigation, prefs, watch). |

## Phase 4 — General, Tabs, Sidebar and navigation

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 4.1 | General | 👁 | Two switches, `instance` and `restore` as `segmented`, `tree` switch, `recent keep` as `range_input` (0 to the reader's maximum) with *0: none, and those remembered are forgotten at once*; Open folder, Edit XML…. **As built:** *recent keep* goes 0 to 1000: `RECENT_KEEP` (and `TREE_MAX_FOLDERS`, 0 to 10000) added to the library, and the reader now refuses a value beyond it with a warning, so the editor and y-plore agree. Grouped in *Deleting*, *Starting*, *Recent folders*, *The file*. |
| 4.2 | Tabs | 👁 | `new-tab` + path (⚠ when gone), `close-button`, `icons`; the start page card (icon and colour pickers from Phase 6, combos until then). **As built:** *A folder* starts at the user's folder and keeps a folder typed through a change of kind; the ⚠ says a new tab then opens in the user's folder. The start page's three fields are disabled with the reason unless *Start page* is chosen; icon and colour are combos of the catalog's names until Phase 6. |
| 4.3 | Sidebar and navigation | 👁 | Tree reveal (local, network), `tree-max-folders` (0 = no limit), dot folders; quick-jump chips and `max`; the five icon styles. **As built:** four of the five icon styles here (places, tree, quick jump, path bar), the tabs' on Tabs where they belong; the six sources as chips, any may be off (the reader takes none). `tree-max-folders` slides by 10. |

## Phase 5 — File list, Cut and copy

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 5.1 | List | 👁 | Icons, folder colour, program icons; layout, size and spacing for a new tab. **As built:** `list_view.rs`; the folder colour is greyed with Windows icons; the sizes offered are the chosen layout's (`Layout::sizes`), a size the layout has not becomes the nearest (`Display::set_size`). |
| 5.2 | File types | 👁 | Table ↑ ↓ ✕; a duplicate extension marked (*the first line wins*); `*` last. **As built:** edits through the library's `Draft` (`insert_file_type`, `remove_entry`, `move_entry`), so a line's comment moves and goes with it; ✕ offers Undo. Each line says under it what y-plore would do: a word that is not an extension (left out), an extension of an earlier line (*line N*, which counts), no extension or no look (skipped). *`*` last* as: a new line goes before the `*` line; moving is free (the `*` line's place changes nothing in y-plore). The box being typed keeps its text (`ConfigApp::typing`), since the model holds the extensions read from it. Greyed with the reason while the list uses Windows icons. Icon and colour are catalog combos until Phase 6.3. |
| 5.3 | Cut and copy | 👁 | Two cards; style, then the overrides; preview per D5. **As built:** `marks_view.rs`; *Start from* lights the ready-made style the mark is exactly (an Explorer copy is also *none*: *Explorer* lights); choosing one over your own parts offers Undo. The parts: bar and its colour (greyed with no bar), fill, opacity (greyed with no fill), name colour, icon. The preview is WinUI's: a dashed or dotted bar as short bars, the catalog colour of the current theme, the accent WinUI's. |

## Phase 6 — Icons and colours

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 6.1 | Colours | 👁 | Name, one value or light + dark, swatches and an inline `ColorPicker`; reset to the 8 defaults with Undo. **As built:** two swatches per row (light, dark), each opening the picker under the row: it changes the colour as it moves, Cancel puts back the colour as it was, *Use for both themes* makes one value (the writer then writes `value=`). ↑ ↓ ✕ (Undo), *Add a colour* (grey, a free name), *Put back the 8 colours* (Undo, the library's `Draft::reset_list`). |
| 6.2 | Icons | 👁 | Name, picture, *glyph* or *file*; a glyph grid picker or the code typed; a file with *Browse…* and its index chosen among its icons; reset to the 25 defaults with Undo. **As built:** the glyph grid is `ui-kit`'s (`glyphs.rs`), over the font's own list asked of GDI (`y_core::font::has_glyphs`: 1574 glyphs in Segoe Fluent Icons), a page of 120 at a time; the file's sources: *Browse…*, imageres, shell32, ddores; its icons and their count read on the thread pool (`file_icons.rs`), a page of 60. Each entry says where its name is used (both files) and what y-plore would say (`name_problem`, `glyph_of`: the reader's rules, now public). **Rename and removal do not change the uses** (decided here, as plan 1.6 left it to this phase): the names used that no entry has are listed above each table (`Draft::unknown_icons`, `unknown_colors`, added to the library). **Not lifted:** the icon-file pickers of y-pop-config and y-snap-config stay theirs (each is bound to its app's model). **Limit:** a glyph cannot be coloured in this `windows-reactor` (no foreground on `FontIcon`): a swatch goes beside it. |
| 6.3 | Pickers by name | 👁 | For Tabs, File list, Git, Favourites, Folder looks. **As built:** `pickers.rs`: a field button with the picture and the name (⚠ for a name the catalog has not), opening a grid of the catalog's entries under the field, *None* first; choosing closes it. On Tabs (start page) and File list (folder colour, file types); Git and the folders screens use it in Phases 7 and 8. The marks keep their combos (they also offer *Accent*). |

## Phase 7 — Git (settings)

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 7.1 | Running | 👁 | `enabled`, `program` (*Browse…*, ⚠ when not full or not there), `engine`, `timeout`, `ignored`. **As built:** `git_view.rs`; the program is kept as the reader keeps it (trimmed, `/` as `\`), the box keeps what is typed; *not full* from the library's `is_full_path` (made public), *not there* looked at only for a drive path (a share could hang the window). A note says git runs nowhere without Git trust. |
| 7.2 | Where it shows, badges | 👁 | `view`, `overlay`, `column`, `status-text`, `name-color`, `folders`, `show-deleted`, `deleted-fade`, `badge-size`, `badge-edge`, `folder-badge`. **As built:** the deleted rows' fading shows only with the rows, the badge's three settings only with badges. No preview: the badges are y-plore's painting (Phase 10). |
| 7.3 | States | 👁 | Seven rows: shape (or the one `shape`), icon, colour, show; `priority` reorderable. **As built:** the rows *are* the order of urgency, ↑ ↓ on each; the shape a combo (*As all: …*, the ten, *Nothing*), the icon and colour the pickers by name of Phase 6.3 (an icon replaces the shape: one `symbol` in the model); each change through `Draft::set_state`, so a state back to its default loses its `<state>`. |

## The Keys screen (y-plore's keys plan, step 7)

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| K.1 | Keys | 👁 | `<keys>` (y-plore's `docs/design/keys-plan.md`), decided with the user 2026-12-05: each key a field (click: change, ✕: remove), *Add a key…*, ↺ back to the own keys; a key another action has is **taken**, warned first; the actions **by group**. **As built:** `keys_view.rs` (`GROUPS` with the screen's words, `key_problem`, the dialog `KeysUi`/`KeysMsg` on `favourite_key`'s rules); `Edit::{SetKey, RemoveKey, ResetKeys}` over the library's `Draft::{key_table, set_action_keys, reset_action_keys}` (a key given is taken from any other `<key>`; an action back to its defaults loses its `<key>`); all three undo. `Screen::Keys` (`--screen keys`) in `y_plore::ipc`; `<keys>` problems mapped there. The favourites' key check now uses the keys being edited. |

## Phase 8 — The folders screens (live)

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 8.1 | Favourites | 👁 | Path (folder dialog), name, key (`key_field`, `KeyRules` from `favourites::Keys`; the implied `Alt+1`…`Alt+9` greyed; a key used twice marked), icon, colour; ↑ ↓ ✕, Add. Each change one `folders::update`. **As built:** `folders_view.rs`, each change a `FolderEdit` naming its row by path (`folders_edit.rs`), written at once and the file read again. The key in a dialog (`favourite_key.rs`, as y-coustic-config's): Ctrl, Alt, Shift and any key; what y-plore would refuse said under it by y-plore's own table, **moved into the library** for this (`y_plore::shortcuts`: `decide`, `favourite_keys`; the window keeps the keys held), plus a key without Ctrl or Alt (typing would trigger it). A favourite renamed by its folder follows a new folder; removed, its look goes to `<looks>` (the library's rule). **Reworked after review (the user, 2026-12-05):** a list of previews (picture, colour dot, name, folder, key) with ↑ ↓ ✕ on the line, a click opening that favourite's fields under it (one at a time), so the list stays readable; Phase 9's red mark goes on the preview. |
| 8.2 | Folder looks | 👁 | D0.2: path, icon, colour, ✕. **As built:** plus *Give a folder a look…* (the folder dialog; the catalog's first icon to start with, a look needing one); neither icon nor colour removes the look. A folder that is a favourite is refused (its look is there). **Reworked as Favourites (the user, 2026-12-05):** a line per look (icon, colour dot, name, folder, ✕), its fields open under it on a click. |
| 8.3 | Git trust | 👁 | D8: path, trust (yes, no, as above), subfolders, show, *N allowed* opening the `<allow>`s with ✕ each. **As built:** plus *Trust a folder…*; adding trust or setting *Yes* waits for the question (y-plore's sentence, Cancel first, *every folder under it* for a new one); taking trust away is written at once. The path is not editable (a new entry is a new decision). **Reworked as Favourites (the user, 2026-12-05):** a line per entry (check, cross or folder; name, folder; a summary *Git may run · and under it · shown · 2 accepted*; ✕), its three fields and its accepted settings open under it on a click. |
| 8.4 | Undo | 👁 | The reverse change through `update`, one level, refused with a note if the entry changed since. **As built:** every folders change can be undone (one level, shared with the settings' Undo: the last edit's); the file before and after are kept and *before* written back only while the file says *after* — the **whole file**, not the entry (simpler; refuses after any change by y-plore). A typed name's writes merge into one Undo. A file with a warning is never written (`update`'s rule): the screens grey and say so. |

## Phase 9 — Missing folders

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 9.1 | The check | 👁 | In the library, no window: each path of `y-plore-folders.xml` gets *there*, *not found* or *cannot be reached* with the reason (drive letter not mounted, share or WSL not answering within the limit, access refused). The root (drive, share) is tried first and once per root, so a missing disk is one wait, not one per entry. Pure parts tested (the root of a path, the verdict from what was tried); the disk part with a temp folder. **As built:** `y-plore/src/folders/check.rs`, `check(paths, limit)`: a thread per root (a hung share is left to Windows, the answer is *did not answer within N s*), the limit again for its folders; a file where the folder was is *not found*. The app gives 5 s. |
| 9.2 | The state on the rows | 👁 | Favourites, Folder looks, Git trust: a mark on the line (the user's wish; nothing shown when *there*; a red mark *not found*; a distinct mark *cannot be reached*, the reason as tooltip). Filled as the worker answers; *Check again*. **As built:** a red or amber ⚠ before the picture, and *— not found* or the reason after the path, in its colour; checked when the app opens and for any path that appears since; *Check again* is on the Missing folders screen. |
| 9.3 | Missing folders screen | 👁 | D6: every entry not *there*, grouped by state, then by kind; *Remove* per row, a selection for several (*cannot be reached* never preselected), one Undo for the last removal. Each removal one `folders::update`. **As built:** two sections (*Not found*, *Cannot be reached*), each in the file's order (favourites, looks, trust) with the kind on the line; nothing preselected, *Select every one not found* ticks the first; ✕ and *Remove the selected* are one `RemoveEntries` each (one write, one Undo). A favourite removed here takes its look with it (the screens' ✕ moves it to `<looks>`; for a folder that is gone that would only leave another missing entry). |

## Phase 10 — Optional: real previews

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 10.1 | A row's painter in the library | ⬜ | The mark and the git badge drawn by y-plore's own code into a PNG, as `y_coustic::paint::render_png`. |

## Phase 11 — Polish, docs and the live pass

| # | Item | Status | Notes |
| --- | --- | --- | --- |
| 11.1 | Problem markers | 👁 | Every warning of either reader on its row. **As built:** for `y-plore.xml`, the settings as Save would write them are read back by y-plore's reader, and each warning's `(line N)` finds its element (`y_plore::settings::problems`: the way to it, each step a name, a rank and its `name`); `problems.rs` makes that a screen and a line. On the pane (*Title ⚠*), under a line (file type, icon, colour, git state; the reader's words only where the screen's own check found nothing), else in a card at the top. Recomputed after every change, so a marker goes when fixed. **Not per row for the folders file**: a folders file with any warning is written by neither program, so its three screens grey and point at the banner, which lists them. |
| 11.2 | Keyboard paths | 👁 | Every action a real control. **As built:** audited: every action is a button, combo, switch, check box, box or the colour picker; no pointer-only handler (`ui-checklist.md` S14). |
| 11.3 | Docs | 👁 | The crate's README, user manual, `development.md`, `ui-checklist.md`; y-plore's README and manual get a *Settings* section; `configuration.md` complete; the roadmap. **As built:** `configuration.md` now has every element of both files; y-plore had no README: one written (what it is, the two files and the settings app, the docs); its manual's *Settings* section was there since Phase 2. |
| 11.4 | Live pass | ⬜ | With the user: a change on each screen, Save, y-plore applies it; `Ctrl+D` and the git dialog in y-plore while the editor shows Favourites and Git trust; a removal in the editor while y-plore runs. |

## Changes outside the new crate

| Phase | Crate | Change |
| --- | --- | --- |
| 0 | `y-plore` | the folders file; three writers move there, *Stop remembering folders* opens the settings; the text patches removed; the watcher reads both; the looks out of the state file (D0.2) |
| 1 | `y-plore` (lib) | the settings keep comments; writer; safe save; edits |
| 1 | `y-core`, `y-coustic` | `y_core::xml::kept` lifted, y-coustic on it (decided by the user, built 2026-12-04); a comment's inner indentation fixed in `y_core::xml` |
| 2 | `y-plore` | `ipc`; *Settings…*; `--screen` entries in the sidebar's menus |
| 6 | `ui-kit`, `y-core` | the glyph grid (`ui-kit/src/glyphs.rs`) over `y_core::font::has_glyphs` (which characters a font draws); the icon-file picker not lifted |
| 11 | `y-plore` (lib), docs | `settings/problems.rs` (each warning with its element); `docs/configuration.md` complete; `README.md` new |
| 9 | `y-plore` (lib) | `folders/check.rs`, the folder check |
| 8 | `y-plore` (lib and window) | `shortcuts.rs`: the shortcut table (`Shortcut`, `decide`, `favourite_keys`) moved from `ui/navbar/shortcut.rs`, its tests with it; its warning now names `y-plore-folders.xml` (it said `y-plore.xml`) |
| 7 | `y-plore` (lib) | `settings::git::is_full_path` public, re-exported by `settings::edit` |
| 6 | `y-plore` (lib) | `Draft::reset_list`, `unknown_icons`, `unknown_colors`; `edit::name_problem`, `glyph_of` and `free_name` public |
| 3 | root `Cargo.toml` | the new workspace member |
| 3 | `y-plore` (lib) | `settings::DEFAULT_XML`, the shipped file, which the tests now use too |
| 4 | `y-plore` (lib) | `RECENT_KEEP`, `TREE_MAX_FOLDERS`: upper limits the reader now checks (said in the shipped file) |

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
