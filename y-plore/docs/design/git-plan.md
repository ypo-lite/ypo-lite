# y-plore — git: trust, indicators and panel, read only (draft)

Design: [`docs/design/file-explorer.md`](../../../docs/design/file-explorer.md),
"Git integration". This is the design's phase 6, taken up before phase 4 is
finished.

Status: **all 11 slices built** (2026-11-29; **the live checks of 3 to 10 are
not all done**). What "Later work" lists is not part of it. Each decision says
whether it is **decided** (by the user, 2026-11-28) or **proposed** and
waiting. What git and libgit2 do is described from their documentation or
sources. "To check" has not been tried.

## Scope

**This plan (git phase 1):** local repositories, **read only**: it shows the
status and writes nothing into a repository.

* git is switched on in `y-plore.xml`, and runs only in **trusted** folders,
  after an **analysis** of each repository's configuration;
* the status is read with the **git command line**, and later with **libgit2
  as a fallback** when git is not found (G14);
* **indicators** on files and folders, configurable, and a status column;
* rows for **deleted** files and folders;
* a **git panel** on the right: staged, changed, untracked.

**Later** (see "Later work"): the more advanced integration, as an IDE has it
(content and differences, stage, unstage, restore); the last-commit columns;
**WSL**.

## Where we start

* Spikes S6 and S7 settled on the git command line. The plan then moved to
  the `git2` crate (libgit2) for a while, and **came back to the command line
  after S13** (G14).
* On a large repository (Citron: 3 674 tracked entries, 22 submodules;
  user's runs, 2026-11-28, details in `docs/spikes.md`):

  | State of the index | `git.exe` | libgit2 |
  | --- | --- | --- |
  | First S7 run | 0.42 s (first 1.0 s) | 3.3 s (first 61.7 s) |
  | After the index was written again | 42–58 ms | 33–46 ms |

  In the first run both read the same index, one after the other: git first,
  not writing it. So **git coped with an index that libgit2 did not.**
* On a fresh copy, libgit2 **read 3 652 files at every status** (3.1–3.5 s,
  51 s the first time).
* **Likely reason, not proven for this repository:** this build of libgit2
  compares file times **with their fractions of a second** (`libgit2-sys`
  defines `GIT_USE_NSEC`); git compares them only with `core.useNanosec`, off
  by default. Where only the fractions differ, git trusts the index and
  libgit2 reads the file. The other file details compared on Windows are the
  same in both (creation time as `ctime`; no file id, user or group). Why
  git still took 0.42 s then, against 45 ms later, is not known.
* `vcs/gitstatus.rs` runs git and reduces `--porcelain=v2 --branch -z` to
  **counts** (no paths), and finds the repository root. The app uses neither
  yet. `vcs/wsl.rs` splits WSL paths.
* The list has **three fixed columns** (`set_sort_arrow` and `set_dpi` assume
  three). Optional columns need a column model first.
* The list has **its own image list** (`ui/listimages.rs`).
* The watcher watches **the shown folder only**, not its subfolders.
* The app already edits `y-plore.xml` as text (favourites, phase 4 D3) and
  reloads it live.
* `Ctrl+G` and `Ctrl+Shift+G` are not used.

## The engine

### G14 — The git command line, libgit2 as a fallback — decided (user)

**`git.exe` is the engine.** It reads status as the user's own git does
(filters such as Git LFS, newer repository formats), it is what VS Code, Zed
and GitHub Desktop run, and actions and WSL will need it. It costs about
30 ms of process start per run (S7), and Git must be installed.

**libgit2 comes later, as a fallback** (its own slice):

* `engine="auto|git|libgit2"`: `auto` takes git when found, else libgit2.
  `program="…"` names a `git.exe`.
* The fallback is for git **not found** only. A git that runs and fails shows
  its error: switching would hide it.
* The status bar says when libgit2 is in use.
* Both fill the same `RepoStatus`; the display knows no engine.
* **Same trust and analysis** for both: installing git must not change what
  has been approved.
* The price: two readings to keep in agreement and test, and a larger binary
  (not measured).
* Until that slice, without git the feature shows one message and stays idle.

### How git is run

```
git.exe -c safe.bareRepository=explicit -C <root> --no-optional-locks
        status --porcelain=v2 --branch --ahead-behind -z
        --untracked-files=normal --renames --ignored=<no|traditional>
```

**git must read the repository that was analysed and no other.** Two ways it
would not, both reproduced by a test with git 2.54 and blocked:

* a folder whose `.git` is not valid: git goes up and reads a **parent
  repository**, with a configuration nobody looked at. Blocked by
  `GIT_CEILING_DIRECTORIES`, set to the root's parent;
* a plain folder laid out as a **bare repository**, which git takes with its
  own configuration. Blocked by `safe.bareRepository=explicit`.

Submodules and linked worktrees are still read with both (tested). The
analysis (G18) must still find the repository the same way git does.


* **At the repository root**, with what changes the output written on the
  command line, so the user's settings cannot change what we parse.
* The path of `git.exe` is resolved once, from `program` or the `PATH`,
  **never from the folder looked at**.
* Variables that redirect git (`GIT_DIR`, `GIT_WORK_TREE`,
  `GIT_INDEX_FILE`, …) are removed from its environment;
  `GIT_TERMINAL_PROMPT=0`; no console window; no input.
* No `safe.directory` override: git's owner check stays, and its message is
  shown.
* The runner must be able to **end** git on timeout, with the processes git
  started (a job object): `Command::output` cannot, so spawn and read on a
  thread.
* **git 2.38.0 or later** is required, and an older one is not run: the bare
  protection came with it (git's release notes and source), and an older git
  ignores a setting it does not know. Only 2.54 has been tried.

### The index is not updated — proposed with G14, accepted

`--no-optional-locks`: `status` does not save the index it refreshed.

* y-plore writes nothing into a repository, never holds its lock (a plain
  background `status` can make the user's own git command fail while it saves,
  as git's documentation says), and never wakes its own watcher.
* A repository whose index is out of date **for git** stays slower until
  another git command saves it. The reading is in the background.

No private copy of the index: that idea was for libgit2 as the engine, and is
dropped. **libgit2's own index update is never used**: from its sources, it
can overwrite an index change made while the status ran, and fails the whole
status if the index is locked.

### What differs with the libgit2 fallback

Read in libgit2 1.9.7 (`libgit2-sys 0.18.8`), for that slice:

| Subject | libgit2 |
| --- | --- |
| `core.fsmonitor`, hooks, external filters | **nothing is run** (only `crlf` and `ident` are built in) |
| Git LFS and other external filters | not applied: a file may show as modified when git says clean (**a test shows it** with a filter of ours; Git LFS itself not tried) |
| File times | compared with fractions of a second: some repositories are **much slower** than with git. `libgit2-sys` sets this in its build script; changing it means keeping our own copy |
| `include.path`, `includeIf` | followed |
| Owner check | on by default; kept |
| Repository formats | unknown extensions refused (reftable, partial clone: to check); a split or sparse index cannot be read |
| Cancelling | a status cannot be interrupted through `git2` |
| Writing | the index is not written unless asked; we never ask |

## The model: what a row can be

A status lists what **differs**. A tracked, unchanged file is not listed.
Porcelain v2 gives two letters, the **staged** side and the **not staged**
side.

| State | Porcelain v2 | Side |
| --- | --- | --- |
| `staged` | first letter `M`, `A`, `T` | staged |
| `deleted` | `D` on either side | the side it is on |
| `renamed` | `2` records (`R`, `C`) | the side it is on |
| `modified` | second letter `M`, `T` | not staged |
| `conflict` | `u` records | not staged (proposed) |
| `untracked` | `?` | not staged |
| `ignored` | `!` (only when asked for) | not staged |
| `clean` | not listed, not ignored | none |

* A **file can have two states**, one per side (staged, then modified again).
* **Untracked and ignored folders are reported once.** Everything under them
  **inherits** the state.
* **`clean` is only known if ignored files are asked for**, or an ignored
  file looks clean. A `clean` badge forces `ignored`.
* **A folder's state** is, **for each side**, the states under it with a count
  for each. `ignored` and `clean` are not passed up.
* Names are matched **ignoring case**, as folder looks are.
* `.git` itself has no indicator.

## Trust

### G7 — Where git may run — decided (user)

* **By default git runs nowhere.** A repository is read only once trusted.
* The user **trusts and removes trust** from the right-click menu or through
  `Ctrl+G` (G15).
* Trusting a folder can cover **all its subfolders**.
* Before it is read, each repository's `.git/config` is **analysed** for what
  could run a command. A repository with findings is **blocked until the user
  confirms**, even under a trusted folder.
* The result is **stored with the trust**. If the configuration later gains
  something, y-plore **detects it, stops, and asks again**.

Trust and display are two things: **trust** says git may read the
repository, **show** says whether git information is displayed there by
default (G15).

**This protection is essential with the command line:** `git status` can run
a program that the repository's configuration names (an fsmonitor hook, a
clean filter), only because the folder is looked at. A folder unpacked from
an archive can carry such a `.git`, and git's owner check does not help:
unpacked files belong to the user. Accepting a finding is **accepting that
the program runs**; the dialog says so.

### G18 — What the analysis looks for — built, blocking rule decided (user)

It is **our own reader** of git's configuration format (compared by a test
with the installed git's reading), run **before** git is run. It starts
nothing. It reads:

* the repository's `config` and `config.worktree`, found through `.git` (a
  folder, or a file pointing elsewhere: linked worktrees, submodules);
* every file they include, conditional includes counted as met;
* `commondir` and `objects/info/alternates`;
* the same for every **submodule the index lists**, since a status runs in
  them with their configuration. **`.gitmodules` is not enough:** git needs no
  entry there. So the index is read by us (versions 2 to 4, SHA-1 and
  SHA-256).

The user's own global and system configuration is not analysed: it is theirs.

**Confirmed by a test:** a status run by the app's command **does run** a
`core.fsmonitor` program, the repository's own or that of a submodule listed
in no `.gitmodules`; the analysis finds both and runs neither.

| Class | What | Blocks |
| --- | --- | --- |
| **Can run on reading status** | `core.fsmonitor` that is not yes/no; `filter.*.clean`, `filter.*.process`; `hook.*.command` (git's configured hooks: which a status fires is not sure) | **yes**, until accepted |
| **Reads outside the repository** | an include, `core.worktree`, `core.excludesFile`, `core.attributesFile`, `submodule.*.gitdir`, a `.git` file's `gitdir`, `commondir`, an alternate | **yes**, until accepted |
| **Cannot be checked** | a file that cannot be read or understood; an include on the network, of a form not resolved, or too deep; anything reached through a link or junction inside the repository; a `.git` or `commondir` on the network; a split index | **yes, and nobody can accept it** |
| **Runs on other git commands** | `filter.*.smudge`, hooks path, ssh, pager, editors, credential helpers, diff and merge drivers and tools, `!` aliases and submodule updates, remote programs and `ext::` addresses, signing programs, other tool commands (the full table is `command_risk` in `vcs/analysis.rs`) | **no** — said, not stored |

* **Decided (user):** only what a status can do blocks. The last class does
  not: y-plore only reads the status, and blocking on it would stop ordinary
  repositories (a hooks path set by a tool, a local credential helper). The
  dialog says it. **When later actions run more of git, this class must block
  too.**
* A **linked worktree** has its git folder outside it: one "reads outside" to
  accept. So has a submodule opened as a repository of its own. A submodule
  seen from its parent has none.
* A split index blocks for good: we do not list its submodules. Rare.
* **The list is not proved complete.** It was reviewed against git's
  documentation (`git help config` of 2.56, `gitattributes`, 2026-11-28); not
  read: `githooks`, `gitrepository-layout`. y-plore must not promise that an
  analysis with no finding makes a repository safe.
* Hook scripts in `.git/hooks` are not listed. To check that none runs on a
  status that does not save the index. Later actions must look at hooks.

### G19 — What is stored, and how a change is detected — built

In `y-plore.xml`, as the user's configuration:

```xml
<git enabled="yes">
  <!-- everything under C:\Dev is trusted, git shown by default -->
  <folder path="C:\Dev" trust="yes" subfolders="yes" show="yes"/>
  <!-- except this part -->
  <folder path="C:\Dev\downloads" trust="no" subfolders="yes"/>
  <!-- a repository with findings the user accepted, hidden until Ctrl+G -->
  <folder path="C:\Dev\tool" trust="yes" show="no">
    <allow in=".git/config" key="core.fsmonitor" value=".git/hooks/watch.sh"/>
  </folder>
</git>
```

* **The closest entry wins**, for `trust` and for `show`.
* **Only accepted findings are stored.** A clean repository needs no record:
  it has accepted nothing, so **any finding appearing later is new**. This
  works for a repository covered by a parent folder, without an entry for
  each.
* An `<allow>` counts for the repository **at exactly that path**, never for
  subfolders. A trusted parent never accepts findings.
* `in` is the file that says it: the same setting in another file (a
  submodule's) is another finding, and may name another program.
* `show` left out means **no**. A `<folder>` with anything wrong in it, or
  written twice, is read as **not trusted**.
* A new key, or a new value of an accepted key, **blocks the repository**:
  indicators go, the status bar says why, and the dialog shows what changed
  when asked. It is not a pop-up out of nowhere.
* A finding that disappears is no event.
* We compare **findings, not the file**: adding a remote or a branch changes
  `config` and must not warn.
* **Checked before each run of git**: the configuration files' times and
  sizes are compared, and the analysis is done again when one changed. A
  change between that check and git reading the file is not covered.
* A script named by an accepted key can change without the key changing.
  **Not detected** in the first version; the dialog says that accepting trusts
  the script, whatever it later holds. A hash of the script can come later.
* A link or junction: the **real path** must be trusted as well as the path
  shown.
* The app adds, changes and removes the `<folder>` lines as text, as it does
  favourites. The rest of the file is untouched. Before saving, it reads its
  own result back: the entry must say what was meant and no other change.
  A file written in a way it cannot edit so is left alone.

### The trust dialog — built

A **Windows task dialog**, not a window of ours:

```
 Trust this repository?
 C:\Dev\tool

 Reading a Git status can run programs that the repository names.

 Its configuration asks for the following:

 core.fsmonitor = .git/hooks/watch.sh
     in .git/config
     Git can run this program when the status is read.

 Trusting accepts these, and whatever a program they name later does.

 ( ) This repository only
 [x] Show Git here by default
                                              [ Trust ]  [ Cancel ]
```

* **Cancel is the default.** With nothing found, it says that nothing was
  found, and that this does not prove the repository safe.
* **Nobody accepts what they were not shown whole.** It cannot scroll, so
  there is no **Trust** with more than 12 blocking findings, or when a
  finding's file, key and value pass 300 characters together. Such a
  repository cannot be trusted from the app; a scrolling window of ours would
  lift this.
* Control and text-direction characters from the repository are written as
  codes.
* "And all its subfolders" is offered for the **immediate parent** only, and
  not with blocking findings, a folder excluded by its own entry, a link, or a
  drive.
* The task dialog is not themed dark.

### G15 — `Ctrl+G` and the menu — decided (user)

`Ctrl+G` switches git on and off where one is.

| Where | `Ctrl+G` does |
| --- | --- |
| `enabled="no"` | status bar: git is off in `y-plore.xml` |
| outside a repository | status bar: not a git repository |
| repository not trusted, or blocked | analysis, then the trust dialog; **Trust** shows git |
| trusted, git hidden | shows it |
| trusted, git shown | hides it: indicators, columns, ghost rows, panel |

The toggle is **per repository**, for every tab and window showing it, and
**lasts until y-plore closes**. What a repository does at the next start
comes from `show` in the settings, changed by the dialog's box or by the
menu. A key press then never rewrites the configuration.

Right-click menu of the folder's background (built; a repository's folder row
has no git entry yet):

* not trusted: **Git: trust this repository…**
* trusted: **Git: show/hide** · **Git: show by default here** (checked or
  not) · **Git: remove trust**

Removing trust from a repository covered by a parent writes a `trust="no"`
entry for it.

In a repository that is not trusted, the status bar says **`git repository ·
Ctrl+G`** and nothing else: no analysis and no reading until asked. Knowing
it is a repository only takes looking for `.git`.

### G20 — Entries for folders that are gone — decided (user)

The future **config tool** lists the configuration's folders that **no longer
exist**, to help cleaning. This covers git `<folder>` entries and every other
path (favourites and so on). Noted in `improvements.md`, with the rule that a
drive or share that does not answer is **not** known to be gone. Nothing to
build here. `y-plore` itself never removes an entry on its own.

## Display

### Where git shows — decided (user)

Git information, columns and commands about files appear **only in an
approved repository** (trusted, not blocked, shown): its root and all its
subfolders. Elsewhere the list is exactly as without git.

### G16 — Indicators, panel or both — decided in principle (user)

```xml
<git view="both">   <!-- list | panel | both -->
```

`list`: indicators and columns in the file list. `panel`: the list stays
as it is, git is in the panel only. **Proposed default: `both`**, the panel
closed until opened with **`Ctrl+Shift+G`**.

```
├────────────────────────────────┬─────────────────────────────┤
│ Name            Git   Modified │ main ↑1 ↓2         ⟳     ✕  │
│ 📁● docs        ✓ ●    18:02   │ ▾ Conflicts (0)             │
│ 📁  src                09:40   │ ▾ Staged (1)                │
│ 📄● README.md     ●    16:21   │    ✓ docs\guide.md          │
│ 📄− old.txt       −            │ ▾ Changes (3)               │
│                                │    ● README.md              │
│                                │    − old.txt                │
│                                │    ● docs\notes.md          │
│                                │ ▾ Untracked (1)             │
│                                │    ? docs\draft.md          │
└────────────────────────────────┴─────────────────────────────┘
```

Proposed:

* It shows the **whole repository**, whatever folder the list is in, with
  paths from the root.
* Sections: Conflicts, **Staged**, **Changes** (not staged: modified,
  deleted, renamed), **Untracked**. They fold; empty ones are hidden. A file
  staged and changed again is in **both**, as the command line shows it.
* A click selects. **Enter or a double click** goes to the file's folder in
  the list and selects it; for a file in a deleted folder, to the nearest
  folder that exists, with the deleted folder's row selected. A right click
  offers *Copy path*.
* Docked at the right, width dragged and remembered, like the sidebar at the
  left. It follows the repository of the visible tab, says why it is empty
  otherwise, and gives way in a narrow window.
* It must stay light with thousands of entries: only visible rows are drawn.
  Whether it is a virtual list view or painted like the sidebar is decided
  while building.
* ⟳ reads the status again (as F5).
* The dual pane of `improvements.md` (5) also wants room on the right: to be
  settled when that one is specified.

### G1 — Badges — decided (user): configurable, no letters

* A badge is a **shape**, or an **icon of the `<icons>` catalog** (glyph or
  file), in a colour of `<colors>`, or nothing.
* **Colour alone is a valid choice:** one `shape` for all states.
* **No letters.**

Proposed shapes: `dot`, `square`, `ring`, `triangle`, `plus`, `minus`,
`check`, `question`, `diamond`, `dotted` (a dotted ring), `none`. Proposed
defaults:

| State | Shape | Colour |
| --- | --- | --- |
| `conflict` | triangle | red |
| `deleted` | minus | red |
| `modified` | dot | orange |
| `renamed` | ring | blue |
| `staged` | check | green |
| `untracked` | question | teal |
| `ignored` | ring | grey |
| `clean` | none | — |

**The overlay's look — settings (user, after GS1: "it should be something
configurable in the app").** The defaults are the look the user liked; the
names and ranges are proposed:

| Setting of `<git>` | Values | Default |
| --- | --- | --- |
| `badge-size` | 5 to 14: pixels on a 16 px icon, scaled with the icons | 8 |
| `badge-edge` | `none`, `window` (a ring in the list's background), `white`, `black`, `disc` | `window` |
| `folder-badge` | `same`, `smaller` (three quarters), `hollow` | `smaller` |
| `deleted-fade` | `windows` (`LVIS_CUT`), `own`, `none` (slice 8) | `windows` |

The `window` ring keeps the background's colour on selected and hovered rows.
It follows the theme, so the badges are made again when the theme changes.

Two places, each on or off: **`overlay`**, on the icon, lower right (the
shortcut arrow is lower left), and the **status column**, where there is room
for the full size. A **name colour** can be added, off by default.

An overlay on a 16 px icon is about 8 px. **A catalog glyph or icon may not
be readable that small**: GS1 shows it. The column draws it at full size. A
separate mark left of the icon would also give full size, but shifts every
row; not proposed.

### G2 — How a badge is drawn — settled by GS1: B, overlays

* **A. Composed images**: icon plus badge, drawn once into our image list.
  One image (1.1 KB at 16 px, S11) per icon-and-state pair seen. Files' own
  icons, freed by `filecache`, need their composed images freed with them.
* **B. Overlays of the image list** (`ImageList_SetOverlayImage`, up to 15).
  To check: owner-data (`LVM_SETCALLBACKMASK`), quality with 32-bit alpha.
* **C. Custom draw** after the row is painted.

**B.** The user saw no difference between the three, and the times do not
separate them (S14). B needs one image for each state whatever the icon,
files' own and glyphs included. With a folder's variant it takes **14 of the
15 overlays**: one more variant, or two more states, would not fit. The status
column needs custom draw in any case, to draw symbols.

### G3 — Several states on one badge — decided (user): the most urgent

The **overlay** is **one badge**, for the most urgent state of both sides
together. At 16 px there is room for one readable shape, and a second corner
would meet the shortcut arrow. The rest is in the column and the panel. The
order is a setting; proposed default:

```
conflict > deleted > modified > renamed > staged > untracked
```

Also: should a folder's badge differ from a file's ("contains changes"
against "is changed"), for instance hollow or smaller? To decide on GS1's
pictures.

### G4 — The status column: two symbols — decided (user)

As `eza --git` and git's own short status: **staged** first, **not staged**
second. Each place is empty when its side has nothing.

| Row | Staged | Not staged | `status-text="words"` |
| --- | --- | --- | --- |
| modified, not staged | | ● | `Modified` |
| staged | ✓ | | `Staged` |
| staged, then modified | ✓ | ● | `Staged · modified` |
| deletion, staged | − | | `Staged deletion` |
| new file, untracked | | ? | `Untracked` |

* Each symbol is the state's badge (shape or icon, and colour), at full size.
  **Its place says staged or not, its shape says what happened.**
* **A folder:** each place shows the most urgent state of its side, by G3's
  order. Counts and the rest are in the cell's tooltip and in the panel (to
  check what the list's tooltip allows).
* **Proposed:** `status-text="symbols"` by default. Sorting goes by the most
  urgent state of both sides, then name, folders first.

### G5 — The status column — decided (user): in approved repositories only

The `git` column comes and goes with git: this is the user's setting acting,
so it does not break the rule that y-plore never changes a display by itself.
`column="no"` leaves it out. Choosing columns from the header and keeping
widths stays in phase 5.

A tab sorted on the git column that leaves the repository sorts by name
there, and takes its sort back on return (proposed).

### G13 — Deleted files and folders — decided (user)

A deleted file has no entry on disk: the list adds a **ghost row** for each
deleted child of the folder shown, file or folder, staged deletion or not.

* **Look:** name dimmed and struck through, faded type icon, `deleted` badge;
  size and date empty. Setting `show-deleted="yes"`.
* It sorts, filters and is found by typing like any row. The status bar
  counts it apart ("12 items · 1 deleted").
* **It is not on disk:** open, copy, cut, rename, delete, drag, drop onto it
  and the shell menu must all leave it out, a mixed selection included. Its
  menu has *Copy as path* only. Seeing its content and restoring it belong to
  the later work. This is the riskiest part of the slice: every action takes
  paths from the selection.
* A **deleted folder** is a ghost folder row. In the first version one
  **cannot go into it**; the panel lists its files.
* A file removed from git but still on disk is an ordinary row with its two
  states.
* A rename gets no ghost for the old name; the new row's tooltip names it.

### G9 — A folder that holds repositories — follows "approved repositories only"

Take `C:\Dev\Github`: it is not a repository, but its subfolders `ypo-lite`
and `guipro-git` are. The question was whether the list of `C:\Dev\Github`
should show anything on those two rows (that they are repositories, or that
one has changes).

**No.** The user's rule is that git shows only inside an approved repository,
its folder and subfolders. In `C:\Dev\Github` the list is as without git;
going into `ypo-lite`, once trusted, shows it. Trusting `C:\Dev\Github` with
its subfolders only spares trusting each repository: it shows nothing on
that folder's own rows.

## Freshness

### G8 — Refreshing — decided in need (user), means proposed

A status is computed when asked: neither git nor libgit2 tells y-plore about
later changes. y-plore watches, then asks again.

* **By hand:** F5, and ⟳ in the panel.
* **After our own** file operations.
* **Watching:** while a visible tab is in an approved repository, one watch on
  the **repository root with its subfolders**, `.git` included, so edits deep
  down and commits made in a terminal are seen. A linked worktree or a
  submodule keeps its git folder elsewhere and needs a second watch.
* Debounced (500 ms of quiet); at most **one status in flight and one
  waiting** per repository; a minimum interval of a few times the last one's
  duration.
* A build writing into `target/` also signals. Today's watcher gives no file
  names, so the interval is the only brake. Reading names
  (`ReadDirectoryChangesW`) would allow skipping ignored folders: add it if
  measured to matter.
* When the window is activated again, an old status is read again.
* Our status never writes the index, so it does not wake our own watcher.

### G12 — Slow places — proposed

* **WSL: not in this plan** (decided). Later, git inside the distribution
  (S6).
* **Network** shares and mapped drives: off (`network="no"`).
* **Timeout** (10 s by default): git is **ended**, the status bar says so, and
  that repository is read on F5 only until a run succeeds. (libgit2 cannot be
  interrupted: its slice only stops waiting, and starts no second run.)
* A repository git refuses (owner and so on) shows git's message in the
  status bar.

## Other settings

### G6 — The `<git>` element — proposed

```xml
<git enabled="no" engine="auto" program="" view="both"
     overlay="yes" name-color="no" status-text="symbols" shape=""
     badge-size="8" badge-edge="window" folder-badge="smaller"
     deleted-fade="windows"
     column="yes" folders="yes" ignored="no" show-deleted="yes"
     priority="conflict deleted modified renamed staged untracked"
     network="no" timeout="10">
  <state name="modified" color="orange" shape="dot"/>
  <state name="untracked" color="teal" icon="star"/>
  <state name="ignored" show="no"/>
  <folder path="C:\Dev" trust="yes" subfolders="yes" show="yes"/>
</git>
```

* `enabled="no"` (default): no `.git` lookup, no process, no thread, no extra
  memory, and nothing in the menus.
* `engine` comes with the fallback's slice; `program` from the start.
* `shape` on `<git>`, when not empty, gives every state that shape: colours
  alone tell them apart.
* `<state>` **changes one state** and leaves the others at their defaults,
  unlike `<icons>` and `<colors>`: the states are a fixed set. It takes
  `shape` or `icon` (a catalog name), `color` (a catalog name), `show`.
* The suite's severity split: a wrong value warns and keeps the default. A
  wrong `<folder>` entry **never grants trust**. A malformed file keeps what
  the running app had (as today); at start, nothing is trusted.
* Changes apply **live**. `rsc/y-plore.xml` documents every setting.

### G11 — Elsewhere — proposed

The status bar, in an approved repository:
`main ↑1 ↓2 · 3 modified · 2 untracked`, `main · clean`, `main · reading…`,
or why not. Badges on tabs, the sidebar and the folder tree are left for
later.

## Architecture

```
View, panel (UI thread)          vcs/ (library; no window handles)
  painting ── name ──▶ RowStates     lower-case name → both sides' states
                            ▲        (for the folder shown)
                        RepoStatus   paths → states by side,
                            ▲        per-folder totals, added up once
                        RepoCache    root → status; folders in no repository
                            ▲
   WM_GIT_STATUS ◀──── worker: find root → ANALYSE → trust? → engine → parse
                       trust.rs, analysis.rs: pure, tested
                       engine: git.exe (porcelain v2) · later libgit2
```

* **The UI thread never touches the disk and never waits for git.**
* **No engine runs before analysis and trust allow it.** One function starts
  a status; nothing else runs git or opens a repository.
* The parser and `RepoStatus` are tested on bytes, without git or a window.
* Painting looks up a map; totals are never added up while painting.
* The list shows first, indicators when the status arrives. A kept status
  shows at once and is then read again.
* One cache per process, on the UI thread, like `tree/cache.rs`. A repository
  no visible tab shows is dropped after a delay. Memory follows the number of
  changed paths; a cap on kept paths covers the unusual case.
* The spikes keep their functions in `gitstatus.rs` until they are removed
  (phase 4, slice 19 C). Until the fallback's slice, `git2` and
  `libgit2-sys` serve the spikes only, and the app does not link them.

## Built

**Slice 1** (2026-11-28), unit tests and tests running the installed git on
small repositories in the temporary folder (they say so and pass without
git):

* `vcs/status.rs`: `RepoStatus` from porcelain v2: both sides, one change for
  a path listed twice, inheritance, folder totals by side, `Priority`.
* `vcs/git.rs`: `git.exe` from `program` or the full-path `PATH` entries;
  the command above; the run, ended on timeout with its processes (a job
  object; closing it ends nothing, so a file monitor git starts stays); the
  output capped at 64 MB.
* Not built: the cap on kept paths (see "Architecture").
* A process git starts in the instant before it joins the job would not be
  ended.

**Slice 2** (2026-11-28), same kinds of tests:

* `vcs/gitconfig.rs`, `vcs/index.rs`, `vcs/analysis.rs`: G18.
* `vcs/trust.rs`: the closest entry, the real path, accepted findings, and
  `Approved`, which only it makes. **`read_status` takes nothing else**, and
  refuses one whose analysed files changed (size or last-write time).
* `settings/git.rs`: `<git enabled>` and its `<folder>` entries, read and
  edited; documented in `rsc/y-plore.xml`. Other `<git>` settings are unknown
  until their slices.

**Slice 3** (2026-11-28): the app uses git. Unit tests and tests running the
installed git; **no live check yet**.

* `vcs/session.rs`: what a window knows of git, the status bar's line, what
  `Ctrl+G` does, and the look a worker makes (find the root, trust, analysis,
  version, status). `Ctrl+G`'s choices are shared by every window.
* `vcs/ask.rs`: the dialog's words and the settings changes of each answer.
* `ui/app/git.rs`, `ui/gitdialog.rs`: the wiring, `Ctrl+G`, the menu, the
  dialog. One look at a time for a window, and one waiting.
* Trust and the analysis are done again at **every** look. A look follows a
  navigation, F5, a change in the shown folder, a choice and new settings.
  There is **no watch on the configuration files**: a change there is seen at
  the next look. Refreshing on window activation and watching the whole
  repository are slice 6.
* **No cache shared between windows yet** (`RepoCache`): each window reads for
  itself.
* Folders on shares and in WSL are left alone. `network` and `timeout` are not
  settings yet: 10 s. Ignored files are not asked for.
* With `--stats`, the log says how long the check and git each took: the
  analysis' cost on a large repository is **still to be measured**.

**Slice 4** (2026-11-28): the status column. Unit tests; **no live check
yet**, drawing included.

* `vcs/marks.rs`: the states of the rows of the folder shown, and each state's
  symbol (G1's proposed shapes and colours, `teal` for untracked), drawn from
  its coverage of the pixels. Colours are taken from `<colors>` by name.
  Nothing else is configurable yet.
* `ui/gitcolumn.rs`: draws the two places over the cell the list painted.
* The column is the list's **last** one, shown after the name, so the other
  columns keep their numbers. It is there once a status is **read**: not
  during a repository's first reading, nor after a failure.
* A width the user gives it is lost when it goes.
* Sorting: the first click puts the most urgent first, rows with no state
  last; folders stay first. A tab keeps this sort, saved with the session, and
  is sorted by name where there is no column (G5).
* A new status can reorder a list sorted so. The **selection, the focus and
  the start of a Shift+click stay on the same files**. During a rename nothing
  moves: the order then waits for the next status. This part has no automatic
  test (it needs the control).
* Not built: the cell's tooltip with a folder's counts (what the list allows
  is still to be checked); `status-text="words"` and `column="no"` (slice 9).

**Slice 5** (2026-11-28): badges on the icons. Unit tests; **no live check
yet**.

* `vcs/badge.rs`: the look, each badge's pixels (edge, folder's variant) and
  its overlay number. `vcs/marks.rs`: the check, staged's symbol (column
  too), and one place for a state's colour.
* `ui/listimages.rs`: the 14 overlays' slots in the list's image list, shared
  by the windows. Taken when a first badge is shown, never freed, and drawn
  again **in place** when the look, the theme, the background or the catalog
  changes: at most about 16 KB at 16 px (14 images of 1.1 KB, S11).
* The list asks each painted row for its overlay
  (`LVM_SETCALLBACKMASK`); without a git status or with `overlay="no"` the
  answer is none.
* `<git overlay badge-size badge-edge folder-badge>`, applied live. A change
  of these alone reads no status again (until now any change of `<git>` did).
* A folder's badge is for the most urgent state under it, both sides.
* The badges' size follows the list's images (the system's small icon size),
  not each monitor's scaling, like the icons themselves.

**Slice 6** (2026-11-28): refreshing. Unit tests, one of them running the
watcher on a temporary folder; **no live check yet**.

* `shell/treewatch.rs`: `ReadDirectoryChangesW` on a folder and all under it.
  **Not the plan's means** (a signal without names, names "if measured to
  matter"): git's built-in file monitor (`core.fsmonitor`) writes a file in
  `.git` for each question asked, our status included, **as understood, not
  tried**; a signal without names would then never stop. New feature of the
  `windows` crate: `Win32_System_IO`.
* `vcs/refresh.rs`: what does not wake (`.git`'s `objects`, `*.lock`,
  `fsmonitor--daemon`, `.git` itself merely modified), the pace, and the git
  folder of a linked worktree or submodule (watched too).
* Pace: 500 ms of quiet, **or 5 s of changes that never stop** (added to the
  plan: something writing all the time would otherwise put the read off for
  ever); then at least 3 times the last read's duration after it, at most
  60 s.
* Watched while git is shown in the tab: reading, read, or failed. Not when
  hidden, untrusted or **blocked** (unblocking is seen on F5, a navigation or
  the window's activation). A minimized window reads nothing for changes.
* Activation reads again a status older than 2 s, blocked and hidden ones
  too.
* After a timeout, neither changes nor activation read again until a read
  succeeds. **A navigation still does**, as F5.
* A watched repository's changes in the folder shown go through the pace: the
  folder's own watcher lists it again without asking git.
* The same status again is not given to the list: nothing moves.
* **Each window watches and reads for itself** (still no `RepoCache`): the
  plan's one read in flight is per window.
* The watch holds the root open: Windows may then refuse to rename a folder
  **above** it. Not tried.
* Not followed: git's global configuration and files outside the repository.

**Untracked is a question mark** (user, 2026-11-28, after slice 6): a plus
reads as "added", the opposite. It is no letter. `plus` stays a shape one can
choose; so will **`diamond` and `dotted`**, the other symbols considered,
which slice 9 draws. A new file once staged keeps staged's check. At 6 px the
question mark is drawn pixel by pixel.

**Slice 7** (2026-11-28): the git panel. Unit tests of what it shows;
**its window has no test and no live check yet**.

* `vcs/panel.rs`: the sections, their lines and folding, what stays selected
  through a new status (by section and path; else the same path in another
  section), why it is empty, and where a line leads.
* `ui/gitpanel.rs`: **decided while building: a virtual list view** (one
  column, no header) in a child window of ours, which paints the header, the
  edge and the "why empty" text. The sidebar's way, painting on the main
  window, would have spread its mouse and keys through the app. The window is
  made when first opened.
* Keys: `Enter` or a double click goes to the file; a click or `Enter` on a
  section's line folds it; `←` `→` fold and unfold, `←` on a file goes to its
  section; `Ctrl+C` and the menu copy the **full** path; `F5` reads again;
  `Esc` gives the keyboard back to the list; `F6` includes the panel.
* Going to a file: a worker finds the nearest folder that is there; the name
  leading to the file is selected if listed (a deleted one is not, until
  slice 8). The tab's filter is dropped.
* `<git view>`: `both` (default), `list` (no panel), `panel` (no column, no
  badges). `Ctrl+Shift+G` with git off, or `view="list"`, says why in the
  status bar.
* Open or not and the width (160 to 700, 300 at first) are kept per window in
  the state file (`gitpanel` line, written once they differ). The file list
  keeps 240: the panel gives way, and hides under 160.
* A rename shows `new  ← old`; a long line has the list's own tip.
* Folded sections are not kept across restarts. No menu entry or button opens
  the panel: `Ctrl+Shift+G` only.

**Slice 8** (2026-11-28): deleted rows. Unit tests of the list's data and of
what git says was deleted; **the control's part has no automatic test, and no
live check yet**.

* A deleted row is an entry of the listing marked **ghost**, after those on
  disk (whose places do not change). **Which names are gone is the listing's
  to say**: what git calls deleted and the folder does not have. No disk
  access of its own, so a file removed from git but still there is an
  ordinary row. None while the folder is read, nor if it failed.
* **The guard:** `Listing::disk_row`. `View::path_of_row` goes through it,
  and every action on a file gets its paths there. Also left out: the first
  selected item's "is a folder", F2 and the slow second click, the folder
  tree, files' own icons, names counted as taken. Paths **as text** (copy as
  path, mixed selections included) are a function of their own.
* `Enter`, `Delete`, `F2`, copy, cut or open in tabs on deleted rows alone
  say "Deleted: it is not on disk". Their menu is *Copy as path* only, never
  the shell's. (A drag of them alone does nothing and says nothing.)
* Rows come and go under the user's feet: the **selection, the focus and the
  start of a Shift+click stay on the same items**, and nothing moves during a
  rename (then at the next look at git). A row that is gone is dropped from
  the selection.
* A selection remembered by name (a folder read again, a tab come back to)
  takes a file of that name if one is there.
* Status bar: "12 items · 1 deleted"; "n selected" and its size count what is
  on disk.
* Look: name struck through and dimmed, no size or date, `deleted` badge,
  `deleted-fade` (`windows`, `own`, `none`); `show-deleted="no"` leaves the
  rows out. A renamed row's tip names what it was.
* Not done: going into a deleted folder (as planned); showing what a deleted
  file held (later work).

**Found while building, older than git, fixed** (2026-11-28, after slice 8):
the list knows its selection by row, and a sort asked from a column's title,
`Ctrl+H` and the sort at the end of a listing refilled it without moving the
selection with its files: **`Delete` could then get other files**. Reproduced
by tests on the real list control, which failed before the fix (selecting `a`
and `b` and sorting the other way gave `d` and `e` to `Delete`).

* `View::keeping_items`: every change of the rows goes through it, but for
  batches added at the end. Selection, focus and the start of a Shift+click
  follow their items; what is no longer shown leaves them.
* The filter still drops the selection (D9); the focus and the Shift+click's
  start now stay on their item.
* A name being edited whose row would move: the edit is cancelled, nothing is
  renamed (it could otherwise rename another file, with a listing that ends
  during the edit).
* `ui/view/tests.rs`: the control in a window never shown, made-up rows, no
  disk. It covers slice 8's rows coming and going too. Run without the app's
  manifest, so with the older common controls: **the live check stays**.

**A crash of slice 7, fixed** (2026-11-28, found by the user's run): a "why
empty" text with an empty second line ("Reading…", "No changes") crashed the
app as the panel was painted, at every start once the panel was kept open.
An empty `Vec<u16>` points nowhere, and `DrawTextW` reads there when it is to
add an ellipsis. `Gdi::text` and the popup menu's text now draw nothing for
an empty text; a test crashed before the fix. Slice 7's tests never painted
the panel.

**Slice 9** (2026-11-29): the configuration. Unit tests, and **the list and
the panel painted for real, off screen, in windows never shown**; no live
check yet.

* `vcs/style.rs`: `GitStyle`: each state's symbol, colour and whether it
  shows; `shape`, `priority`, `name-color`, `status-text`, `column`,
  `folders`. `ui/gitstyle.rs` keeps the one of the process, like the catalog.
* `<state name shape icon color show>`. A shape and an icon: the icon, with a
  warning. A glyph takes the colour; a file's icon shows as it is, from when
  it is read. A name `<icons>` or `<colors>` does not have: the state's own
  shape, or the list's text colour, **without a warning** (as folder looks).
* Shapes `diamond` and `dotted` are drawn. `shape="none"`: no badge, an empty
  place in the column. `show="no"`: the next state in `priority` takes its
  place in badges, column, name colour and sort; **the panel and the status
  bar still count it**.
* `folders` was named in G6 and never defined. **Decided while building:**
  `no`: a folder **that is there** shows only what is its own (untracked, or
  in an untracked or ignored folder). A deleted folder keeps its mark.
* `ignored="yes"` asks git for them; `timeout` (1 to 600 s). A change of
  either reads the status again; the rest only draws again.
* `status-text="words"`: G4's words, in a column of 150. The panel keeps
  symbols.
* **Left out:** a `clean` badge (two more overlays would make 16, and an image
  list has 15: G2); `network` (the analysis refuses configuration read from
  the network: allowing git there needs its own design); `engine` (slice 10).
  The cell's tooltip with a folder's counts is still not built.

**Slice 10** (2026-11-29): the libgit2 fallback. Tests run **both engines on
the same small repositories** in the temporary folder, libgit2 without the
user's or the machine's configuration; no live check yet.

* **A build option** (user, 2026-11-29): the cargo feature `libgit2`, **off by
  default**. Without it the library is not compiled in, `engine="libgit2"`
  says this y-plore has none, and `auto` without git says git was not found.
  `docs/development.md` says how to build and check both.
* `vcs/libgit.rs` fills the same `RepoStatus`, from an `Approved` repository
  only. It opens **the repository at that folder and no other** (no search of
  parents; a folder only laid out as a repository is refused), keeps the owner
  check, and never asks for the index to be written.
* **The same as git** in the tests: changes on both sides, a rename in the
  index, deletions, untracked and ignored files and folders, names with
  accents and spaces, a conflict, a linked worktree, a detached `HEAD`, no
  commit yet, ahead and behind. **Not compared:** submodules, sparse and
  partial clones, newer repository formats, `core.autocrlf`, intent-to-add,
  case-only renames.
* In the tests it **runs neither** a configured file monitor nor a filter
  that git runs on the same repository, leaves the index's bytes and time
  alone, and does not take a parent repository.
* Renames are not looked for among the working files: git pairs no untracked
  file with a deleted one.
* `engine="auto|git|libgit2"`. `auto` takes libgit2 only when no `program` is
  set and the `PATH` has no git. A change reads the status again. The status
  bar ends with "read by libgit2"; a failure starts with "libgit2:".
* A run **cannot be ended**: after the timeout the app stops waiting, and
  refuses another run of that repository until the first ends; nothing more
  is read of it by itself meanwhile. A bug there, found by its test before
  any use, would have hung every later read (`then_some` for `then`).
* **Size** (release, same sources but this slice): 1 204 224 →
  **2 444 288 bytes** (+1.24 MB). Two DLLs more are asked for **at start**,
  used or not: `ws2_32.dll`, `secur32.dll` (19 → 21 in the import table; what
  they cost in memory is **not measured**). A way to try if it matters:
  delay-loading them (`/DELAYLOAD`).
* The sizes and DLLs above are the build **with** the feature. The default
  build, measured after the feature was added: 1 202 688 bytes, and the same
  19 DLLs as before the slice. Delay-loading is then only for those who build
  with libgit2; not tried.
* **Not measured:** libgit2's memory and speed. Its comparison of file times
  is left as it is (S13: much slower than git on some repositories).
* Without any git installed there is no system configuration of git's, where
  Git for Windows sets `core.autocrlf`: a repository checked out with it may
  then show its files as modified. **Not tried.**
* To see to before a release: the notices of libgit2 and of the libraries
  built with it.

**Slice 11** (2026-11-29): documentation, **for git only**: y-plore had
neither a user manual nor a configuration reference.

* New: `docs/user-manual.md` and `docs/configuration.md`, both saying they
  cover git only. `docs/development.md` has a Git section: the way from a
  folder to the screen, the modules, what must stay true, how it is tested.
* Written from the code, not from this plan. Their configuration examples are
  parsed by a test.
* No `README.md` for y-plore: presenting the whole app is its own task.
* They say that not all of git support has been checked in the running app.

## Spikes

Prepared
 by Claude, **run by the user**.

| # | Question | How |
| --- | --- | --- |
| **GS1** | Badges: which drawing (G2), which shapes are readable, are catalog glyphs usable at 8 px | A window with a virtual list showing every state, folder and file icons, ghost rows, the two-symbol column; keys switch method, shapes, light and dark; selected and hovered rows |
| S7, S13 | The engine on a large repository — **done** | `docs/spikes.md` |

**GS1 is done** (2026-11-28; results in S14): `s14-badges`, described in
`docs/spikes.md`, S14. Beyond the
table: icon files as badges, an **edge** around the badge (none, a ring, a
disc) in case a badge is lost on the folder's colour, the folder variants of
G3, and the ghost row's fading. To note for method B: two overlays a state
(files', folders') make 14 of the image list's 15; one more variant or two
more states would not fit.

Left for the fallback's slice: libgit2's memory, the binary size with it
linked, and whether its time comparison is worth changing.

## Slices

Each ends with `cargo clippy` and `cargo test` clean, and live checks by the
user.

| # | Slice | What can be seen or tested |
| --- | --- | --- |
| 1 | **Model and reading**: porcelain v2 → `RepoStatus` (both sides, inheritance, totals, priority); finding and running git, with timeout | unit tests |
| 2 | **Analysis and trust** (G7, G18, G19): config reader, findings, `<folder>` entries read and edited | unit tests |
| 3 | **In the app**: `enabled`, worker, cache, `Ctrl+G`, dialog, menu, status bar, the check before each run | trust a repository; branch and counts |
| 4 | **Columns and the status column** (G4, G5) | **first indicators** |
| 5 | **Badges** (G1–G3), after GS1: overlays, the check for staged, `overlay`, `badge-size`, `badge-edge`, `folder-badge` | indicators on icons, with the user's look |
| 6 | **Refreshing** (G8) | edits and terminal commits show by themselves |
| 7 | **Git panel** (G16) | the repository at a glance |
| 8 | **Deleted rows** (G13) | deletions visible |
| 9 | **Full configuration** (G6): states, shapes (`diamond` and `dotted` among them, user), icons, `ignored`, name colour, `column`, `status-text` | the user's own indicators |
| 10 | **libgit2 fallback** (G14) | git status without Git installed |
| 11 | **Documentation** | — |

### Live checks to plan for

* **Trust:** a clean repository; one with each class of finding; a finding
  added while it is shown; a changed value; a remote added (no warning); an
  `include` of a missing file; a trusted parent with an excluded subfolder; a
  submodule with a finding; a junction pointing out of a trusted folder; with
  git off or a repository not trusted, no git process starts.
* **States:** each one on each side, staged then modified, a conflict; a new
  untracked folder; a deleted file and folder, staged or not; a rename
  changing case only; spaces and accents; a submodule, a linked worktree; a
  detached HEAD, no commit yet; Git LFS; line endings (`core.autocrlf`).
* **Compare** with `git status` on the user's repositories.
* **While y-plore is open:** the user's own git commands never fail on the
  index lock.
* **Without Git**, a wrong `program`, a git that times out.
* **Ghost rows** with every file operation, alone and in a mixed selection.
* Light and dark, 100 % and 150 %, `--stats` with git off and on.

## Later work

Not planned here. Each needs a plan of its own; their order is not decided.

### Advanced integration (user, 2026-11-28)

Something closer to what an IDE such as VS Code does. **Stage, unstage and
restore** come with it, not before: to offer them, y-plore must first be able
to **show the user the content** they act on, deleted files included.

What the work on this plan found, to start from:

* Content and differences: what shows them (a view of ours, or a tool the
  user configures) is the first question.
* *Restore* of a modified file loses the changes for good: ask first, naming
  the files. Bringing a deleted file back loses nothing.
* **Write with the git command line.** It runs filters (Git LFS) as the
  user's git does; libgit2 does not, and would stage a LFS file's full
  content. The fallback therefore stays read only, or refuses such paths.
* More of git runs then (hooks, other filters): G18 and G19 must be reviewed,
  hook scripts included. A lock held by another git is to report, not force.
* These would be y-plore's first writes into a repository.

### Last-commit columns (user, 2026-11-28: later)

Date, author, message, hash. Git keeps no "last commit of this file": the
history has to be walked, which costs much more than a status. The way to
try: for the folder shown, **one** `git log --name-only` read as a stream,
ended once every committed child (`git ls-tree`) is dated; never one command
per file. One file untouched for years makes it walk the whole history. To
measure first.

### WSL

Git inside the distribution (`wsl.exe -d … git`, S6), with the same parser.
Trust and analysis for repositories there need their own look.
