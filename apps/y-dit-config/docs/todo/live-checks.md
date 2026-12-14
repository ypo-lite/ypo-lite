# y-dit-config: live checks

Run by the user (`cargo build -p y-dit -p y-dit-config`, both in
`target\debug`). ⬜ to check · ✅ checked.

## The shell (phase 4): accepted by the user, 2026-12-14

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | `Ctrl+,` in y-dit | the settings app opens on General; `Ctrl+,` again brings it forward, no second window | ✅ |
| 2 | Go through the nine entries, make the window narrow | each page has its title; the pane becomes an icon rail | ✅ |
| 3 | Close on *Keys*, open again | opens on *Keys* | ✅ |
| 4 | *Edit XML…* and *Open folder* on General | `y-dit.xml` opens in y-dit; Explorer shows its folder | ✅ |
| 5 | Add `<what/>` to `y-dit.xml`, *Reload* | a banner lists it; it closes | ✅ |
| 6 | With no `y-dit.xml`: open, then *Save* | the status says Save creates it; the commented default is written, y-dit reloads | ✅ |

## General, Markdown, Clipboard, Tabs (phase 5)

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | Open each of the four screens, change nothing | the status stays *No unsaved changes*, *Save* disabled | ⬜ |
| 2 | General: turn *Reopen the last tabs* off, *Save* | y-dit applies it; the file keeps its comments; a `.bak` holds the old one | ⬜ |
| 3 | General: the read-only size: type a number, change the unit | the value follows; at `0` the unit is MB and greyed | ⬜ |
| 4 | Markdown: toolbar *Over the status bar*, *Save* | an open Markdown document moves its toolbar | ⬜ |
| 5 | Clipboard: change the entries with the slider and by typing | both agree; *Save* writes `<clipboard entries>` | ⬜ |
| 6 | Tabs: *Icon only*, then a fixed width, *Save*, with a pinned tab | the pinned tab changes at once in every y-dit window | ⬜ |
| 7 | Make the window narrow on each | cards stack, nothing is cut | ⬜ |

## Editor, Languages (phase 6)

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | Open both screens, change nothing | *No unsaved changes* | ⬜ |
| 2 | Editor: pick an installed font, then type another name | the box and the list agree; a name with spaces types well | ⬜ |
| 3 | Editor: size, line height, letter spacing; *Save* | y-dit changes at once | ⬜ |
| 4 | Editor: wrapping off | the three choices under it are greyed | ⬜ |
| 5 | Languages: *Add a language*, set a font and a size, *Done*, *Save* | a Markdown document takes them | ⬜ |
| 6 | Languages: empty the size box | the row says *as on Editor*; *Save* drops `font-size` | ⬜ |
| 7 | *Add* then *Cancel*; delete a row then *Undo* | nothing added; the row comes back | ⬜ |
| 8 | Make the window narrow on both | the table turns into cards; nothing cut | ⬜ |

## The preview (phase 7)

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | Open Editor beside y-dit on the same file kind | the same letters, size and colours | ⬜ |
| 2 | Change the size, the font, *Line numbers*, *Spaces and tabs* | the picture follows at once, unsaved | ⬜ |
| 3 | *Dark*, *Code* / *Markdown* | the picture changes; *Save* stays as it was | ⬜ |
| 4 | Drag the size slider | it stays smooth enough | ⬜ |
| 5 | Narrow the window | the preview goes above the settings; nothing cut | ⬜ |

## Colours (phase 8)

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | Open the screen, open a swatch, *Done* without touching | *No unsaved changes* | ⬜ |
| 2 | Choose a theme for the dark side; *Save* | y-dit takes it | ⬜ |
| 3 | Change *Keywords*: colour, *Bold*; *Cancel*; again, *Done* | put back, then kept; the preview follows | ⬜ |
| 4 | Drag in the picker | it stays smooth enough; no jump back | ⬜ |
| 5 | *Selection* with a see-through colour | the text shows through, here and in y-dit | ⬜ |
| 6 | *Light*, then a language, set a colour; *Save* | only that language, in light windows | ⬜ |
| 7 | *All of these as inherited*, then *Undo* | gone, then back | ⬜ |
| 8 | Narrow window | swatches wrap, preview above; nothing cut | ⬜ |

## Tab icons (phase 10)

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | Open Tabs with icons in the file, change nothing | symbols in their colours; *No unsaved changes* | ⬜ |
| 2 | *Add an icon*, a symbol, a colour, *Done*, *Save* | y-dit's tabs of that language take them | ⬜ |
| 3 | *Extensions*: type `log txt` with the space | the caret stays put; the title follows | ⬜ |
| 4 | Type an extension another rule has | said why; the other rule keeps it | ⬜ |
| 5 | *Another* colour, drag in the picker | the symbols follow; no jump back | ⬜ |
| 6 | Delete, then *Undo*; *Add* then *Cancel* | back; nothing added | ⬜ |
| 7 | Narrow window | the choices wrap; nothing cut | ⬜ |

## Keys (phase 11)

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | Open the screen; change the group; search `ctrl+s` | quick enough; *Save* stays off | ⬜ |
| 2 | Click a key, choose another, *OK*, *Save* | y-dit takes it, and shows it in its menus | ⬜ |
| 3 | Give a command the key of another | warned; the other has lost it | ⬜ |
| 4 | Pick a letter without Ctrl or Alt | *OK* is off, with why | ⬜ |
| 5 | ✕ a key, then *Undo*; ↺ a changed command | back | ⬜ |
| 6 | The dialog, narrow and wide window | all of it reachable | ⬜ |

## Themes (phase 9)

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | Look at a shipped theme; *Duplicate* it | the preview shows each; the copy can be changed | ⬜ |
| 2 | Change colours and styles of the copy, *Cancel* one, *Done* another | the preview follows | ⬜ |
| 3 | Type a new name, *Rename*; try `a/b` | renamed; `a/b` is refused, with why | ⬜ |
| 4 | Choose it on Colours, *Save* | the file is in `themes\`, y-dit takes its colours | ⬜ |
| 5 | Delete the theme in use | asked first; *Undo* gives it back before Save | ⬜ |
| 6 | Delete it, *Save* | the file is now `.xml.bak`, the side has the window's colours | ⬜ |
| 7 | Narrow and wide window | list, fields and swatches all reachable | ⬜ |

## Problem markers and the keyboard (phase 12)

| # | Do | Expect | |
| --- | --- | --- | --- |
| 1 | Type a font that is not installed on Editor, then put it back | a warning under the field and ⚠ in the pane, both gone after | ⬜ |
| 2 | Name a missing theme in `y-dit.xml`, give two commands `F2`, *Reload* | ⚠ on *Colours* and *Keys*, with why on the screen | ⬜ |
| 3 | Without the mouse: change a setting, open and close a row's editor, *Save* | all reachable with `Tab`, `Space`, `Enter` | ⬜ |

