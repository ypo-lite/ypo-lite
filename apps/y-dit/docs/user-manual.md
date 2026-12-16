# Y-Dit — user manual

Y-Dit is a text editor with tabs, made to use very little memory. This manual
says what works today. Every setting and command is in the
[configuration reference](configuration.md).

- [First steps](#first-steps)
- [Files and tabs](#files-and-tabs)
- [Sessions](#sessions)
- [Editing](#editing)
- [Selecting several places](#selecting-several-places)
- [Finding and moving around](#finding-and-moving-around)
- [The clipboard](#the-clipboard)
- [Markdown](#markdown)
- [Binary files](#binary-files)
- [Large files and logs](#large-files-and-logs)
- [Encodings, line endings and languages](#encodings-line-endings-and-languages)
- [The look](#the-look)
- [What is kept, and where](#what-is-kept-and-where)
- [Not there yet](#not-there-yet)

---

## First steps

Start `y-dit.exe`, or give it a file:

```sh
y-dit notes.md
y-dit main.rs:120        # at line 120
y-dit main.rs:120:8      # and column 8
```

| Do this | To get this |
| --- | --- |
| `Ctrl+N` or `Ctrl+T` | a new tab |
| `Ctrl+O`, or drop files on the window | open files |
| `Ctrl+S` / `Ctrl+Shift+S` | save / save as |
| `Ctrl+Shift+P` | the command palette: every command, by name |
| The icon at the left of the title bar, or `F10` | the menu |
| `Ctrl+,` | the settings app (`y-dit-config.exe` beside Y-Dit), else the settings file; saving applies it |

A second start of Y-Dit opens its file in a tab of the running window.

### The command palette

Type a few words of a command's name (*sort*, *pin tab*, *lang rust*). Every
word has to match. `Enter` runs the selected one; what you ran lately comes
first. `Escape` closes it.

---

## Files and tabs

If `y-dit` is stopped while saving, your file is as it was and
`<name>.y-dit-tmp` stays beside it; opening the file says so. `y-dit` never
deletes or writes over it: look at it, then delete it.

A file that is not UTF-8 (UTF-16, ANSI) is converted to be edited, and read
again after each save: a very large one holds the window meanwhile.

A tab whose file cannot be reached when `y-dit` starts (a share, a USB stick)
is not shown, but comes back at a later start; so does a pinned one whose file
is gone.

**Undo goes on after a save**: you can take back what was done before it (a
save that changes the line endings starts the history anew).

In the margin, a bar marks each **line that is not saved**, and a short one
under a line says lines were removed there; saving clears them, as does undoing
the change. (A new document with no file has none.)

A dot on a tab means it has changes that are not saved; point at it and it turns
into the close button. A middle click closes a tab. Tabs can be dragged into
another order.

**Right-click a tab** for: close, close others, close to the right, close all,
pin, reopen a closed tab, save, save as, reload, copy the path or the name, show
in Explorer, move to a new window. A **pinned** tab comes first, has no close button and survives
*Close all*.

**Moving a tab to another window.** Choose *Move to new window*, or drag the tab
out of the tab bar: let go anywhere for a window there, or on another Y-Dit
window's tab bar to put it in that one. Unsaved text goes with the tab; its undo
history does not. A second window's tabs do not come back at the next start
(closing it asks to save), but its unsaved text is backed up: see
[Sessions](#sessions). A file with unsaved changes is not moved into a window
that already has it open.

The **arrow** in the title bar lists the open tabs and the ones closed lately.

| Do this | To get this |
| --- | --- |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | next / previous tab |
| `Ctrl+W` | close the tab |
| `Ctrl+Shift+T` | reopen the tab closed last, the caret where it was |
| `Ctrl+R` | the recent files: type part of a name or a folder |
| `F5` | read the file again |

The menu's **Open recent** shows the last ten files that no tab has.

Y-Dit does not reload a file by itself: when another program changes or deletes
it, the status bar says so.

---

## Sessions

The tabs you have open come back at the next start, **unsaved text included**,
so closing the window asks nothing. Closing a single tab with changes still
asks. Set `<session restore="false"/>` to be asked at closing instead.

Unsaved text is **backed up while you work**: two seconds after you stop
typing, and at least every ten seconds while you go on. If Y-Dit or Windows
stops without closing it, the text is there at the next start, that of other
windows too (in the first window).

A **named session** is a set of files to come back to: in the menu or the
palette, *Sessions: Save as…*, *Load…*, *Rename…*, *Delete…*. It holds files
only, not untitled text. Loading one closes the current tabs first.

---

## Editing

| Keys | Does |
| --- | --- |
| `Ctrl+Z` / `Ctrl+Y` | undo / redo |
| `Ctrl+D` | duplicate the selection or the line |
| `Alt+Up` / `Alt+Down` | move lines |
| `Ctrl+Shift+K` / `Ctrl+J` | delete lines / join lines |
| `Ctrl+Shift+U` / `Ctrl+U` | UPPER CASE / lower case |
| `Ctrl+/` (`Ctrl+:` on a French keyboard) | comment or uncomment |
| `Shift+Enter` | a line break without the indentation |

In the menu and the palette: sort lines, remove duplicate lines, trim trailing
spaces, tabs to spaces and back. Sorting, removing duplicates, trimming and the
tab conversions act on the selected lines, or on the **whole document** when
nothing is selected.

A selection can be dragged elsewhere in the document; hold `Ctrl` to copy it.
Double click selects a word, triple click a line.

---

## Selecting several places

**A column.** `Alt` + drag, or `Alt+Shift` + arrows. `Alt+Shift` + click makes
the column from the caret to the click. If another program takes `Alt` + drag
(Y-Snap does), use `Shift+Alt` + drag.

**Several carets.** `Ctrl` + click adds one, or removes it. `Ctrl+Shift+D`
selects the word, then each next occurrence.

Typing, `Enter`, `Tab`, deleting, copy, paste and moving along the line work at
every caret. `Escape` or a plain click goes back to one.

---

## Finding and moving around

| Keys | Does |
| --- | --- |
| `Ctrl+F` / `Ctrl+H` | find / replace |
| `F3` / `Shift+F3` | next / previous match |
| `Ctrl+G` | go to a line (`1200`, or `1200:15` for a column) |
| `Ctrl+F2` | set or remove a bookmark |
| `F2` / `Shift+F2` | next / previous bookmark |

In the find box: `Enter` and `Shift+Enter` move between matches, `Tab` changes
box, `Enter` in the second box replaces, `Ctrl+Alt+Enter` replaces all,
`Escape` closes. You can match the case, whole words, or search only the
selection.

**Regular expressions.** The **.\*** button of the card turns them on. The syntax
is that of the Rust [regex](https://docs.rs/regex/latest/regex/#syntax) crate:
`\d`, `\w`, `\s`, `[a-z]`, `(…)`, `(?<name>…)`, `*`, `+`, `?`, `{2,5}`, `|`. There
is no lookahead and no backreference in the pattern.

- `^` and `$` are the start and the end of a line.
- `\n` is a line break, CRLF or LF, so a match can span several lines:
  `\{\n\s*\}` finds an empty block. A match longer than 64 KB is not found.
- In *Replace with*, `$1` or `${name}` is a group, `$0` the whole match, `$$` a
  dollar, `\n` a line break of the file's kind, `\t` a tab.
- With the button off, both boxes are plain text.

Replacing `^` with `// ` comments every line; replacing `(\w+)=(\w+)` with `$2=$1`
swaps the two sides.

Bookmarks are kept per file. *Bookmarks: List…* jumps to one.

---

## The clipboard

By default Y-Dit uses Windows' clipboard, as any program.

Press `Ctrl+Shift+V` (or *Edit → Internal clipboard*) to switch to Y-Dit's **own
list**: cut, copy and paste use it, and Windows' clipboard is left alone. A
panel on the right shows the entries.

**The panel**

- The entry `Ctrl+V` pastes has a coloured bar. Click another to pick it; a new
  copy takes the mark back.
- The button on each row pastes it at once. Point at a row to copy it to
  Windows' clipboard or delete it.
- What Windows' clipboard holds is shown first, apart: paste it, or add it to
  the list. `Ctrl+Alt+V` pastes it too.
- The chevron folds the panel to a narrow strip of numbers. Drag its left edge
  to change its width.
- *Clear* empties the list; the cross turns the internal clipboard off.

**With the keyboard.** The panel has a coloured frame while it has the keys.
`Ctrl+Shift+V` gives them to it, and pressed again turns the clipboard off.
Arrows move, `Enter` pastes, `Space` picks, `Delete` removes, `Escape` or `Tab`
goes back to the text.

The list is forgotten when Y-Dit closes, unless `<clipboard keep="true"/>`: it
is then written to disk, **passwords you copied included**.

---

## Markdown

A Markdown document (by its extension, or its language chosen in the status
bar) has a toolbar and a preview.

**The preview.** `Ctrl+Shift+M` shows it beside the text; drag the divider to resize.
The toolbar's two last buttons show it beside or alone. It follows the text as
you scroll, not the other way round. Each tab keeps its own view.

In the preview: select text, then `Ctrl+C` copies it as shown and `Ctrl+Shift+C`
copies the Markdown. Web and mail links open in your browser, links to Markdown
files open in a tab, others are not followed. Right-click a picture to view it
larger or copy it.

**Writing.** `Ctrl+B` bold, `Ctrl+I` italic, `Ctrl+K` link. The toolbar also has
strikethrough, code, headings, lists, task lists, quotes, images and tables; used
again on the same text, a style or a list mark comes off. `Enter` continues a
list or a quote, and ends it on an empty item. A web address pasted over words makes a link of them.

**Tables.** The table button opens a grid to choose the size. With the caret in
a table, it offers to insert, move and delete rows and columns. Tables are
written compact; *Align table* pads one.

---

## Binary files

A file with zero bytes in its first 64 KB that is not UTF-16 opens as binary,
**read-only**, with three views:

| View | Shows |
| --- | --- |
| Hex | the offset, 16 bytes in hexadecimal, and their characters |
| Binary | 64 bytes a row, as characters |
| Plain | lines of text |

Switch with **View:** in the status bar, the View menu, or `Ctrl+Shift+H`. `Tab`
moves between the hexadecimal and the character columns, and a copy takes the
one you are in. `Ctrl+G` asks for an offset, in hexadecimal as the rows show it,
or `#500` for a decimal one.

A text file taken as binary can be read again with *Reopen with encoding*.

---

## Large files and logs

A file over 10 MB opens **read-only** to protect it; click *Read-only* in the
status bar to edit it. The limit is `<files read-only-above="10MB"/>`.

**Follow** (menu *File*, or the palette) shows what another program adds to a
file, as `tail -f`. Scrolling up pauses it, and scrolling to the end resumes. It
works on UTF-8 files.

A line longer than 4 MB is shown in pieces. Sorting and the other commands that
rewrite text refuse more than 16 MB at once.

---

## Encodings, line endings and languages

The status bar shows the indentation, the encoding, the line ending and the
language. Click one to change it.

- **Reopen with encoding**: UTF-8, UTF-16 LE, UTF-16 BE or ANSI, when the one
  detected is wrong.
- **Change encoding** and **line endings** apply at the next save.
- **Language** sets the colours, the comment marks and whether the document has
  Markdown's tools. It follows the extension until you choose one.
- **Indentation**: tabs or spaces and the width, detected in code files.

---

## The look

`Ctrl+Plus`, `Ctrl+Minus`, `Ctrl+0` and `Ctrl` + wheel zoom the text; the
magnifier at the right of the status bar opens a slider (50 to 400 %).

In the *View* menu: line numbers, word wrap (`Alt+Z`), special characters
(spaces, line breaks, invisible characters).

The window follows Windows' light or dark mode. Editor colours, themes, fonts
and tab icons are set in the [settings app](../../y-dit-config/docs/user-manual.md)
(`Ctrl+,`) or in [`y-dit.xml`](configuration.md).

---

## What is kept, and where

The settings are next to `y-dit.exe` if `y-dit.xml` is there, else in
`%APPDATA%\Ypo-Lite\`, with your themes. What Y-Dit writes for itself is in
`%LOCALAPPDATA%\Ypo-Lite\y-dit\` (with a `y-dit.xml` beside the program, in
`y-dit-data\` there too).

| File or folder there | Holds |
| --- | --- |
| `sessions.xml` | the last session and the named ones |
| `backup\` | unsaved changes, compressed unless `<session compress="false">` |
| `tmp\` | working copies of files that are not UTF-8, deleted when you close them or `y-dit` ends |
| `windows\` | unsaved changes of other windows |
| `move\` | a tab on its way to another window |
| `recent.txt` | the recent files |
| `bookmarks.txt` | the bookmarks |
| `clipboard.bin` | the clipboard list, only with `keep="true"` |
| `clipboard-panel.txt` | the panel's width, and whether it is folded |

---

## Not there yet

Editing bytes in a binary file, scrolling the text
from the preview, an installer entry.
