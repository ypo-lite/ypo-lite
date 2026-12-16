# y-text

Text of any size, without loading it. This is what an editor, a viewer or a
preview needs from a text and that has **no window**.

A 1 GB file costs about what a 1 KB one does: it is read through a small cache
of pages, edits are a list of pieces over it, and its lines are counted on a
worker.

## Scope

**In:**

* reading a file a range at a time;
* editing it (piece table, undo and redo);
* finding lines, by looking around an offset or through a sparse index;
* looking for plain text, and every match of it, a window at a time;
* encodings, byte-order marks and line endings, on open and on save;
* saving without ever losing the target;
* a line lexer that says which runs of a line are comments, strings, numbers
  or keywords;
* `TextSource`, the trait that lets a reader take the file or the edited text
  alike.

**Out:**

* windows, painting, colours, fonts and input (`y-textedit`, `y-markdown`);
* caret, selection, scrolling and clipboard (`y-textedit`);
* what a text *means*: Markdown, git, projects;
* watching files, dialogs, settings, "save before closing?" (the application).

## Where it sits

| Crate | Depends on | Used by |
| --- | --- | --- |
| `y-text` | `windows` (file sharing, the system's code pages) | `y-textedit`, `y-markdown` |
| `y-textedit` | `y-text`, `y-core`, `windows` | `y-dit`, later `y-code` |
| `y-markdown` | `y-text`, `y-core`, `windows`, `pulldown-cmark` | `y-dit` |

`y-text` depends on no other crate of the workspace, and `y-textedit` and
`y-markdown` do not know each other.

## Modules

| Module | Holds |
| --- | --- |
| `source` | `Source`: a file behind a cache of 8 pages of 64 KB, opened with full sharing, read and never mapped (a truncation is a short read, not a crash) |
| `buffer` | `Buffer`: the piece table over a `Source` and an append buffer, undo and redo, edit groups, a revision number |
| `lineindex` | `LineIndex`: a worker that keeps one offset every 1,024 lines |
| `encoding` | detection from the first 64 KB; UTF-8 read in place; UTF-16, ANSI and CR-only files streamed once into a UTF-8 scratch file |
| `save` | `SavePlan` and `write_out`: a temporary file beside the target, then a rename; `Stamp` to notice a file changed since it was read |
| `lexer` | `lex_line`: one line and a small state in, coloured spans and the next state out |
| `search` | `Query`, next and previous match, count, all of them, the start of a line by number; cancellable, for a worker |
| `text` | `TextSource`: `len`, `read(offset, len)`, `revision` |

All positions are **byte offsets** in the UTF-8 text. It is the one measure the
editor and the preview share.

## Using it

```rust
use y_text::encoding;
use y_text::save::write_out;

let opened = encoding::open_text(path)?;
let mut text = opened.buffer;          // nothing was read whole
text.insert(0, b"// hello\n");
text.undo();

// The plan owns what it needs, so a worker can write it.
let plan = text.save_plan(Some(&opened.content), path);
write_out(&plan)?;                     // set plan.format to keep the file's own
```

`opened` also carries the file's `format`, and `content`, the file the buffer
reads (the scratch copy when the file was converted): give *that* one to
`LineIndex::start` and to `save_plan`.

## Rules

1. **Never read a text whole** to answer a question about it.
2. **Never lose text**: a failed save leaves the target as it was.
3. A call that can take long belongs to a worker, or says that it does not know
   yet (`None`, an estimate).
4. Memory is bounded by the cache, the pieces, what was typed and the index.

## Limits today

* The pieces are searched one after the other. Enough for thousands; a tree
  only if a measure asks for it.
* A line is followed for 4 MB (`MAX_SCAN`); a longer one is cut there.
* Detection looks at the first 64 KB only.
* Converting a UTF-16, ANSI or CR file is synchronous: a very big one holds the
  caller.
* The append buffer and the undo history grow with the session, and
  `save_plan` copies the append buffer.
* A file is not watched: `Source` keeps the size it had when opened.
* The lexer knows one C-like shape and one keyword list for every language.
* The names of the temporary files still say `y-dit`.

## How it will evolve

**Expected, from the `y-dit` plan:**

| Change | When |
| --- | --- |
| Regular expressions in `search` | later |
| Encoding conversion on a worker, with a "converting" state | later |
| Cluster widths (`y-textedit/src/document/width.rs`) move here | when a second crate needs them |
| Lexer state checkpoints, more languages | if far-away comments prove a problem |
| `syntect` in place of the lexer | only if the lexer proves too crude (D5) |

`Source`, `Buffer` and `TextSource` are meant to stay as they are: a new reader
(search, minimap, difference view) should take a `TextSource` and need nothing
else.

## Tests

```sh
cargo test -p y-text
```

The design and its reasons:
[`apps/y-dit/docs/design/plan.md`](../../apps/y-dit/docs/design/plan.md)
(D1 to D3, D5, D10) and [`spikes.md`](../../apps/y-dit/docs/spikes.md).
