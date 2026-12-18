# Open with: our own programs for files

Decided with the user 2026-12-18. Built the same day; live checks pending.

## What it does

- A file opens (Enter, double-click, *Open*) with the program `<open-with>` gives it, in place of the one Windows has registered.
- When a program of ours applies, the file's menu offers **Open with system choice** under *Open*: the program Windows has (what Explorer would run, or its chooser when there is none).
- A file **without extension** and a file with an **extension Windows has no program for** can each have a program (`y-dit` for many files). Before opening through one of these, y-plore asks (`confirm`, on by default): *Open notes.xyz with y-dit?* — **Open**, **Choose program…** (Windows' own chooser), **Cancel**.

## The file

```xml
<open-with>
  <program extensions="rs toml md" path="y-dit"/>
  <no-extension path="y-dit" confirm="no"/>
  <unknown path="y-dit" confirm="yes"/>
</open-with>
```

Reference: `docs/configuration.md` (`<open-with>`).

## Decisions

| | Decision | Why |
| --- | --- | --- |
| Format | A section of its own, one entry per rule, like `<file-types>` | Icons and opening are different matters; the settings app edits lists of entries already |
| Unknown | An extension for which `AssocQueryStringW` finds no program | `.pdf` and `.txt` keep their programs; only the oddities go to `y-dit` |
| Order | A `<program>` naming the extension first; else `<unknown>` if Windows has none; no extension: `<no-extension>` | A named extension is the user's wish, whatever Windows has |
| Confirm | A dialog with Open / Choose program… / Cancel; the yes/no is a setting (`confirm`) | y-plore never writes `y-plore.xml`, so no "don't ask again" box; a named `<program>` never asks |
| Program | `path` + `args` (`%1` is the file); a bare name is looked for next to `y-plore.exe`, then by Windows | `y-dit` travels with y-plore |
| A program that cannot start | The file opens as Windows says | Rather than nothing |
| "System choice" | `ShellExecute open` (the registered program, or the chooser when none) | What the user asked for under *Open*; *Choose program…* is the `openas` verb |

## How it is built

| What | Where |
| --- | --- |
| Rules, which one applies (`resolve`, pure, tested), command line | `src/settings/open_with.rs` |
| Read, written back, kept comments | `settings.rs`, `settings/kept.rs`, `settings/write.rs` |
| Opening, the question, the menu entry | `src/ui/app/list.rs` (`open_file`), `src/ui/contextmenu.rs` (`add_open_system`) |
| `has_association`, `choose_program` | `crates/core/src/shell.rs` |
| The three-button question | `crates/core/src/dialog.rs` (`ask_open_with`) |

## Not built

- A *Browse…* button for the program in `y-plore-config`'s Open with screen (the program is typed).
- The start page's tiles and the sidebar open folders only: no change.
- Several files selected: *Open* acts on the first, as before.
