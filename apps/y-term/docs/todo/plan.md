# Y-Term: plan (nothing built)

`y-term` is a **command runner with a memory**, not a terminal. People who
compile, test, lint or deploy run the same handful of commands dozens of
times a day. Today that means a terminal window to find, a line to retype or
recall, and a scrollback to dig through when something fails. `y-term` turns
each of those commands into a one-keystroke action and keeps the result.

The defining choice: **`y-term` owns the process's stdin/stdout/stderr and
never opens a console or a terminal window.** Because it owns the streams, it
can do things a terminal cannot:

* keep a **record of every run** (command, directory, start, duration, exit
  code, output);
* show a **progress indicator** and a clear **success/failure** state without
  anyone watching the output scroll by;
* let you **come back to the output later**, with search, selection and copy.

There is no GUIPro ancestor for this app (HulK → `y-snap`, PortAL → `y-pop`,
VulCan → `y-coustic`); this is a new design, so the "reinterpret prior art"
rule from `CLAUDE.md` does not apply.

Status: nothing is implemented. `apps/y-term/src/main.rs` is still the
placeholder. This document records the shape and the decisions still open.

**Scope under revision.** A wider direction (terminal-grade rendering, folder
context and git helpers, a live `ls`, multi-window `cp`/`mv`) is explored in
[`exploration.md`](exploration.md). Where the two disagree, in
particular on "not a terminal emulator" below, the exploration is the newer
thinking and nothing in either is decided yet. The Run/History/progress model
in this document is expected to survive either way.

## What it is, and what it is not

Is: run a configured command, in a configured directory, with the streams
captured; show state at a glance; browse and search the output; re-run.

Is **not**:

* **Not a terminal emulator.** No cursor addressing, no alternate screen, no
  line editing, no shell session that persists between commands. Interactive
  programs (`vim`, `ssh`, a REPL, anything that prompts) are out of scope.
  Their stdin is a closed `NUL` by default, so a tool that unexpectedly asks a
  question gets EOF and fails fast instead of hanging invisibly. An
  optional "send input" box (see below) covers the occasional `y/n`.
* **Not a build system.** It runs the command line it is given. It does not
  know what `cargo` or `msbuild` are, beyond the optional output patterns a
  user configures.
* **Not a task scheduler.** Runs are started by a person (hotkey, runner,
  tray, button). No cron-like triggers, at least not now.

## Concepts

* **Command**: a named, configured entry (`label`, command line, working
  directory, environment, how success is judged, how progress is read). The
  catalog of commands is the config file.
* **Run**: one execution of a command. It has an id, a state, timestamps, an
  exit code, and an output log. Runs are **immutable records** once finished.
* **History**: the list of runs, newest first, persisted across restarts and
  bounded (count and bytes) so it can never grow without limit.

State of a run: `Queued` → `Running` → `Succeeded` | `Failed` | `Cancelled` |
`TimedOut` | `LaunchFailed` (the executable could not be started; kept
distinct from a non-zero exit because the remedy is different).

## Running a command

### Process launch

`std::process::Command` is enough for launching and needs no `unsafe`:
`stdin(Stdio::null())`, piped stdout/stderr, and `CommandExt::creation_flags`
with `CREATE_NO_WINDOW` so no console is ever created. Two additions in a
thin `apps/y-term/src/proc.rs` wrapper (the only `unsafe`, per project convention):

* **A Job Object** per run, with `KILL_ON_JOB_CLOSE`. Cancel kills the whole
  process tree (a build tool and every compiler it spawned), and quitting
  `y-term` can never leave orphans behind. `Child::kill` alone only kills
  the direct child, which for `cmd /c` or `npm` is the wrong process.
* **A new process group**, so a polite break (`CTRL_BREAK_EVENT`) can be tried
  before the hard job kill, letting tools clean up when they can.

### Direct vs. through a shell

Per command, `shell="none"` (default: the program and arguments are passed
as-is, no quoting surprises, no shell injection from a substituted value),
`shell="cmd"` or `shell="powershell"` for pipelines, redirections and builtins.
Windows quoting through `cmd /c` is a recurring source of bugs; the doc for
the config will say plainly which mode to pick when, and `y-term` will pass
arguments with `raw_arg` only in `cmd` mode.

### stdout, stderr and ordering

Terminals show stdout and stderr interleaved in the order written. Reading
two pipes on two threads loses that order. Options, in order of preference:

1. **One shared pipe** for both streams (the OS then does the interleaving);
   recent `std` offers `io::pipe()` with a cloneable writer. Loses the ability
   to tell the streams apart, so stderr can no longer be coloured differently.
2. **Two pipes, two reader threads**, each line stamped with an arrival
   sequence number and the stream it came from. Close to the original order;
   exact only to within scheduling.

Decision pending (see open questions). Reader threads only ever
`PostMessageW` a chunk to the owner window; all state lives on the UI thread.

### Colour, progress bars and "is this a TTY?"

Many tools switch off colour and rewrite-in-place progress bars when stdout is
not a terminal. That is mostly *good* here (clean logs), but sometimes the
colour is wanted. Per command:

* `tty="false"` (default): plain pipes. `y-term` sets conventional hints
  (`NO_COLOR` or `CLICOLOR_FORCE`/`FORCE_COLOR`, per a `color` attribute).
* `tty="true"`: run under a **ConPTY pseudo console** (`CreatePseudoConsole`)
  so the tool believes it has a terminal. The output then contains VT
  sequences that the viewer must interpret. Costlier and more complex; a
  later phase, not v1.

Either way the viewer needs an **ANSI/VT-lite interpreter**: SGR colours and
styles, and carriage-return handling (`\r` rewrites the current line, which
is how progress bars work, so the stored log keeps the final state of the
line, not every redraw).

### Text encoding

Console programs write in the **OEM code page** (`GetOEMCP`), not UTF-8, and
some tools switch to UTF-8 or UTF-16. Decoding wrongly turns accented
characters into mojibake in the log. Default: try strict UTF-8 per chunk,
fall back to the OEM code page; `encoding="..."` overrides per command.

### Cancel, timeout, concurrency

* Cancel: break event, short grace period, then terminate the job.
* `timeout` per command, ending in `TimedOut` (with the same kill sequence).
* If a command is **already running** when it is triggered again, a per-command
  policy decides: `ignore`, `restart`, `queue`, or `parallel`. Default
  `ignore`, with a visible "already running" cue, because an accidental
  double-press of a build hotkey should not start two builds on top of one
  another.
* A global limit on simultaneous runs, with the rest `Queued`.

### Stdin

Closed `NUL` by default. A running run can optionally expose a **"send
input"** line in its viewer: the text is written to a pipe that was opened for
that run (only for commands with `stdin="pipe"`). This is deliberately
minimal: no echo, no line editing, no password-prompt handling. Anything
needing a real terminal is out of scope.

## Progress and result

A process has no standard way to report progress, so this is layered from
"always works" to "needs configuration":

1. **Always**: state, elapsed time, a heartbeat that shows output is still
   arriving, and the last line of output as a one-line status.
2. **Learned from history** (no configuration): the median duration of the
   last N *successful* runs of the same command gives an **estimated
   progress bar** and ETA. Shown as approximate (it overshoots and holds at
   ~95 % rather than lying about completion).
3. **Parsed from output** (opt-in, per command): a `progress` regular
   expression with one or two capture groups (`(\d+)%`, or `\[(\d+)/(\d+)\]`
   for ninja-like output). When it matches, the real value replaces the
   estimate.

**Judging success** defaults to "exit code 0". Per command it can be
widened (`success-codes="0,1"`: robocopy treats 0–7 as success) and refined
with output patterns (`error-pattern`, `warning-pattern`), whose match counts
appear in the result ("succeeded, 3 warnings"; or "exit 0 but 2 errors" when
a tool lies with its exit code). Counts are cheap: matched while lines
arrive, not by rescanning the log later.

## Surfaces

`y-term` is a tray app plus a few windows, each cut to the smallest job.

| Surface | Job | Notes |
| --- | --- | --- |
| **Tray icon** | Aggregate state at a glance: idle, running, last run failed, last run succeeded | Icon variants rather than balloons; the shell throttles/suppresses balloons |
| **Launcher** | Pick a command and start it | Type-to-filter, Enter runs; the `runner` presenter from `y-pop`'s plan (see below) |
| **Progress toast** | Per running command: label, progress, elapsed, last line, cancel | Non-activating, topmost, layered overlay (`y_core::overlay`), never steals focus; on completion it turns into the result and fades |
| **Output viewer** | Read, search, select and copy a run's output | A real window; see next section |
| **History** | Browse past runs, re-run one, open its output | Can be a pane of the viewer rather than a separate window |
| **Tray menu** | Recent commands, reload config, startup toggle, quit | `y_core::menu` |

### The launcher and `y-pop`'s `runner`

`y-pop`'s plan already describes a `runner` presenter (single input box,
live-filtered flat list) and notes it is the likely shape of `y-term`'s UI.
Decision for `y-term`: **adopt it rather than reinvent it**. The filtering and
ranking should be shared. Whether the presenter lives in `y_core` or in a
shared crate (`ui-kit` is for the WinUI config apps, so probably not) is the
real question, and has to be answered with `y-pop`'s step 10, not here.
Until then the launcher can be a plain tray-menu list, which is enough to
prove everything else.

### Hotkeys

Each command may carry its own `hotkey` ("run the build"), plus global ones:
re-run the last command, re-run the last failed one, cancel the latest run,
open the latest run's output. This is where most of the daily value sits: the
usual loop is *edit, hotkey, glance at the tray icon*.

## The output viewer

The riskiest piece, and the reason `y-term` is more than a process wrapper.
Requirements, from the brief:

* **Search**: incremental find, highlight all matches, next/previous, count,
  case and regex toggles.
* **Selection and copy**: mouse and keyboard selection, copy as plain text
  (no colour codes, no wrapping artefacts), "copy line", "copy all", copy
  selected lines without the stream prefix/timestamp gutter.
* **Live follow**: tail the output of a running run, and stop following the
  moment the user scrolls up (resume with End).
* **Navigation aids that justify the structured log**: jump to next/previous
  error or warning (from the configured patterns); **filter** to only
  matching lines (a grep view with context lines); fold repeated lines;
  timestamps in a gutter, off by default.
* **Clickable locations**: `path:line[:col]` in the output (cargo, rustc,
  MSVC, TypeScript and most compilers print it) opens the file in a
  configured editor command (`editor="code -g {file}:{line}:{col}"`), resolved
  against the run's working directory.
* **Large outputs without large memory**: see storage below. A multi-million
  line log must scroll smoothly and cost a few MB.

### How to build it

Two honest options; this is a decision to make, and spike, early:

* **Custom Win32 view** (GDI/DirectWrite) in the Ypo-Lite house style:
  virtualised line rendering over a line index, hand-written selection and
  find. Smallest footprint and no extra stack, but selection, IME, DPI,
  accessibility and scrolling polish are all ours to build.
* **A WinUI window** through `windows-reactor`, as `y-snap-config` and
  `y-pop-config` do, with a virtualised list control. Much of the interaction
  comes for free, at the cost of pulling the heavy UI stack into an app whose
  value proposition is being light, plus a second process model if the
  settings app and the runner are kept separate.

The default recommendation: **custom Win32 for the output viewer** (it is a
monospace text grid, the easiest custom control to get right), WinUI only for
the future settings screen, which is a separate executable like the other
config apps. To be confirmed by a spike.

## Storage

Memory is a project goal, so the log is **not** held as a `String`.

* Output is appended to a **file per run** under `%LOCALAPPDATA%\Ypo-Lite\y-term\runs\`
  (raw bytes plus the stream tag), through a buffered writer on a
  worker thread. The UI thread never touches the disk.
* A compact **line index** (offsets, flags for error/warning, stream) is kept
  in memory for runs being viewed, and rebuilt lazily for old ones. Rendering
  and search read the needed ranges from the file.
* Running a command whose output is enormous is bounded by `max-output`
  per command (default several hundred MB, then the log is marked truncated
  and the process is left running). A visible truncation marker, never a
  silent one.
* **History** is an index file: one record per run (id, command id, cwd,
  start, duration, state, exit code, counts, byte length). Append-only with
  periodic compaction, written with the hand-rolled formats the project
  already uses; no database dependency. Retention: keep the last N runs per
  command and at most M MB in total, oldest evicted first, and a failed run is
  kept longer than a successful one.

## Configuration

`y-term.xml`, same locations and same loader as `y-snap` (`y_core::config` +
`y_core::xml`). Severity split as everywhere: a malformed document aborts the
load with a line number; an unknown attribute, a bad regex or a bad hotkey is
a non-fatal warning and the rest still loads. A first sketch, names not final:

```xml
<y-term>
	<defaults history="50" max-output="256MB" editor="code -g {file}:{line}:{col}"/>

	<hotkeys>
		<hotkey key="Ctrl+Alt+R" action="rerun-last"/>
		<hotkey key="Ctrl+Alt+F" action="rerun-failed"/>
		<hotkey key="Ctrl+Alt+C" action="cancel"/>
		<hotkey key="Ctrl+Alt+O" action="open-last-output"/>
		<hotkey key="Ctrl+Alt+Space" action="launcher"/>
	</hotkeys>

	<group label="Rust" cwd="C:\Dev\ypo-lite">
		<command id="check"  label="cargo check"  run="cargo check --workspace --all-targets"
		         hotkey="Ctrl+Alt+B" error-pattern="^error" warning-pattern="^warning"
		         progress="\[(\d+)/(\d+)\]"/>
		<command id="test"   label="cargo test"   run="cargo test --workspace" timeout="10m"/>
		<command id="clippy" label="clippy"       run="cargo clippy --workspace --all-targets"/>
	</group>

	<command id="sync" label="robocopy sync" shell="cmd"
	         run="robocopy src dst /MIR" success-codes="0-7" when-running="ignore"/>
</y-term>
```

Variables available in `run`, `cwd` and `env` values: `${clipboard}`,
`${prompt:Label}` (asks once, then runs) and `${env:NAME}`. They are
substituted into arguments **after** splitting (never re-parsed by a shell),
so a clipboard that contains `&` or a quote cannot change the command's
shape. This is the single most important safety property of the design; it
holds only for `shell="none"`, and the docs must say so.

The config comes from the user's own file and runs with the user's rights;
there is no sandbox and none is claimed. Elevation: `y-term` runs as a
normal user and does not start elevated commands (consistent with
`y_core::process::can_drive` for the other apps); an `elevated="true"` per
command is **not** planned.

## Application shape

Standard Ypo-Lite layout (`skeleton/README.md`):

```
y-term/
  Cargo.toml
  build.rs, rsc/            icons (idle/running/ok/fail), manifest, version, default y-term.xml
  src/main.rs               App struct, y_core::app::start, message match
  src/config.rs             XML → typed Config (+ warnings), with unit tests
  src/proc.rs               process launch, Job Object, kill sequence (the unsafe)
  src/run.rs                Run state machine, output pipeline, success/progress judging
  src/store.rs              per-run log files, line index, history index, retention
  src/vt.rs                 ANSI/VT-lite interpreter (SGR, \r), pure and tested
  src/view/                 output viewer: layout, selection, find, rendering
  src/toast.rs              progress/result overlay
  docs/todo/plan.md  this file
```

Most of the interesting logic is pure and testable without a window or a
process: `config`, the VT interpreter, the line index, progress/error pattern
matching, history retention, `${...}` substitution and the run state machine
(fed with synthetic chunks). `proc.rs` needs a few real child processes
(`cmd /c exit 3`, a process that writes to both streams, one that spawns a
grandchild, one that never exits) and can be tested with those.

## What must be added to the workspace

* `windows` features in the **root** `Cargo.toml`: `Win32_System_JobObjects`,
  `Win32_System_Pipes` (if raw pipes are used), `Win32_System_Console`
  (ConPTY and `GenerateConsoleCtrlEvent`), `Win32_Storage_FileSystem`, and
  `Win32_Globalization` for the OEM code page. `Win32_System_Threading` is
  already there. Exact list confirmed when writing `proc.rs`.
* Nothing else is expected; tray, menu, hotkeys, overlay, theme, config and
  memory trimming exist in `y-core`.

## Phases

1. **Run and record.** Config loader, `proc.rs` (Job Object, no console
   window, stdin `NUL`), one pipeline from chunk to log file, history index,
   tray icon with the four states, tray-menu launcher, re-run last. No
   viewer yet: "open output" opens the log file in the default text viewer.
   This already delivers the headline benefit.
2. **Progress and result.** The progress toast, elapsed/heartbeat/last-line,
   history-based estimate, success codes, error/warning patterns and counts.
3. **Output viewer.** Virtualised read-only view with live follow, ANSI
   colours, find, selection and copy.
4. **Navigation.** Jump-to-error, filter view, clickable `file:line`, the
   history pane, folding.
5. **Launcher and ergonomics.** The `runner` launcher, `${prompt}` and
   `${clipboard}`, per-command hotkeys, run policies (`restart`, `queue`,
   `parallel`).
6. **Pseudo console.** `tty="true"` through ConPTY, and the VT handling it
   needs; "send input" for `stdin="pipe"`.
7. **Settings app.** A `y-term-config` in the style of the other two, once
   the schema is stable.

## Open questions

* **One interleaved pipe or two tagged pipes?** Exact ordering versus being
  able to colour or filter stderr separately. (Leaning: two tagged pipes,
  because "show me only the errors" is a feature the viewer wants.)
* **Viewer technology**: custom Win32 or WinUI, to be settled by a short
  spike on selection, find and scrolling over a million lines.
* **Where does the `runner` presenter live**, and does `y-pop` or `y-term` get
  it first? (See `apps/y-pop/docs/todo/boards.md`.)
* **Working directory source.** Fixed per command is the baseline. Worth
  considering: take it from the focused Explorer or IDE window, so the same
  "build" command applies to whichever project is in front. Powerful but
  fragile (Explorer shell automation, IDE title parsing); not v1.
* **Notifications on completion.** The toast covers an attentive user; a long
  build finished while the user is in another app might warrant a Windows
  toast notification as well. Interacts with `crates/core/docs/design/notifications.md`.
* **Should a run keep running if `y-term` quits?** Current design: no (Job
  Object kills it), which is simple and safe. Detached long-running tasks
  (a dev server) argue for an opt-in `detached` mode, which would give up the
  guarantee that nothing is orphaned.
* **Secrets in output.** Logs are plain files on disk and may contain tokens
  a tool printed. Retention limits bound the exposure; an opt-in masking
  pattern per command is possible. Whether that is worth the complexity is
  open.
* **Interactive tools.** The stance is "unsupported, fail fast on EOF". If
  real use shows that is too harsh, the ConPTY phase is the escape hatch and
  not a hidden terminal.
