# y-plore-config — UI checklist

What has to be looked at in a real window, screen by screen, resized through
each threshold down to the minimum (`shell::MIN_WINDOW`, 560 × 472 with the
title bar). Nothing here can be checked by reading the code: the user runs
`cargo run -p y-plore-config` and reports.

Status: ⬜ to check · ✅ checked · ✗ wrong (say what)

## Shell

| # | Check | Status |
| --- | --- | --- |
| S1 | Opens on the screen it was closed on; a first run opens on General; `--screen looks` opens on Folder looks | ⬜ |
| S2 | The pane shows two groups, *Settings* (seven screens) and *Folders* (four), expanded, with labels from 1000 px and as an icon rail below; clicking a group's title does not change the page | ⬜ |
| S3 | The pane footer shows both paths when labelled; on the rail they are in the status tooltip | ⬜ |
| S4 | A second launch (y-plore's `Ctrl+,` again) brings the open window forward instead of opening another | ⬜ |
| S5 | With no `y-plore.xml` the status says *No y-plore.xml yet: Save creates it*, and Save creates a commented file (needs a screen that edits, Phase 4) | ⬜ |
| S6 | A file with problems shows the warnings banner above every screen; closing it keeps it closed until Reload | ⬜ |
| S7 | A `y-plore.xml` that is not XML shows *Couldn't load* with the reason, and Reload picks it up once fixed | ⬜ |
| S8 | With nothing pending the status counts favourites, folder looks and git folders; on a folders screen it says changes are written at once | ⬜ |
| S9 | `Ctrl+D` in y-plore while the app is open: the count of favourites in the status goes up within a second | ⬜ |
| S10 | `y-plore.xml` edited by hand (and saved) while the app is open: the status says it was read again | ⬜ |
| S11 | The window has no icon in its title bar, a Mica backdrop, and cannot be sized below the minimum | ⬜ |
| S12 | Every screen of the pane opens its page (no placeholder is left) | ⬜ |
| S13 | Problem markers: add `bogus="1"` to `<tabs>` and to a `<state>` by hand, Reload: *Tabs ⚠* and *Git ⚠* in the pane, the first in a card at the top of Tabs, the second under the state's line; the shipped file shows none | ⬜ |
| S14 | Keyboard: Tab reaches every control of a screen (lines of the folders screens, ↑ ↓ ✕, pickers' choices, the dialogs' buttons); Space or Enter acts | ⬜ |

## General

| # | Check | Status |
| --- | --- | --- |
| G1 | Every control shows the file's value, and opening the screen does not mark the file *Unsaved* | ⬜ |
| G2 | Each switch and choice marks the file unsaved; choosing the chosen one again does not | ⬜ |
| G3 | *Recent folders*: slider and box stay in step; 2000 typed is brought to 1000; after Save, 0 makes y-plore forget its recent folders at once | ⬜ |
| G4 | The setting cards keep their control beside the text when wide, under it when narrow; nothing clipped at 560 px | ⬜ |
| G5 | *Open folder* opens the folder, *Edit XML…* opens the file; both greyed when they do not exist | ⬜ |
| G6 | Change something, Save: y-plore applies it (a new tab, a delete asking or not) and the file keeps its comments | ⬜ |

## Tabs

| # | Check | Status |
| --- | --- | --- |
| T1 | The four *new tab* choices show the file's; *A folder* shows a box with your folder in it | ⬜ |
| T2 | A folder that does not exist shows the ⚠ line; a real one does not | ⬜ |
| T3 | Switching away from *A folder* and back keeps what was typed | ⬜ |
| T4 | The start page's fields are greyed, with the reason, unless *Start page* is chosen; the combos list the catalog's icons and colours | ⬜ |
| T5 | The three start page fields sit side by side when wide and stack when narrow | ⬜ |

## Sidebar and navigation

| # | Check | Status |
| --- | --- | --- |
| N1 | The two *way to the current folder* choices, the limit (0 to 10000) and the dot folders switch show the file's values | ⬜ |
| N2 | The six source chips show which are on, toggle, and wrap to fewer columns when narrow | ⬜ |
| N3 | The four icon choices show the file's values; the tabs' is on Tabs | ⬜ |

## File list

| # | Check | Status |
| --- | --- | --- |
| L1 | Every control shows the file's value; opening the screen does not mark the file *Unsaved* | ⬜ |
| L2 | With Windows icons, the folder colour and the whole file types table are greyed, with the reason; with Glyphs they are not | ⬜ |
| L3 | Changing the layout changes the sizes offered, and the size shown is that layout's | ⬜ |
| L4 | Typing `rs toml ` in an extensions box keeps the space and the caret; `a.b` shows a ⚠ line; `md` in a later line says *line 1* | ⬜ |
| L5 | ↑ ↓ move a line (the first cannot go up, the last cannot go down); ✕ removes it and the bar offers *Undo*, which brings it back with its comment | ⬜ |
| L6 | *Add a file type* adds a line before the `*` line, marked as having no extension yet | ⬜ |
| L7 | Narrow: the table becomes cards, nothing clipped at 560 px | ⬜ |
| L8 | Save, then in y-plore with glyphs: a file type's glyph and colour, and a new tab's layout, size and spacing | ⬜ |

## Icons and colours

| # | Check | Status |
| --- | --- | --- |
| C1 | Both tables show the file's entries, each with its picture (glyph) or swatches (light, dark); opening the screen does not mark the file *Unsaved* | ⬜ |
| C2 | Under each entry, *Used by…* lists the places in both files (a favourite's icon too) | ⬜ |
| C3 | Typing a name keeps the caret and the spaces; a name an earlier entry has, `-`, or `folder` for an icon shows its ⚠ line | ⬜ |
| C4 | Renaming `blue` lists it above the Colours table with its uses; renaming it back removes the list | ⬜ |
| C5 | The smiley button opens the glyph grid on the page of the icon's glyph; clicking a glyph changes the row's picture; the pages turn; hovering shows the code | ⬜ |
| C6 | Typing `E8A5` changes the glyph; `E8G` shows *not a glyph's code* and keeps the glyph | ⬜ |
| C7 | *File*: Browse… picks a `.dll`; its icons appear (symbols first, then the pictures); clicking one sets the index; imageres.dll's button fills the path | ⬜ |
| C8 | A colour's swatch opens the picker; the swatch follows it; Cancel puts it back; *Use for both themes* makes the two swatches one | ⬜ |
| C9 | ✕, *Put back the 25 icons*, *Put back the 8 colours* offer Undo, which brings back the entries with their comments | ⬜ |
| C10 | Narrow: the tables become cards, the grids wrap, nothing clipped at 560 px | ⬜ |
| C11 | Save; in y-plore, a favourite or file type using a changed icon or colour shows the change | ⬜ |

## Git

| # | Check | Status |
| --- | --- | --- |
| R1 | Every control shows the file's value; opening the screen does not mark the file *Unsaved* | ⬜ |
| R2 | The program: `git.exe` alone shows *not a full path*; a missing file *no such file*; *Browse…* fills the box | ⬜ |
| R3 | Turning off *Rows for deleted files* hides their fading; turning off *Badges* hides size, edge and folder badge | ⬜ |
| R4 | The states' table lists them in the order of urgency; ↑ ↓ move a row (the first cannot go up) | ⬜ |
| R5 | A state's icon replaces its shape (the shape combo shows nothing chosen); *None: the shape* gives it back | ⬜ |
| R6 | Narrow: the states' table becomes cards, nothing clipped at 560 px | ⬜ |
| R7 | Save, then in a trusted repository: a changed colour or shape, the column off, the panel only — each as chosen | ⬜ |

## Keys

| # | Check | Status |
| --- | --- | --- |
| K1 | Opening the screen does not mark the file *Unsaved*; each action shows y-plore's keys (go-box: Ctrl+L, Alt+D, F4) | ⬜ |
| K2 | A click on a key opens the dialog on it; OK with another key replaces it; Cancel changes nothing | ⬜ |
| K3 | *Add a key…* then F6 for *Move to the other pane*: the dialog warns *it will lose it*; after OK, *Next part of the window* has no key | ⬜ |
| K4 | ✕ removes a key; the last one gone, *No key*; ↺ (greyed until then) puts the own keys back | ⬜ |
| K5 | Undo after each of K2–K4 gives the keys back | ⬜ |
| K6 | Save, then in y-plore: the new keys work at once, the old ones no more, and the menus show the new ones | ⬜ |
| K7 | Narrow (560 px): each group's table becomes cards, nothing clipped; maximized: nothing stretched absurdly | ⬜ |
| K8 | A favourite's key that is now an action's: its dialog on Favourites says it is one of y-plore's own | ⬜ |
| K9 | A `<keys>` problem written by hand (an unknown action) shows on Keys, and the pane counts it | ⬜ |

## Pickers by name

| # | Check | Status |
| --- | --- | --- |
| P1 | Tabs: the start page's icon and colour buttons show the picture and name; each opens a grid under the fields, *None* first; choosing closes it | ⬜ |
| P2 | File list: the folder colour and each file type's icon and colour open their grid (the file types' under the row); greyed with Windows icons | ⬜ |
| P3 | A name the catalog has not shows *⚠ name (not in the list)* on its button | ⬜ |

## Favourites

| # | Check | Status |
| --- | --- | --- |
| F1 | The list shows the favourites of `y-plore-folders.xml` in order, one line each: icon (or a folder), colour dot, name, folder, key (greyed when by its place) | ⬜ |
| F1b | A click opens the favourite's fields under it (one at a time); a second click closes them; ↑ ↓ ✕ stay on the line | ⬜ |
| F2 | *Add a favourite…* opens the folder dialog; the favourite appears in y-plore's sidebar at once | ⬜ |
| F3 | Typing a name keeps the caret; y-plore shows the name; Undo gives back the name before the typing | ⬜ |
| F4 | The key dialog: Ctrl+D says *one of y-plore's own keys*, Alt+1 of the first favourite *the key of …*; OK writes, Cancel does not; the ✕ goes back to the key of its place | ⬜ |
| F5 | Icon and colour pickers write at once and close; y-plore's sidebar follows | ⬜ |
| F6 | ↑ ↓ reorder (and the `Alt+n` keys follow); ✕ moves its look to *Folder looks*; Undo puts it back | ⬜ |
| F7 | `Ctrl+D` in y-plore while the screen is open: the row appears | ⬜ |
| F8 | Narrow: the list and the open fields fit (the fields one column), nothing clipped at 560 px | ⬜ |

## Folder looks

| # | Check | Status |
| --- | --- | --- |
| L1 | The looks of the file are listed one line each (icon, colour dot, name, folder); a click opens the folder, icon and colour fields, a second closes them; *Give a folder a look…* adds one with the first icon | ⬜ |
| L2 | Changing the icon or colour shows in y-plore at once; *None* for both removes the row | ⬜ |
| L3 | Clicking the folder changes it; a folder that is a favourite is refused with the reason in the status | ⬜ |

## Git trust

| # | Check | Status |
| --- | --- | --- |
| T1 | The entries of `<git-trust>` show one line each: check / cross / folder, name, folder, the summary (*Git may run · and under it · shown · 2 accepted*); a click opens the three fields and the accepted settings | ⬜ |
| T2 | *Trust a folder…*: the question shows the folder and the sentence; Cancel writes nothing; OK with *every folder under it* writes `subfolders="yes"` | ⬜ |
| T3 | *Yes* on an entry asks; *No* and *As the folder above* are written at once | ⬜ |
| T4 | In an open entry, ✕ on an accepted setting removes it; y-plore asks again in that repository | ⬜ |
| T5 | A mistake typed into the file by hand: the three screens say so, every control greyed, nothing written | ⬜ |
| T6 | Undo after a change made, then y-plore changing the file: *changed since: nothing is undone* | ⬜ |

## Missing folders

| # | Check | Status |
| --- | --- | --- |
| X1 | A favourite whose folder was deleted shows a red ⚠ and *— not found* on its line (Favourites), and in *Not found* (Missing folders) | ⬜ |
| X2 | An entry on a USB disk unplugged (or a drive letter not there): amber ⚠ and *drive E: is not connected*, in *Cannot be reached*, not ticked by *Select every one not found* | ⬜ |
| X3 | A share that does not answer: the screens stay usable; after about 5 s, *did not answer within 5 s* | ⬜ |
| X4 | Plug the disk back, *Check again*: the entry leaves the screen and its mark goes | ⬜ |
| X5 | ✕ on one entry, then Undo; several ticked, *Remove the selected (N)*, then one Undo gives them all back | ⬜ |
| X6 | A favourite removed here leaves no line in Folder looks | ⬜ |
| X7 | Everything there: *Every folder of y-plore-folders.xml is there.* | ⬜ |

## Cut and copy

| # | Check | Status |
| --- | --- | --- |
| M1 | Both cards show the file's marks; the shipped file lights *Bar* in both; opening the screen does not mark the file *Unsaved* | ⬜ |
| M2 | Changing a part unlights the ready-made button and says *Your own look*; choosing a ready-made one then offers *Undo* | ⬜ |
| M3 | The preview follows each part: solid, dashed and dotted bar, its colour, the fill and its opacity, the name's colour, the icon faded | ⬜ |
| M4 | The bar colour is greyed with no bar; the opacity with no fill | ⬜ |
| M5 | The colour fields sit side by side when wide and stack when narrow | ⬜ |
| M6 | Save, then cut and copy a file in y-plore: the marks are those chosen | ⬜ |
