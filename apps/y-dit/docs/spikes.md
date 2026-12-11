# y-dit — spikes

## S1 — a painted view over a file of any size (built 2026-12-11, not yet measured)

**Question** ([plan](design/plan.md), D1 to D4): with the file read through a
small cache of pages and its lines counted on a worker, what does a
1 GB file cost against a 1 KB one, and does it scroll well?

**What was built** (it is the start of the editor, not throw-away code):

| Part | Where | Does |
| --- | --- | --- |
| `Source` | `src/source.rs` | A file opened with full sharing, read with `ReadFile` at an offset through 8 pages of 64 KB (the cache is the only file memory). Finds the next and the previous line by scanning at most 4 MB (a longer line is cut there). Tested |
| `LineIndex` | `src/lineindex.rs` | A worker reads the file once in 1 MB chunks and keeps the offset of every 1,024th line (8 bytes per 1,024 lines). The view asks the line number of its top (exact where the worker has passed, else `…`) and an estimate of the total (`~N (counting, P%)`). Cancelled when the document closes. Tested |
| `TextView` | `src/view.rs` | The top (a line start, a byte offset), the lines from it, scrolling by lines, by the scrollbar's fraction, Home and End, the status text |
| The window | `src/app.rs` | Paints a line at a time through a buffer **one line high** (Consolas, `Font::Mono` in `y_core::paint`), a scrollbar by bytes, the keys (Up, Down, PageUp, PageDown, Ctrl+Home, Ctrl+End), the wheel (3 lines a notch), a status bar. One document per tab; a file given on the command line opens in its tab |

**Not in the spike, on purpose:** editing, encodings (the bytes are read as
UTF-8, wrongly-encoded bytes show as �), horizontal scrolling and wrapping
(a line is cut at 4,000 bytes and ends with "…"), selection, search, the
file dialog (open with `y-dit.exe <file>` or "Open with"), menus, a changed
file noticed.

**Known departures from the plan's rules** (to settle with the numbers):

* **The UI thread reads the file** to paint (a cache miss is one `ReadFile`
  of 64 KB). The plan's rule 3 says the UI thread never touches the disk; a
  local disk answers in well under a millisecond, a network drive may not.
  The way out is a read-ahead on a worker with the view showing what is
  there; to design if S1 shows the stalls matter.
* The line-number lookup for the top reads at most 1,024 lines (more for long
  lines) on the UI thread, once a paint.
* The worker runs at normal priority.

**How to measure** (you run it; it opens a window on your screen and the
first script writes about 1.4 GB):

```powershell
cd scripts\y-dit-spike
.\New-TestFiles.ps1 -Folder D:\y-dit-tests            # small, medium (100 MB), big (1 GB), nonl, oneline
cargo build --release -p y-dit
.\Measure-YDit.ps1 -Exe ..\..\target\release\y-dit.exe                              # baseline, no file
.\Measure-YDit.ps1 -Exe ..\..\target\release\y-dit.exe -File D:\y-dit-tests\small.txt
.\Measure-YDit.ps1 -Exe ..\..\target\release\y-dit.exe -File D:\y-dit-tests\big.txt
```

While it samples, scroll (wheel, PageDown held, Ctrl+End, Ctrl+Home, drag the
thumb). Read off: private MB with no file, 1 KB, 100 MB, 1 GB, **idle and after
scrolling**; how long the status bar takes to stop saying "counting" on the
1 GB file; whether holding PageDown or dragging the thumb stutters; `nonl.txt`
(the last line has no break) and `oneline.txt` (200 MB, one line: it must
open, show the first 4,000 bytes and not hang).

**Bar** (plan): a 1 GB file costs little more than a 1 KB one (the 512 KB
cache, 200 KB of index, a line's buffer).

**Result:**

small.txt

Seconds PrivateMB WorkingMB Threads
------- --------- --------- -------
      5      2,31     13,84       4
     10      2,08     13,62       4
     15      2,28     13,86       4

medium.txt

Seconds PrivateMB WorkingMB Threads
------- --------- --------- -------
      5       2,3     13,88       4
     10         3     14,55       4
     15      3,07     14,54       4

big.txt

Seconds PrivateMB WorkingMB Threads
------- --------- --------- -------
      5      3,59     15,08       5
     10      3,13     14,68       4
     15      3,14      14,7       4

(Measured by the user, release build, after the display fix of 2026-12-11; 15
seconds each, the decimal comma is theirs. The window was scrolled during the
runs; the scripts' idle-and-after rows were not taken apart.)

**Reading (2026-12-11, Claude):**

| File | Private MB (last) | Working set MB (last) | Peak private |
| --- | --- | --- | --- |
| small.txt, 1 KB | 2.28 | 13.86 | 2.31 |
| medium.txt, 100 MB | 3.07 | 14.54 | 3.07 |
| big.txt, 1 GB | 3.14 | 14.70 | 3.59 |

* **The bar is met.** A 1 GB file costs **0.9 MB of private memory more than a
  1 KB one**, and a 100 MB one 0.8 MB: the 512 KB of cache once filled, the
  line index (about 200 KB for 1 GB, less at 100 MB), a line's buffer and a
  few small strings. The file's size does not show past the 100 MB one: the
  memory does not grow with the file.
* **The peak of 3.59 MB at 5 s on the 1 GB file** is the worker: its 1 MB read
  buffer, freed when it ends (the thread count falls from 5 to 4 by the 10 s
  sample, so **counting 1 GB took under 10 seconds**, the exact time is not
  known). A chunk of 256 KB would cut the peak by 0.75 MB at no visible cost;
  not done, the peak is short and 0.5 MB.
* **The working set (13.8 to 14.7 MB) is almost all the process itself** (the
  Win32, GDI and Windows runtime pages mapped in), which the 1 KB file has as
  much as the 1 GB one. It is the baseline of every GUI program here, not of
  the file; the working-set trimming that the other apps do (`y_core::memory`)
  was not used, and is the lever if that number matters.
* The rendering fault found on the first run (lines painted over each other:
  `Gdi::begin` keeps the buffer and its pixels) was a bug of the view, not of
  the approach.

**Not reported, to do or to drop:** the baseline with no file, the memory
after scrolling to the end of the 1 GB file (it should stay put: the cache
is fixed), the feel (PageDown held, dragging the thumb), `nonl.txt` and
`oneline.txt`.

**Conclusion for the plan:** D1 (windowed reads, no mapping) and D2 (offset
scrollbar, sparse index on a worker) **hold on memory**. D4 (an own text
control, painted a line at a time) works. What S1 did not test is the
UI-thread read (a local disk only). Go on to S2.

## S2 — a piece table, edits, undo, save (built 2026-12-11, not yet measured)

**Question** (plan D3): can a 1 GB file be edited — typing, deleting, undo,
redo, save — with the memory staying near S1's?

**What was built** (as for S1, the start of the editor):

| Part | Where | Does |
| --- | --- | --- |
| `Buffer` | `src/buffer.rs` | The text as a **list of pieces**: runs of the file (read through S1's page cache) and runs of one append buffer. `insert`, `delete`, `undo`, `redo` replace a few pieces by a few others, so an edit costs the pieces and what was typed. A run of typing is one step of undo (the append piece is made longer). The line functions (`next_line_start`, `line_start`, `line_end`) and `line_of` (the line number of an offset, the file's pieces counted by the worker's index) work on the edited text. Pieces are searched one after the other (enough for thousands) |
| `write_out` | `src/save.rs` | Copies the pieces, 256 KB at a time, to `<name>.y-dit-tmp` beside the file, `sync_all`, then renames it over the file. A failure removes the temporary and leaves the file. The file is open (S1's handle) during the rename: tested |
| The view | `src/view/` | A caret (a byte offset; columns by character, a tab is 4): Left, Right, Up, Down (keeping the column), Home, End, Ctrl+Home, Ctrl+End, PageUp, PageDown, a click; typing (UTF-8, surrogate pairs, Enter is `\n`, Tab is a tab), Backspace, Delete (`\r\n` is one step), Ctrl+Z, Ctrl+Y; the view scrolls to keep the caret in sight |
| Saving | `src/view/save.rs`, `src/app.rs` | **Ctrl+S** on a worker; the text cannot be edited until it ends ("Saving…" in the status bar). A file changed on disk since it was read is **not** overwritten. After a save the text is the file again: the line count restarts, **the history of undo ends**. Closing a tab or the window with changes asks first |

**Tested without a window** (10 tests): random inserts, deletes, undo and redo
against a plain `Vec<u8>`, undo back to the file, typing as one step, the lines
and line numbers of edited text, a document with no file, saving over an open
file, a save that fails.

**Not in the spike:** selection, clipboard, search, Save As (an untitled
document cannot be saved), a line ending kept (Enter writes `\n`), a file
changed on disk while open (noticed only at save), undo past a save, a tree
instead of a list of pieces, auto-save.

**To measure** (you run it; **Ctrl+S rewrites the file**: use a copy of
`big.txt` and keep 1 GB free for the temporary):

```powershell
.\Measure-YDit.ps1 -Exe ..\..\target\release\y-dit.exe -File D:\y-dit-tests\big-copy.txt -Seconds 120
```

and, in the window while it samples: type a few words in the middle (drag the
thumb to the middle, click), hold a key (Backspace, then a letter) for a few
seconds, Ctrl+Z many times, Ctrl+Y, Ctrl+Home, Ctrl+End, then **Ctrl+S**; note
how long "Saving…" lasts, and that the window answers meanwhile. Then reopen the
file and look at the places you edited.

**Bar:** private memory stays near S1's (3.1 MB for 1 GB) while editing — each
typed byte costs about a byte, each edit a few dozen bytes — and the save
costs a 256 KB buffer, not the file. Typing is not delayed by the size of the
file.

**Result (partial, 2026-12-11):** the user ran it on `medium.txt` (100 MB, a copy), editing while sampling. Private MB, every 5 s:

| s | 5 | 10 | 15 | 20 | 25–40 | 45–55 |
| --- | --- | --- | --- | --- | --- | --- |
| Private MB | 2.33 | 2.88 | 2.88 | 2.91 | 2.91 | 2.40 |
| Working set MB | 13.96 | 14.48 | 14.50 | 14.76 | 14.76–14.83 | 14.36 |

* **Editing cost 0.6 MB at most** over the opening (2.33 to 2.91 MB), and it stays flat from 20 to 40 s: the page cache filling to its 512 KB, the pieces and what was typed. This is within the bar (near S1's 3.07 MB for 100 MB, and below it).
* **The drop to 2.40 MB at 45 s** is most likely the save: the document is read again, which drops the cache and the append buffer (not confirmed: the run does not say when the save was pressed or whether it succeeded).
* **Not reported yet:** whether the save worked and how long "Saving…" lasted, the feel of typing and of undo, the file as reopened, and the same on the 1 GB file (the save needs 1 GB free).

## S3 — tree-sitter, syntect and a line lexer (harness built 2026-12-11, not yet measured)

**Question** (plan D5): what does colouring cost in memory, in time and in the
program's size, with tree-sitter, with syntect and with a small lexer, on a
window of a 1 MB, a 10 MB and a 200 MB file? (syntect, which `bat`, `delta`
and `leaf` use, was added after the user pointed it out; the plan had left it
out as "heavy", which nothing had measured.)

**What was built**

| Part | Where | Does |
| --- | --- | --- |
| The lexer | `src/lexer.rs` (tested, 6 tests) | One pass over a line from a small state (`Normal`, inside a block comment of some depth, inside a string): keywords, numbers, strings, characters, `//`, `#` and nested `/* */` comments. No tree: the state at the top of the window comes from a checkpoint (one every 1,024 lines, 16 bytes each) or from `Normal`. C-like text only, one keyword list for all languages: the *approximate* the plan expects. Wired into the view (see plan, step "colours") |
| syntect | optional features `sy-fancy` (regex engine in Rust) and `sy-onig` (in C), syntect 5.3 with its bundled syntaxes (a 360 KB dump) and no themes: the **scopes** it finds are mapped to a few colours by us | A line at a time: `ParseState::parse_line` gives scope operations and the state goes on to the next line, so the state at a checkpoint (a `ParseState` and a `ScopeStack`, cloned every 1,024 lines) is all a window needs, as for the lexer |
| tree-sitter | optional features of `y-dit`: `ts-rust`, `ts-python`, `ts-json` (tree-sitter 0.27, grammars from crates.io, compiled from C: a C compiler is needed **only with these features**) | The editor's own build is unchanged |
| The harness | `examples/highlight.rs` | One process, one mode: `read` (baseline), `lexer-window`, `lexer-scan` (the whole file in a stream, checkpoints kept), `ts-window` (parse the window alone, run the highlight query), `sy-window` and `sy-scan` (syntect on a window from a clean state, and over the whole file in a stream keeping the checkpoints), `ts-full` (read the whole file, parse it all, query the window: the strawman, whose memory grows with the file). Prints its private bytes before and after each step and the commit peak |

A smoke run on a 40 KB source file works in every mode (checked for
correctness, not a measure: the lexer gave 1,064 spans in 0.3 ms, tree-sitter
7,278 captures, parse 5 ms; **tree-sitter's own start costs about 1.5 MB**,
mostly the highlight query being compiled: to see in the numbers).

**How tree-sitter would be used on a big file** (what `ts-window` shows): it
cannot parse the whole of a 200 MB file (the tree grows with the text), so a
window of the text around the view is parsed alone, on a worker, and the
captures are painted. The price: a window starts in the middle of a block
comment or a string and its colours are then wrong until the window's start
moves out of it, which the lexer's checkpoints avoid. `ts-window` measures the
cost; how wrong it looks is for you to see (open the window's text in y-dit
after the lexer is wired, if it goes on).

**To run** (you run it: it builds five times, with a C compiler, then runs
console programs, and writes 211 MB of test files; the syntect scan of the 200 MB file is skipped unless `-Full200`):

```powershell
cd scripts\y-dit-spike
.\New-HighlightFiles.ps1 -Folder D:\y-dit-tests
.\Measure-S3.ps1 -Folder D:\y-dit-tests -Out D:\y-dit-tests\s3
```

Give back `D:\y-dit-tests\s3\s3-results.txt`. It has: the size of the program
without tree-sitter, with each grammar alone and with the three (the cost of
the engine and of each grammar); then for each file, the baseline read, the
lexer and tree-sitter on a 64 KB and a 512 KB window (memory and time), the
lexer's scan of the whole file (time for the checkpoints, memory), and
tree-sitter's whole-file parse on the 1 MB and the 10 MB files (the memory
that grows with the file).

**What decides** (proposed, to confirm with the numbers):

* If tree-sitter's engine plus a few grammars add more than a few MB to the
  program, or its private bytes on a window exceed the lexer's by more than
  a few MB, the **lexer is the default** and tree-sitter a build feature (or
  for Markdown only, where structure matters).
* **syntect has to be weighed too**: it brings the most languages for the least
  work and a state that checkpoints, but loads the most. If its memory (the
  set loaded, the compiled regexes, the checkpoints) and its time on a window
  are small, it can replace both the others; the first smoke run says its
  first lines cost the most (compiling regexes), the numbers say how that
  settles on a window.
* If a window parse is cheap, tree-sitter can stay for the languages that
  have a grammar and the lexer for the rest and for big files.

**Result (2026-12-11, run by the user, release builds; the raw file is
[s3-results.txt](s3-results.txt)).** Windows are at the middle of the file; "peak" is the process's
commit peak in MB, the baseline read of the window alone being 0.7 MB (64 KB) and
1.6 MB (512 KB). A screen is about 3 to 4 KB, so **both windows are far larger than
what is shown**; no screen-sized run was made.

*The program's size* (the harness; the first line is the program without any engine):

| Build | Bytes | Added |
| --- | --- | --- |
| base (no engine) | 253,952 | |
| tree-sitter + json | 1,424,384 | +1.17 MB (the engine is most of it) |
| tree-sitter + python | 1,878,528 | +1.62 MB |
| tree-sitter + rust | 2,533,376 | +2.28 MB |
| tree-sitter + the three | 2,998,272 | +2.74 MB |
| **syntect, regex in Rust (fancy)** | 1,809,408 | +1.56 MB, about 50 languages |
| **syntect, regex in C (onig)** | 1,204,736 | **+0.95 MB, about 50 languages** |

*A window of the text* (the same on the 1, 10 and 200 MB files: the size of the file does not matter, as it should not):

| Engine | 64 KB: time, peak | 512 KB: time, peak |
| --- | --- | --- |
| lexer | 0.4 ms, 0.7 MB | 3.4 ms, 1.6 MB |
| tree-sitter (a window alone) | 8 + 6 = 14.5 ms, 3.0 MB | 72 + 58 = 130 ms, 20.6 MB |
| syntect onig | 51 ms, 3.1 MB | 401 ms, 4.6 MB |
| syntect fancy | 236 ms, 15.4 MB | 1,505 ms, 18.0 MB |

*The whole file once* (for the checkpoints that give the state at any place):

| Engine | 1 MB | 10 MB | 200 MB |
| --- | --- | --- | --- |
| lexer | 5 ms | 57 ms | **1.1 s** (176 MB/s), 5,592 checkpoints, peak 4.9 MB |
| syntect onig | 0.76 s | 7.4 s (1.4 MB/s) | not run: about 2.5 minutes at this rate |
| syntect fancy | 2.9 s | 28 s | not run: about 9 minutes |
| tree-sitter, whole file read and parsed | 148 ms, **38.5 MB** | 1.4 s, **345 MB** | not run: about 7 GB at the same ratio |

**Reading**

* **tree-sitter cannot parse a big file whole**: the tree costs about 35 times the
  text (38.5 MB for 1 MB, 345 MB for 10 MB). On a window it is accurate and quick, but
  its memory goes with the window (about 35 times it, on top of about 1.5 MB for the
  query) and the engine and the grammars are the biggest in the program: +2.7 MB
  for three languages, against a 0.3 MB editor.
* **syntect with onig is the lighter of the two libraries**: +0.95 MB for about 50
  languages, a window's peak of 3 to 4.6 MB, and 0.8 MB left resident after use
  (private at the end 1.5 to 1.6 MB, against 0.7 for the lexer and 1.0 to 1.2 for
  tree-sitter). **Its regex engine in Rust (fancy) is no match**: 4 times slower and
  15 to 18 MB at the peak. Its weak point is **speed: 1.4 MB/s**, so that the state
  at a far place cannot be had by reading the file from its start (minutes for
  200 MB): the first view after a jump has to start from a clean state or from
  the nearest state known. The cost of a checkpoint was not isolated (about 0.5 MB
  for 280 of them in the 10 MB run: **to be checked**; at that rate 5,600 would be
  about 10 MB).
* **The lexer costs almost nothing** (0.4 ms for 64 KB, 176 MB/s, 16 bytes a
  checkpoint) and **gives the exact state at any place of a 200 MB file after one
  second of work on a worker**, but it is approximate (one lexer for C-like text,
  one more for each other family) and every language is work.
* The first run of syntect in a process includes compiling the regexes it needs,
  so its times above are the worst case, not the steady state: a warm screen of 50
  lines was not measured.

**Not measured:** a screen-sized window (50 lines) for each engine; syntect's
checkpoint cost; a long line (a minified file); Markdown, which a lexer does
badly and a grammar well.

The decision (D5) is the user's: see the plan.

**After S3 (2026-12-11):** the user chose the lexer. tree-sitter, syntect, the
`ts-*`/`sy-*` features and the harness (`examples/highlight.rs`,
`Measure-S3.ps1`) were removed from the tree; the numbers above stay as the
record. `New-HighlightFiles.ps1` stays: its big Rust files are what to open in
y-dit to see the colours.

**User verdicts (2026-12-11).** S2: the test, made on the 100 MB file, is good.
S3: acceptable; a few colour faults when scrolling very fast on a 10 MB file
(expected: the first row's state comes from 64 KB of lookback, see the plan's
"Colours wired"; checkpoints are the remedy if it is disliked).

## S4 — Markdown preview (started 2026-12-11; parser measured, painter not built)

**Question** (plan D9): can the preview be small enough to be its own program
(`y-md`) without a web engine, and how far does an own painter over
`pulldown-cmark` have to go to look right?

**First half: the parser's cost.** `pulldown-cmark` (0.13, in the cargo
registry already) is a *pull* parser: it yields events and keeps no tree, so
its memory should not follow the file. `examples/md-spike.rs` checks that, in
four modes: `read` (the window's bytes, baseline), `window` (parse 64 KB at the
middle), `stream` (parse the whole file, events counted and dropped), `collect`
(keep every event: the strawman that grows with the file). It is a
dev-dependency only, so y-dit's own build is unchanged.

**To run** (you run it; a few seconds, console):

```powershell
cd scripts\y-dit-spike
.\New-MarkdownFiles.ps1 -Folder D:\y-dit-tests          # 100 KB, 1 MB, 10 MB
cargo build --release -p y-dit --example md-spike
foreach ($f in 'md-100kb','md-1mb','md-10mb') { foreach ($m in 'read','window','stream','collect') {
  ..\..\target\release\examples\md-spike.exe $m D:\y-dit-tests\$f.md } }
```

Give back the output. `held` is the file's own bytes in the whole-file modes
(they read it to feed the parser), so the parser's cost is `private` minus
`held`.

**Second half, not built yet** (waits for the first numbers): a window that
paints the events with DirectWrite (headings, emphasis, lists, code blocks,
tables, links, wrapping), measured for private bytes against the other
options of D9, and `leaf`'s approach read for what a console render covers
(rivolink/leaf, syntect for code blocks, a table of contents, LaTeX; its
source is not read yet).

**Result of the parser half (2026-12-11, run by the user, release build).**
"private" is after the run; "peak" is the commit peak. `held` is the file's
bytes where the mode reads it whole.

| Mode | File | Private after (MB) | Peak (MB) | Time |
| --- | --- | --- | --- | --- |
| window 64 KB | any | +0.7 | 2.1 | 3.5 ms (11,700 events) |
| stream | 100 KB | +0.1 | 2.9 | 5.4 ms |
| stream | 1 MB | +1.6 (held 1.0) | **19.8** | 51 ms |
| stream | 10 MB | +10.4 (held 10.0) | **192.4** | 505 ms |
| collect | 1 MB | +21.8 | 44.4 | 57 ms |
| collect | 10 MB | +171.8 | 375.6 | 571 ms |

**Reading**

* **My assumption was wrong: `pulldown-cmark` is not a pure stream.** What it
  keeps *after* the run is small (parser residue of 0.4 to 0.6 MB), but its
  **peak is about 19 times the file** (19.8 MB for 1 MB, 192 MB for 10 MB):
  the first pass builds a tree of the blocks, dropped when the parser is.
  Parsing a whole big file is out, as with tree-sitter.
* **A window is cheap and does not depend on the file**: 64 KB cost 0.7 MB
  after and 2.1 MB at the peak, in 3.5 ms. The same cost at 100 KB, 1 MB and
  10 MB.
* So **the preview parses by windows** (a run of blocks around the view),
  starting at a block boundary: a blank line outside a code fence. Where a
  fence or a list was opened above is the same problem as colours; a cheap
  line scan (fence open/closed, as the lexer's checkpoints) gives the
  starting state. Whole-file parsing can stay for files up to a limit (1 MB
  costs a 20 MB peak, which is fine for a program that exists only to preview).
* The collect strawman (17 times the file, kept) confirms that events must
  never be stored for a file.

**Not measured:** the painter, which is the real cost (DirectWrite factory,
text layouts, fonts: y-coustic's HUD painter is the reference), and `leaf`.

**`leaf` read (2026-12-11; the repository's `Cargo.toml`, `ARCHITECTURE.md` and
`src/markdown/` mod, blocks, tables, table_layout, wrapping, syntax, highlight;
`spans`, `lists`, `callouts`, `footnotes`, `latex`, `mermaid` not read).** A
Ratatui terminal program: `pulldown-cmark` 0.13 and `syntect` (onig) for code.

* **It reads and parses the whole file on the UI thread, with no size limit**
  (`read_to_string`, one pass, reparsed at each width change). Nothing to
  take for big files; our windows are the difference.
* Its model is a flat list of styled lines plus side maps (source line,
  headings for a table of contents, links, code blocks): the same shape as
  our `Item` list and `Block` index. Wrapping is greedy by word, long words
  cut, the prefix (quote bar, list indent) carried to continuation lines.
* **Tables** (the useful part): column widths are the widest cell; when too
  wide, columns shrink toward their longest word (capped at 12 cells), in
  share; cells wrap; a row is as high as its tallest cell. Ported to pixels.
* Code blocks: a box with the language in the header, optional line numbers,
  a mark on wrapped lines, colours from syntect per line. Math is turned
  into Unicode text, Mermaid into ASCII art, front matter into a table;
  images are not drawn. None of these is needed for a first preview.

**The painter (built 2026-12-11, not yet looked at)**:
`examples/md-view/` (`layout.rs`, `main.rs`), run as `md-view.exe file.md`.

| Part | Does |
| --- | --- |
| `layout::build` | One pass over `pulldown-cmark`'s events gives a flat list of `Item`s (a run of text in one style, or a tinted rectangle) at document coordinates for a column width, plus `Block`s (one per top-level paragraph, heading, list, quote, code block, table, rule) so the painter finds the visible ones by binary search. Headings (6 sizes, a rule under the first two), paragraphs wrapped by measured words, bold, italic, strikethrough, inline code, links (coloured and underlined, not clickable yet), nested and ordered lists with task boxes, quotes with a bar, code blocks (tinted box, mono, not wrapped), tables (leaf's way, in pixels), rules, footnote marks, images as their alt text in italics |
| `main.rs` | A window (GDI, `y_core::paint::Gdi`, as the rest of the suite; DirectWrite was in the plan, GDI is lighter and is what y-dit already uses). Reads **at most 1 MB** (cut at a blank line), lays it out for the window's width (again on resize), paints the blocks in view, wheel, Up/Down/PageUp/PageDown/Home/End, a thumb that can be dragged. **The title bar shows the layout time, the items and blocks, and the private MB**, so the numbers are read off the window |
| `y_core::paint` | `Font` gained `UiBold`, `UiItalic`, `UiBoldItalic` (weight and slant of the cached GDI font): small, used by nothing else yet |

Left out: syntax colours in code blocks (y-dit's lexer would do), column
alignment in tables, clickable links, images, HTML, selection and copy,
search, dark theme, **windows of the file**: for now the whole of the first MB
is laid out, which is what the measure below will price.

**To run** (you run it; it opens a window):

```powershell
cargo build --release -p y-dit --example md-view
.\target\release\examples\md-view.exe D:\y-dit-tests\md-100kb.md
.\target\release\examples\md-view.exe D:\y-dit-tests\md-1mb.md
.\target\release\examples\md-view.exe D:\y-dit-tests\md-10mb.md     # shows its first MB
```

Read the title bar after the window opens, after scrolling to the end and
back, and after resizing: layout ms, items, private MB. Also say whether it
**looks right** (headings, lists, the table, the code block, wrapping when
narrowed), which is what this half of the spike is for. The bar to compare
with: y-dit with a small file is 2.3 MB private.
