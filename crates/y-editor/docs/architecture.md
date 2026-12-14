# y-editor — how it works

The path of a key and of a click through the editor, and what is not obvious on
the way. What each file holds is in [development.md](development.md) and at the
top of the file itself.

## The parts

```
y-dit, y-code     the application: its names, its `main`, its `Host`
y-editor          the window: tabs, documents, commands, panels, settings
y-textedit        one text in a rectangle: caret, selection, keys, mouse
y-markdown        the preview of that text
y-text            the text itself: piece table, undo, line index, saving
y-core            title bar and tab strip, popup menus, window plumbing
```

`main` gives `run` two things: the application's `Names` and its `Host`. `run`
(`run.rs`) hands the file over to a window already open if it must, builds
`App` (settings, clipboard, last session, command line) and runs the message
loop.

`App` (`app.rs`) is the one window. It is one type, and each file of `app/`
adds the methods of one job to it. A module of the same name at the root of
`src/` (`session`, `clipboard`, `palette`, ...) holds what needs no window.

## A message

`App::handle_message` (`app.rs`) gets every message:

1. the frame first (`y_core::frame`): the title bar and the strip take theirs;
2. then a flat `match`, a short arm for each message;
3. last, `app/messages.rs`: what our own dialogs, menus, cards and workers post
   back.

What the strip did (a tab clicked, closed, moved) is not a message: it is read
with `take_strip_event` after the frame was called.

## A key

`WM_KEYDOWN` goes to `on_key` (`app/input.rs`), except Escape, which goes to
`on_escape` and gives up one thing at a time. The first that wants the key has
it:

1. **a command** (`config.keys`): commands come before everything else;
2. the host's panel, if it has the keys;
3. the clipboard's list, if it has them;
4. the host's tab, if it is the active one;
5. the preview, if it was clicked last or a picture is enlarged;
6. the editor (`TextEdit::key`), then `changed`.

The character that follows (`WM_CHAR`) takes the same route in `on_char`,
unless the key was a command (`swallow_char`). Keys with Alt arrive as
`WM_SYSKEYDOWN`: a command, or a column selection.

## A command

Keys, menus, the palette and the toolbar all end in `run_command`
(`app/commands_window.rs`). It takes the keys back from the clipboard's list and the
host's panel, refuses a command that needs a text on a tab that has none, and
runs it.

| What | Where |
| --- | --- |
| the variants and their default keys | `commands.rs` |
| name, group, label, needs a text | `commands/table.rs` |
| what a menu or the palette greys out | `contextmenu.rs`, `Context::allows` |
| what it does | `app/commands_window.rs` |

`allows` only greys rows out. A key still runs the command, so **what it does
must refuse on its own** (a save running, a read-only file).

A menu is not tracked inside the message that asked for it: `show_menu` defers
it, and the choice comes back as `WM_MENU_DONE`.

## A click

`on_button_down` (`app/input.rs`) first closes what a click outside closes
(palette, zoom, table grid), then offers the point in this order: status bar,
tab strip, host's panel or tab, clipboard panel, Markdown toolbar, and
`press_text` (enlarged picture, divider, preview, editor).

A right click on the text becomes `WM_CONTEXTMENU` (`app/menu.rs`); elsewhere
it is handled when the button goes up.

## Who has the keys, who holds the mouse

Both are in `app/focus.rs`, one value each, so two parts can never have them at
once.

- **Keys**: `Focus` is the document, the clipboard's list or the host's panel.
  Editor or preview is apart (`PreviewPane::clicked_last`): it stays while a
  panel has the keys, and is found again after.
- **Mouse**: `Option<Grab>` says what the held button drags. `hold` sets it and
  captures; the moves then go to that part only. It is cleared when the button
  goes up, when Escape gives the drag up, and when the capture is lost.

## After a change

- The text changed: call `changed`. It sets the preview's and the session's
  timers, tells the search, updates the strip and repaints.
- Another tab is to be shown: `leave_tab` before, `after_tabs_changed` after.
- Nothing else is drawn at once: handlers invalidate, `app/paint.rs` paints.
  After painting, the palette, the zoom panel and the table grid close if the
  area they were opened over changed.

## Adding to the editor: `Host`

`host.rs` is the whole interface. An application implements `Host`, whose
methods may all be left out, and lists its commands in `Names::commands`.

```rust
struct Project;

impl Host for Project {
    fn created(&mut self, cx: &mut Cx) {
        // A panel at the left, in device-independent pixels.
        cx.room.left = 220.0;
    }

    fn paint_panel(&mut self, cx: &mut Cx, hdc: HDC, area: Area) {
        // Draw with `cx.colors` and `cx.scale`.
    }

    fn run(&mut self, cx: &mut Cx, place: u16) {
        // `place` is the command's place in `Names::commands`.
        cx.ask(Ask::Notice("Done".to_string()));
    }
}
```

A host does not change the editor itself: it asks (`Ask`), and the editor does
it when the call returns. To have the window painted again for a change of its
own, it invalidates `cx.hwnd`.

### A tab of the host's

`Ask::OpenTab` opens one, shown where the text would be. It is a
`HostTab`: it draws there, or holds child windows of the editor's.

- Its methods take `&self`: a child window sends messages while the tab is
  being called, and they come back to it. What changes is in cells.
- `shown` (with the area, again when it changes) and `hidden` place and hide
  the child windows. Both come from `sync_host_tab` (`app/host_window.rs`), called
  when the tabs change and before painting.
- The editor passes it what a child window sends: `focus`, `notify`,
  `context_menu`. The messages of a shared component (`SHARED_MESSAGES`) go
  to `Host::message`.
- A key pressed in a child window is offered to the editor first (the message
  loop in `run.rs`): only a command that needs no text is taken.
- With `fixed`, the tab is first, and neither closed, unpinned nor moved.

Before the window, `Host::argument` is offered the command line's argument: one
the host takes is not opened as a file, and that start has a window of its own.

`y-code` is the first to use these paths. What is known to be missing is in the
[split plan](../../../apps/y-code/docs/todo/editor-split-plan.md).

## Traps

- **Losing the capture is not heard from within a message.** A handler that
  releases it gives up the drag itself; `release_grab` clears the grab.
- **A dialog runs its own message loop.** It is shown once the handler has
  returned (`window::defer`), and its answer comes back as a message.
- **Ids are shared with the host.** The editor's messages are in `identity.rs`
  (from `WM_APP + 0x80`) and its timers in `app/timers.rs`; under them,
  `SHARED_MESSAGES` are left to shared components, and the host has
  `HOST_MESSAGES` and `HOST_TIMERS`.
- **Some files have a stand-in** for a build without their feature
  (`preview/off.rs`, `app/bookmarks_window/off.rs`): a change of signature is made
  in both, and both builds are checked.
- **Tests run under nobody's names** (`test-editor`). An application's own
  tests set its names first.
