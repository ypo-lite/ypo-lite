# Dual pane: the second pane is a tab

What the dual pane is and every decision (DP1–DP14). How it was built, step by step, and where it departs from this text: [`dual-pane-as-built.md`](dual-pane-as-built.md). Its setting is `<second-pane narrow="sidebar|second|nothing">`; the *Second pane* button hides a pair's second pane per pair, kept in the session; what hides for lack of room comes back by itself.

What is marked **(user)** was decided by the user, in `todo/improvements.md` or
since; every DP1… decision is now taken ([Decisions](#decisions)). "Read in
the code" means just that; **to check** has not been tried. The build plan:
[dual-pane-as-built.md](dual-pane-as-built.md).

**The rule that settles the cases not written here** (user): the second pane
**is** the partner tab, displayed in another place. It shows whatever that
tab shows (a folder, the start page, …), the way its own tab would. No
special case is invented for the second pane.

## The goal

* Help **copy and move** files between two folders, and keep a folder **at
  hand** while working in another (user).
* So the second pane is **a file list only**: no sidebar, tree or address bar
  of its own (user).
* It **belongs to a tab**, not to the window: it shows when that tab does. For
  something that stays whatever the tab, two windows do the job (user).

## Words

| Word | What it says |
| --- | --- |
| **Main pane** | The list of the tab shown, where it is today. Navigation acts on it, or on the focus pane (see [the focus bar](#the-focus-bar)) |
| **Second pane** | The other list, beside it. It shows **another tab**, the *partner* |
| **Pair** | A tab (the *owner*) and the tab its second pane shows (the *partner*) |
| **Displayed** | The partner keeps its own tab in the strip (*Display as second pane*) |
| **Moved in** | The partner's tab is hidden from the strip; it lives in the owner only (*Move into second pane*) |
| **Focus pane** | The pane that selection commands, the filter box and the View button act on. **Not** the keyboard focus |

## The model: the second pane is a tab

**The second pane is not a second view of the owner: it is the partner tab,
shown in another place** (user: "a shared view, one tab seen in two
places"). So it already has everything a tab has: its folder, history, sort,
display, filter, selection and scroll position (`model::tabs::Entry`, read
in the code). Nothing is copied between the two places, so nothing has to be
kept in step.

What a window shows at a time does not change: **one tab**. When the owner is
shown, its partner is shown beside it; when the partner's own tab is shown
(displayed), it is shown alone, in the main pane. The two places of one tab
are never on screen together in one window.

What a tab entry holds for it (as built, step 2 of the plan):

| Field | Meaning |
| --- | --- |
| `second: Option<Second>` | On the owner: `Shown(id)`, a partner displayed (it keeps its own place in the list), or `Inside(Box<Entry>)`, a partner moved in, which leaves the list and lives inside its owner |
| `split: u16` | On the owner: the main pane's share of the width, in thousandths (DP9) |

A moved-in partner is **stored inside its owner**, not as a hidden tab in the
list: whatever is done to the owner (closing and reopening, pinning, moving to
another window, the session) takes it along with no special case, and the
strip, `Ctrl+Tab`, `Ctrl+1…9` and *close others* never meet it.

### What a pair can be (DP1)

* **A tab is in at most one pair.** An owner cannot be a partner and a partner
  cannot have a second pane: no chains, no tab shared by two owners.
* Choosing a tab that is already a partner as another tab's second pane
  **moves** it: its old owner goes back to one pane.
* Why: with a tab shared by several owners, the colours that show the pair
  (below) no longer say which is which, and closing it touches several tabs.
  Nothing in the goal needs it.

### Only within one window (DP2)

A pair lives in one window. The owner and its partner are in the same
`TabSet`. A displayed partner dragged to another window **leaves the pair**
(the owner goes back to one pane). See [moving tabs](#tabs-pinned-duplicated-moved).

## Making and ending a pair

### The two ways (user)

* **Display as second pane**: right click on a tab **that is not the one
  shown**. The shown tab becomes the owner; the tab clicked stays in the strip.
* **Move into second pane**: the same, but the tab clicked is **hidden** from
  the strip and lives in the owner only.

### Menu entries (DP3)

On a tab that is **not** shown:

| Entry | When |
| --- | --- |
| *Display as second pane* | always, except on the shown tab's partner |
| *Move into second pane* | the same |

On the **shown tab** with a second pane (tab menu), and in the second pane's
own context menu (empty part):

| Entry | Does |
| --- | --- |
| *Show second pane's tab* | Moved in → displayed: the partner gets its tab back, right after the owner. Only when moved in |
| *Hide second pane's tab* | Displayed → moved in. Only when displayed |
| *Split into two tabs* | The pair ends; both are plain tabs, the partner right after the owner (if it was hidden) |
| *Close second pane* | The pair ends. **Moved in: the partner tab is closed** (it goes to the closed tabs, so `Ctrl+Shift+T` brings it back as a plain tab). **Displayed: its tab stays**, only the pair ends |

On the **shown tab without** a second pane:

| Entry | Does |
| --- | --- |
| *Open second pane here* | A new tab on the **same folder**, moved in. The common start: "the same folder on both sides, then go somewhere in one" |

In the **list's context menu on a folder**: *Open in second pane*: the
second pane goes there (made, moved in, if there was none). A key for the
second pane: [keys](#keys-dp7).

So **each way can be turned into the other** (show / hide the tab), and both
can be undone (split, close).

### Closing tabs (DP4)

| Closed | What happens |
| --- | --- |
| A **displayed** partner's tab | The pair ends, the owner goes back to one pane. *Reopen closed tab* brings the partner back as a plain tab |
| The **owner**, partner displayed | The partner stays as a plain tab |
| The **owner**, partner moved in | **Both** close, as **one** closed entry: *Reopen closed tab* brings the pair back, partner still moved in |
| Close other tabs / to the right | A moved-in partner is never "another tab": it goes or stays with its owner. A displayed partner is a tab like any other |
| The window | As today; the session keeps the pairs |

### Swapping (DP10)

**Not in the first version, maybe later** (user, who does not much like the
feature). If it comes: **the tabs trade places** (user): the partner becomes
the owner, in the strip where it was, and the owner its partner; e.g.
`[Work | Photos] [Docs] [Photos]` becomes `[Work] [Docs] [Photos | Work]`.
An action of the shortcut table with no default key.

## What the strip shows

### The owner's tab (user)

* It **shows both names**: *folderA | folderB*.
* Long titles: each half is cut with **"…"**; the **tooltip** has the two full
  paths, labelled *Main* and *Second*.
* Its icon: **the two tabs' icons, slightly overlapped**, so each folder's
  own look stays (user). Proposed: the second icon about 40 % behind the first,
  down and right by a quarter; the **focus pane's icon in front**, so the icon
  says which pane has the focus. Two alike icons still show as two.
* Proposed: the two halves of the title share the room equally; a half that
  needs less gives the rest to the other.
* A **pinned** owner: the two overlapped icons and, like any title, *A | B*,
  in a pinned tab a little wider. With `<tabs pinned="icon">`, the icons only.

### The pair's colour (user; colours DP5)

* A tab **takes a specific colour** when it is the partner **of the tab
  shown**, and the owner takes it when its **partner's own tab is shown**:
  either way, the two are seen as a pair.
* Proposed: a tint of the accent colour behind the tab (the shown tab keeps
  its look), and a thin accent line along its bottom. In light and dark, and
  when the window is not active (greyed). Exact colours: to design with the
  strip's palette (`frame::Palette`).

### A hidden partner (DP6)

* **Not in the strip.** `Ctrl+Tab`, `Ctrl+1…9` and `Ctrl+PgUp/PgDn` skip it.
* **Not lost** (user): the list of tabs and quick jump still list it. Proposed:
  right under its owner, indented, with the pair's two-icon mark and *in
  second pane of folderA*.
* **Choosing it shows its owner, with the focus pane on the second pane**
  (user).
* The session keeps it ([below](#session)).

## Layout (DP9)

```
 ┌──────────┬─────────────────────────┬─────────────────────────┐
 │          │ ◀ ▶ ↑  C:\Work\src      (address bar: acting pane)  │
 │ sidebar  ├─────────────────────────┬─────────────────────────┤
 │ (main)   │ main pane               ║ second pane             │
 │          │                         ║  (border: focus pane)   │
 │          │                         ║                         │
 ├──────────┴─────────────────────────╨─────────────────────────┤
 │ 12 items · 2 selected (3 MB)  │ 40 items · git main ✓  [View]│
 └───────────────────────────────────────────────────────────────┘
```

* **Side by side** only, in the first version. One above the other may come
  later as a setting.
* A **divider** to drag; a double click on it puts it back in the middle. Its
  place is kept **per owner tab** (`split`), so each pair keeps its own.
* Each pane has a minimum width (proposed: 240 px at 100 %). Read in the
  code: today the sidebar never hides by itself, it only shrinks to its
  minimum (`sidebar::layout::width_px`).
* **A window too narrow for both** (user): **a setting** says what hides
  first: the sidebar, the second pane, or nothing (the panes stop at their
  minimum). Nothing is hidden without a way back: the **navbar gets a
  *Second pane* button**, next to the *Sidebar* button, shown while the tab
  has a pair; it shows and hides the second pane by hand too, as the sidebar
  button does. The rule *Y-Plore never changes how a folder is displayed by
  itself* is about the list's display, not this.
* The **git panel** (`Ctrl+Shift+G`) stays at the far right, right of the
  second pane. It follows the **main pane** (see [what acts on which
  pane](#what-acts-on-which-pane)).

## The focus pane

The user's rules: one of the two panes is the focus pane; it has a **border
colour**; **the other pane's selected items have a different background**;
what acts on selected items, and the tools to come, act on the focus pane's.

* It is **changed by**: a click (any button) anywhere in a pane, its header
  and its part of the status bar included; a drop into a pane does **not**
  change it; `Tab` in a list ([keys](#keys-dp7)); `F6` reaching a list.
* It is **not** changed by typing in the filter box, the address bar, the
  sidebar, the git panel, or a menu. The window remembers it (user).
* **Border** (DP5): 2 px of the accent colour around the focus pane, only while
  there are two panes. Window not active: the same border greyed.
* **Selection of the other pane** (DP5): the look of a selection in a list
  that has not got the keyboard focus (our list already paints one, to check
  that it differs enough), in light and dark. The focus pane's selection keeps
  today's look, even while the keyboard is in the filter box.
* A new pair starts with the focus on the **main** pane, except when it is
  reached through a hidden partner (list of tabs, quick jump), then the second.

## The focus bar

Added 2026-12-18 on a user's feedback (plan and decisions:
[`focus-bar-plan.md`](focus-bar-plan.md)). It replaces "navigation acts on
the main pane only". `<second-pane address-bar>`:

| Value | The address bar, ◀ ▶ ↑ and the sidebar act on |
| --- | --- |
| `focus` (default) | the pane that has the focus; the bar shows its path |
| `split` | the same, and the bar shows both paths (below) |
| `main` | the main pane, whatever pane has the focus (the former rule) |

In `split` the address box holds two fields, each on its pane's side. The
acting pane's keeps the whole breadcrumb and the room it needs; the other
pane's is a small field (at least `address-min`, 20% by default, at most half) with its path
shortened by whole folders (`C:\…\src\ui`, `y_explorer::pathfit`). A click on
it focuses that pane and opens its path for editing; hovering it shows its whole path in a tooltip. The widths swap with
the focus. The acting pane is `App::acting_side()`; `sync_bar` feeds the bar,
the buttons and the sidebar from it.

## What acts on which pane

### Decided (user)

| What | Acts on |
| --- | --- |
| Navigation (address bar, sidebar, buttons) | the **acting pane**: the focus pane by default, the main pane with `address-bar="main"` (see [the focus bar](#the-focus-bar)) |
| The address bar | the acting pane's path; in `split`, both paths |
| The sidebar, folder tree included | the acting pane |
| The filter box | the **focus pane** (it shows and changes that tab's filter) |
| The toolbar buttons (◀ ▶ ↑) | the acting pane; never duplicated |
| The status bar | **both** |
| Inside the second pane's list | `Enter` or double click opens a folder **there**, `Backspace` goes up. Its own tab changes too (it is the same tab) |

### Decided with DP7

| What | Acts on |
| --- | --- |
| `Alt+←`/`Alt+→`, `Alt+↑` | the **main pane** (the rule above). The second pane has no Back by key |
| The mouse's back/forward buttons | the **pane under the pointer**: the partner is a tab and has its history, so this is cheap; over anything else, the main pane |
| Go-to box (`Ctrl+L`, `F4`), quick jump and their keys | the main pane |
| Favourites, `Ctrl+D` (add the current folder) | the main pane |
| Everything on **selected items**: `Enter` on a file, `Del`, `F2`, `Ctrl+C`/`X`, `Ctrl+Shift+C`, `Ctrl+A`, `Ctrl+Enter` (open in a tab), context menu | the **focus pane** |
| `Ctrl+V`, `Ctrl+Shift+N` (new folder) | the **focus pane's folder** |
| A drop on a list's empty part | the folder of the **pane under the pointer** (a drop on a folder row: that folder, as today) |
| `F5` | the focus pane |
| `Ctrl+H` (hidden files) | as today (both panes, if it is the window's) |
| The View button, the view menu, `Ctrl+` `+`/`-` | the focus pane's tab (the display is per tab) |
| Column headers, sort | the pane clicked (each tab has its sort) |
| `Ctrl+G` (git here) | the focus pane's repository (decided at step 5b; first written: the main pane's) |
| The git panel: `Enter` on a file | goes to it **in the main pane** (navigation) |
| Tab keys (`Ctrl+T`, `Ctrl+W`, `Ctrl+Tab`…) | the strip: `Ctrl+W` closes the shown tab, the owner (with what [closing](#closing-tabs-dp4) says) |

The rule behind it: **what reads or changes items follows the focus pane;
what moves through folders follows the main pane**; the only exceptions are
the second pane's own `Enter`/`Backspace`/double click (user) and the mouse
buttons over it.

## Copying and moving between the panes (DP8)

* **Drag and drop** between the two lists works as between two windows today:
  the usual rules (same drive: move, else copy; `Ctrl`/`Shift` to force),
  through the same file operations, with the same conflicts dialog.
* **Commands**: *Copy to other pane* and *Move to other pane*, in the context
  menu of selected items and by key ([keys](#keys-dp7)): the focus pane's
  selection goes into the **other pane's folder**, with no question asked
  beyond today's conflicts dialog.
* After a copy or move, the target pane **selects what arrived**. Read in the
  code: a paste does **not** do it today (`ui/app/list.rs`, `Event::Paste`);
  the user calls that a bug: **paste is fixed to select what arrived too**,
  and so is a drop. The focus pane does not change.

## Keys (DP7)

Read in the code: `Tab` is not used by the list today (only by the address
bar and the view menu); `F6`/`Shift+F6` move between the parts of the window;
`F7` and `F8` are not used.

| Key | Does |
| --- | --- |
| `Tab` (in a list) | the keyboard and the focus pane go to the other list (the classic dual-pane key) |
| `F6`, `Shift+F6` | as today, the second pane counted as a part, right after the main pane |
| `F7` | *Copy to other pane* |
| `F8` | *Move to other pane* |
| Second pane on / off | **no default key** (user); the navbar button and the menus do it |

**Every one of these is an action of the shortcut table** (`shortcuts.rs`),
so any can be given another key in `y-plore.xml` and `y-plore-config` (user);
the second pane on/off has one with no default key.

With one pane only, `Tab`, `F7` and `F8` do nothing (user).

## The status bar (DP11)

* **One bar in two sections**, split where the panes are split, each
  section the text of its pane (counts, selection, git). The **View button**
  stays at the far right and acts on the focus pane, its layout read from it.
* The focus pane's section is in the normal text colour, the other dimmed.
* In a narrow section, the text gives up, in this order: the selection size,
  the git text, the selection count; the item count stays.
* Notices (a configuration warning, a file operation) and `--stats` take the
  focus pane's section.

## Other parts

| Part | What happens |
| --- | --- |
| **Start page** | A tab on `start:` shows the start page, in whichever pane it is shown: the owner's in the main pane, the partner's in the second pane (user). A tab on `start:` can be made a partner like any other |
| **Display modes** | The second pane shows its tab's display (user, `todo/improvements.md` 2). The column layout in one pane of two is narrow: allowed, not adapted (`display-modes.md` already notes it) |
| **Cut/copy marks** (N1) | Each pane shows the marks of the items it lists |
| **Folder watcher** | One per shown pane; the second one exists only while a pair is shown |
| **Git** | Each pane's rows have their badges; each pane may be in another repository, so each has its own status read |
| **Rename (`F2`), new folder** | In the pane they act on, as in the main one |
| **Title of the window** | The main pane's folder, as today |

## Tabs pinned, duplicated, moved

| Action | What happens (DP2, DP12) |
| --- | --- |
| **Pin** the owner | The pair stays; a moved-in partner is pinned with it (it is part of the tab) |
| **Pin** a displayed partner | Allowed; it stays a partner |
| **Duplicate** the owner | The copy has **one pane**, the main one |
| **Duplicate** a displayed partner | A plain copy |
| **Move** in the strip | Nothing changes for the pair |
| **Drag** the owner **to another window** (or *Open in new window*) | A **moved-in** partner goes with it (it has no other home). A **displayed** partner stays: the pair ends |
| **Drag** a displayed partner to another window | The pair ends |

## Session

* The state file keeps a displayed pair as `second <n>` on the owner, `n`
  the partner's place among the window's tabs, and a moved-in partner as a
  tab block marked `inside` written just before its owner's (an older build
  reads it as a tab of its own). A pair whose partner is missing on load is
  dropped quietly, the owner keeping one pane.
* The `split` ratio is kept; the focus pane is not (a restored pair starts on
  the main pane).
* `restore="pinned"`: a pinned owner comes back **with its moved-in partner**;
  a displayed partner comes back only if it is pinned itself, else the owner
  has one pane.
* Carried between windows (`tabs::encode`): the owner and its moved-in
  partner, as one.

## Memory and cost

* A pair shown costs a **second list, listing, lister and folder watcher**;
  a pair not shown costs a few bytes more than a tab (the partner is a tab:
  its listing is dropped in the background, as every tab's).
* Nothing changes for a window without a second pane: the second view is made
  the first time a pair is shown (as the start page is), and may be dropped
  when no pair has been shown for a while (DP13).

## What the code assumes today

Read in the code, for the build plan:

* `ui::view::View` is self-contained (its list, rows, lister and generation),
  so a second one is cheap to make.
* `App` holds **one** `view`, one `watcher`/`watched`, one `drop_target`, one
  `header_column`; every list event, file operation, menu and the status text
  go to "the" view. They need a pane to go to.
* Both listers would post `WM_LISTED` to the same window: the results must
  say which pane they are for.
* `TabSet` knows one shown tab (`active`); a hidden tab must be skipped by the
  strip, `step`, `activate_number`, `close_others`/`close_right`.
* The status bar paints one text and the View button.

## First version (DP14)

Enough for the copy and move asked for, every door left open (user: the
list below, plus the two overlapped icons, the mouse back/forward per pane
and the hidden tab's place in the lists):

1. The model: pairs, displayed and moved in, the menu entries, close and
   split, the session.
2. Two panes side by side, the divider, the focus pane (border, other
   selection colour), `Tab` to switch.
3. What acts on which pane, as in the tables above.
4. *Copy / Move to other pane* (`F7`/`F8`), drag and drop (already there).
5. The status bar in two sections.
6. The strip: *folderA | folderB*, the pair's colour, the tooltip, the two
   overlapped icons.
7. The mouse's back/forward buttons on the pane under the pointer.
8. A hidden partner under its owner, indented, in the list of tabs and quick
   jump (DP6).
9. The narrow-window setting and the navbar's *Second pane* button (DP9).
10. Paste and drop select what arrived (the fix, [above](#copying-and-moving-between-the-panes-dp8)).

Later: swapping (maybe), one above the other, dropping the second view after
a while.

## Decisions

All taken with the user on 2026-12-05.

| # | Question | Decided |
| --- | --- | --- |
| DP1 | Can a tab be the partner of several, or have a partner and be one? | No: a tab is in at most one pair; choosing it again moves it |
| DP2 | Pairs across windows? | No: one window. Moving the owner takes a moved-in partner along and ends a displayed pair |
| DP3 | The menu entries | As listed; plus *Open second pane here* and *Open in second pane*. No start-page exception |
| DP4 | Closing | Displayed partner closed: pair ends. Owner closed: displayed partner stays, moved-in one closes with it, one closed entry |
| DP5 | Colours: pair tint, focus border, other selection | Accent tint and line; 2 px accent border; the list's `selected_away` colour. Built as proposed, then tuned live |
| DP6 | A hidden tab in the list of tabs and quick jump | Under its owner, indented, *in second pane of…*; in the first version |
| DP7 | Keys | `Tab` switch, `F7` copy, `F8` move, all in the shortcut table; second pane on/off: an action with no default key; with one pane, `Tab`/`F7`/`F8` do nothing; navigation keys on the main pane, mouse buttons under the pointer |
| DP8 | Copy/move commands | *Copy / Move to other pane*, no extra confirmation; the target selects what arrived, and paste is fixed to do so too |
| DP9 | Layout | Side by side only; divider per pair; a setting says what hides first in a narrow window (sidebar, second pane, nothing); a navbar *Second pane* button |
| DP10 | Swap | Not in the first version, maybe later; if built, the tabs trade places |
| DP11 | Status bar | One bar, two sections, the other pane's dimmed, one View button for the focus pane |
| DP12 | Pin, duplicate, drag | As in the table: a duplicated owner has one pane |
| DP13 | Drop the second view when unused | Later, if memory says so |
| DP14 | Scope of the first version | As listed in [First version](#first-version-dp14) |

## Spikes

None needed: nothing here is new to Windows or to the app (two lists, two
watchers and two drop targets in one window are ordinary). To check while
building: the `WM_LISTED` routing, and the drop target per pane.
