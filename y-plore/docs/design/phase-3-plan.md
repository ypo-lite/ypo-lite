# y-plore — phase 3: file operations

Design: [`docs/design/file-explorer.md`](../../../docs/design/file-explorer.md)
(phases). The pieces were proven by spikes S4 (`shell/fileops`, `clipfiles`,
`watch`), S5 and S10 (`shell/shellmenu`, `popmenu`).

## Rules

* Operations run on the file-operations thread (`IFileOperation`, shell
  dialogs and Recycle Bin included), started with the first one. The UI
  thread never touches the disk: what is checked on the UI thread (a name is
  taken) is asked of the entries already read.
* A modal loop (menu, drag, dialog) is started through
  `y_core::window::defer`, never inside the handler.
* After a job ends the folder is read again (until the watcher of phase 2
  does it) and what was created or renamed is selected.

## Decisions (user, 2026-11-24)

* Rename: **F2 only** for now (a popup menu and a toolbar will give the other
  ways in).
* New folder: **Ctrl+Shift+N**; the folder appears as "New folder" (numbered if
  taken) and goes straight into rename.
* A refused name (invalid character, empty-looking, reserved, too long, already
  taken) shows an **error tip under the edit box**, like Explorer's, and the
  edit stays open. Typing one of `\ / : * ? " < > |` is turned away at once.

## Slices

1. **Rename and new folder** — built; live check pending (F2, Ctrl+Shift+N,
   the tip for each kind of refusal, the new item selected, dark mode).
2. **Delete** (Delete to the Recycle Bin, Shift+Delete for good) — built; live
   check pending. Both ask first by default: our own confirmation (a message
   box on the operations thread, default button No), turned off per kind in
   `y-plore.xml` (see below). The shell stays quiet (`FOF_NOCONFIRMATION`), so
   our setting is the one that counts.
3. **Copy, cut, paste** — built; live check pending. Ctrl+C, Ctrl+X, Ctrl+V,
   Ctrl+Shift+C (the selected paths as text). The clipboard carries the shell's
   own formats (S4), so it works with Explorer both ways; a cut moves once.
   Not yet: selecting what was pasted, dimming cut items.
4. **Drag and drop, in and out** — built; live check pending.
   *Out*: dragging the selection starts a shell drag (`SHDoDragDrop`) through
   `window::defer`; whoever takes the drop does the copy or move.
   *In*: our own `IDropTarget` on the list (`shell/dragdrop.rs`): takes files
   (`CF_HDROP`: Explorer, other apps, our own drags), shows move on the same
   volume and copy elsewhere (Shift moves, Ctrl copies; moving into the folder
   the items are already in is refused), and posts the job to the operations
   thread. It never touches the disk. Into the folder shown only: not yet onto
   a folder row, nor with a drop highlight.
   *Watcher*: the folder shown is watched (a thread, opened off the UI thread);
   changes read it again quietly after 250 ms, keeping the selection and the
   place in the list, and waiting while a name is being edited. A listing that
   began after a change is not repeated.
5. **Our own context menu** — built; live check pending. Right-click, Shift+F10
   or the menu key on the list: `popmenu` (GDI, dark-aware) with the icon row
   (Cut, Copy, Paste, Rename, Delete), Open, Copy as path, Delete permanently,
   and "More options…". For the empty part of the list it is about the folder
   (Paste, New folder, Refresh, Copy folder path). Every entry does what its
   key does. The shell's menu is built in a helper process (this exe with
   `--host`, `menuhost.rs`) started when "More options…" is highlighted, shown
   where our menu was; Shift+right-click goes straight to it. The menu is a
   modal loop and runs through `window::defer`, telling the window how it ended
   with a posted message.
   Not yet: tooltips on the icon buttons, customization from `y-plore.xml`, the
   shell menu opening at our menu's place for keyboard use only approximately.

**Phase 3 is built; the live checks of the five slices are what remains.**

## Settings (`y-plore.xml`, first use)

Decided 2026-11-24: deletion asks for confirmation by default, and the user
can turn that off. The file is the one phase 4 extends (favourites…); read once
at start by `settings.rs`, defaults when absent, the suite's severity split
(a malformed file: defaults and a warning with the line; a wrong value or an
unknown name: a warning, the rest loads; warnings appear in the status line).

```xml
<y-plore>
  <operations confirm-delete="yes" confirm-permanent-delete="yes"/>
</y-plore>
```

Looked for: `--config <path>`, next to the executable, `%APPDATA%\Ypo-Lite\y-plore.xml`.
`confirm-delete` is Delete (Recycle Bin), `confirm-permanent-delete` is
Shift+Delete. The message box is the system's (not dark); a themed prompt can
come with the own menu and dialogs.
