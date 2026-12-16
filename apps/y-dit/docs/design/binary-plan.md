# Binary files in Y-Dit: plan

Written 2026-12-14. Steps 1 to 4 are built and checked in the app; what is
under *Later* is not. The causes below come from reading the
code: the display was not timed.

## Before step 1

Nothing treats a binary file specially: it goes through the text path.

**Display.** Scrolling lags and blinks because:

1. rows are blitted to the window one at a time (`y-editor/src/editor/paint.rs`),
   so a slow frame is seen half drawn;
2. each character from U+0370 up is one `DrawTextW` call (`width.rs`,
   `is_own_cell`), and binary content is full of them;
3. each control-character box is a translucent fill (`GdiFlush`, then a blend
   pixel by pixel);
4. lines can be huge, and only 4 long lines' measures are kept (`view/line.rs`);
5. the thumb's length follows the bytes of the rows shown, so it changes.

**Opening and saving** (`y-text/src/encoding`).

* A file that is not UTF-8 is taken as ANSI and converted **whole** to a copy
  in `%TEMP%`.
* If the first break found is a lone `\r`, every `\r` and `\r\n` becomes `\n`
  in that copy, and a save writes every `\n` as `\r`. The file's `\n` bytes are
  lost. A text file with mixed endings that starts with a lone `\r` is hit too.

## Decided (user, 2026-12-14)

* A binary file opens in a **hex view**; a command switches to the text view.
* **Read-only** in this first version, in both views. Hex editing is later.

```
00000000  4D 5A 90 00 03 00 00 00  04 00 00 00 FF FF 00 00  MZ··············
00000010  B8 00 00 00 00 00 00 00  40 00 00 00 00 00 00 00  ········@·······
```

## Steps

### 1. Open safely (built 2026-12-14)

* `y-text`: a file is **binary** when its first 64 KB hold a `NUL` and it is not
  UTF-16. It is read in place, byte for byte: no conversion, no scratch copy.
* `y-editor`: a binary document is read-only, and cannot be made writable.
* A lone `\r` first no longer makes a file old-Mac text if the head also has a
  `\n`. A file whose first `\n` is past the first 64 KB is still read as
  old-Mac text.
* Two zero bytes together rule out UTF-16 without a mark, which some binary
  data looks like.
* The large-file protection (`read-only-above`) does not apply to a binary file: it is
  read-only for good.
* "Reopen as <encoding>" stays, for a text file taken as binary.
* Tests: detection, the bytes read equal the file's, the mixed-endings case.

### 2. Hex view (built 2026-12-14)

* In `y-editor`, its own module, behind a Cargo feature (`hex`) so that its
  cost can be measured.
* 16 bytes a row. Row `n` starts at byte `16 n`: no line is looked for, and the
  thumb is exact. Only the rows shown are read (`Buffer::read`).
* Plain ASCII only (`·` for what is not printable): three draw calls a row.
* Keys, wheel, scrollbar; a selection of bytes, shown in both columns.
* Status bar: offset, size, "Binary", "Read-only".

### 3. The toggle and the commands (built 2026-12-14)

* `hex-view` (View menu, palette, `Ctrl+Shift+H`) switches bytes and
  characters; the byte at the top stays at the top. Each tab has its own view,
  and it is in the session.
* The caret is in the column of the digits or of the characters (a click, or
  `Tab`). A copy takes that column: `4D 5A 90`, or the characters with `.` for
  what is not printable ASCII.
* "Go to" asks for an offset: hexadecimal as the rows show it, `#500` for
  decimal. A line number given from outside (`file:12`) still counts lines.
* Find: text, as before, the match shown in the hex view.
* In the hex view, language, indentation, tab width and the bookmarks are
  greyed. Encoding and line ending are greyed for a read-only document already;
  "Reopen as" stays. The preview is for Markdown that is not binary.

### 4. Display speed, what is left

Look again once the hex view is in.

* Built 2026-12-14. A binary file has **three views** (decided by the user),
  one per tab, kept in the session: *Hex* (digits and characters), *Binary*
  (rows of 64 bytes painted as the hex view's characters: the offset, then `·`
  for any byte that is not printable ASCII) and *Plain* (lines of text as the
  encoding reads them, causes 2 to 4 still there). No line is looked for in the
  first two, and what holds in one holds in the other (go to offset, what is
  greyed). Switching: **View:** in the status bar, three ticked rows of the View
  menu, `hex-view`, `binary-view`, `plain-view`, and `next-view`
  (`Ctrl+Shift+H`). This replaces step 3's two-way `hex-view` toggle.
* If tearing is still seen: compose the editor's area in one buffer, blit once,
  then `Gdi::discard` it. About 8 MB for the time of a paint at 1920×1000, none
  kept.

## Later

Hex editing (overwrite first, size unchanged), searching for hex bytes, a hex
view asked for on a text file.

## Docs

In the README, user manual and configuration reference of `y-dit` (written
2026-12-14).
