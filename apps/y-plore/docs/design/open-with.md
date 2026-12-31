# Open with: our own programs for files

Decided with the user 2026-12-18. Built the same day; live checks pending.

## What it does

- A file opens (Enter, double-click, *Open*) with the program `<open-with>` gives it, in place of the one Windows has registered.
- When a program of ours applies, the file's menu says **Open with y-dit** (its name) and offers **Open with system choice** under it: the program Windows has (what Explorer would run, or its chooser when there is none).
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
| Program | `path` + `args` (`%1` the file, `%*` all the files, `%d` the folder, `%n` the name, `%%` a percent; one pass, so a name holding `%d` stays as it is); a bare name is looked for next to `y-plore.exe`, then by Windows | `y-dit` travels with y-plore |
| A program that cannot start | The status bar says it (`WM_OPEN_FAILED`); nothing else opens | A first version fell back to Windows' chooser, which hid a typo in `path` (2026-12-18) |
| Menu | *Open* is renamed *Open with y-dit* when a program of ours applies | The click's result is known before it is made |
| "System choice" | `ShellExecute open` (the registered program, or the chooser when none) | What the user asked for under *Open*; *Choose program…* is the `openas` verb |

## How it is built

| What | Where |
| --- | --- |
| Rules, which one applies (`resolve`, pure, tested), command line | `src/settings/open_with.rs` |
| Read, written back, kept comments | `settings.rs`, `settings/kept.rs`, `settings/write.rs` |
| Opening, the question, the menu entry | `src/ui/app/open.rs`, `src/ui/contextmenu.rs` (`add_open_system`) |
| `has_association`, `choose_program` | `crates/core/src/shell.rs` |
| The three-button question | `crates/core/src/dialog.rs` (`ask_open_with`) |

`ShellExecute` loads about thirty shell DLLs into its caller and they stay, so
`launch` on `<open-with>` says who calls it: by default the helper of
`shell/openhost.rs` (`y-plore --open`, started with `CreateProcess`);
`direct` starts the program with `CreateProcess` from what
`AssocQueryString` says (`shell/direct.rs`), which loads nothing more, and
leaves to the helper whatever it does not read; `inside` is the call from
y-plore itself.

## Not built

- The start page's tiles and the sidebar open folders only: no change.
- *Choose program…* for a selection (the chooser takes one file).

## Several files selected (decided with the user and built 2026-12-18; live checks pending)

The aim is to open a selection without ever opening 40 windows by a slip of
Enter, and without mixing behaviours.

1. **Which keys.** Enter and the menu's *Open* open the whole selection; a
   double-click opens the row clicked, only.
2. **One way for the whole selection, or nothing.** Every selected item must be
   a file, and all must open the same way, which is one of:
   - a `<program>` line: the same line (its extensions may differ: `.rs`,
     `.toml` and `.md` of one line go together);
   - `<unknown>`: the same extension (`a.xyz` with `b.lock` is two kinds: nothing);
   - `<no-extension>`: only names with no extension;
   - Windows' own: the same extension.

   `<no-extension>` and `<unknown>` are two ways: **they never mix**. Anything
   else (a folder, two lines, our program and Windows', a name without
   extension with a `.lock`) **opens nothing** and the status bar says why. No
   setting for it for now.
3. **Starts.** A line whose `args` has `%*` takes the files of the selection in
   one start (split in several if the command line would pass its limit of
   about 32,000 characters, 8,000 for a `.bat` or
   `.cmd`, which `cmd.exe` runs; each part is a start). Without `%*` it is one start
   per file.
4. **The limit.** Above `ask-above` starts (an attribute of `<open-with>`, **5** by
   default, 1 to 20), y-plore asks once: *Open 40
   files, each in its own window?* — **Open** / **Cancel**. A hundred files in
   one `%*` start is one start: no question.
5. **The question of `<no-extension>` / `<unknown>`** (`confirm`) is one for the
   whole selection: *Open 12 files with y-dit?*; it holds the count of starts
   when above the limit too, so never two questions.

### What Windows does (read 2026-12-18, registry of one machine)

Windows' model for a file type is `MultiSelectModel` on its verb
(`HKCR\<ProgId>\shell\<verb>`): `Player` (one start with all the files),
`Document` or `Single` (one start per file); absent means `Document`.

| Read on | |
| --- | --- |
| `.mp3`, `.mp4` (VLC) | `Player` — and the command line is a plain `"%1"`, so **the command line says nothing**; only the model does |
| `.docx` (Word), `.md`, `.exe`, `.bat` | no model: one start per file (`.exe` is `"%1" %*`, which is not "many files" either) |
| `.txt`, `.png`, `.jpg` | no model and no command: the program is a package app or a handler, which the registry does not describe: one start per file |
| `.pdf`, `.lnk`, `.lock` | no verb of their own in this read |

Caveat: that read followed the default ProgId of the extension; the one the
user chose is `HKCU\…\FileExts\.ext\UserChoice` and can differ: it is the
ProgId to read in the build. Not verified: Explorer's own confirmation above a
number of files.

### Windows' own program with several files

Not `ShellExecute`, which takes one file, but what Explorer does: the shell's
`IContextMenu` of the selected items with its default command invoked
(`shellmenu::open_together`). It hands the files to the program as Explorer
would (`DataObject`, `Player`, package apps), so y-plore reads nothing in the
registry. It runs in a helper process (`shell/openhost.rs`, `y-plore --open`,
the paths on its standard input), so shell extensions stay out of y-plore and
the window does not wait; what fails there is said in the status bar. The
limit asks before. Tried 2026-12-18: three files opened by one call.

### Smaller choices

- A selection is asked about with **Open** / **Cancel** only: no *Choose
  program…*, the chooser takes one file.
- The menu says *Open with y-dit* for a selection that opens that way; *Open
  with system choice* is for one file.
- Several `.exe` follow the same rules (Windows' own, the limit asks).
- With `%*`, the `%1`, `%d` and `%n` of the line are the first file's.

| What | Where |
| --- | --- |
| The one way of a selection (`resolve_all`), the starts (`Program::starts`, `%*`) | `src/settings/open_with.rs` |
| Enter told apart from a double-click (`Event::OpenSelection`) | `y-explorer`, `list/controller` |
| Opening, the questions | `src/ui/app/open.rs` |
