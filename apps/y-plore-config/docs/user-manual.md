# Y-Plore-config — user manual

The settings app of Y-Plore. What each setting does is in Y-Plore's
[configuration reference](../../y-plore/docs/configuration.md); this manual is
about the app. How it is built: [`design/architecture.md`](design/architecture.md).

## Opening it

| From Y-Plore | Opens on |
| --- | --- |
| *Settings…* in the window menu, or `Ctrl+,` | General |
| *Manage favourites…* in the sidebar's menu | Favourites |
| *Manage folder looks…* in the sidebar's menu | Folder looks |
| *Stop remembering folders…* on the start page | General |

Started alone, it works on the files Y-Plore would use and opens on the screen
that was open last. From a command line: `--config <path to y-plore.xml>` (the
folders file is the one next to it) and `--screen <name>`, one of `general`,
`tabs`, `sidebar`, `file-list`, `marks`, `icons`, `git`, `favourites`, `looks`,
`git-trust`, `missing`.

Only one window opens at a time: a second launch brings the open one forward
(it does not change its screen).

## The window

The navigation pane has two groups, one per file.

- **Settings** (`y-plore.xml`): General, Tabs, Sidebar and navigation, File list,
  Open with, Cut and copy, Icons and colours, Git, Keys. Changes wait for **Save**.
- **Folders** (`y-plore-folders.xml`): Places, Favourites, Folder looks, Git trust,
  Missing folders. Changes are written at once, since Y-Plore writes this file
  too.

The pane is labelled from 1000 px wide and an icon rail below. When labelled, its
foot shows where both files are; on the rail they are in the status line's
tooltip.

The bar along the bottom:

- **The status line**: *Unsaved changes*, *Saved: Y-Plore applies it at once*, or
  *Saved. Y-Plore isn't running…*, *No y-plore.xml yet: Save creates it*, or how
  many favourites, folder looks and git folders the folders file has.
- **Reload from disk** reads both files again. With unsaved changes it asks
  first.
- **Undo**, beside the status after an edit that took something away (a file
  type removed, a mark set to a ready-made style over your own): gives back
  the settings as they were just before. On a folders screen, after any change:
  writes the folders file back as it was before it, unless Y-Plore changed the
  file since (then it says so and changes nothing). One level, the last edit's.
  A name typed is undone as a whole, not a letter at a time.
- **Save** writes `y-plore.xml`. Comments, unknown attributes and the entries
  Y-Plore cannot use are kept; only the layout is the app's. The first save of a
  run keeps the old file as `y-plore.xml.bak`.

If Y-Plore would report problems in either file, a banner above every screen
lists them. Closing it keeps it closed until the next Reload.

**Problem markers.** What Y-Plore would say about the settings **as you are
editing them** is shown where it belongs, and goes as soon as it is fixed: a ⚠
after a screen's name in the pane, the messages about a line of a list (a file
type, an icon, a colour, a git state) under that line, and the others in a
card at the top of the screen. The banner speaks of the files on disk; the
markers of what Save would write.

**A file changed outside the app.** The folders file is read again whenever it
changes (a favourite added in Y-Plore with `Ctrl+D` shows at once). For
`y-plore.xml`: with nothing pending, it is read again and the status says so;
with unsaved changes, the bar says so and offers **Reload** (drop yours) or
**Keep mine** (the next Save overwrites the file). Save never overwrites a file
changed since it was read without asking.

A `y-plore.xml` that is not XML cannot be edited: the app says why, and Reload
picks it up once it is fixed.

## General

- **Deleting**: whether Delete (to the Recycle Bin) and Shift+Delete (for good)
  ask first.
- **Starting**: where a folder opens when Y-Plore is started again while it runs
  (*Auto*: a new tab if there is one window, else a new window); what a start
  without a folder brings back (everything, the pinned tabs, or nothing); and
  whether the folder tree's open folders come back with each tab. The last two
  are read when Y-Plore starts.
- **Recent folders**: how many are remembered, 0 to 1000. 0 remembers none, and
  forgets those remembered at once. The start page's *Stop remembering
  folders…* opens this screen.
- **The file**: where `y-plore.xml` is; *Open folder* opens its folder, *Edit
  XML…* the file itself (greyed while it does not exist).

## Tabs

- **Where a new tab opens** (`Ctrl+T`, the `+` button): the current tab's
  folder, your user folder, the start page, or a folder you type. A folder that
  does not exist is marked ⚠: a new tab then opens in your folder. `%VARIABLES%`
  are not replaced.
- **Tabs**: what a pinned tab shows (icon and name, or icon only), how wide it
  is (a share of another tab, or a fixed size) and how it is
  marked (top border, pin, both, nothing); whether a divider parts the pinned
  tabs from the others; the close button on every tab or only the current one (and the one
  under the pointer); Windows icons or glyphs on the tabs.
- **Start page**: its title, icon and colour, from the lists of *Icons and
  colours*: click the icon or colour to see every one of them and choose by
  sight. Greyed, with the reason, unless new tabs open on the start page.

## Sidebar and navigation

- **Folder tree**: whether the way to the current folder shows every level in
  full or only the way, locally and on the network (shares, network drives,
  WSL); the largest folder listed in full (0: no limit); whether dot folders
  such as `.git` are hidden until you go into them.
- **Quick jump**: what `Ctrl+P` searches (tabs, favourites, shelf, recent,
  drives, history) and how many rows it shows.
- **Icons**: Windows icons or glyphs for the places, the folder tree, quick jump
  and the path bar's suggestions. A folder with a look of its own shows it in
  both.

## File list

- **Two panes**: whether a tab can show a second tab beside it (off by
  default; switched off, Y-Plore splits every pair into two tabs), and what
  hides first when the window is too narrow for the sidebar and both panes:
  the sidebar, the second pane, or nothing; and which pane the address bar,
  the back, forward and up buttons and the sidebar follow: the pane with the
  focus (the default), both (the same, and the bar shows the two paths, the
  focused one in full and the other shortened), or always the first pane; with the split bar, the least share of it (in %) the other pane's path keeps.
- **Icons**: the usual Windows icons or glyphs in the list; with glyphs, the
  colour of a folder that has no look of its own (greyed with Windows icons);
  whether programs, icons and shortcuts show their own icon. The colour is
  chosen by sight: its button opens the list of colours under it.
- **A new tab**: the layout (details, list, content, grid), the pictures' size
  (the sizes of that layout) and the spacing a **new** tab starts with. Each
  tab then changes with the View button of Y-Plore's status bar (`Alt+V`) and
  keeps its own.
- **File types**: with glyphs, which glyph and colour a file gets by its
  extension, one line per group of extensions (the icon and the colour chosen
  by sight, as above). Type the extensions separated
  by spaces (`rs toml`); `*` is every file no other line names. A line can be
  moved (↑ ↓) and removed (with Undo); *Add a file type* adds one before the
  `*` line. A line says, under it, what Y-Plore would do with it: a word that
  is not an extension, an extension an earlier line has already (the earlier
  one counts), a line with no extension or with neither icon nor colour
  (skipped). The table is greyed, with the reason, while the list uses Windows
  icons.

## Icons and colours

The lists the other screens, and the favourites, choose from by name. Each is
a table: ↑ ↓ set the order the pickers show, ✕ removes (with Undo), *Add*
adds one at the end, and *Put back the 25 icons* / *the 8 colours* returns to
the lists Y-Plore has without them (with Undo).

Under each entry: what Y-Plore would say about it (no name, a name an earlier
entry has, a name Y-Plore keeps for itself, a glyph code that is not one, a file
it cannot read an icon from) and where its name is used, in both files.
**Renaming or removing an entry does not change the places that use it**: they
then name one that is not there, and are listed above the table, so you can
give an entry that name again or choose another where it is used.

- **Icons**: a glyph of Windows' icon font, or an icon of a file.
  - A glyph: type its code (`E734`), or click the smiley button for a grid of
    every glyph of the font, a page at a time; hovering one shows its code.
  - A file: type its path, or click the file button for *Browse…*, three
    system files full of icons (imageres, shell32, ddores), and the icons of
    the file, to click the one you want. A path may hold `%VARIABLES%`; a
    relative one starts at the folder of `y-plore.xml`. The file's icons are
    read in the background: a symbol shows until they come.
- **Colours**: a value for the light theme and one for the dark theme. Click
  a swatch for a colour picker; it changes the colour as you go, *Cancel* puts
  it back, *Done* keeps it, *Use for both themes* makes the two one.

Glyphs are shown in the text's colour everywhere in this app (the toolkit
cannot colour them): where a colour goes with an icon, it is a swatch beside
it.

## Git

How Y-Plore shows git. **Which folders git may run in is not here**: that is
*Git trust*, which Y-Plore fills when you answer the question `Ctrl+G` asks in
a repository.

- **Running**: git on or off; the full path of `git.exe` when it is not the one
  of the `PATH` (*Browse…*; ⚠ when it is not a full path or not there); what
  reads a status (*Auto*: git, else libgit2 if Y-Plore was built with it); the
  time limit, 1 to 600 seconds; whether ignored files are marked.
- **Where it shows**: the file list, the panel (`Ctrl+Shift+G`) or both; the
  status column and whether it shows symbols or words; names in their state's
  colour; whether a folder shows what changed under it; rows for deleted files
  and their icon's fading; badges on the icons, their size, what goes around
  them and a folder's badge. A setting that only matters with another one shows
  only while that one is on.
- **States**: one shape for every state (so colour alone tells them apart), then
  a row per state in the order of urgency: ↑ ↓ change which state wins where
  only one can show. Each state: its shape (*As all* follows the one above), an
  icon of *Icons and colours* (it wins over the shape; a glyph takes the
  state's colour), its colour, and whether the list marks it at all.

## Keys

Y-Plore's window-wide shortcuts (`<keys>`), by group: Navigation, Tabs,
Window, Sidebar, Folders, Git, Two panes. Each action shows the keys it has
now, its name in the file under its title.

- **A click on a key** changes it, in the key dialog: Ctrl, Alt, Shift and a
  key. **✕** removes it. **Add a key…** gives the action one more. An action
  with no key left says *No key*.
- **A key another action has** is taken from it: the dialog says so before
  OK (*F6 is the key of "Next part of the window": it will lose it*), and so
  it does for a favourite that has the key. A key without Ctrl or Alt (other
  than F1–F24) is taken from typing everywhere in Y-Plore: the dialog says so
  too.
- **↺** puts the action's own keys back (taken back from any action that had
  them). It is greyed while the action has its own.
- With two panes off, the *Two panes* group says its keys do nothing until
  they are on (File list).

Every change can be undone (**Undo** on the bar) and waits for **Save**. The
keys of the list itself (`Tab`, `Enter`, `F2`, `Del`…) are not here. The
actions and their default keys are in Y-Plore's [configuration
reference](../../y-plore/docs/configuration.md#keys).

## Places

The sidebar's groups (*Favourites*, *This PC*, *WSL*, *Shelf*): *Move up* and
*Move down* order them, the switch shows or hides one. Under them, what *This
PC* lists: the start page, Home, Desktop, Documents, Downloads, the drives. A
folder that is a favourite is not listed under This PC too. The start page
follows the same arrangement, and so do the right-click menus of Y-Plore's
sidebar.

## Favourites

The sidebar's favourites, in their order (↑ ↓, which is also the order of
`Alt+1` to `Alt+9`), each as a preview: its icon (the folder's when it has
none) with a dot of its colour, its name, its folder, and its key (greyed when
it is the key of its place). ✕ removes it. Click a favourite to open its fields
under it; click it again to close them. Everything here is written at once.

- **Folder**: click it to choose another folder. A favourite named after its
  folder takes the new folder's name.
- **Name**: as typed; empty is the folder's own name.
- **Key**: click it for the key dialog (Ctrl, Alt, Shift and any key). It says
  when Y-Plore would not use the key: one of Y-Plore's own, another favourite's,
  or a key without Ctrl or Alt that typing would trigger. The ✕ takes the
  favourite's own key away: the first nine favourites without one get `Alt+1`
  to `Alt+9` by their place, shown greyed.
- **Icon** and **Colour**: chosen by sight from *Icons and colours*; no icon is
  the folder's own.
- **✕**: no longer a favourite. Its look stays the folder's, on *Folder looks*.
- **Add a favourite…**: the folder dialog.

## Folder looks

The icons and colours given to folders that are not favourites (in Y-Plore:
*Folder look…*), one line each: the icon and a dot of the colour, the folder's
name and path, ✕ to take the look away. Click a line to change its folder, icon
or colour; *Give a folder a look…* starts with the first icon of the list. A folder
left with neither icon nor colour has no look, and leaves the list.

## Git trust

Where git may run. Reading a git status can run programs that a repository's
own configuration names, so git runs in no folder until it is trusted here or
in Y-Plore's question (`Ctrl+G`).

One line per folder: a check (git may run), a cross (it may not) or a folder
(as the folder above), its name and path, and what it says in a few words
(*Git may run · and under it · shown · 2 accepted*). The ✕ removes the
folder's entry: the folder above decides again. Click a line to open its
fields: whether git may run there (*Yes*, *No*, or *As the folder above*),
whether that holds for every folder under it, whether git shows there when a
tab opens it, and the settings of its repository you accepted in Y-Plore's
question (✕ one to take it back; git then stops there until Y-Plore asks
again).

**Trusting asks first**: *Trust a folder…*, or *Yes* on a folder, shows the
question with the folder and why it matters, Cancel being the safe answer.
Taking trust away is written at once. The app never adds an accepted setting:
only Y-Plore does, from what the repository really asks.

If the folders file has a mistake, these three screens say so and change
nothing until it is fixed by hand, so that no entry Y-Plore could not read is
lost.

**A folder that is not there** is marked on its line, on all three screens:
a red ⚠ and *— not found* after its path when its drive or share answers and
the folder is not in it; an amber ⚠ and the reason (*drive E: is not
connected*, `\\nas\photos did not answer within 5 s`) when it cannot be
reached, since it may come back. The folders are checked in the background
when the app opens and whenever the file changes; a drive or share gets 5
seconds to answer, once for all the folders on it.

## Missing folders

Every entry of the three screens whose folder is not there, so you can remove
the ones that are gone for good. Nothing is ever removed on its own.

- **Not found** and **Cannot be reached**, each a list: the entry as its screen
  shows it, what it is (*Favourite*, *Folder look*, *Git trust*), and why.
- ✕ removes one entry now; the checkboxes and *Remove the selected* remove
  several in one go. Either way, Undo gives them back (one Undo for the last
  removal). A favourite removed here goes with its look: its folder is gone.
- *Select every one not found* ticks the first list. The second is never
  ticked for you: plug the disk in or wait for the share, then *Check again*.

## Open with

Which program opens a file, in place of the one Windows has registered
(`<open-with>`; the reference is Y-Plore's own).

- **Programs by extension.** One line per program: the extensions (written
  without the dot, separated by spaces), the program and its arguments (`%1` is
  the file, `%*` the files together, `%d` its folder, `%n` its name, `%%` a
  percent sign; empty, just the file). A bare name such as `y-dit` is looked
  for next to Y-Plore first. The button beside a program opens a file dialog
  (*Browse…*), in the folder of the one written. These files open at once, without asking. Of two lines
  with one extension, the first counts: ↑ ↓ change the order. Under a line,
  what Y-Plore would skip or ignore.
- **Files without an extension** and **extensions Windows has no program
  for**: a switch each gives them a program (Y-Dit to start with). *Ask before
  opening* shows *Open*, *Choose program…* and *Cancel* first; off, they open
  at once. An extension Windows has a program for is never in the second kind.
- A file one of these applies to has *Open with y-dit* in its menu, and *Open
  with system choice* under it.
- **Several files selected**: *Ask above this many windows* (5 to start with,
  1 to 20) is the number of starts a selection may make without a question.
- ✕ and switching a kind off offer Undo.

## Cut and copy

How the file list marks the files cut (`Ctrl+X`) or copied (`Ctrl+C`), one card
each:

- **A preview** of a marked row, close to what Y-Plore draws (the real one is
  in the file list).
- **Start from**: a ready-made look (bar, tint, text, as Explorer, none). Its
  button is lit while the mark is exactly that look; choosing one replaces
  every part (Undo gives your own back).
- **Then each part**: the bar at the left edge (none, solid, dashed, dotted)
  and its colour; a fill over the row, its colour and opacity (5 to 60 %); the
  name's colour; the file's icon (normal, faded as Windows fades a cut file, or
  Y-Plore's own fading). A colour is the accent or one of *Icons and colours*.
  An Explorer copy and *none* are the same look: the *Explorer* button lights
  for both.
