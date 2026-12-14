# y-textedit

The text editor as a **control**: a host window gives it a rectangle, the keys
and the mouse, and it paints the text there. It is not an application and has
no window of its own.

It edits text of any size, because the text is [`y-text`](../y-text/README.md)'s.

## Scope

**In:**

* one document: its top line, caret, selection, edits, undo and save;
* what a host's search needs: a copy of the text for a worker, marks on the
  matches, showing and replacing them, going to a line;
* painting the text, the caret, the selection, the code colours and the
  scrollbars, in the host's `Area` and `Theme`;
* binary files as bytes, 16 a row with their offset and characters, read-only
  (feature `hex`), as 64 characters a row, or as lines of text
  ([`BinaryView`]); in hex a copy takes the digits or the characters, whichever
  column the caret is in (Tab changes it);
* long lines: scrolling across, or word wrap with a choice of where the next
  rows start (`Options::wrap`, `Options::wrap_indent`);
* keys, characters, mouse and wheel inside that area: word moves, double and
  triple click, block indent, auto-indent (`Options::auto_indent`), clipboard,
  dragging the selection elsewhere in the text;
* commands on lines and text (`Command`): move, delete, join, sort, remove
  duplicates, trim, tabs and spaces, upper and lower case;
* the grid of cells (emoji, CJK, joined sequences) that caret, clicks and
  painting agree on;
* what a host needs to show a status bar, and to let another view follow.

**Out, the host's job:**

* the window, tabs, title bar, menus, toolbar, status bar;
* shortcuts that are not editing (Ctrl+S, open, preview...);
* timers: caret blink, polling a save, repainting while lines are counted;
* mouse capture, pointer shape, focus (the control says what it wants);
* dialogs, settings, reload when the file changes on disk;
* the Markdown preview. `y-textedit` does not know `y-markdown`.

## The two halves

| Type | Is | Use it for |
| --- | --- | --- |
| `TextView` | the windowless half: document, top line, caret, edits, save | tests, and any logic that needs no screen |
| `TextEdit` | a `TextView` on screen: paint, scrollbar, keys, mouse | the control a window hosts |

## Hosting it

```rust
use y_textedit::{Area, TextEdit, TextView, Theme};

let mut editor = TextEdit::new(TextView::open(path)?);

editor.paint(hdc, area, scale, &theme);        // WM_PAINT
editor.key(vk, ctrl, shift);                   // WM_KEYDOWN: true = repaint
editor.character(unit, ctrl);                  // WM_CHAR: true = repaint
editor.mouse_down(area, scale, x, y, shift);   // then drag_to
editor.mouse_up(area, scale, x, y, ctrl);      // drops a dragged selection
editor.let_go();                               // capture lost, Escape
editor.wheel(delta);                           // WM_MOUSEWHEEL
editor.wheel_across(delta);                    // Shift+wheel, WM_MOUSEHWHEEL
editor.view_mut().begin_save()?;               // then poll_save() on a timer
```

Also the host's to call: `set_caret_visible` (blink and focus), `caret_point`
(for the input method and the emoji panel), `wants_text_cursor`,
`context_click`, `copy`, `paste`.

Another view follows the editor with `view().top_byte()`, moves it with
`view_mut().scroll_to_byte(..)`, and reads the unsaved text through
`view_mut().buffer_mut()`, which is a `y_text::TextSource`.

[`y-dit`](../../apps/y-dit) is the one host today.

## Limits today

* A line longer than 4 MB is cut in pieces shown as separate lines (`y-text`'s
  `MAX_SCAN`).
* A line is coloured up to its first 64 KB.
* The scrollbar across goes as far as the widest line seen, not the widest of
  the file.
* The tab width and indenting with spaces are settings (`Options`).
* One font (monospaced) and one size; the code colours are built in, not part
  of `Theme`.
* The search's card and keys are the host's.
* The text cannot be edited while a save runs.
* A copy of more than 64 MB is refused.
* A command that rewrites text (join, sort, trim, case...) reads at most 16 MB
  (`REWRITE_MAX`), else it says `Ran::TooBig`.
* No IME composition of its own beyond the caret position, and no
  accessibility.
* `status()` returns its parts (`Status` and an English text each), not the
  numbers behind them.

## How it will evolve

**Decided:** `y-code` will reuse this control (plan D10). Nothing of `y-code`
is built, and its own plan does not yet say which of its views use it.

**Open, to be decided with `y-code`** (2026-12-12): its difference view (old and
new text, added and removed lines coloured) may be this control grown with a
read-only flag, line backgrounds and a gutter, or a view of its own over
`y-text`. Until then `y-textedit` stays a one-document editor, and nothing is
added for it in advance.

**Expected:**

| Change | Asked by |
| --- | --- |
| Set the encoding and line ending (already there, no command calls them) | `y-dit` menu bar |
| `TextView` split in three parts (review finding F7) | when `y-code` needs it |
| Cluster widths move to `y-text` (F13) | when a second crate needs them |
| Lines of any length in one piece | the plan's D2; needs `y-text` |

**The line to hold:** a feature belongs here if every host would want it around
one document. What concerns several documents, a file on disk or the window
stays in the application.

## Tests

```sh
cargo test -p y-textedit
```

The design and its reasons:
[`apps/y-dit/docs/design/plan.md`](../../apps/y-dit/docs/design/plan.md)
(D4, D10 and the notes on what was built).

Several carets and columns (`document/multi.rs`): Ctrl+click, Alt+drag,
Alt+Shift+arrows (the host calls `TextEdit::column_key`),
`Command::SelectNext`, and `TextEdit::leave_carets` for Escape.
`TextEdit::mouse_down` takes the keys held (`Held`).

For code: `Command::ToggleComment`, the pair of the bracket by the caret is
marked (`document/brackets.rs`), and by `Options`: auto-closing, the indentation
the file's own lines use, and the caret's line (`Theme::line`). The look is the
host's: `Theme` with a `Style` (colour, bold, italic, underline) per kind of
text, and `Options` with a `Face`, some per language (`control/style.rs`).
