# y-term: exploration of a wider scope (nothing decided)

`plan.md` describes `y-term` as a **command runner with a memory**:
processes on plain pipes, no terminal, results kept and browsable. This
document records a wider direction raised afterwards and what it would
change. **Nothing here is decided.** It lists the ideas, the forks they
create, what is worth measuring before choosing, and a cheap order to
investigate in.

The new ideas, in the words they came in:

1. Use the same *kind* of technology as Windows Terminal or the GPU terminals
   (Alacritty, WezTerm, Warp).
2. Help with day-to-day CLI use **by context**: the folder drives what is
   offered (`cd`, `ls`), and a **git** context (branch, status) with
   customizable quick actions (`fetch`, `stash`, `commit` with a message).
3. Git support probably as a **plugin** (wasm or dll, to be seen).
4. `ls` as something **between GUI and CLI**: a compact, live, filterable
   listing with icons and interaction.
5. **Several `y-term` windows** with easy `cp`/`mv` between them.
6. The ideas may not all be served by the same interface.

Point 6 is the most useful one, and the proposed architecture below is built
around it.

## What this changes in the first plan

* **"Not a terminal emulator" is no longer a given.** Idea 1 implies a
  terminal surface: a VT parser, a cell grid and a renderer, with a
  pseudo-console (ConPTY) underneath. The first plan had ConPTY as phase 6
  (`tty="true"`); this direction could promote it. The promise that *no
  console window is ever opened* still holds: `y-term` itself would be the
  terminal.
* **Interactive programs become possible** (REPLs, `ssh`, prompts) as soon as
  there is a pty. The "closed stdin, fail fast" stance would then apply only
  to the plain-pipe mode.
* **The footprint goal is under tension.** Ypo-Lite apps aim to be "low
  memory, fast". A GPU renderer (D3D11 + DirectWrite glyph atlas) has a real
  fixed cost. See "Rendering" for how to find out before committing.
* **The project's "no DLL plugin system" precedent is touched** by idea 3
  (`CLAUDE.md`: HulK's DLL modules were dropped on purpose). A plugin
  mechanism would be a deliberate exception, or a different mechanism
  (wasm, or no in-process plugin at all). See "Plugins".

## Proposed shape: sessions, engines, providers, surfaces

The ideas differ in *interface* but share *state*. Separating the two keeps
each idea optional and lets them be built, measured and dropped separately.

```
Surfaces (what you look at)     Launcher · Progress toast · Output viewer
                                Terminal view · File-list view · Dual-pane
                                          │ only talk to ▼
Session (headless, no UI)       cwd · env · command line · history of Runs · context
                                          │ drives ▼
Engines (what executes)         Pipe run · Pty run (ConPTY) · Internal ops (ls, cd, cp, mv)
Providers (what describes)      git · project type · … (compiled-in, external or wasm)
```

* A **Session** is the unit a window shows: a working directory, an
  environment, the command-line input, an ordered list of **Runs**, and the
  context computed for the current directory. It has no window handle, so it
  is testable and several windows (or none) can show it.
* A **Run** stays what the first plan defined: an immutable record with
  state, timestamps, exit code and an output log. New: a Run does **not have
  to be a process**. `cp` of a large tree or a long `ls` of a network share
  is an *internal run* with the same progress, cancel and history, so the
  existing toast and history surface it without special cases.
* **Engines** produce Runs; **providers** produce context; **surfaces**
  render a Session. Idea 6 falls out: the file list and the terminal grid are
  two surfaces over one Session.

## The fork that matters most: who owns the command line?

This decision shapes everything else, and neither answer is free.

**A. `y-term` owns the command line** (a "structured shell" like Warp's
blocks or Nushell's model, without being a shell language):

* There is a persistent input line in the window. Each submitted line becomes
  a Run (via `cmd`/`powershell` for external commands, or an internal engine
  for builtins such as `cd`, `ls`, `cp`, `mv`).
* `y-term` tracks the working directory itself, so `cd` is trivial, context
  updates instantly, and each Run records its own cwd.
* A Run is naturally a **block** (command + output + status), which is exactly
  the record the first plan already keeps.
* Cost: no persistent shell state. Environment changes (`set FOO=1`,
  `$env:X`, functions, aliases defined interactively) do not carry from one
  line to the next unless `y-term` models them. Cheapest honest answer: the
  Session owns `cwd` and an explicit `env` map and shows it; everything else
  is per line.

**B. `y-term` hosts a real shell in ConPTY** (Windows Terminal, Alacritty,
WezTerm):

* Full shell semantics for free, any shell the user likes.
* To know where a command starts and ends (needed for blocks, status, cwd,
  context) the shell must emit **OSC 133** prompt markers and **OSC 7**
  working-directory reports. Both PowerShell and bash can be configured to;
  `cmd.exe` cannot without hackery. Without them `y-term` is a plain terminal
  that cannot tell which folder it is in.
* Context and the listing follow the shell's own cwd, so they lag and break
  with shells that do not report it.

A hybrid is likely in the end (A for the daily-driver flow, B as a "shell
tab" for when a real shell is needed), but the **first** one built decides
the vocabulary. Recommendation to discuss: start from **A**, because the
context, `ls`, and `cp`/`mv` ideas all want `y-term` to *know* the cwd and the
command, which A gives exactly and B only approximately.

## Terminal technology (idea 1)

What the reference terminals do, from general knowledge; **verify before
relying on any detail**:

* **Windows Terminal**: ConPTY gives it a pseudo-console (a hidden conhost
  translating Win32 console API calls to VT); the terminal parses VT into a
  cell grid and renders with its *Atlas* engine, a Direct3D 11 + DirectWrite
  glyph atlas.
* **Alacritty**: a VT parser (`vte`) feeding a grid, OpenGL rendering, no
  tabs or splits by design. Its grid/parser is published separately
  (`alacritty_terminal`), the renderer is not meant for reuse.
* **WezTerm**: Rust, `portable-pty` (a ConPTY wrapper), its terminal model
  and `termwiz`, wgpu/OpenGL rendering, Lua configuration.
* **Warp**: Rust, GPU-rendered, the "blocks" model (command + output as a
  unit, filtered by command, copy-able), shell integration through hooks.

The pieces `y-term` would need, and what is plausible to reuse:

| Piece | Candidate | Note |
| --- | --- | --- |
| Pseudo-console | raw `CreatePseudoConsole` (`windows` crate) or `portable-pty` | Raw is small and already in the toolbox; the wrapper hides edge cases (resize, shutdown ordering) |
| VT parser | `vte` | State machine only, small |
| Grid / scrollback / reflow / selection | `alacritty_terminal`, or write it | Writing it is large; reflow and wide-character handling are famous time sinks |
| Renderer | see below | |
| Fonts / shaping | DirectWrite | Already the Windows answer, handles fallback and ligatures |

Each external crate is weighed against the project's posture: XML is
hand-rolled to avoid a dependency, and the release profile is size-optimized
(`opt-level z`, LTO, strip). A terminal grid is the one place where "write it
ourselves" is expensive enough that a dependency may be the right call. This
is a decision to make with a binary-size number in hand, not before.

### Rendering: is GPU worth it here?

A GPU renderer earns its keep with huge scroll throughput, smooth scrolling
at high refresh rates, many panes, and effects. It costs a D3D device, glyph
atlas textures and driver memory, and usually a noticeably larger working set
than a CPU renderer of a monospace grid. The existing overlays draw into a
CPU pixel buffer pushed with `UpdateLayeredWindow`, which is the opposite end
of that tradeoff.

Proposed approach: put a **`Renderer` trait** over a cell grid and start with
the cheapest implementation (CPU / Direct2D / DirectWrite with a glyph cache
and dirty rectangles). A text grid redraws very little per frame, and that may
be plenty. Build the D3D11 atlas renderer **only if a measurement shows the
cheap one is not enough** (see spike S2). If it turns out to be needed, it is
a second implementation of the same trait, not a rewrite.

## Context by folder, and git (idea 2)

A **context provider** is a function from `(cwd, environment)` to a small
typed description: a label, status segments, and a set of quick actions.
Context is recomputed when the Session's cwd changes, when a Run finishes,
and when a file watcher on the relevant files fires, never on a timer.

Git, as the first provider:

* **Data**: `git status --porcelain=v2 --branch` gives branch, upstream,
  ahead/behind, staged/unstaged/untracked counts in one call, with no
  library. Cost is a process spawn (tens of milliseconds on Windows, more on
  huge repositories), acceptable if cached and refreshed on events.
  Alternatives: libgit2 (`git2`, C dependency) or `gix` (pure Rust, large);
  both are heavy for something `git.exe` already answers, and they must be
  kept in sync with the user's git behaviour (hooks, config, worktrees).
  Shelling out is the likely winner for a first version.
* **Invalidation**: `ReadDirectoryChangesW` on `.git` (HEAD, index) and the
  worktree, debounced.
* **Quick actions**: configurable entries, each one a *command* in the first
  plan's sense: `fetch`, `pull --ff-only`, `stash`, `stash pop`, `commit -m
  ${prompt:Message}`. They are ordinary Runs with history, progress and
  output. That is the main advantage of building this on the Run model: a
  quick action needs no special execution path, only a way to be offered in
  context.

Other providers worth keeping in mind so the interface is not git-shaped:
project type (`Cargo.toml` → offer the Rust commands, `package.json` → its
scripts), language runtime versions, the active virtual environment.

## Plugins (idea 3)

The question is not "wasm or dll" but **what needs to be extensible, and by
whom**. Options, cheapest first:

1. **Compiled-in providers** (git first), behind Cargo features. Matches the
   project precedent; extending means recompiling. Probably enough while
   there is one provider.
2. **External-process providers**: a provider is an executable or script
   declared in config; `y-term` runs it as a Run in the folder and parses a
   small JSON document from stdout (label, segments, actions). No ABI, no
   in-process risk, any language, hot-reloadable, and it reuses the machinery
   that already exists. Slower per call than in-process, which the caching
   above absorbs.
3. **WebAssembly**: sandboxed, language-neutral, safe to load from strangers,
   and a stable interface if defined with the component model. Costs a
   runtime: a full engine (e.g. Wasmtime) adds several MB and a large
   compile-time/dependency load; a small interpreter (e.g. Wasmi) is far
   lighter but slower. Needs a host API (read files, run commands) that must
   be designed and secured. *Numbers to be measured, not assumed.*
4. **DLL**: fastest and simplest to call, but Rust has no stable ABI (so a C
   ABI, `unsafe`, and versioning), a plugin crash takes the host down, and it
   is exactly what the project dropped from HulK.

Suggested path: (1) now, design the provider interface as a plain Rust trait
plus a JSON schema, then (2) as the first extension mechanism, because it
falls out of the same schema. Revisit (3) only if a real need appears for
sandboxed or in-process extensions that (2) cannot serve.

## The listing: between GUI and CLI (idea 4)

An **internal `ls` engine** that returns a *structured* result (entries with
name, kind, size, times, attributes), not text. The surface decides how to
show it:

* **Compact graphical list**: icon, name, optional size/date columns,
  density options. Icons come from the shell icon machinery already built
  for `y-pop` (`y_core::icon`, with its caching).
* **Live filtering**: typing narrows the list in place (substring/fuzzy),
  with an obvious way to clear. Sorting, grouping (folders first), hidden
  files toggle.
* **Live updating**: a directory watcher keeps the list current instead of a
  static dump, so the entry stays truthful after a build creates files.
* **Interaction**: Enter on a folder is `cd`, on a file is open; selection
  (multi) feeds the next command (`${selection}` as an argument source), a
  context menu through the shell's own `IContextMenu` where it is cheap.
* **Fallbacks**: `ls -la` typed explicitly, or any external tool, still goes
  through the pipe/pty engines and shows text. The structured engine is
  chosen only for the builtin.

The honest risk is **scope**: a compact, interactive, filterable,
icon-bearing, live file list with selection and drag is a small file
manager. That is a real and useful thing, but a different product with a
different effort. Proposal: keep the surface minimal (list, filter, open,
select-to-argument) and treat anything beyond that as a separate decision.

## Several windows, `cp` and `mv` (idea 5)

* One process, several top-level windows, each showing its own Session.
  Windows share the process, so "send to the other window" is a function
  call, not IPC. (The app is already single-instance via
  `y_core::single_instance`.)
* **Move/copy by gesture**: select entries in one window, then drag them to
  another, or press a key to `cp`/`mv` them to *the other window's cwd*
  (the classic dual-pane convention). With exactly two windows "the other"
  is unambiguous; with more, a picker or the most recently focused one.
* **Execution**: either the shell's `IFileOperation` (progress and conflict
  dialogs, undo, recycle bin, long-path handling, all provided), or an
  internal engine with our own progress. The second integrates with Runs and
  the toast (progress, cancel, history); the first is much less to build and
  more correct about edge cases (reparse points, ACLs, conflict prompts). A
  likely split: use `IFileOperation`, wrapped as an *internal Run* so it still
  appears in history and the toast shows what it reports.
* **Window layout**: docking two windows side by side is a window-management
  problem, and `y-snap` already solves it. `y-term` should not grow its own
  tiling.

## What to investigate, in what order

Cheap spikes, each answering one question that changes a decision. None
needs a UI beyond a throwaway.

| # | Spike | Answers |
| --- | --- | --- |
| S1 | Run `cmd` and `pwsh` under raw ConPTY, dump the VT stream, resize, close | How much of ConPTY we can drive without a wrapper; shutdown pitfalls; what OSC 7/133 the shells emit |
| S2 | A monospace grid, CPU/DirectWrite vs a D3D11 atlas, scrolling 1 M lines | Working-set and frame-time difference; **whether GPU is needed at all** |
| S3 | `git status --porcelain=v2 --branch` timing on a small and a huge repo, plus a `ReadDirectoryChangesW` invalidation loop | Whether shelling out is fast enough; refresh strategy |
| S4 | `FindFirstFileEx` + shell icons + live filter over 100 k entries | Feasibility and memory of the compact listing |
| S5 | Release build with and without Wasmi / Wasmtime linked | The real size and startup cost of option 3 for plugins |
| S6 | `IFileOperation` from a background thread: progress, conflicts, cancel | Whether it can be wrapped as an internal Run |

S1–S3 are the ones that decide direction; S4–S6 can wait.

## Open questions

* Is `y-term` now **a terminal** (hosted shell, B), **a structured command
  line** (owned input, A), or **A first with a shell tab later**? (Leaning A
  first.)
* Is a GPU renderer a **goal** or only a **means**? If it is a goal, the
  footprint target for this one app needs to be restated.
* How far should the file list go before it counts as a file manager, and
  does that belong in this app or in its own crate/app?
* Which plugin form, if any, beyond compiled-in git, and is stretching the
  "no DLL plugin system" precedent acceptable for it?
* Should the shared pieces (VT parser/grid, renderer trait, run engine) live
  in their own crate (e.g. `term-core`) so a future `y-pop` or settings app
  can reuse them, or stay private to `y-term` until a second user exists?
* Windows versions: ConPTY needs Windows 10 1809 or newer. Is that a
  floor the suite is happy to adopt?
