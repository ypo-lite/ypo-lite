# Y-Dit — configuration and next features (draft, to review)

Written 2026-12-12. Step A, step B (but single instance), the line numbers and the title bar menu
are built, committed and checked live by the user (2026-12-12); the rest is not.
Memory with the `ypo-lite` README open, as the user read it: 2496K / 16016K. It follows `plan.md` (whose rules
still hold: memory is the product, never read a file whole, never lose text).

## Order

A to F are the first list; G to O were added on 2026-12-12 after a review of
what an advanced editor is expected to do (decided by the user that day). The
letters are names, the rows are in the **proposed** order.

| # | Step | Holds | Size |
| --- | --- | --- | --- |
| A | Commands, keys, `y-dit.xml` | the base of every later shortcut and option | medium |
| B | Files | open, Save As, reload, single instance (**left**) | medium |
| C | Editor comforts | line numbers, duplicate, special characters | small |
| D | Input bar | go to line, find, replace | large |
| G | Long lines | horizontal scroll, word wrap (**built**) | large |
| H | Editing comforts 2 | auto-indent, line operations, text transforms, zoom, save in the close prompt, drag and drop of text (**built**) | medium |
| I | Status bar and encodings | clickable parts, reopen with an encoding, language of a document | medium |
| J | Huge files | read-only mode, follow the end of a file | medium |
| K | Selection | column mode, then multiple cursors | large |
| L | Code | more colours, comment toggle, brackets, current line, indentation detection | medium |
| M | Markdown helpers | a toolbar by mode, an overlay later | medium |
| N | Navigation | bookmarks, reopen a closed tab, `file:line:column` | small |
| E | Internal clipboard | the ring and its panel | medium |
| F | Sessions | create, load, rename, delete | medium |

**The menu (built and checked 2026-12-12; decided by the user: as
Opera does it)**: no menu bar; a button with the program's icon at the left of
the title bar (`menu_button` of `y_core::frame`, off in Y-Plore) opens the
commands with their keys; `menu` (F10) does the same. The icon is
`rsc/y-dit.ico`, also the window's and the executable's. A toolbar (plan D7) can still come at any point.

**Sub-menus (built 2026-12-13, live check pending; decided by the user that
day)**: they open **beside their row** (`Item::Submenu` of
`y_core::popmenu`), on hover after 250 ms, at once by a click, Right or Enter;
Left and Escape go back a level. The app menu is *New tab*, *Open*, *Save*,
then *File*, *Edit* (with *Lines* and *Convert*), *Search*, *View*, then
*Settings* and *Exit*. Live check: hover in and across rows, the keys, a
window near the right and bottom edges of the screen, dark theme.

**Command palette (built 2026-12-13, live check pending; user that day)**:
`command-palette` (Ctrl+Shift+P, and in the app menu) opens a card at the top
of the window: every command but `menu` and itself, as *Group: name* with its
key, filtered by `y_core::matcher` (every word typed must match). The commands
run from the palette come first, the latest leading (8, until the app closes);
with words typed, only if they match better than by stray letters. What cannot
run is greyed and passed over. Escape, the same keys, a click elsewhere or
another window closes it. Code: `palette.rs`, `palette/list.rs`,
`app/palette.rs`. Possible later: open tabs, `:line`, the choices of step I.
Live check: typing and the accented letters, the keys, mouse and wheel, dark
theme, from the preview mode and from a find box.

## A — Commands, keys, configuration — built and checked 2026-12-12

As built, against what follows:

* Commands: `apps/y-dit/src/commands.rs`; the file: `src/config.rs`, its
  commented default `rsc/y-dit.xml`; the shared keys and table:
  `y_core::keys` (Y-Plore uses them too).
* Only the commands that do something exist: new, save, close-tab, next-tab,
  previous-tab, preview, settings, undo, redo, cut, copy, paste, select-all.
  The others of the table below come with their step.
* A key without Ctrl or Alt is refused unless it is F1 to F24: it would take a
  key the text needs.
* No `<files>` yet: an untitled document cannot be saved before B.
* A tab is a fixed number of cells (as before), not a jump to the next tab
  stop.
* A file that is not XML keeps the settings in use (the defaults at start).

### Commands

Today the keys are matched by hand in two places (`app/input.rs` and
`Editor::key`). They become one list of **commands**, each with a stable name:

* `y-editor` gets `Command` (undo, redo, cut, copy, paste, select-all, later
  duplicate...) and `Editor::run(command)`. Caret movement, Backspace, Delete,
  Enter and Tab stay fixed keys.
* `y-dit` holds the table `keys → command` (defaults, then the file's entries),
  used by the key handler, the right-click menu (which shows the keys in use)
  and later the menu bar.
* `Keys`, `parse_keys` and `parse_key_list` move from
  `apps/y-plore/src/settings/keys.rs` to `y-core`: second user.
* **AltGr**: a bound `Ctrl+Alt+...` must not swallow `#`, `{`, `@` on AZERTY.
  It matches with the left Alt only; the right Alt (AltGr) types.

Default keys (proposed):

| Command | Keys | Command | Keys |
| --- | --- | --- | --- |
| new | Ctrl+N, Ctrl+T | find | Ctrl+F |
| open | Ctrl+O | find-next / previous | F3 / Shift+F3 |
| save | Ctrl+S | replace | Ctrl+H |
| save-as | Ctrl+Shift+S | go-to-line | Ctrl+G |
| reload | F5 | duplicate | Ctrl+D |
| close-tab | Ctrl+W | clipboard-panel | Ctrl+Shift+V |
| next / previous tab | Ctrl+Tab / Ctrl+Shift+Tab | special-characters | none |
| preview (beside) | Ctrl+P | settings | Ctrl+, |
| line-numbers | none | word-wrap | Alt+Z |
| preview-only (alone) | none | next-view (binary files) | Ctrl+Shift+H |

The preview (2026-12-14): for Markdown documents only, and each tab has its own
view. `preview` switches the text alone and the split; `preview-only` shows the
preview alone and goes back to what there was. A tab's view is in the session.
`preview-only` has no key (decided by the user 2026-12-14): the Markdown toolbar
has a button for each of the two, the one shown lit, and the toolbar stays with
the preview alone, its writing buttons dimmed.
A link followed from the preview opens its document with the same view.

### The file

`y-dit.xml`, found as the other apps' files are (next to the executable first,
else `%APPDATA%\Ypo-Lite\`). Read by `y_core::xml`: malformed aborts (the
defaults are used and the status bar says why), unknown warns.

```xml
<y-dit>
  <editor font="Consolas" font-size="14" tab-width="4" indent="tabs" colours="true"/>
  <preview renderer="auto" sync-scroll="true"/>
  <keys>
    <key action="duplicate" keys="Ctrl+D, Ctrl+Shift+D"/>
    <key action="preview" keys=""/>
  </keys>
</y-dit>
```

* A setting appears in the schema **with the feature that reads it** (C adds
  `<show>`, E adds `<clipboard>`, F adds `<session>`).
* The *settings* command opens `y-dit.xml` in Y-Dit (written with the defaults,
  commented, if absent); saving it there applies it. No file watcher, no
  settings app for now (plan D8).

## B — Files — open, Save As, reload built and checked 2026-12-12

As built: `open`, `save-as`, `reload` commands, drops, `<files>` for new
documents. A file opened replaces an untouched "Untitled" that is the only
tab. A file changed or deleted outside is said in the status bar; **nothing
reloads by itself** (still to decide). Reload keeps the caret by bytes (not by
line number, which is not known until the lines are counted again), in its
column. A save over a changed file is refused; Save As may write over it,
except when the text is read from that very file (it can no longer be put
together: reload). **Single instance (`<window open-in>`) is not built.**

* **Open**: the system dialog (`y_core::dialog::open_files`, several files).
  A file already open is shown, not opened twice. Files dropped on the window
  too.
* **Save As**: needs a save dialog in `y_core::dialog`, and `begin_save` to
  another path. Save on an untitled document becomes Save As. The encoding and
  line ending are kept.
* **Reload**: asks first if the document is modified; keeps the caret's line
  and the scroll; the undo history is lost. The same step notices a file
  changed outside (size and time, checked when the window or the tab is
  activated) and says so in the status bar; an unmodified document could reload
  by itself (to decide).

## C — Editor comforts — built 2026-12-12, live check pending

As built: `duplicate` (Ctrl+D) repeats pieces (`Buffer::repeat`); a last line
without a break gets one. **The caret and the selection stay as they are**
(decided, user 2026-12-12), against the text below: the copy is not selected,
and the caret stays on the original line. `special-characters` (no key, in the menu) switches
the three of `<show>` at once. Marks are in `y-editor/marks.rs`: a named
character takes a cell a letter, so the column in the status bar counts it.
The kind of break shown is the line's own (a mixed file shows both). The
joiner inside an emoji is left alone. Live check: a file with tabs, spaces,
mixed endings, `U+00A0`, `U+200B`; caret, selection and clicks on a marked
line; Ctrl+D with and without a selection, undo.

* **Line numbers** (built and checked 2026-12-12), in a gutter left of the text (`<show line-numbers="true"/>`,
  command `line-numbers` to toggle; shown by default, proposed). Only the
  visible rows are numbered: the top one by `Buffer::line_of`, the next ones by
  counting down. A number shown is exact, as in the status bar: while the
  lines are still being counted, the gutter is left blank past the point
  reached. A line too long to be one row has a number on its first row only. Its width follows the total (the estimate while counting, four
  digits at least), so it does not jump. The mouse, the caret, the horizontal
  and the input method position start after it; a click or a drag in the
  gutter selects whole lines.
* **Duplicate**: with a selection, a copy is inserted after it and the copy is
  selected; without one, the line is copied below, the caret keeping its
  column on the copy. One undo step. The piece table can repeat pieces, so a
  large selection costs no memory.
* **Special characters**, a toggle (`<show whitespace eol control/>`):
  spaces `·`, tabs `→`, line ends `CR` / `LF` / `CRLF`, control characters as
  boxed names (`SOH`, `ESC`, `DEL`), and the invisible or misleading Unicode:
  U+0085, U+2028, U+2029, NBSP, zero-width and direction marks. U+2028 and
  friends are **shown as marks, they do not break the line** (line numbers
  stay those of other tools). Marks take cells, so `width.rs` must give the
  painter, the caret and the mouse the same widths.

## D — Find, replace, go to line — built 2026-12-13, live check pending

As built (the display was decided by the user that day):

* A **card at the bottom centre** of the editor (`findbar.rs`), with native
  edit boxes; *Go to line* uses the same card (`1200` or `1200:15`). A match is
  scrolled above it.
* Commands `find` (Ctrl+F), `replace` (Ctrl+H), `find-next` / `find-previous`
  (F3, Shift+F3), `go-to-line` (Ctrl+G), also in the title bar's menu. In the
  boxes: Enter and Shift+Enter go to the next and previous match, Tab changes
  box, Enter in the second one replaces and Ctrl+Alt+Enter replaces all,
  Escape closes.
* Search as you type, match case, whole word, in selection (on by itself when
  the card opens on a selection of several lines). Every match shown is marked;
  the status says "3 of 12".
* The search is `y_text::search`, run on a **worker** over a copy of the piece
  table, and dropped when something else is asked.
* **Replace all** is one step of undo. It refuses past 100,000 matches;
  streaming to a new scratch copy is left.
* Left out: regular expressions (later), a history of what was searched, a
  match past the right edge of the window is scrolled to (G).

## E — Internal clipboard

**Built 2026-12-14** (tests pass, live check pending). As built, against what
follows, with the user's answers of that day:

| Question | Answer |
| --- | --- |
| Kept between runs? | A setting, off: `<clipboard keep="true"/>` writes `y-dit-clipboard.bin` beside the sessions (first window only); off removes it |
| Turning it on | **Changed after the first try**: the panel is the switch. `clipboard-panel` (Ctrl+Shift+V, *Edit → Internal clipboard*) turns it on with the panel and off again; the setting says how Y-Dit starts |
| Making room | The panel folds to a strip of numbers, and its left edge is dragged (180 px to half the window) |
| A click on a row | Picks it: `paste` takes it, until something new is copied. A button on each row pastes at once |
| After a paste from the panel | It stays open, the keys go back to the text |

* `clipboard.rs` (the list, its bounds, the picked entry), `clipboard/panel.rs`
  (the panel, painted by the window), `app/clipboard.rs`.
* The panel: at the right, 280 px as it opens. Windows' text first, apart, with
  *paste* and *add*; then the entries. The picked one has a bar and names the
  keys of `paste`. *Paste* is on every row; *copy to Windows* and *delete* show
  on the row under the pointer. *Clear*, fold, close. With the keys: arrows,
  pages, Enter (paste), Space (pick), Delete, Escape (back to the text).
* The keys on the list show as a frame and a title of the accent's colour,
  and the text's caret hides. A click on the list gives them (not a paste);
  Ctrl+Shift+V gives them if the text has them, and turns the clipboard off if
  the list has them. Escape, Tab and any shortcut give them back to the text.
* Folded: a number an entry, the picked one filled, its words in the tooltip.
  Folded or not and the width are kept in `y-dit-clipboard-panel.txt`.
* Turning it off keeps the list for the rest of the run.
* Cut, copy, paste and the preview's copy use the list. Still Windows': *Copy
  path*, *Copy name*, a link's address, a picture, and the boxes of the find
  card and the prompts.
* The same text is not listed twice: it comes back first. Pasting an entry does
  not move it in the list.

Off by default. When on, cut, copy and paste use Y-Dit's own list and leave the
system's clipboard alone. A **side panel** lists the entries (first lines and
size): paste, copy to the system clipboard, delete, clear all. Bounds:
a number of entries and a total size, so it cannot grow without limit.

**Text from another program** (decided, user 2026-12-12: configurable). The
panel always shows what the system clipboard holds, as a preview entry apart
from the list, with *paste* and *keep* (copy it into the list). The setting
says what else happens (values proposed):

```xml
<clipboard internal="false" entries="50" max-size="16MB" system="separate"/>
```

| `system` | A URL copied in the browser is pasted with |
| --- | --- |
| `separate` (default) | the *paste-system* command (Ctrl+Alt+V); Ctrl+V keeps pasting the list |
| `import` | Ctrl+V: it becomes the newest entry when Y-Dit gets the focus |
| `panel` | the panel's preview entry only |

`paste-system` is Ctrl+Alt+V in every mode.

## F — Sessions

A named set of tabs: for each, the path, the caret, the top line and the mode;
and which tab was active. Commands: save as a new session, load, rename,
delete, from a list. Kept in `y-dit-sessions.xml`, apart from the settings,
since the app rewrites it.

**Unsaved text is kept** (decided, user 2026-12-12), untitled tabs included, as
Notepad++ does: closing Y-Dit asks nothing. For a file, the backup holds **the
changes, not the text** (the piece list and what was typed), so a 1 GB file
with three edits costs a few bytes. It is bound to the file's size and time: if
the file changed meanwhile, the backup cannot be applied blindly, so Y-Dit says
so and keeps it (rule 4). Backups are also written while editing, after a short
idle, so a crash loses little. Closing a **tab** still asks.

**Built 2026-12-14** (live check pending), with single instance.

| Question | Answer (user, 2026-12-14) |
| --- | --- |
| The last session at start | Comes back, unsaved text included; `<session restore="false"/>` asks to save at closing instead |
| Loading a named session | Only the session: the tabs close first, asking about unsaved changes |
| A file changed while Y-Dit was closed | The unsaved version is shown (files up to 16 MB, from a copy), and the status bar says so |
| A second start with no file | The running window comes to the front |

Kept beside the settings: `y-dit-sessions.xml` (the last session and the named
ones) and `y-dit-backup` (per unsaved document, `<key>.changes`, the piece
list and what was typed, and `<key>-<size>-<time>.orig`, a copy of the file up
to 16 MB). Written 2 s after the last change, and at closing. Restored text has
nothing to undo and counts as modified. What cannot be put together again is
left in the folder (`.typed.txt`, `.lost`). A named session holds files only.
Only the first window keeps the last session; a window of
`<window open-in="window"/>` asks to save as before. Without restoring, what
has unsaved text still comes back if Y-Dit did not end properly.

**Live checks:** close and start with a changed file, an untitled one, a pinned
one, a UTF-16 or ANSI one; change a file while Y-Dit is closed; kill the
process and start; save, load (with an unsaved tab), rename and delete a
session; a second start, with and without a file, window minimized; several
files opened together from Explorer; shut Windows down.

**One window or several** (decided, user 2026-12-12: configurable). Y-Dit is not
single-instance today (`main.rs`), although `plan.md` step 1 says so:

```xml
<window open-in="tab"/>   <!-- tab (default): the running window; window: a new one -->
```

With `open-in="window"`, several processes share the session file: the last
writer must not erase the others' tabs. To design with F.

## G — Long lines: horizontal scroll and word wrap — built 2026-12-13, live check pending

As built (decisions of the user that day):

* **Screen rows** (`y-editor/view/rows.rs`): the top, the caret's moves, the
  clicks and the selection go by row, one a line without wrapping. Lines are
  measured and broken in chunks (`view/line.rs`), what was found being kept for
  the lines looked at.
* **Across**: a scrollbar at the bottom, only when a line is wider than the
  window, as far as the **widest line seen**; Shift+wheel, the tilt wheel, and
  a drag of the selection past an edge.
* **Wrap**: command `word-wrap` (Alt+Z), in the menu, `<editor wrap="false"/>`.
  It breaks after a blank, and at the edge where there is none (binary content).
  `wrap-indent`: `indent` (under the line's indent, half the width at most),
  `left`, or `auto` (the default: left for Markdown, plain text and a document
  with no file).
* Home and End stop at the row first, then go to the line's ends.
* `LINE_CAP` is gone. The **4 MB** cut of `y-text` stays (left to do): a longer
  line is shown in pieces. A line is coloured up to its first 64 KB.
* Live check: a long code line and a long prose line, wrap on and off (Alt+Z),
  Up/Down/Home/End on wrapped rows, clicks and a selection there, the bar and
  Shift+wheel, find a match far to the right, a tab and an emoji at the left
  edge when scrolled.

The plan was:

* **Horizontal scroll** first: a first column, a scrollbar, Shift+wheel and the
  tilt wheel; the caret is kept in view. A line is read and painted **in
  windows**, never laid out whole, which also lifts `LINE_CAP`.
* **Word wrap**: command `word-wrap`, `<editor wrap="false"/>`, off by default.
  Only the visible rows are wrapped. A line number is on the first row of its
  line; Up, Down, Home, End, clicks and the gutter then work by screen row.
  The scrollbar stays by byte offset.

## H — Editing comforts 2 — built 2026-12-13, live check pending

As built, against what follows:

* Sort, remove duplicates, trim and the tab conversions act on the lines of the
  selection, on the **whole document** with none (decided). Upper and lower
  case act on the selection or the word at the caret; move, delete and join on
  the caret's line.
* What rewrites text reads it, up to 16 MB at once; over that it is refused and
  the status bar says so. Move and delete lines repeat pieces: any size.
* Keys: Alt+Up, Alt+Down (move), Ctrl+Shift+K (delete lines), Ctrl+J (join),
  Ctrl+Shift+U (upper), Ctrl+U (lower); Ctrl+Plus, Ctrl+Minus, Ctrl+0 and the
  wheel with Ctrl (zoom). The others have no key.
* Sort is by bytes (no locale). Spaces to tabs converts the indents only.
* Menus: "Lines" and "Convert" are sub-menus, in the app menu (under *Edit*)
  and the right click; line numbers, word wrap, special characters and the zoom
  are under "View" (see the menu, above).
* Close: one question for each modified document, its tab shown; Cancel, or a
  save that fails or is given up, keeps the window open
  (`y_core::dialog::ask_save`). Windows shutting down is not asked about.
* Drag and drop stays **inside the document** (decided, no OLE); let go outside
  the text, or Escape, drops nothing.

* **Auto-indent** (decided): Enter keeps the indentation of the line,
  **Shift+Enter** inserts a plain break. `<editor auto-indent="true"/>`; with
  `false` the two are swapped (Enter plain, Shift+Enter indents).
* **Line operations**: move up and down, delete, join, sort, remove duplicates.
* **Text transforms**: upper and lower case, trim trailing spaces, tabs to
  spaces and back. Each is one undo step. On a huge selection they stream, as
  Replace all does (D), or refuse past a limit.
* **Zoom**: Ctrl+wheel, `zoom-in`, `zoom-out`, `zoom-reset`. It does not change
  `font-size` in the file.
* **Close prompt**: Save / Don't save / Cancel.
* **Drag and drop** of the selected text: move, or copy with Ctrl.

## I — Status bar, encodings, language — built 2026-12-13, live check pending

As built:

* The bar (`app/status.rs`) is in **parts** (`TextView::status`,
  `view/status.rs`): position (go to line), size and place (not clickable),
  indentation, encoding, line ending, language, and at the right end the zoom.
  A click opens a menu **above** the part, the current value ticked.
* **Zoom** (decided by the user that day): a magnifier and the percentage,
  always there, open a **panel** (`zoompanel.rs`) with a slider (50 to 400 %,
  100 % in its middle), minus, plus and 50 to 200 % buttons. The zoom is now a
  percentage of `font-size`, stepping by 10 % (keys, Ctrl+wheel); `zoom-50`...
  `zoom-200` are commands. The editor only: **not the preview** (left for
  later).
* Every choice is a **command** (`reopen-*`, `encoding-*`, `line-ending-*`,
  `language-*`, `indent-*`, `tab-width-*`), so the palette lists them and
  `<keys>` can bind them. None has a key.
* *Reopen with encoding* reads the file again (`y_text::encoding::open_as`),
  asking first if modified; *Reload* goes back to detecting. *Change encoding*
  and *Line endings* apply at the next save and mark the tab modified; a new
  empty document just takes them. A file is read back after a save in the
  encoding it was written in.
* Choosing a line ending for a mixed file makes every break that one, the
  kind shown included.
* **Invalid UTF-8** further than the detection looks is found by the line
  counter and said in the encoding's part.
* **Language** (`y-editor/language.rs`): by the extension, or chosen; it says
  whether the text is coloured and, with `wrap-indent="auto"`, where a wrapped
  line goes on. The colours are still the same for every language (L).
* **Indentation** chosen in the bar is the document's, over the settings.
* Not kept between runs (sessions, F). Read-only and follow parts come with J.
* Live check: each part's menu and its hover, dark theme, a window at the
  bottom of the screen; an ANSI file and a UTF-16 one, reopened and converted,
  on copies.

The plan was:

* The status bar is in **parts**, each clickable: line and column (go to line),
  encoding, line ending, language, indentation, zoom, read-only, follow.
  `Editor::status()` gives the parts instead of one string.
* **Encodings**: detection reads 64 KB and can be wrong. *Reopen with
  encoding* reads the file again as the one chosen (asks first if modified);
  *Save with encoding* and *line ending* use `set_encoding` and
  `set_line_ending`, which nothing calls today. A file that turns out not to be
  valid UTF-8 further on says so in the status bar.
* **Language** of a document: from the extension, changeable by hand, so that
  an "Untitled" or a file with no extension can be Markdown or any other. It
  drives the colours (L), the comment toggle (L) and the Markdown toolbar (M).

## J — Huge files: read-only and follow — built 2026-12-13, live check pending

As built:

* **Read-only**: command `read-only`, ticked in the menu's *File*; a
  *Read-only* part in the status bar, a click turns it off. A file over
  `<files read-only-above="10MB"/>` (0: never) opens so. Refused on a document
  with changes. Save is refused; Save As is not.
* **Follow** (`view/follow.rs`): command `follow`, the same two places; the
  part says *Following (paused)* when scrolled up, and scrolling back to the
  end resumes. Looked at every 500 ms, background tabs too. UTF-8 files read
  in place only (not UTF-16, ANSI, CR).
* What was added is taken by `Source::grow` and `LineIndex::extend`; a file
  shorter, or whose last 256 bytes read are gone, is **read again** and shown
  from its end (log rotation). A file that cannot be opened for a moment is
  tried again.
* Following stops at *Save As*, and if the replaced file is no longer UTF-8.
* Left: a followed converted file; the preview follows only its editor's top.
* Live check: a log written by another program (slowly and fast), scroll up
  and back, rotate it (rename and recreate), a file over 10 MB.

The plan was:

* **Read-only** (plan D10): a command and a status bar part; no edit, no save.
  **Proposed** above a size (`<files read-only-above="10MB"/>`): the file opens
  read-only and one click allows editing.
* **Follow** (`tail -f`): command `follow`. The file's new size is checked on a
  timer, the new bytes are indexed and the view stays at the end; scrolling up
  pauses it. The document is read-only while following. A file that shrank or
  was replaced is read again. `Source` keeps the size it had at open today.
  **Proposed**: UTF-8 first; a converted file (UTF-16, ANSI) later.

## K — Selection: column mode, then multiple cursors — built 2026-12-13, live check pending

As built (`y-editor/src/view/multi.rs`, `multi/edit.rs`,
`y-text/src/buffer/each.rs`):

* **Column**: Alt+drag (with Y-Snap running, which takes Alt+drag to move
  windows: **Shift+Alt+drag**), Alt+Shift+arrows. **Alt+Shift+click** makes
  the column from the caret to the click, as in Notepad++ (asked by the user
  that day); so does Shift+Alt+drag, whose first corner is the caret. A short line takes the text **at its
  end** (decided by the user that day). Lines, not screen rows. Typing turns
  the column into a caret a line.
* **Carets**: Ctrl+click adds one (on a caret: takes it away), then
  Ctrl+drag selects. `select-next` is **Ctrl+Shift+D** (decided: Ctrl+D stays
  Duplicate): the word, then each next occurrence, whole words if it started
  from a word. Escape or a plain click: one caret.
* At every caret: typing, Enter, Tab, Backspace, Delete (and by word), copy
  (a line each), cut, paste (as many lines as carets: one each), Left, Right,
  Home, End and by word. **The others act on the main caret only** and drop
  the rest: up, down, pages, the line commands, case, duplicate.
* One step of undo per edit, one for a run of typing (the history does not
  grow with it). Undo leaves one caret.
* 10,000 carets at most; a taller column is refused when something is done.
* Live check: AltGr characters in a column, Alt let go after a drag (no
  keyboard lost), Y-Snap running at the same time, a wrapped file, typing in
  a column of thousands of lines.

The plan was:

Decided: column mode first, multiple cursors after, on the same base.

* **Column**: Alt+drag and Alt+Shift+arrows select a rectangle of cells.
  Typing, Delete and paste apply to each line, as one undo step. A rectangle is
  kept as two corners, so its cost does not grow with its height. With word
  wrap on, it works on lines, not screen rows (**proposed**).
* **Multiple cursors**: Ctrl+click adds one, a command adds the next occurrence
  of the selection, Escape returns to one. Their number is bounded.

## L — Code — built 2026-12-13, live check pending

As built:

* **Colours**: a table per language in `y-text/src/lexer/syntax.rs`, markup in
  `lexer/markup.rs`. XML (and the project files), HTML, CSS, PowerShell,
  shell, batch, SQL, YAML, INI added; C, Rust, Python and the others no longer
  share one rule (`#include` is not a comment, nor Python's `//`). The same
  lexer colours the Markdown preview's fences. The status bar's language menu
  is in groups.
* **Toggle comment**: `toggle-comment`, Ctrl+/ on a US keyboard, **Ctrl+:** on
  a French one. XML, HTML and CSS wrap each line.
* **Brackets**: `()[]{}` by the caret and its pair are marked, 64 KB away at
  most. Those in strings and comments are counted too.
* **Auto-closing**: `<editor auto-close="true">`, **off** by default.
* **Current line**: `<show current-line>`, on. Not with a selection.
* **Indentation** seen in the first 64 KB of a file of code (three indented
  lines at least), over the settings; `<editor detect-indent="false">`.
* Left: JavaScript and CSS inside HTML, YAML's `|` blocks.
* **Markdown** (asked by the user that day, `lexer/markdown.rs`): headings,
  links, code, comments and the marks of lists, quotes and emphasis; the text
  stays plain and still wraps as prose. The code of a fenced block is coloured
  as its language (one colour without one); a block that opened more than
  64 KB above is not seen.
* **Colours of one's own** (asked too): `<colors theme="dark|light">` in
  `y-dit.xml` (`config/colors.rs`), the four kinds of code, Markdown's heading,
  link and code, and what is behind the text.
* **Themes, styles, faces** (asked next): theme files (`config/theme.rs`;
  monokai, solarized-dark, solarized-light, high-contrast shipped in
  `rsc/themes/`, or `themes\name.xml` next to the settings); bold, italic and
  underline on any kind of text, Markdown's `**`, `*` and headings shown so;
  `<colors language>`; the editor's own surfaces; `font-weight`,
  `line-height`, `letter-spacing` and `<language>` faces. Left out: more kinds
  of word (functions, types), the window's chrome and the preview's page in a
  theme, a command or screen to pick a theme; a theme file edited is read at
  the next reading of the settings.

The plan was:

* **More colours**: XML (`y-dit.xml` is edited here), HTML, CSS, PowerShell,
  shell, batch, SQL, YAML, INI. The lexer knows one C-like shape today: it
  needs one per family.
* **Comment toggle** on the line or the selection.
* **Brackets**: highlight the match (searched within a bounded distance),
  optional auto-closing.
* **Current line** highlighted.
* **Indentation detected** from the first lines of a file; the setting is used
  when the file does not say.

## M — Markdown helpers

Decided: a **toolbar by mode**, shown when the document's language is Markdown
(so also on an "Untitled" set to Markdown, I). An **overlay** near the
selection may come later.

Decided by the user, 2026-12-13:

| Question | Answer |
| --- | --- |
| Where is the toolbar? | Configurable: under the tabs (default), at the bottom, or off |
| Buttons | Bold, italic, strikethrough, code, heading, list, numbered list, task list, quote, link, image, table |
| Heading button | A small menu: Heading 1 to 6, Plain text |
| Typing helpers | Enter goes on with lists; a URL pasted over words makes a link; a command aligns a table |

**Editing (built 2026-12-13, live check pending).** `y-editor`,
`view/markdown.rs` and `view/markdown/`: each helper is a toggle, one step of
undo, done with one caret, nothing outside Markdown. Commands: `bold`
(Ctrl+B), `italic` (Ctrl+I), `link` (Ctrl+K), `strikethrough`, `code` (a
fenced block over several lines), `image` (asks for the file, its path written
from the document's folder when under it), `heading-1` to `heading-6`,
`paragraph`, `bullet-list`, `numbered-list`, `task-list`, `quote`, `table`,
`align-table`. In the menus of a Markdown document (*Markdown*) and in the
palette. `<markdown continue-lists paste-link/>`, both on.

**Tables (decided by the user 2026-12-14, after trying the first version).**
Written **compact** (`|a|b|`), never padded: padding falls apart as soon as
the cells are typed in; `align-table` pads one on request. `table` opens a
**grid** to choose columns and rows (up to 8 x 8, the titles' row among them;
arrows and Enter too). With the caret in a table the Table button opens a menu
instead: rows and columns inserted, moved, deleted (`table-row-*`,
`table-column-*`), leaving the other cells as typed.

Left simple: a list goes on inside a fenced block too; the items after a new
numbered one are not renumbered; a table's columns are counted in characters,
so wide ones (CJK, emoji) do not line up.

**Toolbar (built 2026-12-13, live check pending).** `app/toolbar.rs`; the look
chosen on a picture by the user: flat icons at the left, thin dividers between
the groups, no state shown (a lit button is the one under the pointer). Shown
for a Markdown document while its text is (not in the preview alone), dimmed
while it cannot be edited, a tooltip with the key on each button; Heading
opens its menu. `<markdown toolbar="top|bottom|false"/>`, `top` if not said.

Live check: each command on a word, a selection, several lines and an empty
line, and again to take it off; Ctrl+Z after each; Enter at the end of a list
item and on an empty one, Shift+Enter; paste an address over words; Image from
a saved and an unsaved document; Align table. Tables: the grid with the
mouse and the arrows, at the toolbar and from the palette; each row and column
command; empty cells in the preview. The toolbar: top, bottom and
off; each button and its tooltip; the heading menu at both places; light and
dark; split and preview modes; switching to a tab of another language.

## N — Navigation

* **Bookmarks**: toggle, next, previous; a mark in the gutter. They follow the
  edits.
* **Reopen** the last closed tab.
* Open at `file:line:column` from the command line.

**Built 2026-12-14** (live check pending). Reopen was built with the tabs.
Bookmarks are the `bookmarks` feature, on by default (`cargo build --release
-p y-dit --no-default-features --features preview` leaves them out, to compare
size and memory).

| Question | Answer (user, 2026-12-14) |
| --- | --- |
| The mark | A short accent bar at the left edge of the margin (colour `bookmark`) |
| Kept? | Per file, in `y-dit-bookmarks.txt` beside the settings |
| Also | A list to jump from; clear all |

Keys: Ctrl+F2 toggle, F2 next, Shift+F2 previous; the list and clear all in
*Search* and the palette. The text buffer moves the marks (`y_text`), undo and
redo put them back. The file keeps byte offsets, written when the text is the
file's (at a toggle, or at a save): a file changed by another program may get
its marks a few lines off.

**Live checks:** the bar, with and without line numbers, light and dark; the
five commands; editing above a mark, undo; close and reopen; save as;
`y-dit file:12:5`.

## Recent files — built 2026-12-14 (live check pending)

Beyond the lettered steps. The files opened and closed lately, in
`y-dit-recent.txt` beside the sessions; read when shown, so nothing is held in
memory and several windows share it.

* The app's menu has *Open recent*: the last 10 that no tab has, then *Open
  recent…* and *Clear recent files*.
* `recent-files` (Ctrl+R): a card to type in, as the palette's, matching the
  name and the folder.
* `<recent files="20"/>`: how many (0 to 100); 0 keeps none and removes the
  file. A file that is gone leaves the list when chosen.

## Decisions

| Question | Answer (user, 2026-12-12) |
| --- | --- |
| Internal clipboard: how does text from another program get in? | Configurable; the panel previews the system clipboard beside the list (E) |
| Do sessions keep unsaved text? | Yes (F) |
| Regular expressions in find? | Later: plain text, case and whole word first; the search is written so they can be added (D) |
| Regular expressions, built? | **Yes, 2026-12-14**, the user's choices: the Rust `regex` crate (feature `regex`, +902 KB of exe: 1,379,840 to 2,281,984 bytes); a match can span lines, up to 64 KB (`y-text/src/search/regex.rs`; `.*` button on the card; live check pending) |
| One window or several? | Configurable, a new tab by default (B) |
| Auto-indent: Enter or Shift+Enter? | Enter indents, Shift+Enter is a plain break; configurable (H) |
| Column mode or multiple cursors first? | Column mode first (K) |
| Markdown helpers: toolbar or overlay? | A toolbar by mode; an overlay may be added later (M) |
| Long lines | Both horizontal scroll and word wrap (G) |

Not planned: printing, macros, plugins. Regular expressions in find stay for
later (D).
