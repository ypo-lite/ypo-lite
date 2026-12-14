# y-dit-config: architecture

The settings app for `y-dit.xml` and y-dit's theme files: WinUI 3 on
`windows-reactor`, `ui-kit` and `y_core`, following
[`config-apps.md`](../../../../docs/design/config-apps.md). Where each file is,
and the rules that held, are in [development.md](../development.md).

## The screens

| Screen | Edits | Notes |
| --- | --- | --- |
| General | `<session restore>`, `<window open-in>`, `<recent files>`, `<files>` | read-only size as a number and a unit; Open folder, Edit XML… |
| TextEdit | `<editor>`, `<show>` | face, indentation, wrapping; the preview |
| Languages | `<language>` | one face per language: a table with an editor per row |
| Colours | `theme`, `theme-light`, `theme-dark`, `<colors>` | a scope (both sides, light, dark; all languages or one), 21 entries, style toggles on the first 9; the preview |
| Themes | `themes\*.xml` | the 4 shipped ones read only; duplicate, rename, delete, edit your own; the preview |
| Tabs | `<tabs>`, `<tab-icons>` | a table of icon rules: by language, extension or name; a symbol and a colour |
| Markdown | `<markdown>`, `<preview>` | |
| Clipboard | `<clipboard>` | *keep* says it may write passwords to disk |
| Keys | `<keys>` | every command, by group or search; clashes marked |

## Decisions

The user's, 2026-12-14:

1. **`Ctrl+,` starts y-dit-config** from next to `y-dit.exe`; without it, it
   opens `y-dit.xml`. The command `settings-file` (*Edit settings file*) always
   opens the XML.
2. **Theme files are edited too**, not only picked.
3. **The preview is drawn by y-textedit's own painter** into a PNG.
4. **Every setting is in the first version.**

From the recipe, and what follows from them:

5. **The editor is a library** (`crates/y-editor`): the reader, the writer, the
   command list and key table, themes, tab icons, the clipboard's settings,
   `ipc`. The app uses it, so both read one way; which application's settings
   they are comes from `y_dit::names::NAMES`.
6. **Two layers.** `Settings` is the file as written (each `<colors>`,
   `<language>`, `<icon>` and `<key>` an entry of a list, comments kept);
   `Config`, what y-dit runs with, is made from it.
7. **Ranges are constants** of the library.
8. **Nothing is written until Save**, theme files included: a theme deleted or
   renamed is so on disk at Save, and Undo gives it back before.
9. **Renaming a theme** renames it where `y-dit.xml` names it. Deleting one that
   is named asks first and takes the name out.
10. **A theme of yours named like a shipped one** takes its place; the screen
    says so.
11. **Every y-dit window reloads** on Save: the message is broadcast, and the
    themes are read again. "Running" is "a window of the class exists": with
    `open-in="window"` no mutex lasts as long as the last window.

## The round trip

`SettingsFile` (and `ThemeDocument` for a theme) reads, holds what was written
beside each value, and writes back:

- a value not changed is written as it was spelled (`10240KB`, `TRUE`, a number
  out of range), and a setting the file did not say is not added;
- unusable elements (a wrong `<icon>`, a second section) become comments;
- the first save lays the file out as the other applications do: tabs, one line
  per element.

Golden tests read, write and read again the shipped file and the four themes.

## The preview

`y_editor::sample::render_png(config, sample)` paints a code or a Markdown sample
with `y_textedit::TextEdit` into a bitmap, at the dpi of the monitor in front.
`y-dit.exe` does not call it. The app keeps the last four pictures.

## Saving themes

The themes are written first, then `y-dit.xml`, which names them. All new
contents are written before any old file is moved, so two themes can swap names.
A file deleted or renamed away is renamed to `<name>.xml.bak`.

## A change of colour

A colour set in a scope goes in the `<colors>` of that scope, else in a new one;
one for both sides is put before those of one side, so that these stay over it.
A rule left with nothing is taken out, its comment with it.

## Left out

See [later](../todo/later.md).
