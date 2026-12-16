# Y-Dit-config — user manual

The settings app of Y-Dit. What each setting does in `y-dit.xml` is in the
[configuration reference](../../y-dit/docs/configuration.md); this page is about
the app.

- [The window](#the-window)
- [General](#general) · [Editor](#editor) · [Languages](#languages)
- [Colours](#colours) · [Themes](#themes)
- [Tabs](#tabs) · [Markdown](#markdown) · [Clipboard](#clipboard) · [Keys](#keys)

---

## The window

The screens are listed on the left; a narrow window shows their icons only. The
bar at the bottom says where things stand and holds **Reload** and **Save**.

- **Save** writes the themes you changed, then `y-dit.xml`, and asks every Y-Dit
  window to read them again. Comments, attributes the app does not know and
  entries Y-Dit cannot use are kept.
- **Reload** reads the files again. With changes not saved, it asks first.
- **Undo** appears after something was taken away (a language, a tab icon, a
  key, colours, a theme). It goes back one step.
- A **banner** above the screens lists what Y-Dit would report about the files
  on disk.
- A **⚠** after a screen's name says something on it answers to nothing: a font
  or a theme that is not there, a key written twice.

Everything can be done from the keyboard: `Tab` and `Shift+Tab` move between
controls, `Space` and `Enter` use them.

## General

Whether the last tabs are reopened, whether the backups of unsaved text are
compressed, where a second start of Y-Dit opens its
file, how many recent files are listed, the encoding and line endings of a new
document, and above what size a file opens read-only. **Open folder** shows
where `y-dit.xml` is; **Edit XML…** opens the file as text.

## Editor

The font (typed, or picked among the installed monospaced ones), its size,
weight, line height and letter spacing; indentation; wrapping; what is shown
(line numbers, spaces, line breaks and so on).

The **preview** beside the settings follows every change. Its *Dark* switch and
*Code* / *Markdown* choice only change what you look at.

## Languages

A face of its own for a language. **Add a language**, fill in only what differs
from the Editor screen, then *Done*; *Cancel* takes the change away.

## Colours

The theme used while Windows is light and while it is dark, then your own
changes over it. Choose what they apply to (both sides, light or dark; all
languages or one), then click a swatch.

A swatch says *inherited* when nothing is chosen there, shows your colour when
there is one, and *not shown* when something more precise wins over it (a
language's colour over the one for all languages, a side's over the one for
both). Text entries also take bold, italic and underline.

## Themes

Every theme, with which side of Windows uses it. The four shipped ones can be
looked at and **duplicated**; yours can also be renamed, changed and deleted.
A new theme starts as a copy.

For one of yours: its name, whether it is made for a light or a dark window, and
its colours, per language if you like. The preview shows the theme alone,
without your changes from *Colours*.

- **Rename** also changes the name in `y-dit.xml` where it is used.
- **Delete** asks first when the theme is in use.
- A theme of yours with a shipped one's name takes its place; deleting it brings
  the shipped one back.
- Nothing moves on disk before **Save**. A file deleted or renamed is then kept
  beside the others as `<name>.xml.bak`: rename it back to recover it. Once a
  save has written or moved a theme, *Undo* is no longer offered.

Themes are files in a `themes` folder beside `y-dit.xml`. One that is not XML is
listed and left as it is.

## Tabs

How pinned tabs look, then the **tab icons**: a rule gives the tabs of a
language, of an extension or of one file name a symbol, a colour or both.
**Add an icon** makes a rule to fill in.

## Markdown

The toolbar's place, whether lists and quotes continue on `Enter`, whether an
address pasted over words makes a link, and how the preview is drawn and
scrolls.

## Clipboard

Y-Dit's own list of what was copied: whether it starts on, whether it is kept
between runs (on disk, so it may hold passwords), how much it holds, and what it
does with text copied in another program.

## Keys

The commands with a key; choose a group to see the others, or search every
command by name or key (`ctrl+s`).

| Do this | To get this |
| --- | --- |
| click a key | choose another in its place |
| **Add a key…** | one more for the same command |
| ✕ | remove that key |
| ↺ | the command's own keys again |

A key another command has is taken from it, after a warning. A shortcut needs
`Ctrl` or `Alt`, or is a function key: anything else is typing.
