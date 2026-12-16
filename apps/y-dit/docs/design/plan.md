# Y-Dit — plan (draft, to review)

Status (2026-12-13): **a working editor, usable on small and huge files,
with find, replace and go to line; the next features are in
[next-steps.md](next-steps.md).**
Branch `dev/y-dit`. The name `y-dit` is the user's; whether it is taken
elsewhere was not checked. See [Where we are](#where-we-are-2026-12-12) for
what is built, what the user still has to check, and what is next.

**Renamed 2026-12-14:** the crate this plan calls `y-editor` is now
`y-textedit`; the name `y-editor` goes to the editor application, to be moved
out of `y-dit` (`apps/y-code/docs/todo/editor-split-plan.md`).

Each decision says **decided** (by the user) or **proposed** (waiting). The
memory numbers are in `spikes.md` (the user ran them); the editor built since
has **not been measured again** (see the live checks).

## In short

`y-dit` is a small text editor whose **first quality is a very low memory
footprint**, with Y-Plore's tabs, a menu bar and a toolbar. Opening a file —
however big — never loads it whole: not to show it, not to size the scrollbar,
not to show the indicators (line, column, size, position).

Later: syntax colours (tree-sitter is the candidate), Markdown helpers, and a
Markdown preview that probably becomes **another program**.

## Where we are (2026-12-12)

The plan below was written before anything existed; this section is kept
current. The steps' table further down says the same in its last column.

### Built

| Area | What works | Where |
| --- | --- | --- |
| Reading any size | Windowed reads, sparse line index on a worker, scrollbar by offset, 1 GB costs +0.9 MB (S1) | `y-text` |
| Editing any size | Piece table, undo/redo (typing runs and block edits as one step), safe save on a worker (temp file then replace, refused if the file changed) | `y-text`, `y-editor` |
| Text control | Own painter: caret (blinks with the focus, system rate), selection (keys, mouse, double/triple click, Shift+click), clipboard, Ctrl+arrows and Ctrl+Backspace/Delete by word, Tab/Shift+Tab on blocks, I-beam/arrow pointer, AltGr keyboards, emoji panel (Win+.) at the caret | `y-editor` |
| Unicode on the grid | Clusters (emoji, flags, joined sequences, marks), CJK two cells, other scripts one cell each, so caret, clicks and highlight agree | `y-editor/width.rs` |
| Files | UTF-8 (BOM), UTF-16 LE/BE, ANSI; LF, CRLF, CR; kept on save; a refused save never replaces text | `y-text::encoding` |
| Colours | Line lexer (Rust, C family, JS/TS, JSON, Go, Python, TOML…), visible rows only | `y-text::lexer` |
| Window | Title bar and tabs of `y_core::frame` (shared with Y-Plore), several documents, status bar, right-click menu (Y-Plore's own menu, now `y_core::popmenu`) | `y-dit` |
| Markdown | Preview beside the editor (split), renderer auto/GDI/DirectWrite, one-way scroll sync, Ctrl+P | `y-markdown` |

### Live checks

Done by the user (2026-12-12), memory included: still good, 2496K / 16016K with
the `ypo-lite` README open. Not reported: the 1 GB file after edits.

### Not built yet (in the order proposed)

Since this section was written, Save As, reload, the open dialog, drops,
`y-dit.xml`, the title bar's menu and (2026-12-13) find, replace and go to line
were built: [next-steps.md](next-steps.md) holds what is left and in which
order. Also left from this plan: *Recent* and a tab list, a toolbar (D7), the
preview's two-way scroll sync, the docs set and winget (step 5), conversion of
UTF-16/ANSI on a worker.

### Code health

Review of 2026-12-12; Its findings F1–F6 and F8–F12 are done (2026-12-12):
the stale engine copies and the broken examples are gone, the workspace builds
and tests again (clippy clean, 2059 tests), `app.rs` and `editor.rs` are split
by job, the public items are documented. Left for later: F7 (`TextView` in three
parts, when `y-code` needs it) and F13 (cluster widths into `y-text`, when
another crate needs it).

The configuration and the next features (commands and keys, `y-dit.xml`, files,
find, internal clipboard, sessions) are planned in [next-steps.md](next-steps.md).

## Rules for the whole plan

1. **Memory is the product.** Private bytes of an idle window with a small
   file are measured against Y-Plore's, and a 1 GB file must cost little more
   than a 1 KB one. Any feature that breaks this is a separate build feature or
   a separate program.
2. **A file is never read whole to answer a question.** Size, scrollbar, line
   count, "go to line", search: each works on windows of the file, on a worker
   thread, and says "about" until it knows.
3. **The UI thread never touches the disk** (Y-Plore's rule).
4. **Never lose text.** Saving writes a temporary file then replaces; a file
   changed outside is noticed before saving over it.
5. The suite's rules hold: `unsafe` in `y-core` or thin wrappers, clippy clean,
   `docs/coding-rules.md`.

## Decisions to take

### D1 — How the file is read — built (windowed reads, S1 bar met)

Two ways to see a big file without loading it:

| Way | For | Against |
| --- | --- | --- |
| Memory-map the file (`MapViewOfFile`) | Simplest; the OS pages it in and out; the bytes cost shared, reclaimable file-backed pages, not private memory | A file **truncated by another program while mapped raises an in-page error** (a crash unless handled with SEH, which Rust handles badly); the mapping can block the file's replacement |
| **Windowed `ReadFile`** with a small page cache (e.g. 64 KB pages, a handful kept) | No crash on truncation; opens with full sharing (`FILE_SHARE_READ \| WRITE \| DELETE`) so a log being written can be read; memory is exactly the cache | A little more code (what `less` does) |

**Proposed: windowed reads.** The cache is the only file memory, and a
truncation is a read that returns less, not a crash.

### D2 — Sizing without loading — built (a UTF-16 or ANSI file is converted to a UTF-8 scratch copy once, instead of decoded per window: see Encodings)

* **Scrollbar and indicators by byte offset first**, as `less` does: position =
  offset / size, known at once from the file size. The thumb is exact for
  bytes, approximate for lines.
* A **worker builds a sparse line index** in chunks: one offset every N lines
  (N about 1,024: 8 bytes per 1,024 lines, so 1 GB of 40-byte lines costs about
  200 KB). While it runs, the status bar says `~ 12 M lines`; when done, the
  exact count. "Go to line" inside the indexed part is exact, beyond it waits
  or jumps by estimate.
* The index is **dropped** when the tab closes, and stays **valid** only while
  the file is unchanged (size and time checked on activation).
* **Very long lines** (a minified file on one line of 200 MB): the view paints
  and scrolls horizontally in windows of the line; never lays out the whole
  line. Word wrap is off by default and, when on, wraps only what is visible.
* **Encodings**: UTF-8 (with or without BOM) is handled in place. UTF-16 and
  ANSI code pages are decoded **per window**, never whole. Detection reads the
  first window. Line endings (LF, CRLF, CR) are detected, kept and shown.

### D3 — Editing a file that is not in memory — decided (user, 2026-12-10: edit at any size)

A **piece table**: the original file (read through D1's cache) plus one append
buffer for what was typed, and a list of pieces. Editing a 1 GB file costs
the pieces, not the file; undo is the list of edits; saving streams pieces to a
temporary file then replaces the original (rule 4).

### D4 — The text control is ours, not `EDIT`/RichEdit — built (`y-editor`)

The `EDIT` and RichEdit controls keep the whole text in memory (and `EDIT` has
size limits). Scintilla (what Notepad++ and SciTE use) is C++, large, and built
around a whole-text buffer. So: **an own control**, as Y-Plore did for its
list — a monospace painter with a one-line-high buffer, our caret, selection,
IME, clipboard, and accessibility (the own-list plan's S20 shows the road).

This is the **largest piece of work** of the app, and where memory is won or
lost: it deserves S1 before anything else.

### D5 — Syntax colours — decided (user, 2026-12-11, after S3: the lexer first, syntect later if it proves too crude; tree-sitter not for now)

Candidates:

| Engine | For | Against |
| --- | --- | --- |
| **tree-sitter** (asked) | Exact, incremental, many grammars, what `bat` and editors use; highlight queries can be limited to the **visible byte range** | Each grammar is C code compiled in (binary size, a C compiler at build); the **tree grows with the file**, so a 1 GB file cannot be parsed whole; grammar crates must match the runtime's version |
| Small hand-written lexers (state saved every N lines) | Tiny, no tree, bounded memory, trivially windowed | Approximate; one lexer to write per language; no free grammar updates |
| **syntect** (what `bat`, `delta` and `leaf` use; Sublime syntaxes, regex rules) | Ready definitions for about 50 languages, many more with `two-face`/`syntect-assets`; **works a line at a time with a state that goes from line to line**, so it checkpoints like the lexer and needs no tree; no C grammars (its default regex engine `fancy-regex` is Rust; `onig` is C and faster) | Not measured yet: the regex engine and the lazily loaded syntaxes cost memory and time (a first smoke run: 4 ms to load, 42 ms (onig) to 183 ms (fancy) for the first 1,200 lines, which includes compiling the regexes); regexes over very long lines (a minified file) are slow |

**Proposed:** do not decide; run **S3** (memory, time and binary size of
tree-sitter with 3 grammars, of syntect (both regex engines) and of a line
lexer, on a 1 MB, a 10 MB and a 200 MB file). syntect was added to S3 on
2026-12-11, when the user pointed out that `bat`, `delta` and `leaf` use it. Whatever
wins, these rules hold:

* **Highlight only what is visible** (plus a margin), on a worker, painted
  plain first then coloured.
* **A size limit** above which colouring is off (or lexer-only), shown in the
  status bar. The user may raise it.
* **Grammars are build features**, a default set small (to measure), so the
  binary and memory stay low for who does not need them.

### D6 — Tabs shared with Y-Plore — decided (user, 2026-12-10: road 2, extract the strip now)

Y-Plore's strip is `ui/frame/` (about 1,500 lines: paint, layout, drag, carry,
caption) and the tab model `model/tabs.rs`. Today **a tab is a folder**, and
`y-code`'s plan lists this as its riskiest step (its step 4). `y-dit` needs the
same thing: a tab is a **document**. Three roads:

1. **Wait for Y-Code's steps 1 to 4** and build Y-Dit on the result. Cleanest;
   but Y-Code itself waits for Y-Plore's live checks, so `y-dit` would wait too.
2. **Extract only the tab strip** now into a small shared crate (the strip's
   content is already "a title, a path, a look, a pinned flag", marked "little
   to share" in Y-Code's plan), made generic over what a tab is. Y-Plore uses
   it, Y-Code later.
3. **Copy and adapt** `frame/` into Y-Dit. Quick, two copies to keep.

### D7 — Menu bar and toolbar — proposed (the right-click menu, on Y-Plore's own popup menu, is the first piece)

* **Menu bar**: Y-Plore draws its own popup menus (GDI). Same menu code for
  consistency, with a native `HMENU` bar only if the own one costs more memory
  (to measure, small).
* **Toolbar**: own-painted buttons (glyph font as in `ui-kit/glyphs.rs`), a row
  that can be hidden. Not the common-controls toolbar.
* **Indicators** in a status bar: position, line/column (`~` while indexing),
  size, encoding, line ending, language, colouring on/off.

### D8 — Configuration — proposed

`y-dit.xml` read by `y_core::xml`, as the other apps, with the severity split
of the repo (malformed aborts, unknown warns). A `y-dit-config` app comes
**last, if ever**: the recipe is in `docs/design/config-apps.md`.

### D9 — Markdown, later, two parts — proposed

* **Editing helpers** (bold, italic, heading, list, link, code block, table;
  menu entries, toolbar buttons, right-click) are **text edits** on the
  selection: cheap, they live in Y-Dit, in a module compiled in.
* **Preview** needs a **renderer**, not a text area. Options to spike (S4):

  | Option | Note |
  | --- | --- |
  | `pulldown-cmark` (parser) plus **an own painter** (DirectWrite, like the HUD painter of Y-Coustic) | Small, no web engine; images, tables, wrapping and links are the work |
  | WebView2 | Easy; **hundreds of MB of RAM**: against the product |
  | A console-style render, as `leaf` does | Very light; to read what `leaf` does and how far it goes (not analysed yet) |

  **Renderers: decided (user, 2026-12-11, after S4b): three modes, `auto` first** — `renderer="auto"` (default: GDI for everything, DirectWrite only for the words that hold an emoji, so a page without emoji never loads it), `"gdi"` (never DirectWrite) and `"directwrite"` (everywhere). The reasoning and numbers below; the idea came from the user:

  **Two renderers, the user's idea (2026-12-11):** GDI draws no
  colour emoji; DirectWrite (Direct2D, `ENABLE_COLOR_FONT`) does, at a memory
  cost not measured yet. So the preview may offer both, the user choosing
  (`renderer="gdi"` by default, `"directwrite"` for emoji and finer text). What
  makes it cheap: the layout is independent of the renderer (it asks a
  `Measure` for text widths and produces plain `Item`s: text runs and
  rectangles, see S4's `md-view`), so a renderer is one measuring function and
  one painting function. Two things to check in a spike (S4b): the memory of the
  DirectWrite one, and that **GDI mode does not load d2d1/dwrite at all** (a
  lazy load, or a second executable), or the cheap mode would pay for the dear
  one.

  **Decided (user, 2026-12-11, after S4): one binary, one window: the editor
  and the Markdown preview side by side, the preview in step with the editing,
  the view and the scrollbar included.** (Corrected the same day: it was first
  written down as two programs, which would have made this impossible.) What
  it asks of the S4 code, to settle when it is built:

  * **The preview reads the editor's text, not the file.** `Doc` reads
    segments from a file; it must read from the buffer (the piece table), so
    that unsaved text shows. A text source seen by both, as `Source` already is
    for the editor.
  * **Edits update the segments.** The segment table is offsets: after an
    edit the segments past it shift, and the one edited is re-cut and laid out
    again; the others stay.
  * **Synced scrolling, both ways.** Each laid-out block remembers the byte
    range of its source (`pulldown-cmark`'s offset iterator), so the editor's
    top line maps to a preview position and the preview's top block to an
    editor position. Scrolling either pane moves the other (a switch to turn it
    off); the two scrollbars follow the same anchor.
  * **The split is the window's layout:** a divider the user drags, the
    preview closable (a toggle, a menu entry, a toolbar button), and **nothing
    of it loaded while closed** (no parser work, no DirectWrite).
  * **Memory is rule 1:** the preview adds `pulldown-cmark` to the binary, so
    it is a build feature (`preview`, on by default?), as the plan says of any
    feature that costs; S4's numbers (2.5 MB for a 10 MB file, DirectWrite
    only for emoji) are what it adds while open.
  * `renderer = auto | gdi | directwrite` stays as decided; with both panes
    in one window the DirectWrite overlay draws into the preview's own bands.

  **Earlier proposal (superseded by the decision above):** the preview is **its own program** (`y-md`, name free), opened
  by Y-Dit's command *Preview*, kept alive or not, so Y-Dit never carries the
  renderer's memory or the parser's size. Decided after S4.

### D10 — Crates and modes: reusable parts, one text source seen two ways — decided in principle (user, 2026-12-11), names proposed

The user's aims: `y-code` (git) reuses the editor; the Markdown rendering lives
in its own crate so that `y-dit` can have the preview and a bare renderer
program (`y-md`) stays possible "if required"; and `y-dit` has toolbar buttons
for its **modes**, the preview reading **either the editor's buffer or the file**.

**Crates** (names proposed; the existing `y-dit` library is already the first
one, its parts having no window):

| Crate | Holds | Depends on |
| --- | --- | --- |
| `y-text` (`crates/y-text`) | The engine, from today's `y-dit` library: `source` (windowed reads), `lineindex`, `buffer` (piece table, undo), `save`, `lexer`, and the new **`TextSource` trait** (length, read a byte range): implemented by the file (`Source`) and by the edited text (`Buffer`). No window | `std`, `windows` (file I/O) |
| `y-editor` (`crates/y-editor`) | The editor as a control any app can host: the view (`TextView`), caret, selection, painting in the host's rectangle, keys, mouse, scrollbar, a status line of indicators; **exposes** its top position, a scroll-to, and its `TextSource`. Today's `view.rs`, `view/`, and the painting of `app.rs` | `y-core`, `y-text` |
| `y-markdown` (`crates/y-markdown`) | The S4 code: segments, layout, `Surface` (GDI, DirectWrite, auto), and a **preview control** that paints into a rectangle from any `TextSource`, with its scroll anchor and the source-byte range of each block (for sync) | `y-core`, `y-text` (the trait only), `pulldown-cmark` |
| `y-dit` | The app: window, tabs, menu bar, toolbar, modes, config. Uses `y-editor`, and `y-markdown` under the `preview` feature | the three above |
| `y-code` | Later: its own window and git panels around `y-editor` | `y-editor` (and `y-markdown` if it wants one) |
| `y-md` | Only if wanted: a window around `y-markdown` reading a file (a few dozen lines) | `y-markdown` (`crates/y-markdown`) |

`y-core` stays what it is (Win32 plumbing, `paint`, `frame`); nothing here goes
into it that only the editor or the preview use.

**One source, seen two ways.** The preview takes a `TextSource`, and can be
given either:

* the editor's **buffer** (edit and split modes): what is typed shows at once,
  saved or not;
* the **file** (preview-only and read-only modes): read through windows by
  `Source`, the editor not involved, and followed when the file changes on
  disk (checked on a timer and on activation, as the plan's rule 4 does for
  saving).

Switching mode swaps the source and keeps the place by **byte offset**, the one
measure both share.

**Modes** (toolbar buttons, a menu, keys; stored per document):

| Mode | Shows | Preview reads | Editing |
| --- | --- | --- | --- |
| Edit | the editor | (closed, nothing loaded) | yes |
| Split | editor and preview, the divider draggable, **scroll in step** | the buffer | yes |
| Preview | the preview alone | the file | no |
| Read-only | the editor alone, no edit (the file as a viewer, `less`-like; may be given a preview too) | the file | no |

Read-only is a flag rather than a mode of its own: with it on, no `Buffer` is
made (a `Source` is enough), edit keys do nothing, and saving is off.

What this changes in the code, in order: `TextSource` first (a trait in
`y-text` and the two implementations), then `y-markdown` made to read through
it instead of a `File`, then `y-editor` cut from the app's window code.

## Spikes (before any app code)

| # | Spike | Question | Bar |
| --- | --- | --- | --- |
| S1 | **Done 2026-12-11: bar met, 1 GB = +0.9 MB private over 1 KB ([spikes.md](../spikes.md))**: a window with an own painted monospace view over D1+D2 (read-only) | Idle private bytes with a 1 KB file against a 1 GB file; scrolling feel; index time on a worker | 1 GB costs little more than 1 KB |
| S2 | **Done 2026-12-11: user checked on the 100 MB file, good ([spikes.md](../spikes.md))**: piece table with edits on that view | Typing and undo at the middle of a 1 GB file; save time and memory | Memory stays near S1 |
| S3 | **Done 2026-12-11; accepted by the user (a few colour faults when scrolling very fast on a 10 MB file); decided: the lexer first ([spikes.md](../spikes.md))**: tree-sitter against a line lexer | Binary size per grammar; memory with a 1 MB and a 200 MB file (visible range only) | Decides D5 |
| S4 | **Started 2026-12-11 (user: go on), parser measured, GDI painter built and measured (10 MB file: 2.5 MB private); DirectWrite renderer (S4b) measured: text +3 MB, colour emoji +19 MB live and +7 MB kept; automatic mode built (S4c, default); decision on y-md left ([spikes.md](../spikes.md))**: Markdown preview options | Memory and look of the own painter against `leaf`'s approach | Decides D9 |

The user runs the memory measurements; I prepare the scripts.

## Steps (order proposed)

| # | Step | What can be checked |
| --- | --- | --- |
| 0 | This plan agreed; Q1 to Q3 decided; spikes S1 to S4 | Numbers in a `spikes.md` |
| 0b | **D10: crate split** — *`y-text` done 2026-12-11 (the windowless modules moved, `TextSource` and `Buffer::revision` added, 5 tests); `y-markdown` done 2026-12-11 (the S4 modules and examples moved, `Doc` reads through a `TextSource` passed to each call, `Doc::sync` cuts again when the source changes and keeps the place by byte, 6 tests); `y-editor` done 2026-12-11 (`TextView` with its caret and save moved; new `Editor` control paints in the host's `Area` with the host's `Theme`, takes `key`, `character`, `mouse_down`/`drag_to`, `wheel`, exposes `top_byte`, `scroll_to_byte`, `buffer_mut`; `y-dit`'s `app.rs` 682 → 488 lines; 13 tests)* — (`y-text` from the current library with `TextSource`; `y-markdown` from `examples/md-view` reading through it; then `y-editor`), `y-dit` and the S4 examples build as before | Tests of the engine pass in `y-text`; `md-view` shows the same pages |
| 1 | **Done 2026-12-11.** Crate `y-dit` (workspace member), window, tray-less single-instance app on `y-core`, status bar, **opens a file read-only** with D1/D2 | Opens any size, scrollbar by offset |
| 2 | **Mostly done 2026-12-11.** Tabs: Y-Plore's `ui/frame/` extracted to `y_core::frame` (Y-Plore as before), Y-Dit uses it; several documents, open from the command line. **Left:** open dialog, drop, *Recent*, tab list | Several documents |
| 3 | **Mostly done 2026-12-12.** Editing (D3), undo, clipboard, selection, word editing, encodings, line endings, safe save, right-click menu. **Left:** find, go to line, Save As, reload when the file changed | A usable plain editor |
| 4 | Not started (the right-click menu is its first piece). Menu bar, toolbar, status bar indicators complete | |
| 5 | Not started. `y-dit.xml`, docs (README, user manual, configuration, development), winget wiring | |
| 6 | **Done in its simple form 2026-12-11** (line lexer, D5). Far-away comments and more languages left | |
| 7 | **Preview done 2026-12-11** (split view, one-way scroll sync). Helpers (bold, lists, tables) not started | |

## Not looked at yet

* Printing, split view, column (block) selection, macros, plugins (none: the
  suite has no plugin system), a file-explorer shell integration
  (*Open with Y-Dit* in Y-Plore: cheap, with the Y-Plore `Open with` list).
* How Y-Dit is shipped (release script, installer, winget).
* `leaf`, Scintilla's and `less`'s large-file handling were **not read**: the
  notes above are from general knowledge and each is a point to verify in S1
  and S4.

## Notes on what was built

What each piece does, how, and what it leaves out; newest last.

### Colours wired (2026-12-11)

`lexer::handles(extension)` decides per file (Rust, C family, JS/TS, JSON, Go,
Python, TOML...; prose is never coloured). `TextView::rows` returns `Row {text,
spans}`; the first row's state comes from lexing up to 64 KB (`LOOKBACK`)
before the top, so nothing is stored and an edit cannot make it stale (a block
comment or string opened further back is not known: checkpoints would, if that
proves a problem). `app.rs` draws each run at its column in the mono font with
`kind_color` (dark and light sets). tree-sitter and syntect are out of the
dependencies. Live check pending: open a `.rs` file (and `rust-200mb.rs` at
the middle) and look.

### Selection and clipboard (2026-12-11)

Step 3, first part, built in `y-editor`: the selection is the caret and an
`anchor` (two offsets, so selecting 1 GB costs nothing). Shift with arrows,
Home, End, PgUp/PgDn, Ctrl+Home/End extends it; a plain Left/Right collapses
it to its edge; Ctrl+A selects all; the mouse selects by dragging (the text
scrolls when the pointer goes above or below). Typing, Backspace and Delete
replace or take out the selection as a step of undo of its own. Ctrl+C/X/V go
through `y_core::clipboard` (copy refuses over 64 MB: it would be the file in
memory). Painted as a fill behind the text, `Theme::selection`. Tests: 4 new
in `view/caret.rs`; clippy clean. **Live check pending.** Not done: double
click (word), Shift+click, Ctrl+arrows by word, drag and drop of text.
Left in step 3: find, go to line, encodings, line endings.

### Fixes after the first live checks (2026-12-11)

* **AltGr** (`#`, `@`, `{`... on AZERTY) arrives as Ctrl+Alt: `ctrl_down()` is
  false when Alt is down too, so the character is text, not a shortcut.
* **Win+.** (emoji panel) opens at the caret: after each paint the host gives
  its position to the input method (`y_core::window::set_caret_position`: IMM
  composition and candidate windows, plus a hidden system caret). Checked by
  the user. If it ever fails, the next road is a TSF text store.

### The caret blinks (built 2026-12-11, live check pending; decided: hidden without the focus)

The caret must **blink while the editor has the focus**, and stay still and
visible (or hidden: to decide) without it. What it asks:

* Follow focus (`WM_SETFOCUS` / `WM_KILLFOCUS`; today the host does not track
  it) and use the system's rate, `GetCaretBlinkTime` (a value of `INFINITE`
  means no blinking: the caret stays on).
* A timer that flips the caret's phase and repaints **only the caret's line**
  (`caret_point` gives its rectangle), so an idle window costs nearly nothing
  (rule 1); no timer at all without the focus.
* Any key, click or move shows the caret at once and restarts the cycle.
* The painter draws the caret only in the "on" phase (`Editor` gets a `blink`
  state the host drives); the hidden system caret stays as it is.

### Encodings and line endings (built 2026-12-11, live check pending)

`y_text::encoding`. The first 64 KB decide: **UTF-8** (with or without a BOM),
**UTF-16** LE/BE (with a mark, or by its zero bytes), else the system's
**ANSI** code page; the line ending is the first break seen (LF, CRLF, CR;
"mixed" when others follow). The status bar shows `UTF-8 BOM    CRLF`.

* **UTF-8 is read in place**; a BOM is skipped (the piece starts after it).
* **Deviation from D2** ("decoded per window"): UTF-16, ANSI and CR-only files
  are **streamed once into a UTF-8 scratch file** in the temp folder (256 KB
  blocks, memory flat), which the buffer reads; it is deleted when the document
  closes. Simpler than a per-window decode, since offsets, the line index, the
  caret and the preview all stay byte-for-byte UTF-8. Cost: opening such a file
  takes a pass over it (synchronous for now: a very big UTF-16 file holds the
  window a few seconds; a worker with a "converting" state is the later fix) and
  disk space for the copy.
* **Save** streams the pieces through an `Encoder`: the same encoding, BOM and
  line breaks as the file had (a file that mixes LF and CRLF stays as it is).
  A character the ANSI code page does not have, or bytes that are not UTF-8
  in a UTF-16 save, **fail the save** with a message; nothing is replaced.
* **Enter and paste** use the file's line ending (a pasted CRLF in an LF file
  becomes LF).
* `TextView::set_encoding` / `set_line_ending` choose what a save writes (the
  document shows *Modified*); **no command calls them yet**: they wait for the
  menu bar (step 4), or a status-bar click.
* Known limits: detection looks at the first 64 KB only (a file valid UTF-8
  there and Latin-1 later is read as UTF-8, shown with replacement characters,
  its bytes kept on save); lone surrogates in UTF-16 become U+FFFD; a CR file
  that also holds CRLF is saved with CR everywhere.

### Editing polish (built 2026-12-12, live check pending)

* **Ctrl+Left/Right** by word (Shift extends), **Ctrl+Backspace/Delete** take
  a word; a word is a run of letters, digits and `_`, of spaces, or of signs.
  Each looks at 1 KB around the caret at most.
* **Double click** selects the word (or the run of spaces or signs), **triple
  click** the line with its break; **Shift+click** grows the selection. Clicks
  are counted by the editor with the system's double-click time.
* **Tab** on a selection that spans lines indents each line it touches;
  **Shift+Tab** (also with no selection: the caret's line) takes out a tab or
  up to four spaces. One step of undo for the block, through a new edit group
  in `Buffer` (`begin_group`/`end_group`, tested).
* Not done: dragging after a double click does not grow by whole words;
  indent uses a tab character (no "spaces" setting yet).

### Clusters (2026-12-12)

The grid of cells (caret, clicks, selection) and what is drawn drifted apart on
`⚠`, `❤️` (selector), flags, joined emoji and symbols whose fallback font has
another width. Now `width.rs` cuts the text in **clusters** (a character with
its marks, selector, skin tone, joined characters, a flag's two letters): the
caret steps over one, Backspace takes it whole, a click lands between two, and
the painter draws a cluster alone in its cells when it is wide, or not plain
Latin (anything from U+0370), so nothing after it moves. Latin runs are still
drawn in one call. A joined sequence is drawn as one string; whether the
system shows it as one glyph or as its parts, it takes its two cells.

### The right-click menu (built 2026-12-12, live check pending)

Y-Plore's own popup menu (icon row with aligned Cut/Copy/Paste/Delete, rows
with shortcuts, dark/light) moved from `y-plore/controls/popmenu.rs` to
**`y_core::popmenu`** (with `scale` and the message font in `y_core::font`;
Y-Plore re-exports them, nothing changed there: 844 tests pass). Y-Dit's
`contextmenu.rs` gives the rows: Cut, Copy, Paste, Delete, Undo, Redo, Select
all, on or off by the selection, the clipboard, the history and a running
save. A right click outside the selection places the caret first; the menu
key and Shift+F10 open it under the caret. The modal menu runs deferred
(`window::defer`) and posts its choice (`WM_MENU_DONE`), as Y-Plore does. The
same list becomes the menu bar's Edit menu.

### GitHub look, selection and links (2026-12-12, live check pending)

`y-markdown` now draws after GitHub's style (`theme`, light and dark following
the window) and is a control (`View`). Decided by the user that day: Ctrl+C
copies the shown text, Ctrl+Shift+C the Markdown (both in the preview's
right-click menu); local pictures are drawn; a common subset of HTML; light
and dark. In Y-Dit the keys go to the pane clicked last (`app/reading.rs`); a
click opens web and mail links, and a relative `.md` file in a tab. Details and
limits: `crates/y-markdown/README.md`.

**Live checks:** drag, Shift+click and double click in the preview; both
copies, pasted into Notepad; the right-click menu; a web link, an `#anchor`
and a link to another `.md`; a picture clicked (over the window; click for 100%, drag; Escape, click
beside), **Copy image** pasted into Paint, and a transparent PNG pasted where
transparency shows (an image editor, a chat, a document on a colour), and
private bytes while it is open and after; the link tooltip (also: gone when the pointer
leaves the window, no flicker while the caret blinks) and **Copy link**; wheel
in each pane; typing after clicking back in
the editor; a document with a picture; dark mode; **private bytes with the
preview open** (not measured since the change).
