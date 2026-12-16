# Sharing Y-Plore's frame and tab strip — plan (draft)

Status: **draft** (2026-12-10). Nothing moved yet. Wanted by `y-dit`
([plan](../../apps/y-dit/docs/design/plan.md), D6) and later `y-code`
([plan](../../apps/y-code/docs/todo/plan.md), its steps 1 to 4 overlap with this).
Decided (user): extract the strip now; **put it in `core`** (user's idea,
2026-12-10).

**Rule for every step: Y-Plore behaves as before.** Tests and clippy clean;
the user runs the live checks (title bar, tabs, drag between windows).

## What "the strip" is

`y-plore/src/ui/frame.rs` + `frame/` (2,304 lines) is **the whole custom title
bar**, not only tabs: the caption taken over (`WM_NCCALCSIZE`, `WM_NCHITTEST`,
the three caption buttons with Snap Layouts, the system menu), the tabs (`+`,
close, scroll arrows, reorder by dragging with sliding, pinned tabs), two tool
buttons, and `carry` (a tab dragged to another window or out into a new one,
with a ghost overlay and `WM_COPYDATA`). It is a **state machine that reports
`StripEvent`s** and takes mouse and size messages: nothing in it calls the
explorer. `y-dit` needs all of it.

| File | Lines | Reads from Y-Plore |
| --- | --- | --- |
| `frame.rs` | 554 | `controls::paint` (`Gdi`, `Rgba`, `Rect`, `Font`, `glyph`), `controls::text::wide`, `settings::CloseButton`, `navbar::{Shortcut, with_key}`, `look::Look` in `TabLabel`, `SC_EXIT`/`SC_SETTINGS` |
| `frame/layout.rs` | 373 | only `Rect`. Pure and tested |
| `frame/paint.rs` | 569 | `sidebar::folder_icon`, `looks::folder_icons()` (the tab's folder icon), pair title |
| `frame/drag.rs` | 296 | `timers::ANIM_TIMER` |
| `frame/caption.rs` | 293 | text of the two system-menu items (with shortcuts), "Exit Y-Plore" |
| `frame/carry.rs` | 219 | `toplevel::CLASS` (is that window one of ours), `msgs::WM_TAB_HOVER`, `sidebar`, `looks`, the ghost class `YpoLite.YPlore.TabGhost`, magic `"YPLT"` |

Everything else (`ui/app/*`, `toplevel`, `navbar`, …) talks to it through
`Frame`'s methods and `StripEvent` (79 uses outside `frame/`).

**The paint primitives are the first obstacle, not the strip.** `Gdi`,
`Rgba`, `Rect`, `Font`, `glyph`, `icon_face` live in
`y-plore/src/controls/paint.rs` (535 lines, **uses only `y_core`**: it moves as
it is). 48 places use `controls::paint` or `controls::text`. `core` already
has `gdi.rs` (RAII `MemoryDc`, `Owned`) that it builds on.

## Where: `core` — decided (user, 2026-12-11), with one cost

Two modules in `y-core`, behind its `win` feature:

* `y_core::paint` — the GDI painter and its types (from `controls/paint.rs`).
* `y_core::frame` — the title bar, tabs and carry (from `ui/frame*`).

The cost: `core` grows by about 2,900 lines that **only windows with their own
title bar use** (Y-Plore, Y-Dit, Y-Code), and Y-Snap, Y-Pop and Y-Coustic
compile them without using them. They add nothing to those binaries (unused
code is not linked), only build time. If that bothers later, the modules can
become a crate `y-frame` without changing their paths for the apps. So: start
in `core`.

## What must become a parameter

| Today | Becomes |
| --- | --- |
| "Exit Y-Plore", `Settings…`, their shortcut texts and ids | The app gives the system menu's extra items (`id`, label) |
| `toplevel::CLASS`, `YpoLite.YPlore.TabGhost`, `"YPLT"`, `WM_TAB_HOVER` | One `FrameIdentity` (window class, ghost class, drag magic, message): two apps must not take each other's dragged tabs (Y-Code plan, point 4). The message is registered by name (`RegisterWindowMessage`) from the identity |
| `ANIM_TIMER` id | In the identity |
| `settings::CloseButton` | Moves with the frame (a 2-variant enum); Y-Plore's settings re-export it |
| The two tools (tab list, quick jump) | `y-dit` has the tab list, **not** quick jump: tools are a set the app picks |
| `TabLabel` with `look::Look`, `second`, `second_front`, `paired` | See **Q-content** below |
| Painting the tab's icon (`sidebar::folder_icon`, `looks::folder_icons`) | Done by the app, through the same answer |
| Palette | Stays in the frame (it is the strip's own colours); `y-dit` may add its own later |

## Q-content — what a tab is, to the frame

The only real design question. What the frame needs of a tab: a title, a
tooltip text, whether it is pinned, whether it is drawn wider (two icons),
whether it is "paired" (colour), and **an icon drawn by the app**.

| Option | Shape | For | Against |
| --- | --- | --- | --- |
| **A. A painter trait** | `Frame` stays non-generic; the tab is `TabLabel { title, tip, pinned, wide, paired, key }` with `key: u64` the app understands, and the app gives a `&dyn TabPainter` with `icon(&mut Gdi, Rect, key, dark)` and `ghost icon` | Frame keeps no app types; small; Y-Plore's `Look`, second pane and pair title stay in Y-Plore | The pair title *A \| B* and the second icon need `TabPainter` methods (`second_icon`) or a `second: Option<…>` of the same shape |
| **B. Generic `Frame<T>`** | `T: TabItem` with the methods above | Typed | The type spreads through the 79 call sites and the carry's `WM_COPYDATA` payload must serialize `T` |
| **C. Plain data only** | The app renders the icon to a small bitmap handle and gives it | No trait | A bitmap per tab per DPI per theme to keep: memory, against the product |

**Decided (user, 2026-12-11): A.**

## Steps

| # | Step | Checked by |
| --- | --- | --- |
| 1 | **Move `controls/paint.rs` to `y_core::paint`** — **built 2026-12-11** (`wide` was already in `y_core::window`); Y-Plore's `controls::paint` is a `pub use`, no call site changed; its test moved; clippy clean, 1971 tests pass | Y-Plore as before; workspace tests |
| 2 | **Identity and menu items as parameters, in place** — **built 2026-12-11**: `FrameIdentity` (window class, ghost class, carry magic, hover message, timer, quick jump on/off, system-menu items) set once by `ui/frameid.rs` from `main`; `Opts.quick_jump`; clippy clean, 1971 tests pass, live checks pending | Title bar, system menu, tab drag between two windows as before |
| 3 | **The tab's content through Q-content**, in place — **built 2026-12-11**: a fn pointer `tab_icon` in `FrameIdentity` instead of a trait (the frame is process-wide, one object is not needed); `TabLabel` has `icon_key` (hash of the look) instead of `Look`; `looks::Drawn` is now the frame's `TabIcon`; `Look` derives `Hash`. The frame now reads only `paint`, `wide` and `CloseButton`. Clippy clean, 1971 tests pass, live checks pending. The carry's `WM_COPYDATA` text is untouched (it never held `TabLabel`).
| 4 | **Move `ui/frame*` to `y_core::frame`** — **built 2026-12-11**: `git mv` to `core/src/frame*`, tests with it, `CloseButton` defined there (Y-Plore's settings re-export it), `Default for Frame`; Y-Plore has `pub use y_core::frame;` in `ui/mod.rs`, no call site changed; clippy clean, 1971 tests pass, live checks pending | Everything as before |
| 5 | **Y-Dit's first window** uses it (title bar and tabs of empty documents) — **built 2026-12-11**: crate `y-dit` (workspace member): `identity.rs`, `app.rs` (the frame's messages, tabs of "Untitled N", new, close, reorder, wheel, a status bar saying "No file"), manifest and version resources, no icon; tab menus, the tab list and carrying a tab to another window are ignored for now; clippy clean, 1971 tests pass, **not run** | A window that looks like Y-Plore's |

Doing 2 and 3 **before** the move keeps every step compiling in one crate, and
the move (4) a pure relocation.

## Risks and notes

* **Live checks first.** The caption and the tab drag between windows are the
  hardest to verify statically (Snap Layouts, the system menu, ghosts across
  monitors). Y-Plore's pending live checks should be run **before step 2**, as
  `y-code`'s plan says, or a regression cannot be told from an old bug.
* **Step 3 is the one that can hurt**: carry sends a tab to another process by
  `WM_COPYDATA`; what travels must stay the same bytes for Y-Plore.
* The tests in `frame/layout.rs` and `frame/paint.rs` move unchanged: they are
  the safety net of steps 2 to 4.
* `y-code`'s steps 1 to 4 (move `ui/` into a library, identity in one place,
  a tab that is not a folder) **overlap steps 2 and 3**; they should be done
  once. When this plan is done, update `y-code`'s plan: its identity step is
  partly done, and its "a tab can be something other than a folder" is half
  of Q-content.
* **Measure** Y-Plore's private bytes before step 1 and after step 4 (the user
  runs it). Nothing here should change it.
