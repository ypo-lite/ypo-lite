# Y-Dit tabs: menu, icons, unsaved mark

Written 2026-12-13. Steps 1 to 4 built the same day, live checks pending (end
of this file). Step 5 built 2026-12-14.

## Decided (user, 2026-12-13)

- A right-click menu on a tab, drawn like the text's menu (`y_core::popmenu`).
- Extras in it: **Pin tab**, **Reopen closed tab**, **Move to new window**.
  Not Rename.
- A tab's icon is a **coloured symbol** (icon font) chosen by language or
  extension, changeable in `y-dit.xml`.
- An unsaved document's dot **replaces the close button**; the × comes back
  under the pointer.

## The menu

The menu acts on the tab clicked, which does not become the active one.

| Row | Key | Off when |
| --- | --- | --- |
| Close | Ctrl+W | the tab is pinned |
| Close others | | no other unpinned tab |
| Close to the right | | no unpinned tab to the right |
| Close all | | every tab is pinned |
| — | | |
| Pin tab / Unpin tab | | |
| Reopen closed tab | Ctrl+Shift+T | nothing closed |
| — | | |
| Save | Ctrl+S | |
| Save As… | Ctrl+Shift+S | |
| Reload from disk | F5 | the document has no file |
| — | | |
| Copy path | | the document has no file |
| Copy file name | | |
| Show in Explorer | | the document has no file |
| — | | |
| Move to new window | | the only tab |

- Each new row is also a `Command` (`close-others`, `close-right`,
  `close-all`, `pin-tab`, `reopen-tab`, `copy-path`, `copy-name`,
  `show-in-explorer`, `move-to-window`): palette and `<keys>`. Only
  `reopen-tab` has a key by default.
- Close others / right / all never close a pinned tab. They ask about one
  modified document after the other; Cancel stops the rest. This needs a
  queue in `app/closing.rs`, which today closes one tab.
- Closing the last tab closes the window. **Close all** instead leaves one
  empty "Untitled".
- Reopen keeps the last 10 closed files (path and caret), for this run. A
  pinned tab is not closed, so there is no pin to bring back. A discarded
  "Untitled" does not come back.
- Ctrl+W on a pinned tab says to unpin it first.
- Pins are lost on exit until sessions exist (`next-steps.md` F).

## Look

### Pinned tabs (user, 2026-12-13)

A pinned tab keeps its name: icon only, as in browsers, does not say which file
or folder it is. It comes first, is narrower (7/10 of another tab by default)
and has no close button. In Y-Dit and Y-Plore alike:

```xml
<tabs pinned="name" pinned-width="70%" pinned-mark="line" pinned-divider="true"/>
```

`pinned-width`: `30%`-`100%` of another tab, or `44`-`220` pixels.
`pinned`: `name` or `icon`. `pinned-mark`: `line` (a 1.5 px accent border
round the top edge and its corners), `pin` (a pin after the name), `both`,
`none`. `pinned-divider`: a thin upright line between the pinned tabs and the
others (`true`/`false` in Y-Dit, `yes`/`no` in Y-Plore). The unsaved dot takes
the pin's place.

Tried and refused: a tinted background, then a short thick line on top.

### Unsaved dot

`TabLabel` gets `modified: bool`; the " •" leaves the title. The strip draws
the dot in the close button's place, the × while the pointer is over the tab.
It shows even where `CloseButton::Active` hides the ×. A pinned tab has no
close button: its dot is on the icon's corner. Y-Plore passes `false`.

### Tooltip

Y-Dit showed none on a tab. Added (`Frame::hovered_tab`: the path, and the
name for a pinned tab, which may be cut off or not shown).

### Icons

Colours are Y-Plore's eight names (red, orange, yellow, green, teal, blue,
purple, pink; a light and a dark value each), plus grey and `#RRGGBB`.

| Language | Symbol | Colour |
| --- | --- | --- |
| Plain text | document | grey |
| Markdown | document | blue |
| Rust | code | orange |
| C, C++ | code | blue |
| C# | code | purple |
| Go | code | teal |
| Java, Swift | code | red |
| JavaScript, Python | code | yellow |
| TypeScript | code | blue |
| Kotlin | code | purple |
| PHP | code | pink |
| HTML, XML | globe | orange, green |
| CSS | palette | blue |
| JSON, TOML, YAML, INI | settings | yellow, orange, pink, grey |
| PowerShell, Shell, Batch | terminal | blue, green, grey |
| SQL | database | pink |

`palette`, `terminal` and `database` are not in Y-Plore's list: their code
points are to be checked on screen (Segoe Fluent Icons and MDL2 Assets).

In `y-dit.xml`:

```xml
<tab-icons>
  <icon language="Rust" symbol="code" color="orange"/>
  <icon extension="log out" symbol="history" color="grey"/>
  <icon name="Cargo.lock" symbol="lock" color="#8A8A8A"/>
</tab-icons>
```

The most precise wins: file name, then extension, then language. An entry may
give only `symbol` or only `color`. A wrong one is a warning, as elsewhere.

The icon follows a language chosen by hand. `FrameIdentity::tab_icon` gets
only the path today: it also gets the label's `icon_key`, where Y-Dit puts
the look.

## Steps

1. **Icons**: the table, `<tab-icons>`, the shipped `y-dit.xml`, tests.
2. **Unsaved dot and tooltip** (`crates/core/src/frame`).
3. **Menu**: close rows and their queue, save, reload, copy, Explorer.
4. **Pin and reopen.** Pinned tabs stay first.
5. **Move to new window.** A Y-Dit window is a process of its own here: the
   new one is started on the file. To decide before this step: what a modified
   or untitled document does (offered only when saved, or its text is carried
   over, as `frame::carry` does for Y-Plore). Dragging a tab out of the strip
   (`StripEvent::DropOut`, ignored today) would use the same way.

Each step updates the README, the user manual and the configuration reference
(written 2026-12-14) and the shipped `y-dit.xml`.

**Step 5 built 2026-12-14** (live check pending), the user's answers that day:
unsaved text is **carried over** (undo history is not; the other window keeps no
session); a tab can be **dragged out** too, to a new window or onto another
window's strip.

The tab is written to a folder of `y-dit-move` beside the settings, as a session
writes one, with its backup (`transfer.rs`, `app/moving.rs`). A new window is
started with `--take <folder> x y width height` and removes the folder once it
has a window; only then does the tab leave here (5 s at most, else it stays). A
window dropped on is told by `WM_COPYDATA` and answers whether it took it. A
file with unsaved changes is not moved where it is already open.

**Live checks:** the menu row on a saved file, a modified one, an untitled one,
a pinned one; drag out to the desktop and onto a second window (the marker);
the only tab dragged out and onto another window; close the second window with
unsaved text.

## Live checks (steps 1 to 4)

- Icons: open a `.rs`, `.md`, `.json`, `.ps1`, `.css` and `.sql` file, in a
  dark and a light window; change one language by hand; add a `<tab-icons>`
  rule in the settings and save.
- Dot: type in a file; the dot replaces the ×; the × comes back under the
  pointer; save.
- Tooltip: hover a tab, then another; a pinned one shows its name and path; it
  goes on a click and a right click.
- Menu: each row, on the active tab and on another one.
- Close all / others with two modified documents: Save, Don't save, Cancel; an
  "Untitled" saved through the dialog, and the dialog cancelled.
- Pin: it goes first, shows its dot when modified, survives Close all, and
  cannot be dragged among the others.
- Pinned look, in Y-Dit and Y-Plore: each `pinned`, `pinned-width`, `pinned-mark` and `pinned-divider` value,
  light and dark, active and not, many tabs; in Y-Plore with a second pane,
  and the pinned settings on the Tabs screen of y-plore-config.
- Ctrl+Shift+T: the file comes back with the caret where it was.
- Y-Plore: tabs and their tooltip as before (the tooltip moved to `y-core`).

## The tab list (the title bar's arrow), built 2026-12-14

As Y-Plore's: the open tabs (a check on the shown one, a pin on the pinned, a
dot on the unsaved, the folder at the right), then **Recently closed**, the
files Ctrl+Shift+T can bring back. Over 20 tabs, the rest are under *More*,
since the menu does not scroll. Live check pending.
