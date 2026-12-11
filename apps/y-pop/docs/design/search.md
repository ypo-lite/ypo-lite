# y-pop search

How the search window works: one hotkey, one input box, and the whole
configuration behind it. The section numbers (§2.x) are those of the earlier
specification, kept so that the code comments that cite them still resolve; the
boards (`radial`, `grid`, `strip`) that spec also described are in
[`../todo/boards.md`](../todo/boards.md). What the code does, module by module
and decision by decision, is under **As built** at the end; what is described
here but not built yet is marked **Not built** and its detail is in
[`../todo/`](../todo/).

The static mockup [`overlay-modes-mockup.html`](overlay-modes-mockup.html)
shows the search (and the boards): open it in a browser. The XML syntax is
in the [configuration reference](../configuration.md).

### 1.3 Win32 constraints that shape the design

- **Keyboard input needs real focus.** `y-snap`'s overlays are
  non-activating. Every presenter here reads the keyboard (search, numpad,
  hint letters), so it must be the foreground window. A `WM_HOTKEY` handler
  and a tray click both run with foreground rights, so `SetForegroundWindow`
  works from those paths. Opened from elsewhere (the low-level-hook fallback
  of `override="true"`), activation can fail. The presenter then still shows
  and takes the mouse, and says "click to type".
- **No child controls on a per-pixel-alpha window.** A child `EDIT` does not
  paint on an `UpdateLayeredWindow` surface, so the input box is
  hand-rolled: `WM_CHAR`, caret, selection, `Ctrl+Backspace`, paste. IME
  composition is the risky part. v1 can show it in the system IME window
  placed at the caret (`ImmSetCompositionWindow`) instead of inline.
- **Dismiss on deactivation**: `WM_ACTIVATE` with `WA_INACTIVE` closes the
  popup, as clicking outside a native menu does.
- **No hooks.** The radial gesture (§3.2) comes from the overlay's own mouse
  messages, with capture while a button is held.
- **Text draw order** stays the overlay rule from `CLAUDE.md`: fill, text,
  `restore_alpha`, corners last.

---

## 2. Search

### 2.1 What it is

One input box over **the tray menus, plus the sections the user adds to
`<search>`**: recent launches, the Windows Start menu, groups of apps that
only search shows, and plugins. It answers four questions in one place:

- *Launch it*: type a few letters, press Enter.
- *Again*: the box opens on what was launched last; Enter relaunches it.
- *Where is it?* Every result says which menu, group or section it comes
  from, and `Ctrl+R` reveals a menu item in its tray menu.
- *What is this key?* Type a hotkey (`win+n`) to see what it opens, or `#` to
  list them all and check whether one is free.

What it searches is **only what a section brings in**. The Start menu is
one of the default sections, so out of the box search finds installed apps
as well as `y-pop.xml`'s entries; a `<search>` that lists its sections
without `<start-menu/>` never looks outside `y-pop.xml`. There is no file
index outside the folders the configuration browses, and no web results.

### 2.2 Turning it on

```xml
<y-pop>
  <search hotkey="Alt+Space" results="sections" row-actions="true">
    <recent count="5"/>
    <menus browse="columns"/>
    <start-menu/>
    <group name="Admin tools">
      <app name="Registry Editor" exe="%win%\regedit.exe"/>
      <app name="Services" exe="services.msc"/>
    </group>
    <app name="Scripts" exe="%mydocs%\Scripts" browse="true"/>
    <!-- later (§2.11): -->
    <plugin name="Calculator" src="plugins\calc.wasm" prefix="="/>
  </search>
  <group name="y-pop">…</group>
  <group name="Work">…</group>
</y-pop>
```

- `<search>` is optional, root only. Without it there is no global search,
  but typing in an overlay presenter still opens the search layer for that
  presenter's group (§2.13). A second `<search>` warns and is ignored.
- `hotkey`: same syntax and `override` fallback as `<hotkey>`. One attribute
  rather than a `<hotkey>` child, because search has exactly one entry
  point.
- **The children are the sections** (§2.5), in the order the empty box lists
  them. `<search hotkey="…"/>` with no children means
  `<recent/><menus/><start-menu/>`. As soon as one child is written, the
  list is exactly what is written (except `<menus/>`, always present).
- `collapsed`: `false` (default) opens on Recent and the sections;
  `true` opens on the input row alone (§2.4).
- `monitor`: `cursor` (default) opens on the monitor under the pointer,
  `focus` on the monitor of the focused application (the pointer's when none
  has the focus: the desktop, or a click in a tray menu), `primary` on the
  main monitor.
- `results`, `row-actions`: §2.8, §2.9.
- Also reachable without the hotkey: **Open Search** in the right-click menu
  of any tray icon (a left click opens the menu as written; a right click
  opens the same menu plus a separator, **Open Search**, **About** and
  **Quit**), and the `/` key in any overlay presenter. There is no search
  icon unless `tray="true"` asks for one.

### 2.3 Anatomy

```
┌────────────────────────────────────────────────────────────┐
│ 🔍 Search apps, menus, hotkeys…▌                            │  input
├────────────────────────────────────────────────────────────┤
│ RECENT                                                     │
│ ▣ Notepad                                [⧉] [✎] [✕]        │  selected: Enter relaunches
│   y-pop · %win%\notepad.exe                                │
│ ▣ Firefox                                     25 min ago   │
│   Start menu · …\firefox.exe                               │
│ BROWSE                                                     │
│ ▣ Tray menus                                         ›     │  → opens the section
│   2 tray menus · 21 apps · by menu                         │
│ ▣ Start menu                                         ›     │
│ ▣ Admin tools                                        ›     │
│ ▣ Scripts                                            ›     │  search-only folder
│ Prefixes: > Commands  # Hotkeys  / Files  ? Help           │
├────────────────────────────────────────────────────────────┤
│ ↑↓ Move  ↵ Open  → Open a section  Ctrl+Del Forget  Esc    │
└────────────────────────────────────────────────────────────┘
```

Width 560–720 px, placed in the upper third of the monitor `monitor` names
(§2.2). The input row never moves; the results grow downwards.

### 2.4 The empty box: recent, then the sections

The box opens with nothing typed and shows, top to bottom:

1. **Recent** (if `<recent>` is present): the last `count` things Windows
   remembers (default 5), apps and files, newest first, each with when it was
   opened (§2.10). The first row is selected, so `Alt+Space`, `Enter`
   relaunches the last thing. `Ctrl+Del` (or the ✕ button) forgets one. If
   Windows remembers more than `count`, an **All recent** row follows, saying
   how many; it opens like a section.
2. **Browse**: one row per section, in config order, each with a count
   ("Start menu · 23 apps"). A section from a plugin carries a *plugin*
   badge.
3. One line of prefixes (§2.7), each clickable.

`↓` and `↑` walk these rows like any list. On a section row, `→`, `Enter` or
`Tab` **opens the section**: its name goes into the box as a chip, the list
shows its content, and typing searches inside it. `←` or `Backspace` on an
empty box comes back. What an open section shows with nothing typed depends
on its shape:

| Section | Shows when opened |
|---|---|
| Tray menus, `browse="columns|a-z|list"`. `include="` *(default)* | Miller columns: the tray menus, then the content of what is selected in the column before, and a **details pane** for an app (big icon, path in the tree, exe, hotkey, tooltip; Open / Reveal / Edit). A group previews its content; a browsed folder shows its details, and is only read when `→` opens its column, so that walking past it touches no disk. `↑`/`↓` move, `→` goes in, `←` comes back (out of the section from the first column), `Esc` leaves the section from any column. |
| Tray menus, `browse="a-z"` | Every app of every tray menu in one alphabetical list, letter headers, a clickable letter index that stays above the list as it scrolls. |
| Tray menus, `browse="list"` | The tray icons as a plain list of full rows; a group is entered as a chip, one level at a time. |
| All recent | Everything Windows remembers, newest first, up to 200; typing filters it. Every row keeps its actions, Forget included. |
| Start menu | A–Z, like the Start menu's "All apps"; a shortcut inside a Start-menu folder says so on its second line. |
| A search-only `<group>` | Its items, in config order. |
| A search-only folder | Its files and sub-folders, listed when opened; `→` on a sub-folder goes in. |
| A plugin section | What the plugin returns for an empty query. |

This replaces Revision 3's `empty=` attribute and its separate browse mode:
browsing is now opening a section, and `↓` no longer switches modes.

**Collapsed** (`<search collapsed="true">`): for users who want a bare
launcher box, the box opens as **its input row alone**, with a small ⌄
button at its right end. Nothing else changes; the list is just folded:

- `↓`, or a click on ⌄, unfolds Recent and the sections, first row selected.
  `↑` on that first row folds them again.
- Typing shows results as usual. Erasing the text folds the list again
  (going back up from an opened section does not: you asked to see it).
- `Esc` clears the text, then leaves an opened section, then folds the
  list, then closes.
- `Enter` on the folded box does nothing (there is no selection to act on),
  so collapsed mode loses the "hotkey, Enter relaunches the last thing"
  shortcut; that is the trade the user makes by choosing it.
- The footer of key hints is hidden while folded, so the window is one row
  high.

### 2.5 Sections and their sources

Each child of `<search>` is one section. All of them are searched by a
plain query, and each can be opened alone (§2.4).

| Element | Brings in | Notes |
|---|---|---|
| `<recent count="5"/>` | What Windows remembers: apps and files | `count` is what the empty box shows; the rest is behind **All recent**. A launch of a tray-menu or search-only item *is* that item. The apps and files nothing else holds are searched too. §2.10. |
| `<menus/>` | Every tray menu: groups, apps, browsed folders, built-ins | Present implicitly if omitted, placed after `<recent>`. `browse="columns|a-z|list"`. `include=\|a-z"`. `include="y-pop;Work"` limits it, and the plain search, to some tray menus, `;`-separated because a menu name may contain spaces (replaces Revision 3's `scope`). `#` and `/` still see the others. |
| `<start-menu/>` | Shortcuts in the Start menu's Programs folders, and installed Store apps | On by default (§2.2). §2.5.1. |
| `<group name="…">` | Apps that **only search shows** | §2.5.2. |
| `<app browse="true" …/>` | A folder that **only search shows** | §2.5.3. |
| `<plugin …/>` | Whatever the module returns | Later (§2.11). A plugin only gets a section if it says so (`section="…"`). |

A section can be hidden from the empty box but still searched with
`browse="false"`, and searched only when opened with `global="false"`.

#### 2.5.1 The Start menu, 2.5.2 Search-only groups, 2.5.3 Search-only folders

**Not built.** The sections `<start-menu/>`, search-only `<group>`s and
search-only browsed folders parse (the reader and `y_pop::settings` keep them),
but nothing indexes or lists them yet, and the empty box shows only the sections
that work. Their full specification is in
[`../todo/search-start-menu.md`](../todo/search-start-menu.md) and
[`../todo/search-only.md`](../todo/search-only.md).

### 2.6 What is searched, and how

The index is built from the loaded `ConfigTree` at load and reload, and
from each source when it is ready, never per keystroke.

| Field | Weight | Notes |
|---|---|---|
| Name | 1 | Matched characters are emphasized. |
| `keywords` | 0.8 | New attribute on any node: space-separated extra words. Start-menu entries get none; plugins may supply them. |
| Exe file name | 0.6 | `cmd` finds "Command line" through `cmd.exe`. |
| Path in the tree | 0.45 | `work rem` finds "Work › Remote Desktop". |
| Tooltip | 0.4 | Start-menu shortcuts use their comment field. |
| Hotkey | strong | Only when the query starts with a modifier (`win`, `ctrl`, `alt`, `shift`). Order-insensitive: `shift+ctrl+esc` finds `Ctrl+Shift+Esc`. |

A result found by anything other than its name says which field matched on
its second line ("matched keyword *mail*", "hotkey *Win+N*").

Tray roots, groups and sections are results too. `Tab` on one makes it the
scope (a chip in the box); `Backspace` on an empty query or `Shift+Tab` goes
back up. Browsed folders are results; their *files* are only searched
through `/` (§2.7) or by tabbing into the folder, so opening search never
waits on a slow disk or a network share.

**Variables are no longer searched.** Revision 3 had a `%` prefix listing
them with their values. It answered a question nobody asks from a launcher;
the place to see variables is `y-pop-config`. Copying a path still expands
them.

### 2.7 Prefixes

A first character picks what to search. Typed, or clicked on the empty
box's prefix line.

| Prefix | Searches | Enter does | Notes |
|---|---|---|---|
| *(none)* | Every section with `global="true"` (the default), and commands, ranked lower | Launch / open | |
| `>` | y-pop commands | Run it | Reload configuration, Open settings, Edit `y-pop.xml`, Open configuration folder, Refresh the Start menu, Reload plugins, Start with Windows, About, Quit. |
| `#` | Hotkeys | Launch what the key opens | `#` alone lists every binding in the file, including the search hotkey and each tray menu's. `#ctrl+alt+x` with no match **checks the key** (§2.14). |
| `/` | Files and sub-folders inside browsed folders: the menus' and the search-only ones (§2.5.3) | Open it | Folders are listed on first use of `/` per opening, in the background; results join as they arrive, at most 5000. Network folders (`\\…`) are skipped unless `index="true"` is set on them, and say so. |
| `?` | The prefixes | Type that prefix | Lists every prefix, the plugins' included. |
| *a plugin's* | That plugin only | The plugin's action | `prefix="="` on `<plugin>`. One character, not a letter or digit, not one of the above. Two plugins with the same prefix: the second loses it, with a warning. |

### 2.8 Results

`results="sections"` (default): the best match first as **Top hit**, then
the rest grouped, at most five per group: *Apps* (tray menus and
search-only groups), *Start menu*, one group per plugin that returned
something, *Menus and groups*, *Folders*, *Commands*. `results="flat"`: one
ranked list.

Ranking (shared matcher, §2.12): whole-name prefix > word-start prefix >
acronym > contiguous substring > scattered characters, times the field
weight, plus the history bonus. Ties keep config order, never alphabetical.
A plugin result carries its own score (0–1), scaled into the same range,
so a plugin cannot push itself above an exact name match. The one exception
is a plugin that claims the whole query (the calculator on `12*7+3`), which
is shown as Top hit; §2.11.

### 2.9 Result actions

What can be done to the selected result is **configured**, not fixed: the
actions are named built-ins, you choose which exist, which have a shortcut and
which get a button, and the **action menu** lists the ones that apply to the
selected row with their shortcuts.

| `do=` | Menu label | Applies to | What it does |
|---|---|---|---|
| `open` | Open | all | Launch; on a menu, group, folder or section: open it in the box. Always present. |
| `open-toggle-history` | Open without history / Open and add to history | apps and files, with the history on | Enter's launch, the other way round for Windows's history, this once (§2.10). The label says which way. |
| `run-as-admin` | Run as administrator | programs that do not already have `elevate="true"` | The launch with `elevate`, for this once. y-pop already knows which programs need it; this is for the others. |
| `show-in-folder` | Show in folder | programs with a file, folders, files | Explorer, with the file selected. |
| `copy-path` | Copy path | programs, folders, files | The path, `%vars%` expanded (a Store app: its `shell:AppsFolder\…` address). |
| `reveal` | Reveal in menu | tray-menu items | Opens the item's tray menu with the item highlighted, its submenus open. With an overlay `list` this is exact. With the native popup, y-pop can open the right submenu chain but not highlight a row (`TrackPopupMenu` has no "preselect" API), so it opens the submenu that contains the item. |
| `edit` | Edit in settings | tray-menu and search-only items | Starts `y-pop-config` on that entry (command-line argument `--select <path>`, the positions down the tree such as `2/0/5`; if it is already running, handed over through a request file, see `y_pop::ipc`). |
| `add-to-menu` | Add to a menu | Start-menu items | §2.5.1. |
| `forget` | Forget | recent rows | Removes it from the history (§2.10). |

An action that does not apply to the selected row is not in its menu and its
shortcut does nothing.

```xml
<search …>
  <actions menu-key="Alt+Enter" quick-pick="true">
    <action do="open" key="Enter"/>
    <action do="run-as-admin"/>                    <!-- in the menu only -->
    <action do="reveal" key="Ctrl+R" button="true"/>
    <action do="edit" key="Ctrl+E" button="true"/>
  </actions>
</search>
```

- **`<actions>` is optional.** Without it, the defaults are: `open` on
  `Enter`, `run-as-admin`, `show-in-folder` and `copy-path` in the menu only,
  `reveal` on `Ctrl+R` and `edit` on `Ctrl+E` (both with a button), `forget` on
  `Ctrl+Del`. Written, it lists **exactly** the actions that exist, in the
  order of the menu, except that `open` is always there (added first, on
  `Enter`, if missing).
- **`key`**: a shortcut in the result list, written like a hotkey
  (`Ctrl+Shift+Enter`). Usable: a letter or digit with `Ctrl` or `Alt`,
  `Enter` alone or with any modifiers, a function key, `Ctrl+Del`. Not
  usable, and a warning: the keys that edit the box (`Ctrl+A`, `Ctrl+C`,
  `Ctrl+V`, `Ctrl+X`), `Alt+1…9`, plain letters, the arrows and the like. Two
  actions on one shortcut: the second loses it, with a warning.
- **`button="true"`** puts the action on the selected row as a small button;
  `row-actions="false"` on `<search>` hides all buttons. A **⋯** button always
  ends the row and opens the action menu.
- **The action menu** opens on `Alt+Enter` (`menu-key` rebinds it), on a right
  click on a row, and on `Shift+F10` or the Menu key. `↑` `↓` `Enter` and a
  click choose; the actions' own shortcuts work inside it; `Esc` closes it.
- **`quick-pick="false"`** turns off `Alt+1…9` (open the n-th result) and the
  `Alt+n` hints on the rows.
- Plugin results bring their own actions (§2.11). Custom actions (re-launch the
  entry with another `param` or elevation, e.g. "run with the clipboard") are
  not part of the first cut.

### 2.10 History

**The history is Windows's** (rev. 2026-10-30): what the Start menu's lists are
made of. y-pop keeps no list of its own, so the box and the Start menu cannot
disagree, and what was opened elsewhere shows up too. `<recent>` lists it; the
ranking bonus uses it whether `<recent>` is shown or not.
`<search history="false">` turns both off and tells Windows nothing.

- **Files**: the shortcuts of the `Recent` folder, name and time taken from
  the listing. No shortcut is opened until its row is on screen.
- **Programs**: `UserAssist`, which is **undocumented** though unchanged since
  Windows 7. Only a value's name (ROT13 of a path, a known-folder path or an
  AppUserModelID) and its last-run time are relied on; its run count is often
  0. It is read, never written.
- **Filtered**: `UserAssist` holds everything that ever ran, installers
  included, so a launch is kept only if it is a tray-menu or search-only item,
  or an app of `shell:AppsFolder`, which is the Start menu's "All apps".
- **Told**: a launch the user asks for (a tray menu, a hotkey, search) goes
  through `ShellExecuteExW` with `SEE_MASK_FLAG_LOG_USAGE`, and a document
  through `SHAddToRecentDocs`. `start`/`exit` events and `y-pop-config`'s Run
  do not count. **An app's `shell="false"` is respected**: it is launched
  directly and not recorded. (The global `shell-execute` does not count: the
  shipped file sets it to `false`.)
- **Either way, this once**: the action `open-toggle-history`
  (`Ctrl+Shift+Enter`) does the opposite of what `Enter` would do to the
  selected item: not recorded, or recorded through the shell.
- **Off in Windows**: Settings can turn either list off. Windows then records
  nothing, and y-pop does not make up for it: the **All recent** row says
  when recent files are off.
- The bonus is computed once per opening, so rows don't reorder between
  keystrokes for reasons the user can't see.
- `Ctrl+Del` forgets one entry **in Windows**, as *Remove from list* does in
  the Start menu; the file itself stays. There is no command to clear
  everything: that is a Windows setting, and it reaches far beyond y-pop.
- A plugin result has no place in Windows's history. How plugins are
  remembered is to be settled with §2.11.

### 2.11 Plugins (WebAssembly)

**Not built.** Specified in [`../todo/search-plugins.md`](../todo/search-plugins.md).

### 2.12 The search core (shared)

One matcher, one index type, one text-input state machine, used by search,
the search layer (§2.13), `list`'s type-to-search, and later `y-term`.
Fuzzy subsequence, case- and accent-insensitive, word starts and runs scored
higher, gaps cost a little. Budget: a few thousand entries per keystroke in
well under a millisecond, no allocation per entry (the Start menu adds a
few hundred). Written in `y-pop` with no `y-pop` type in its signatures (it
takes `(label, fields, secondary text, icon handle)` and returns indices),
moved into `y-core` when `y-term` consumes it.

### 2.13 The search layer inside other presenters

**Not built**, it belongs to the boards: [`../todo/boards.md`](../todo/boards.md).

### 2.14 Hotkey check

`#` followed by a full combination that nothing in `y-pop.xml` uses shows
one more row:

- **"Ctrl+Alt+X is free"**: y-pop tried `RegisterHotKey` with it on its own
  window and it succeeded (then unregistered it immediately), so no other
  application holds it either. Enter opens `y-pop-config` ready to assign it.
- **"Win+E is taken by File Explorer (Windows)"**: the registration failed.
  For keys Windows itself reserves, y-pop can name the owner from a small
  built-in table. For a key another application holds, Windows doesn't say
  which one, and the row says so. It also notes that `override="true"`
  could still claim it with the low-level hook.

---

## As built

What the code does, and the decisions taken while building it that the
specification above does not say. The library is `apps/y-pop/src/search/`
(pure Rust but for painting); the window is `apps/y-pop/src/search_window.rs`
and `search_window/` (in the binary, like `tooltip.rs`, so the library stays
Win32-free).

### Not built, and what the box shows meanwhile

The Start-menu section, search-only groups and folders, plugins and the
search layer of the boards (see the `todo/` folder). The empty box lists only
the sections that work: **Tray menus** and each search-only *group* that
holds an app. `tray="true"` on `<search>` (a tray icon of its own for search)
is not built either; search is reached by its hotkey, by **Open Search** in
the right-click menu of any tray icon, and by `monitor=` choosing the screen.

### Configuration

- `SearchConfig` in `model.rs`; read by `Reader::read_search` (root only, a
  second `<search>` warns). No children means `[Recent{5}, Menus, StartMenu]`;
  with children, exactly those, plus `Menus` if missing. `<plugin>` parses and
  warns "not implemented yet"; `popup-style="runner"` warns that `<search>`
  replaces it. `include`/`exclude` lists are **`;`-separated**, since a menu
  can be called "Admin tools". The spec's `browse="false"` and `global="false"`
  on sections are not parsed (`browse` already means columns/a-z/list on
  `<menus>`) and warn as unknown attributes.
- `keywords="…"` on any node is a real field (interned like the other strings).
- `y_pop::settings` keeps `<search>` and its children as real elements,
  round-tripped byte for byte, so saving from `y-pop-config` never disables
  search. `ConfigTree::search_hotkey` is the id after the last node hotkey;
  `main.rs` registers it with the same `override` fallback as the others.
- The right click of a tray icon shows the menu followed, after a rule, by
  **Open Search** (only if `<search>` exists), **About**, **Quit**
  (`ConfigTree::tray_extras`, `menu::build_with`); a left click is unchanged.
  An extra the menu already holds **at its top level** is not added twice (one
  in a submenu does not count); an icon that is a single `<app>` shows just the
  extras. Their command ids sit just below the discovered files' base.

### Matching and ranking

- `matcher` (now `crates/core/src/matcher.rs`, shared with y-plore's quick
  jump; y-pop re-exports it): fuzzy subsequence, case- and accent-insensitive,
  folded once when indexing. **Score bands**, so the spec's order holds whatever
  the lengths: prefix 850–900 > word-start prefix 700–750 > acronym 550–600 >
  substring 400–450 > scattered 1–300; a shorter text wins inside a band.
  Folding is one char to one char (`ß`→`s`, `æ`→`a`, `œ`→`o`), so positions in
  the folded text are positions in the displayed name. No camelCase boundaries.
  `matcher::plain` strips menu mnemonics (`&Word`, `&&` is a literal `&`) in
  the index, rows, group paths and chips; history keys keep the raw names.
- A query is split into words; each must match some field, scored by its best
  field times the field weight, averaged. The "matched by" field is the first
  one that was not the name. Commands (`About`, `Quit`, `Settings`, the `>`
  ones) score at half. Browsed folders are `Kind::Folder`; their files are not
  indexed (except through `/` and the columns).
- A query whose first word is a modifier also compares with each entry's
  hotkeys as a key set: same set 1000, same modifiers with the key still being
  typed 900, a partial combination 700 (`search::hotkey`, aliases through
  `y_core::hotkey::key_from_name`/`key_name`).
- `Index` is one flat `Vec<Entry>` with folded fields, built **for each
  opening** from the tree (cheap at menu sizes) and dropped with the window;
  `Source` says where an entry comes from (tree, history, column, browsed
  file). `Scope`: `All`, `Menus`, `Within(group)`, `Hotkeys`, `Files`.
  `include="…"` leaves menus out of `All`/`Menus` only: they stay in the index,
  so `#` still lists their hotkeys and `/` their folders. Names compare like
  search compares (case, accents, `&` aside); an unknown name is a warning
  issued after the load, since `<search>` can stand before the menus.
- Results: `results="sections"` (Top hit, then groups of at most five) or
  `flat`; ties keep config order.

### The text input and the canvas

`search::input` is pure: text, caret, selection, word-wise edits, paste.
It keeps byte offsets inside and reports UTF-16 units (GDI measures in them);
keys step by character (an emoji is one Backspace). Text is capped at 200
characters; control characters are dropped and line breaks and tabs become
spaces. `y-core` gained for it `Canvas::{blit, draw_icon, draw_caret,
draw_text_ellipsis, round_rect_corners_with_border}`, `Font::caret_offsets`,
`Overlay::{show_at_size, refresh_size}`, `IconCache::with_size`, `y_core::
clipboard` and `TrayIcon::rect`.

- **Icons**: a cache has one size (search uses a 32 px cache for rows, 20 px
  rows in the columns, a second cache at 48 px for the details pane). Tiers:
  ≤16 px the small slot, ≤32 px the large slot (a true 32 px frame), >32 px the
  shell image factory (needs an existing file; falls back to the large slot).
  Chosen by reasoning, not by comparing renders. Icons load on the window's
  thread, for the visible rows only, and never on a network path.
- **The selection highlight** is a `fill_rect` between two `caret_offsets`
  entries before the text; the caret is `draw_caret` after it. Ellipsis is
  `DT_END_ELLIPSIS | DT_NOPREFIX` (so `Q&A` stays `Q&A`); empty text draws
  nothing (a crash on `/`'s "Listing folders…" line was an empty `Vec`'s
  dangling pointer reaching `DrawTextW`).
- **The surface cannot grow**: a layered window's surface is made at the
  tallest size the window gets (footer included) and shown at the height in
  use, which also means the window is placed for the tallest size, so
  unfolding never pushes it off the screen.

### The window

- A focusable `Overlay` with its own handler, placed in the upper third of the
  monitor chosen by `monitor` (`cursor`, `focus`, `primary`; `focus` falls back
  to the pointer's when no application has the focus), width 560–720 px scaled
  by DPI. `SetForegroundWindow` from the hotkey path; if activation fails the
  window says "click to type". It closes on `WM_ACTIVATE`/`WA_INACTIVE`, Esc,
  click outside. The handler only posts private messages carrying the opening's
  **generation** to the tray window; a message from a closed window is ignored.
- A **reload** while open closes the window after the new file has loaded and
  before the tree is swapped, so a file that does not load leaves an open
  window alone.
- **No working-set trim after close**: trimming frees nothing (the pages come
  back by fault on the next touch) and only slows the next opening; what gives
  memory back is dropping what the window held, which a close does.
- **The behaviour is `search::state::State`** (pure; `Event`s in, `Outcome`s
  out: `Redraw`, `Close`, `Activate(hit)`, `Copy`, `Paste`, `Command`), with
  `layout` (rectangles, hit-testing, `with_menu`, `with_row_buttons`,
  `with_prefix_chips`, `with_chevron`, `with_letters`, `columns`) and `display`
  (matched/unmatched runs in UTF-16 units, headings, the second line) beside
  it. Painting and mouse routing are the window's and are only checked live.
- **Keys**: Esc clears the text, then drops a chip, then folds (collapsed
  only), then closes. Up/Down stop at the ends (no wrap) and skip headers;
  PgUp/PgDn move 5; Left/Right/Home/End edit the caret, never the list; the
  wheel scrolls 3 rows per notch. Typing returns to the top of the list; keys
  keep the selection in view; hover and the wheel do not. Names too long are
  cut with an ellipsis. Selected row: the skin's selected colours, or a tint of
  the accent over the panel without a skin. Colours come from the active skin
  (`MenuDesign`, like `tooltip.rs`).
- **Scopes**: Enter or Tab on a group goes inside it as a chip (groups nest;
  one chip per level); Enter on anything else acts. Going in clears the text,
  lists the group's children in file order, and typing then searches below it;
  the placeholder says `Search in <group>…`. Backspace on an empty box or
  Shift+Tab drops the last chip.
- **Acting**: the window closes first and hands the chosen node to the app
  (`SearchWindow::take_activation`), which runs it with the same `YPop::run`
  as a pick from a tray menu, so the new program takes the foreground.
  `Pick::File(App)` runs a file with its folder's `shell` and `elevate`.

### Result actions (§2.9)

- `search::keys::Chord` validates shortcuts. Refused with a reason: a bare
  letter/digit/`Del`, `Ctrl+A/C/V/X`, `Alt+1…9`, `Alt+F4`, `Esc` and arrows.
  Usable: Ctrl/Alt + letter or digit, Enter with any modifiers, F1–F12,
  Ctrl/Alt + Del. `ActionsConfig::default` holds the defaults; a bad shortcut
  is a warning that keeps the action without it; two actions on one shortcut or
  one on the menu key: the second loses it. `<actions>` alone does not disable
  the default sections. `y_pop::settings` keeps `<actions>` with comments, bad
  values included.
- `search::actions::applies`: admin not for `elevate="true"` programs, Store
  apps or groups; show-in-folder and copy-path need a file (copy also takes a
  Store app's `shell:AppsFolder\…` address); reveal only for tray-menu items;
  edit for tray-menu and search-only ones; add-to-menu for Start-menu items;
  forget only on a Recent row. `Entry::facts` carries what that needs.
  **Ctrl+C is text only** (copy of the path is an action).
- **The action menu**: opened by the `menu-key` (default `Alt+Enter`), a right
  click on a row (selects it first), `Shift+F10` or the Menu key. A 300 px panel
  at the window's right edge, tucked under its row or above it if it would pass
  the tallest window, never over the input row; the footer moves below it. Up
  and Down wrap; Enter chooses the lit line; Esc or the opening key closes; an
  action's own shortcut works if it is in the menu; typing waits; a click
  elsewhere only puts it away; the wheel closes it.
- **Row buttons**: on the selected row only, the actions with `button="true"`
  that apply, then a **⋯** that opens the menu; `row-actions="false"` removes
  all of them, ⋯ included. A button is a pill with `ActionId::short_label`;
  they may take half the row at most, the last labelled ones are left out first,
  ⋯ always stays. No keyboard focus on buttons; a right click on one does
  nothing.
- **Alt+1…9** (`quick-pick`) opens that result, counting rows from the top
  whatever group they are in; the rows show `Alt+n` when they have no hotkey of
  their own. The characters Alt+key would type are swallowed (no beep).
- **Reveal** (`menu::reveal_steps`, pure): opens the root's popup at its tray
  icon (`TrayIcon::rect`, falling back to the cursor) after posting the keys
  that walk it to the item (`Down` once per item above the target, one more in
  the first menu where nothing is lit; `Right` to open each submenu), as
  `WM_KEYDOWN`/`WM_KEYUP` to the owner **before** `TrackPopupMenu` starts, so
  `show_menu` hands them to its loop; posted rather than `SendInput`, so they
  cannot reach any other window. Separators are skipped by the keyboard (a
  titled separator of a *native* menu is a greyed item and is not; a themed one
  is `MF_SEPARATOR` and is). This departs from the spec's "can open the submenu
  but not highlight": the highlight works too. If the menu loop does not take
  keys posted to the owner, the fix is a `WM_TIMER` posting them once
  `WM_INITMENUPOPUP` was seen, or `SendInput`.
- **Edit** starts `y-pop-config --select 2/0/5`: the path is the positions
  among siblings (`ipc::path_of`, `roots::resolve_path`), not names. A second
  launch writes `y-pop-config.request` next to `y-pop.xml` (`ipc::post_request`)
  which the open window polls twice a second. Search-only items have no path
  yet: Edit opens the app without selecting.

### History and Recent (§2.10)

- **Windows's history**, not y-pop's own: `y_core::recent` (the `Recent`
  folder, `UserAssist` read only, `add_file`, `tracks_files`, the two forgets)
  and `y_core::apps_folder::all_apps`. `search::history::listing` (pure)
  merges launches and files; a launch of a tree item *is* that item (matched
  by app id, full path, or the file name when `exe` has no folder), so a row
  keeps its name, hotkey and actions and nothing is listed twice. History-only
  items are search results too (`Source::History`, headed Apps or Files), but
  need `<recent>`; without it only the tree's items get the bonus. A file in a
  tray menu can be listed twice (matching it would mean opening every shortcut).
- `UserAssist` is read at each opening (about 2 ms for ~170 launches). Its run
  count is often 0, so a record is judged by its **time**; the 72-byte layout
  held. Its ids are `shell:AppsFolder`'s; matching them drops installers and
  temporary programs. `shell:AppsFolder` takes ~365 ms to enumerate (debug
  build), so `AppNames` reads it on its own thread from start-up; only an
  opening with nothing read yet waits, and it is reread behind the scenes when
  older than ten minutes (a new install can take that long to be listed).
  `Start_TrackDocs` off means no recent files at all.
- **Telling Windows** (`launch::Usage`): a user-asked launch takes the shell
  with `SEE_MASK_FLAG_LOG_USAGE` (`Usage::Logged`), a document goes to
  `SHAddToRecentDocs`, **unless the app says `shell="false"`** (it stays
  `CreateProcessW`, not recorded). No attribute is not the same as `false`
  (`App::shell` is an `Option`). The global `shell-execute` plays no part.
  `start`/`exit` events and `y-pop-config`'s Run stay `Usage::Silent`. A launch
  that fails through the shell shows the shell's message. If the flag did not
  reach `UserAssist` the fallback would be writing the 72-byte record
  ourselves, avoided because the format is undocumented.
- **`open-toggle-history`** (default `Ctrl+Shift+Enter`) is one action whose
  label says which way; not offered with `history="false"`; `Usage::Forced`
  takes the shell this once; a `<search>` with its own `<actions>` has it only
  if listed.
- **Forget** (`Ctrl+Del`, the menu, a button) acts on Recent rows and **on
  Windows**, every record of the item, as the Start menu's *Remove from list*
  does; the selection keeps its place. There is no "clear history" command:
  too much for one Enter, and Windows has a setting for it.
- **Bonus** (`history::bonus`, once per opening via `Searcher::set_bonuses`):
  up to 40 for how often (2 a launch, 20 launches) plus 20 within a day or 10
  within a week; at most 60 on a 0–1000 score; it moves things inside a band and
  across a close neighbour, never a scattered match over a prefix.
- **Recent** is the empty box's first block (newest selected, so hotkey then
  Enter relaunches; the second line leads with `display::ago`). **All recent**
  is a row after it (`Place::Recent`), shown only when there is more than
  `count`, opening as a chip with one flat list; its second line says when
  Windows keeps no recent files. A vanished file is not filtered out (checking
  could block on a network drive); opening it shows the shell's message.
  `history="false"`: nothing read, written, no bonus, no Recent.

### Sections, collapsed mode and browsing

- The sections list (`search::sections::rows`) is computed once per opening;
  selection rests on section rows as on results; they have no actions and are
  not counted by `Alt+n`. Opening one makes it a chip (`Place::Menus`,
  `Place::Group(id)`, `Place::Recent`); `←`/Backspace on an empty box comes back
  with the row selected again.
- **`collapsed="true"`** (`State::with_collapsed`): opens on the input row
  alone with a 26 px **⌄** (`Hit::Chevron`); `↓`/`PgDn` or a click on ⌄ unfold
  to Recent (or the group entered); folds again on `↑` on the first row, on
  `Esc` with nothing typed, and when the text is erased with no group entered.
  Typing unfolds; leaving a group does not fold. The spec's Esc order has one
  overlap: clearing the text also folds, so it is one Esc, not two. The footer
  is dropped while folded.
- **Tray menus**, `browse="columns"` (`search::columns`): Miller columns, three
  visible in equal thirds over a 26 px breadcrumb, fixed 320 px high so the
  window does not jump; 30 px rows with 20 px icons. **The focused column is
  `State::rows`**, so moving, shortcuts, the action menu and `Alt+n` needed no
  change; `State::column_panes` hands the others and the preview to the window;
  a column other than the focused one scrolls itself to show its selection.
  Typing replaces the columns with results; erasing brings them back where they
  were. **A browsed folder is read on `→`, on a thread, not when selected**
  (previewing would read a folder for every row walked past and block on a
  slow share): selected, it shows its details with "→ lists what is inside";
  `Files::list_column` runs one listing at a time (a later one replaces it) and
  the column says `Listing…`; at most `CAP` files. Its files are index entries
  (`Source::Column`, `Target::File`) which no search scope sees, so file
  actions work as for `/`; going into a folder twice lists it twice.
  `Enter` on a group or folder goes in; **Open** on the details pane or the
  action menu opens the folder in Explorer. A click selects, and a click on a
  group or folder also goes in; an app is opened from the **Open** button (no
  double click is handled, and opening on a second click would launch things by
  accident). Hover does not select in the columns (it would change the preview
  under the pointer). `Esc` leaves the section from any column; Backspace goes
  back one column like `←`; Home/End go to the ends of a column. The details
  buttons are the configured `open`, `reveal`, `edit` that apply, and stay with
  `row-actions="false"`. The wheel scrolls the focused column wherever the
  pointer is; a details line is cut, not wrapped.
- **`browse="a-z"`**: apps only (no groups, folders or built-ins), sorted on
  the folded name, ties in file order, a name not starting with a letter under
  `#` first. The letters are a **band above the list**, not a row in it, so
  they remain after a jump; a jump puts the letter's header on top unless the
  window would no longer be full (`layout::scroll_to_top`). Typing searches as
  usual and the band goes until the text is erased.
- **`browse="list"`**: the tray icons as a list; a group is entered as a chip.

### Prefixes (§2.7) and the hotkey check (§2.14)

A prefix is the first character of the box, on the **outermost** box only
(inside a section or group `>` is text); `State::prefix` splits it and
`search::commands` holds `Command`, `Line` (rows that are not index entries: a
command, a prefix, the search hotkey, a key check, the scan note) and
`PREFIXES`.

- `>`: Reload configuration, Open settings, Edit `y-pop.xml`, Open
  configuration folder, Start with Windows (shows On/Off), About, Quit; found by
  label, or at 60 % by other words (`restart` finds Reload). Enter gives
  `Outcome::Command`, handed to the owner after the window has closed
  (`YPop::run_command`). Start with Windows toggles `HKCU\…\Run` under
  `ipc::STARTUP_NAME`.
- `#`: empty, the search hotkey first then every entry with a hotkey in index
  order; with text, ranked as in a plain search (`Scope::Hotkeys`). The search
  hotkey's row closes.
- `#<combination>` check (`search::keycheck`): a *complete* combination
  (`Hotkey::parse`) that no entry and not the search hotkey uses adds a
  `Line::Check`. The window probes it once per typed combination
  (`Open::probe_check`): `HotkeyManager::register` with `Fallback::None` on the
  overlay's own window, then `unregister` at once. Refused: named from a
  built-in table of 23 keys Windows keeps (`keycheck::RESERVED`), or "taken"
  with a note that `override="true"` could still claim it. Free: Enter opens
  `y-pop-config` (plain open, without selecting).
- `?` lists the prefixes (Enter types one); the same list is the last,
  non-selectable row of the empty box, one chip per prefix
  (`Layout::with_prefix_chips`, `Hit::Prefix`).
- `/` (`search::files`): files and sub-folders of the browsed folders (the
  tray menus' and `<app browse="true">` ones). `Files::start` walks with the
  same `browse::list` as the tray menus (so `filter`, `depth` and `open-folder`
  mean the same; `browse` is in the library for that), breadth-first over all
  folders at once, local before network, one folder at a time sent to the
  window with `WM_SEARCH_FILES` at most once between two takes. Results append
  to the `Index` as `Source::BrowsedFile` so rows already shown stay valid;
  `Scope::All` leaves them out and `Scope::Files` sees only them; `State::
  files_changed` keeps the selection on the same result (and an open action
  menu). **Sub-folders are results too**, opened in Explorer. **At most 5000
  files per opening** (`files::CAP`). A file's name, its full file name (with
  the `.exe` the list hides) and the browsed folder's name are searched, so
  `/scripts dep` narrows. A note at the end (`Line::Scan`, not selectable):
  `Listing folders… N found`, then the cap, network folders skipped, or no
  browsed folder; last, so nothing moves when it goes. **A network folder is
  `\\…` only** (a mapped drive is listed, the thread being what keeps that from
  blocking) and is skipped unless `index="true"` (`Browse::index`, an unknown
  attribute for `y_pop::settings` until 11.4, now a switch in `y-pop-config`);
  no icon for a file there. No *Run as administrator* on a file (it needs
  `Kind::App`); `elevate="true"` on the folder still applies. A thread stuck on
  an unresponsive share cannot be interrupted; it ends when the system gives
  up, and another opening starts a thread of its own.

### `y-pop-config` handoff

`--select "<path>"` (above) and `--new-app` (`--name`, `--target`, `--args`,
`--icon`, `--dir`: adds an app with those fields to the open tray menu, else
the first, else a new one, and selects it, exactly as the toolbar does; it does
not open the picker or focus a field). `Item::keywords` and `AppFields::index`
are in `y_pop::settings`, edited by a Keywords box and a "Search inside it with
/" switch. Attributes save in the order name, icon, tooltip, keywords, then the
app's own.

### Tests

The pure parts have unit tests (the state machine in `search/state/tests.rs`,
the layout, the matcher, the reader, `settings` round trips, a timing test on
5,000 synthetic entries with a generous bound that catches an accidental
quadratic). One test deliberately does not exist: the clipboard, which would
overwrite the user's.
