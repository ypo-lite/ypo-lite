# Crash backup, state folder, changed-line markers — plan

Written 2026-12-16. Decided the same day: build in the order below; compare
XPRESS and `lz4_flex` (§4: a benchmark the user runs, then choose); bars for
unsaved lines only; **every window writes a backup** (each its own, brought
back at the next start — part of §3). §1–§5 built 2026-12-16, live checks pending.
§4: XPRESS chosen after the benchmark (about as small and as fast as
`lz4_flex`, no dependency); the Huffman variant was smaller on source (36%
against 44%) and about half as fast. Findings cited (T1, E1, Y7…) are in
`docs/todo/release-review/findings.md`.

## 1. Review fixes first
T1, E1, Y3, E2, C1, C2. They do not depend on what follows.

## 2. State folder
Settings stay in `%APPDATA%\Ypo-Lite\`; state goes to
`%LOCALAPPDATA%\Ypo-Lite\y-dit\` (portable: `y-dit-data\` beside the program).
`y-editor/src/config.rs` `state_path`. The old files are moved once, at start.

## 3. Backup while typing

**Two timers.** *Idle* (2 s, restarted by each edit) and *longest wait* (10 s,
started by the first edit not yet written, never restarted). The first to fire
writes; both are then stopped. Fixes Y7.

**Off the window's thread.**
- On the window's thread: only the snapshot (`Buffer::changes`, the tabs as
  `Tab`s). It copies the pieces and the typed bytes; no disk.
- On a worker: record, compression, the file's copy, `.tmp` + flush + rename,
  `sessions.xml`, then cleaning.
- One write at a time; a request made meanwhile is done after, with a new
  snapshot.
- A document not changed since its last write (`revision`) is not copied.
- Closing and `WM_ENDSESSION` wait for the worker, then write what is left.
- The file's copy: its size and time are checked again after reading.

Cost: for a moment the typed bytes are in memory twice. If a measure shows it
matters: the added bytes only grow, so they could be appended to a log.

## 4. Compression of `backup\`
`.changes` and `.orig`, above 4 KB; a header says the method and the size, and
an old uncompressed file is still read. `sessions.xml` and the `typed.txt` put
aside stay readable. Method: open (Windows' XPRESS, or `lz4_flex`). Speed and
ratio are measured by the user before it is kept.

## 5. Changed-line markers
A bar in the margin, beside the bookmark's.
- Source: the piece list. A line holding added bytes is changed; a break in the
  run of file pieces is a removal. One pass over the pieces, no diff, no copy of
  the file in memory.
- Undo gives the pieces back, so the bar goes. Text deleted and typed again
  the same stays marked.
- A save starts the buffer over the new file: the bars go (keeping "saved"
  bars needs line ranges kept across the save).
- Built: `Buffer::unsaved_in` tells the differences of the rows shown, by
  their bytes: no line numbers to count. A list of hunks (the shape of
  `y_git::git::Hunk`), if `y-code` wants one, is still to make.
- Setting in `y-dit.xml` and `y-dit-config`, a colour in the themes, the user
  manual.

## 6. Later, `y-code`
Current text against the file on disk, and against git's index. While the disk
file is the one that was read, the hunks of §5 are the first answer. Once it
has changed, or against git, a real diff is needed: to be designed there, not
here.

## Every window
A window other than the first keeps its own sessions file and backup folder,
under a key of its own; at start the first window takes in those whose window
is gone.

## Order
1, 2, 3, 4, 5. Each ends with tests, clippy and the user's live checks.
