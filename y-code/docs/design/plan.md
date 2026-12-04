# y-code — plan (draft, to review)

Status: **draft for the user's review, nothing built** (2026-12-01).
The name `y-code` is **decided** (user); whether it is taken elsewhere was not
checked.

**Order (decided, user): finish this plan, then go on with y-plore's own
list**. Nothing here is built before that.

Each decision says whether it is **decided** (by the user, 2026-12-01) or
**proposed** and waiting.

## In short

`y-code` is a second app, for git and development: a window of tabs, **one
repository in each**, with y-plore's explorer to see its files, and views of
its own for git. It **shares y-plore's user interface**, extended where
needed. y-plore stays the light file explorer.

## Why a second app

The wanted git work (log, blame, differences, remotes, stage and restore in
whole or in part, stashes, commit, fetch, pull, push) needs new windows and
panels. It would make y-plore much bigger.

| Choice | Outcome |
| --- | --- |
| A plugin DLL for y-plore | **Not taken.** Panels inside y-plore are its one real gain. The price: a C interface (Rust has no stable ABI), a plugin's crash closing the explorer, safe unloading, and checking signatures before loading. It would also reverse the suite's "no DLL plugin system" |
| A small `y-code.exe` of git windows beside y-plore | **Not taken:** no panels beside the files |
| **An app of its own, sharing the UI** | **Taken.** Panels and files in one window; git code compiled in; no ABI and no loading |

If a DLL is thought of again, two findings to start from: with the
self-signed certificate, a check must accept "untrusted root" **only** for the
very certificate embedded in the app; and under SignPath the certificate is
the SignPath Foundation's, so pinning it would also accept other projects'
files ([code signing](../../../docs/design/code-signing.md)). None of this
was tried.

## Decisions

### R1 — One repository in each tab — decided (user)

* A tab has **one root**. The context is clear: panels, status bar, shortcuts
  and commands are about that repository.
* Proposed: **one tab for each repository**, across windows. Opening it again
  goes to its tab.
* Proposed: a **submodule** or a **linked worktree** is a repository of its
  own, opened in its own tab (R8 says what Files shows of them).

### R2 — The Files view is the explorer — decided (user)

* **Drag and drop and file operations** are there, as in y-plore.
* The **sidebar has the folder tree only**, its root the tab's folder. No
  places, shelf or favourites.
* Proposed: badges, the status column and deleted rows as in y-plore.

### R3 — `+` opens the start page — decided (user)

The start page has the **recent repositories** and a way to **open a folder or
a repository**. Choosing one turns **that tab** into its tab (proposed).

Proposed:

* **The start page never runs git.** A recent repository may not be trusted,
  or no longer be: its name and path are shown, and nothing that needs git.
* Whether each entry is still there is checked **on a worker**: a slow drive
  must not hold the page.
* An entry that is missing is **shown as unavailable and stays** until the
  user removes it: a drive not plugged in is not a repository gone (the rule
  of the git plan's G20).
* A folder **inside** a repository opens the repository at its root, showing
  that folder. Finding the root takes looking for `.git`, not running git.

### R4 — A folder that is not a repository opens too — decided (user)

* It has the **Files view only**, and no git feature.
* Proposed: it is among the recent entries too, shown as a folder. A folder
  that becomes a repository gets the git features (looked for as y-plore
  does: after a navigation, F5, a change).
* Proposed: repositories **inside** such a folder show nothing in it (as the
  git plan's G9); each opens in its own tab.
* *Initialize repository* may come later. It is not part of this plan.

### R5 — A tab stays inside its root — decided (user)

* **Up stops at the root**; the breadcrumb and the folder tree start there.
* For what is outside, a link or junction leading there included, the app
  offers **Show in y-plore** (proposed).
* **Files still come and go**: dragged or pasted in from outside, and out to
  other places.
* To work out in step 5: the go-to box and its completion, history, quick
  jump, and a root that is renamed or removed while its tab is open.

### R6 — The UI is shared whole, with openings — proposed

y-plore has **no generic shell** today: its `App` *is* the explorer. Since the
Files view is the explorer (R2), taking the window apart would duplicate it or
mean a large rewrite. So the whole UI is shared, and opened **only where
`y-code` needs it**.

Not a general plugin interface: the two apps are built together, so an
opening can change whenever needed.

### R7 — y-plore does not write into a repository — proposed

y-plore keeps what is built (indicators, status column, deleted rows,
read-only panel). **Actions that write to a repository are in `y-code` only.**
y-plore's blocking rule (git plan, G18) then stays as it is.

Both apps get: y-plore **Open in y-code**, `y-code` **Show in y-plore**. Each
command is hidden when the other program is not there.

### R8 — Submodules in Files — decided (user)

* In a repository's Files view, **one goes into a submodule** as into any
  folder.
* The git display stays **that of the tab's repository**: the submodule's own
  status is not shown there. y-plore shows the innermost repository's, so this
  is a choice the app makes.
* **Open in a tab** opens the submodule as a repository of its own.
* Proposed: a linked worktree or another repository found inside the root is
  treated the same way.

### R9 — Each app has its own configuration file — decided (user)

* `y-code` has **its own configuration file** (and, proposed, its own state
  file). It does **not read** y-plore's, for the look either (`<icons>`,
  `<colors>`, `<file-types>`, `<list>`, the git indicators' look, favourites'
  looks).
* **Git trust** is part of each app's configuration:
  * A repository used in both is trusted twice, and removing trust in one
    leaves it in the other.
  * Trust given in y-plore can never allow `y-code` to act.
  * A change of an accepted finding is detected by each app for itself.
* Proposed: the elements of the look are **the same in both files**, read by
  shared code.

### R10 — A sync of the look, in `y-code-config` — idea (user)

A future `y-code-config` **could offer to sync** icons and the like with
y-plore's configuration. It does not exist, is not part of this plan's steps
and will need its own design.

* To settle then: which elements, in which direction, what happens when both
  sides changed an entry, and whether looks kept in a **state file** (a
  folder's look chosen in the app) are included.
* Proposed already: a sync **never copies git trust** or accepted findings.
* Until then the elements can be copied by hand.

## Where we start

From reading `y-plore/src` (2026-12-01). The message router, `toplevel.rs`,
`app/git.rs` and `model/tabs.rs`'s start were read; `view.rs`, `frame`, the
sidebar and the git panel **in part**; of the other files, only their
dependencies and names. **Nothing was built or tried.**

| Group | Parts | To share them |
| --- | --- | --- |
| Nearly as they are | `paint`, popup, status bar, rename box, tab tip, tab menu, icons and looks, drive tip, navigation bar | Moving; cutting a few links (the popup asks `toplevel` for a folder's look) |
| Git display | panel, column, style, dialog, badge images | Little. The panel is already a child window of its own that reports by a posted message |
| Tab strip (`frame/`) | A tab there is a title, a path, a look, a pinned flag | Little for content. It uses the sidebar's folder icons |
| One app's identity | window list, single instance, tab dragging, settings watcher, shortcuts | Names and settings become parameters |
| The explorer | `app.rs` and `app/` (about 4,100 lines, 670 of them `git.rs`), the list view (1,650), the sidebar (2,300) | Shared whole; hard to take apart |

`ui/` is about 19,700 lines, and **all of it belongs to the binary**
(`mod ui;` in `main.rs`).

What stands in the way:

1. **A tab is always a folder.** The window has one `view`, reloaded on a tab
   change. `.location()` is called 32 times under `ui/` (71 in `src/`); the
   bar, the tree, the watcher, the session and git follow it.
2. **The router is one large `match`** that offers input to the strip, the
   sidebar, the bar and the list in a set order.
3. **`toplevel` holds several things**: windows, session, shelf, folder looks,
   recent folders, git shown or hidden.
4. **The identity is written in many places**: window classes, titles,
   `y-plore.xml`, the state file, the tab-drag header. With the same class and
   header, the two apps would take each other's dragged tabs, or be mistaken
   for one another.
5. **Settings and trust are in `y-plore.xml`**, and the code that reads and
   edits them knows that file (R9).
6. **A name clash**: the library already has `y_plore::ui`, another name for
   the list control, for the spikes.
7. **The shell menu's helper is the running program** (`--host`): each app's
   `main` must handle it.

What helps:

* `App::layout` gives the list **a plain rectangle** between the sidebar and
  the git panel. Another view can be a child window there.
* The **folder tree's model takes a list of roots**, which `tree_roots()` in
  the sidebar supplies (Home, drives, WSL). Home is already an ordinary
  folder used as a root. Not tried with one root.
* The existing git feature shows what an opening needs: place, theme, DPI,
  focus, status text, shortcuts, menu entries, messages and a timer, notice
  of folder changes and of activation, what the session keeps.

## The tabs

| Tab | Holds |
| --- | --- |
| **Start** | The start page. No sidebar, no git panel |
| **Folder or repository** | Its root, the view shown, and for Files the folder shown, the history and the sort |

The git views (proposed: Files, Changes, History, Stashes) are there only
where there is a repository. Their names and layout are not designed yet.

## Trust and safety

* **An untrusted repository opens.** Files and file operations work; status
  and git actions wait for trust. Nothing runs git before analysis and trust,
  as today (git plan, G7 and G18).
* **The blocking rule is stricter in `y-code`.** What "runs on other git
  commands" does not block today, because y-plore only reads the status.
  Once `y-code` commits, switches or fetches, it must block, and the **hook
  scripts** in `.git/hooks` must be looked at (git plan, G18).
* `y-code`'s trust may need **levels**: "may read the status" and "may run
  actions". Its design says whether it does.
* `y-code` **checks trust itself**. What starts it (y-plore, a command line)
  never grants trust.
* **Fetch, pull and push need credentials.** git runs today with
  `GIT_TERMINAL_PROMPT=0`: a credential helper with a window, or an askpass
  program, must serve, SSH passphrases included.
* **Writing goes through the git command line only.** The libgit2 fallback
  stays read only (git plan, "Later work").
* **Restore of a modified file loses changes for good**: ask first, naming
  the files. Content is shown **before** stage, unstage and restore are
  offered.

All of this needs a design of its own before the first action that writes.

## Steps (order proposed)

Each step ends with `cargo clippy` and `cargo test` clean, and the user's
checks. In steps 1 to 4 and 6, **y-plore must behave as before**.

| # | Step | What can be checked |
| --- | --- | --- |
| 0 | **Read** what was read in part or not at all, and detail steps 1 to 4. Decide the crates (Q2) | This plan, updated |
| 1 | **Move `ui/` into a library**; free the name `y_plore::ui` | y-plore as before |
| 2 | **Identity in one place**: names, window classes, files, settings, `--host` | y-plore as before |
| 3 | **The app chooses** the sidebar's sections and the tree's roots | y-plore as before |
| 4 | **A tab can be something other than a folder** | y-plore as before |
| 5 | **Create `y-code`**: start page, tabs with a root (R3 to R5), Files view, today's indicators and panel | A usable one-repository explorer |
| 6 | **Today's git wiring behind the openings** for views and panels, designed now that two apps use the window | Both apps as before |
| 7 | **The difference view** | The first view `y-code` has of its own |

**Step 4 is expected to be the riskiest.** Step 5 comes before the openings
(6) so that they are drawn from real use. Step 7 may still change them: it is
the first to replace the list.

After step 7, each with its own plan, order not decided: stage, unstage and
restore (whole and partial); commit; log; blame; stashes; remotes, fetch,
pull and push.

## Other work on the same code

* **y-plore's live checks.** Many are pending
  ([roadmap](../../../y-plore/docs/roadmap.md)). Proposed: **run them before
  step 1**, or a bug found later may come from the feature or from the move.
* **The own list**
  ([plan](../../../y-plore/docs/design/own-list-plan.md), draft) **comes
  first** (decided, user). It is kept behind `View`, so `y-code` gets it with
  the shared UI.
  * Proposed: **step 0 waits** until the sharing starts. The own list changes
    `ui/`, and a reading made before it would be partly out of date.
  * Proposed: the own list takes what it needs **through `View`**, with no new
    link to what is y-plore's alone (`toplevel`, its settings, its names), so
    that moving it later costs nothing more.
* **y-plore's start page** (phase 4, D14, slice 14, designed). It shows
  places, `y-code`'s shows repositories: different pages, **the same need**, a
  tab that is not a folder. Step 4 should serve both. Do not build that need
  twice.
* **The spikes** use `y_plore::ui`: their removal (phase 4, slice 19 C) before
  step 1 would spare changing them.

## Open points

| # | Question | Proposal |
| --- | --- | --- |
| Q2 | Where does the shared code live? **Direction (user): some stays in y-plore's library, a part may be extracted** (a shared UI, a git library from `vcs/`) | Decided precisely in step 0 |

## Not looked at yet

* The memory and size of `y-code`, and whether step 1 changes y-plore's.
  **Measure y-plore before and after step 1** (the user runs the
  measurements).
* How `y-code` is shipped (release script, installer, winget).
* A user manual and configuration reference: with step 5.
