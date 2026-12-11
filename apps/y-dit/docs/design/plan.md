# y-dit — plan (draft, to review)

Status: **draft for the user's review, nothing built** (2026-12-10).
Branch `dev/y-dit`. The name `y-dit` is the user's; whether it is taken
elsewhere was not checked.

Each decision says **decided** (by the user) or **proposed** (waiting).
Nothing here was measured yet: every number to come is a spike's job (S1 to
S4 below), and the user runs the memory measurements.

## In short

`y-dit` is a small text editor whose **first quality is a very low memory
footprint**, with y-plore's tabs, a menu bar and a toolbar. Opening a file —
however big — never loads it whole: not to show it, not to size the scrollbar,
not to show the indicators (line, column, size, position).

Later: syntax colours (tree-sitter is the candidate), Markdown helpers, and a
Markdown preview that probably becomes **another program**.

## Rules for the whole plan

1. **Memory is the product.** Private bytes of an idle window with a small
   file are measured against y-plore's, and a 1 GB file must cost little more
   than a 1 KB one. Any feature that breaks this is a separate build feature or
   a separate program.
2. **A file is never read whole to answer a question.** Size, scrollbar, line
   count, "go to line", search: each works on windows of the file, on a worker
   thread, and says "about" until it knows.
3. **The UI thread never touches the disk** (y-plore's rule).
4. **Never lose text.** Saving writes a temporary file then replaces; a file
   changed outside is noticed before saving over it.
5. The suite's rules hold: `unsafe` in `y-core` or thin wrappers, clippy clean,
   `docs/coding-rules.md`.

## Decisions to take

### D1 — How the file is read — proposed

Two ways to see a big file without loading it:

| Way | For | Against |
| --- | --- | --- |
| Memory-map the file (`MapViewOfFile`) | Simplest; the OS pages it in and out; the bytes cost shared, reclaimable file-backed pages, not private memory | A file **truncated by another program while mapped raises an in-page error** (a crash unless handled with SEH, which Rust handles badly); the mapping can block the file's replacement |
| **Windowed `ReadFile`** with a small page cache (e.g. 64 KB pages, a handful kept) | No crash on truncation; opens with full sharing (`FILE_SHARE_READ \| WRITE \| DELETE`) so a log being written can be read; memory is exactly the cache | A little more code (what `less` does) |

**Proposed: windowed reads.** The cache is the only file memory, and a
truncation is a read that returns less, not a crash.

### D2 — Sizing without loading — proposed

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

### D4 — The text control is ours, not `EDIT`/RichEdit — proposed

The `EDIT` and RichEdit controls keep the whole text in memory (and `EDIT` has
size limits). Scintilla (what Notepad++ and SciTE use) is C++, large, and built
around a whole-text buffer. So: **an own control**, as y-plore did for its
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

### D6 — Tabs shared with y-plore — decided (user, 2026-12-10: road 2, extract the strip now)

y-plore's strip is `ui/frame/` (about 1,500 lines: paint, layout, drag, carry,
caption) and the tab model `model/tabs.rs`. Today **a tab is a folder**, and
`y-code`'s plan lists this as its riskiest step (its step 4). `y-dit` needs the
same thing: a tab is a **document**. Three roads:

1. **Wait for y-code's steps 1 to 4** and build y-dit on the result. Cleanest;
   but y-code itself waits for y-plore's live checks, so `y-dit` would wait too.
2. **Extract only the tab strip** now into a small shared crate (the strip's
   content is already "a title, a path, a look, a pinned flag", marked "little
   to share" in y-code's plan), made generic over what a tab is. y-plore uses
   it, y-code later.
3. **Copy and adapt** `frame/` into y-dit. Quick, two copies to keep.

### D7 — Menu bar and toolbar — proposed

* **Menu bar**: y-plore draws its own popup menus (GDI). Same menu code for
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
  selection: cheap, they live in y-dit, in a module compiled in.
* **Preview** needs a **renderer**, not a text area. Options to spike (S4):

  | Option | Note |
  | --- | --- |
  | `pulldown-cmark` (parser) plus **an own painter** (DirectWrite, like the HUD painter of y-coustic) | Small, no web engine; images, tables, wrapping and links are the work |
  | WebView2 | Easy; **hundreds of MB of RAM**: against the product |
  | A console-style render, as `leaf` does | Very light; to read what `leaf` does and how far it goes (not analysed yet) |

  **Proposed:** the preview is **its own program** (`y-md`, name free), opened
  by y-dit's command *Preview*, kept alive or not, so y-dit never carries the
  renderer's memory or the parser's size. Decided after S4.

## Spikes (before any app code)

| # | Spike | Question | Bar |
| --- | --- | --- | --- |
| S1 | **Done 2026-12-11: bar met, 1 GB = +0.9 MB private over 1 KB ([spikes.md](../spikes.md))**: a window with an own painted monospace view over D1+D2 (read-only) | Idle private bytes with a 1 KB file against a 1 GB file; scrolling feel; index time on a worker | 1 GB costs little more than 1 KB |
| S2 | **Done 2026-12-11: user checked on the 100 MB file, good ([spikes.md](../spikes.md))**: piece table with edits on that view | Typing and undo at the middle of a 1 GB file; save time and memory | Memory stays near S1 |
| S3 | **Done 2026-12-11; accepted by the user (a few colour faults when scrolling very fast on a 10 MB file); decided: the lexer first ([spikes.md](../spikes.md))**: tree-sitter against a line lexer | Binary size per grammar; memory with a 1 MB and a 200 MB file (visible range only) | Decides D5 |
| S4 | **Started 2026-12-11 (user: go on), parser measured, painter built (md-view), looks and numbers pending ([spikes.md](../spikes.md))**: Markdown preview options | Memory and look of the own painter against `leaf`'s approach | Decides D9 |

The user runs the memory measurements; I prepare the scripts.

## Steps (order proposed)

| # | Step | What can be checked |
| --- | --- | --- |
| 0 | This plan agreed; Q1 to Q3 decided; spikes S1 to S4 | Numbers in a `spikes.md` |
| 1 | Crate `y-dit` (workspace member), window, tray-less single-instance app on `y-core`, status bar, **opens a file read-only** with D1/D2 | Opens any size, scrollbar by offset |
| 2 | Tabs: **extract y-plore's `ui/frame/` into a shared crate first** (y-plore as before), then use it; open from the command line, drop, *Recent* | Several documents |
| 3 | Editing (D3), undo, clipboard, find, go to line, encodings, line endings, safe save | A usable plain editor |
| 4 | Menu bar, toolbar, status bar indicators complete | |
| 5 | `y-dit.xml`, docs (README, user manual, configuration, development), winget wiring | |
| 6 | Syntax colours (D5) | |
| 7 | Markdown helpers, then preview (D9) | |

## Not looked at yet

* Printing, split view, column (block) selection, macros, plugins (none: the
  suite has no plugin system), a file-explorer shell integration
  (*Open with y-dit* in y-plore: cheap, with the y-plore `Open with` list).
* How y-dit is shipped (release script, installer, winget).
* `leaf`, Scintilla's and `less`'s large-file handling were **not read**: the
  notes above are from general knowledge and each is a point to verify in S1
  and S4.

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
