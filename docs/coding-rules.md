# Coding rules

> **Adopted 2026-12-05.** The decisions taken are listed at the end; change
> a rule by editing this file and noting why.

These rules apply to every crate of the workspace. They exist for one reason:
**the code is read, reviewed and changed by humans**, more often than it is
written. A rule that does not help the reader is not a rule here.

They serve two purposes:

- **writing code**: new code follows them;
- **analyzing and cleaning code**: existing code is read against them, the
  departures are written down as findings, and the code is improved step by
  step. [Section 7](#7-analyzing-and-cleaning-code) gives the method.

Each rule has a number (2.2, 4.3, …) so a finding can cite it, and says *why*
it exists. A rule can be broken when following it would make the code harder
to read; say so in place (see [Exceptions](#exceptions)).

## 1. What we adopt as is

We don't rewrite what Rust already standardizes:

- **Formatting**: `rustfmt` with default settings. No hand formatting debates.
- **Naming and API shape**: the [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/):
  `as_`/`to_`/`into_` conversions, `snake_case`/`CamelCase`, `new` constructors,
  getters without `get_`, `Error` types, etc.
- **Documentation format**: the rustdoc conventions: a one-line summary,
  then details, then `# Errors`, `# Panics`, `# Safety` sections where they apply.

## 2. Files and modules

### 2.1 `mod.rs` or `foo.rs`: the file name says what the file is

The choice between the two layouts depends on what the file does. It is not
a matter of taste:

| The module… | File | Its sub-modules |
|---|---|---|
| holds code | `foo.rs` | in `foo/`, beside it (`foo/tests.rs`, `foo/parse.rs`) |
| only gathers sub-modules | `foo/mod.rs` | in `foo/`, with it |

So a reader knows before opening it: `foo.rs` is code to read, and
`mod.rs` is a map of the folder.

- A module starts as `foo.rs`. When its tests move out (2.5), or a part of it
  gets its own file, they go in `foo/`, and `foo.rs` stays where it is.
- When `foo.rs` has become mostly a list of `mod` and `pub use` lines, because
  its code has moved into the files of `foo/`, it becomes `foo/mod.rs`.
- When a `mod.rs` grows code beyond the limit below, that code moves to a
  sub-module named after what it does (`foo/model.rs`, `foo/draw.rs`). Renaming
  the `mod.rs` back to `foo.rs` is not the fix.

### 2.2 A `mod.rs` is a table of contents

A `mod.rs` declares the sub-modules and re-exports what the outside world
uses. It does not hold the module's logic.

Allowed in it:

- `mod` / `pub mod` declarations,
- `use` / `pub use` re-exports, which hide the inner layout from callers,
- the module's doc comment (`//!`), which says what the module is for and
  how its files divide the work,
- small shared items used by several sub-modules: a few constants, a short
  type alias, a small `enum` or `struct`.

Limit: **at most 100 non-blank, non-comment lines besides `mod`/`use`**.

*Why*: when someone opens a folder, `mod.rs` is the map. If the map is 2,000
lines of code, there is no map. `pub use` lets the sub-modules change shape
without touching every caller.

```rust
// Good: y-plore/src/ui/sidebar/mod.rs as it should read
//! The sidebar: the folder tree, the favourites and the drives, stacked.
//! `tree` draws and hit-tests, `model` holds what is shown, `input` maps
//! keys and mouse to actions.

mod input;
mod model;
mod tree;

pub use model::{Sidebar, SidebarItem};
pub(crate) use input::SidebarAction;
```

### 2.3 One topic per file

A file holds one main type with its methods, or one group of closely related
free functions. The file name says what that topic is: `tabs.rs`,
`search/layout.rs`. Avoid `utils.rs` and `helpers.rs`; name the helper by what it
helps with.

*Why*: a reader looking for something guesses the file from the name.

### 2.4 File size

| | Code lines (tests excluded) |
|---|---|
| Consider splitting | **800** |
| Must split, or justify in the module doc | **1,500** |

"Code lines" count everything but blank lines, comments and the `tests` module.

How to split: by responsibility, not by cutting in half. Typical cuts:
drawing / input / state; parsing / validating / applying; one file per screen.

*Why*: past a certain size nobody reads the file as a whole any more; they
search inside it, and its structure is lost.

### 2.5 Tests

Unit tests live in a `#[cfg(test)] mod tests`.

- While the tests are short, they stay in the file, at the end.
- Once the `tests` module passes **200 lines**, it moves to its own file. Per
  2.1, `foo.rs` stays and the tests go to `foo/tests.rs`; the code keeps:

  ```rust
  #[cfg(test)]
  mod tests;
  ```

  Ten modules already do this, e.g. `y-plore/src/folders.rs` +
  `y-plore/src/folders/tests.rs`. Don't put tests in a sibling file instead
  (`menu_tests.rs`).

- Test helpers shared by several test files go in a `test_support.rs`
  (`#[cfg(test)]`), not copied from file to file.
- A test name says what is checked, as a sentence:
  `the_default_configuration_is_valid`, not `test_config_1`.

*Why*: tests matter, but a reader of the code should not scroll past 2,000
lines of tests to find the end of the file. The Rust standard library keeps
its unit tests in separate `tests.rs` files for the same reason.

### 2.6 Visibility

Items are private by default. Use `pub(crate)` rather than `pub` for what only
the crate uses; `pub` is the library's interface and is documented.

### 2.7 Dependencies between modules

A module uses another through what that module exports, not by reaching into
its internals (`crate::ui::sidebar::tree::draw::row_rect` from the tab strip is
a sign that something is in the wrong place). Two modules that call each other
back and forth are one topic split badly, or need a third module for what
they share.

*Why*: a module that can be understood on its own can be changed on its own.

## 3. Functions

### 3.1 Size

At most **100 lines** in a body.

**Accepted exception**: a `match` that dispatches messages or actions to
one-line or short arms (the window procedure, `update(msg)`). It is long but
flat and reads like a table.

How to split: pull out a step that can be *named*. If the only name you
find is `part2`, the cut is wrong.

*Why*: past that size a reader can no longer hold the whole function in mind
at once.

### 3.2 Arguments

At most **7** arguments. Past that, the arguments that travel together
become a `struct` (often they already exist as one). Two or more `bool`
arguments become an `enum` or a small options `struct`: `open(path, true,
false)` says nothing at the call site.

### 3.3 Nesting

At most **4** levels of indentation inside a function body. Prefer early
returns (`let Some(x) = … else { return };`, `?`) to `if` inside `if`.

### 3.4 One job

A function does what its name says and nothing else. A function called
`load_config` does not also show a balloon; it returns the warnings and
lets the caller decide.

### 3.5 One level of detail

A function reads at one level: either it tells the steps (`read`, `validate`,
`apply`), or it does one step in detail. A function that calls three named
steps and then does pixel arithmetic in the middle is mixing levels; the
arithmetic gets a name.

## 4. Readability

### 4.1 Names

- Names say what a thing **is** or **does**, in full words: `visible_rows`, not
  `vr`; `hit_test`, not `ht`. Short names are fine for a short scope (`i`, `x`,
  `rc` in a ten-line loop) and for Win32 names kept as is (`hwnd`, `lparam`).
- Booleans read as a question: `is_visible`, `has_focus`, `can_paste`.
- One word per concept across the repository: don't call the same thing
  `folder` in one file and `directory` in the next.
- A name that no longer matches what the code does is renamed, not explained
  by a comment.

### 4.2 No magic numbers

A number whose meaning is not obvious gets a named constant with a comment
giving its unit and its source: `const HOVER_DELAY_MS: u32 = 400; // matches
Explorer`. `0`, `1`, `2`, and pixel offsets explained right beside them, are fine.

### 4.3 Comments say why

- The code says *what*. A comment says what the code cannot say: **why**, the
  constraint behind it, the Windows oddity it works around, the alternative
  that was tried and failed.
- No comment that repeats the code (`// increment i`).
- No comment that has gone stale: a comment that contradicts the code is worse
  than none.
- A deliberate simplification, or a behaviour of the GUIPro original that was
  dropped, is noted in place (see `CLAUDE.md`, *Porting from GUIPro*).
- A workaround for a Windows behaviour says what happens without it.
- A `TODO` says what is missing and, if known, where it is planned
  (`// TODO(roadmap phase 5): …`). No bare `TODO`.
- No commented-out code: git remembers it.

```rust
// Bad: says what the code already says
// Post the message to the window.
PostMessageW(hwnd, WM_MIN_HOVER, ..);

// Good: says why
// Deferred to the message loop: the hook must return within 300 ms or
// Windows silently removes it, and painting the overlay can take longer.
PostMessageW(hwnd, WM_MIN_HOVER, ..);
```

### 4.4 Documentation

- Every module starts with a `//!` comment: what it is for, and for a folder
  module, how its files divide the work.
- Every `pub` item has a `///` comment. `pub(crate)` and private items have one
  when the name alone does not say enough.
- A function that can fail documents `# Errors`; one that can panic, `# Panics`;
  an `unsafe fn`, `# Safety`.
- An `unsafe { }` block has a `// SAFETY:` comment when its soundness depends
  on something the call does not show: a raw pointer or `from_raw_parts`, a
  buffer size, a lifetime, a callback, a handle another program owns. One
  comment can cover a group of calls. A plain Win32 call on handles we own
  (`DeleteDC(dc)`) needs none: the comment would only repeat the code (4.3).

### 4.5 Errors and panics

- Library code returns errors; it does not `unwrap()`. `expect("…")` is
  allowed where a failure is a bug, and its message says which invariant broke.
- Code reachable from a low-level hook never panics (see 6.2).
- An error is not silently dropped (`let _ = …`, `.ok();`) unless a comment
  says why ignoring it is right. Exception: the result of a release call
  (`Delete*`, `Close*`, `Release*`, `Unhook*`) during cleanup, which nobody
  could act on.

### 4.6 The `windows` crate and COM

Conventions the code already follows; look for the precedent before writing a
new pattern.

- **Error codes**: compare with `ERROR_X.to_hresult()` (`core/src/window.rs`,
  `y-plore/src/model/complete.rs`). No hand-built `HRESULT`.
- **Locks**: a `Mutex` is never `.lock().unwrap()`. Either `if let Ok(…)` /
  `.map_or(…)` where a missed update is harmless (`listing/lister.rs`), or
  `.unwrap_or_else(|p| p.into_inner())` where the data stays usable
  (`folders.rs`).
- **`#[implement]` objects must be `Send + Sync`** (`windows` 0.101). Hold
  plain data: handles as `isize` (`y-coustic/src/audio/watch.rs`), shared
  state as `Arc<Mutex<…>>` (`shell/fileops.rs`, `shell/dragdrop.rs`), never
  `Rc` / `RefCell`.
- **`unsafe impl Send/Sync`** is the last resort, for a type that really stays
  on one thread (a handle, `shell/treewatch.rs`; UI Automation providers with
  `UseComThreading`, `ui/ownlist/access.rs`). Each impl has a `SAFETY` comment
  saying why the type cannot cross threads.
- **`BSTR`** has no `Display`: use `String::from_utf16_lossy(&bstr)`.
- After a `windows` upgrade, do not invent a replacement for a removed API:
  grep the workspace for how the other crates already do it.

### 4.7 A fixed value is kept in the form it is used

A value known at compile time (a class name, a table, a message, a limit) is
stored once, **in the form the code needs**, not converted or rebuilt at every
use. `String::from_utf16_lossy(&buf) == "tooltips_class32"` converts the
buffer on each call; comparing the buffer with a
`const TOOLTIP_CLASS: [u16; 16]` converts nothing. The same goes for a `Vec`
or a `format!` that always produces the same thing, a regex compiled in a
loop, a `to_string()` made only to compare.

- Prefer a `const` / `static` (built by a `const fn` or `w!` when needed) to a
  conversion at the call site.
- On a hot path this is a requirement: the per-event code of a hook, the
  per-frame code of an overlay and the per-row code of a list do not
  allocate or convert (6.2 for hooks).

*Why*: the conversion is small, but it runs thousands of times, it can hide
an allocation, and it makes the reader wonder whether the two forms match.

## 5. Design

### 5.1 No duplication

The same logic written twice is written once, with a name. Signs: two
functions that differ by a constant, copy-pasted blocks with one line changed,
the same `match` on the same `enum` in several places.

Not everything that looks alike is duplication: two pieces of code that happen
to be similar today but change for different reasons stay apart.

### 5.2 Shared code goes to the shared crates

When two apps solve the same problem (reading a setting, drawing a panel,
registering a hotkey), the solution belongs in `y-core` (Win32 plumbing) or
`ui-kit` (the config apps' UI), and each app uses it. An app that reimplements
what a shared crate already offers is a finding.

### 5.3 Types say what is valid

- A value with a few possible states is an `enum`, not a `bool` pair or an
  integer code. Two `bool` fields that must never both be true are one `enum`.
- A value with units or meaning gets a small type or at least a clear name
  (`dips: i32` vs `pixels: i32`) when mixing them would be a bug.
- `Option` means "may be absent", not "not computed yet" mixed with "absent".

*Why*: a state that cannot be written cannot be a bug.

### 5.4 State has an owner

- A `struct` holds one coherent piece of state. A `struct` with dozens of
  unrelated fields (the app's "everything" struct) is split into parts that
  each own a concern, the app keeping them side by side.
- A piece of state is stored once. A value that can be computed from others
  is computed, or, if cached, the cache says what invalidates it.

### 5.5 No dead code

Functions, fields, variants and settings that nothing uses are removed; git
remembers them. `#[allow(dead_code)]` needs a reason (`// used by the
y-plore-config build`).

## 6. Architecture rules

These are already stated in `CLAUDE.md` and the READMEs; they are repeated
here so an analysis has them in one place.

- **6.1** `unsafe` and Win32 plumbing live in `y-core` or in a crate's own thin
  wrapper module (e.g. `y-snap/src/mouse.rs`). Application code is a plain
  `match` on messages and typed actions.
- **6.2** Low-level hook procedures (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`) do not
  allocate, take a lock, create windows or do GDI work; their state is in a
  `thread_local!`. Anything expensive is posted as a `WM_APP` message.
- **6.3** No cross-process call (`SendMessage` to another process, …) from
  inside a hook.
- **6.4** `ui-kit` never imports an app's `Msg`. Dependencies go app → kit,
  never back.
- **6.5** The `windows` crate features are listed once, in the root
  `Cargo.toml`.
- **6.6** Config loading: a malformed document aborts with a line number;
  anything recognized-but-wrong is a warning and the rest loads.
- **6.7** One version, in `[workspace.package]`, changed by
  `scripts/bump-version.ps1`.
- **6.8** y-plore: nothing opens a file to show it, and the UI thread never
  touches the disk.

## 7. Analyzing and cleaning code

The rules above are applied to existing code in two separate stages:
**analysis** writes down what to improve, **cleaning** changes the code. The
analysis is read and accepted by the user before any cleaning starts.

### 7.1 Scope

One analysis covers one crate, or one folder of a large crate (`y-plore/src/ui`).
Proposed order, from the most shared code to the apps: `core`, `ui-kit`,
`y-snap`, `y-pop`, `y-coustic`, `y-plore`, then the config apps.

### 7.2 Analysis

Three passes, from the outside in:

1. **Map.** List the files with their size (code / tests), the `mod.rs` files
   and what they hold, the dependencies between modules. This finds the 2.x
   findings and shows where the big problems are, before reading any detail.
2. **Read.** File by file, the largest and most changed first, with the
   [checklist](#review-checklist): functions (3.x), readability (4.x),
   design (5.x), architecture (6.x).
3. **Across.** Compare with the other crates: the same problem solved twice
   (5.1, 5.2), the same concept named differently (4.1).

The result is a file `<crate>/docs/code-review-YYYY-MM-DD.md`:

```markdown
# y-pop — code review, 2026-12-08

## Summary
Three to five lines: the state of the crate, the main problems, the
proposed order.

## Findings

### F1. search/state.rs mixes the query state and the result ranking (2.3, 2.4)
- **Where**: y-pop/src/search/state.rs (1,474 lines of code, 2,131 of tests)
- **What**: …what is wrong, with line numbers…
- **Proposal**: move ranking to search/rank.rs, tests to search/state/tests.rs
- **Effort**: S / M / L   **Risk**: low / medium / high
- **Decision**: (left for the user: yes / no / later)
```

A finding cites the rules it breaks and states what is wrong in this code, not
only the rule's name. It proposes a change, but says so when it needs the
user's choice.

### 7.3 Order of the findings

1. **Risky for behaviour**: architecture rules (6.x), silently dropped errors
   (4.5), states the types allow but should not (5.3).
2. **Structure**: `mod.rs` maps, file splits, tests out (2.x). They are mostly
   moves; do them before detailed work, so that work lands in the right file.
3. **Design**: duplication, shared code, state ownership (5.x).
4. **Detail**: long functions, names, comments, docs (3.x, 4.x).

### 7.4 Cleaning

- **Refactoring only**: no change in behaviour. A bug found on the way is
  written down as a separate finding, not fixed in the same step.
- **One finding per step**, small enough to review in one sitting. A move
  (file split, tests out) is its own step, never mixed with edits to the
  moved code, so the diff shows it as a move.
- **Tests pass and `cargo clippy` is clean** after each step.
- The finding's line in the review file gets its outcome: done, dropped, or
  changed (and why).

### 7.5 Tools that help

They measure; the judgement stays human.

- A small measuring script for pass 1 (file sizes without tests, `mod.rs`
  content, test module sizes) is worth writing once the first analysis shows
  which numbers are needed.
- Clippy lints that match some rules: `too_many_lines` (3.1),
  `too_many_arguments` (3.2), `excessive_nesting` (3.3), `missing_errors_doc`,
  `missing_panics_doc`, `missing_safety_doc`, `undocumented_unsafe_blocks`
  (4.4). They can be run on demand during an analysis
  (`cargo clippy -p <crate> -- -W clippy::too_many_lines`) without being
  turned on for the whole workspace.

## Exceptions

An exception is written where it happens, with its reason:

```rust
#[allow(clippy::too_many_lines)] // flat dispatch on Msg, one arm per message
fn update(&mut self, msg: Msg) { … }
```

A file over the size limit says why in its `//!` comment. No silent
exceptions.

## Review checklist

When reading a file, during an analysis or a review of a change:

- [ ] Does each file have one topic, and does its name say which? (2.3)
- [ ] Is every `mod.rs` a table of contents, and every `foo.rs` code? (2.1, 2.2)
- [ ] Are large tests in `tests.rs`? (2.5)
- [ ] Does each module use the others through their exports? (2.7)
- [ ] Can each long function be cut into named steps? One level of detail? (3.x)
- [ ] Do names say what things are? Is one concept called by one word? (4.1)
- [ ] Do comments say *why*? Any that repeat the code or have gone stale? (4.3)
- [ ] Are simplifications and Windows workarounds explained in place? (4.3)
- [ ] Does every `unsafe` block that needs one have a `// SAFETY:`? (4.4)
- [ ] Is any error dropped without a reason? (4.5)
- [ ] Is a fixed value converted or rebuilt at each use, above all on a hot
      path? (4.7)
- [ ] Is the same logic written twice, here or in another crate? (5.1, 5.2)
- [ ] Can the types hold a state that should be impossible? (5.3)
- [ ] Does each struct own one concern? Is any state stored twice? (5.4)
- [ ] Anything unused? (5.5)
- [ ] Do hook procedures stay free of allocation, locks and cross-process
      calls? (6.2, 6.3)

## Where the code stands (2026-12-05)

First measurements, before any analysis:

- Largest files: `y-pop/src/search/state.rs` 3,605 lines (2,131 of them tests),
  `y-coustic/src/config.rs` 2,572 (883), `y-pop/src/search_window.rs` 2,284.
- `mod.rs` files holding most of their module's code: `y-plore/src/ui/sidebar`
  (2,216), `tree` (1,756), `ui/frame` (1,567), `ui/ownlist` (1,459),
  `ui/navbar` (1,314), `listing` (1,201).
- About 110 functions over 100 lines (rough count).
- One sibling test file: `y-pop-config/src/menu_tests.rs`.

## Decisions

Decided 2026-12-05:

- file size 800 lines (consider splitting) / 1,500 (must split), tests excluded;
- `mod.rs` holds at most 100 lines besides `mod`/`use`;
- `mod.rs` or `foo.rs` according to the file's role (2.1);
- tests move to `foo/tests.rs` past 200 lines;
- functions: at most 100 lines and 7 arguments;
- doc comments on every `pub` item, elsewhere when the name is not enough;
- the rules are used to analyze code and clean it crate by crate (section 7);
  tools only help measure.
- a fixed value is stored in the form it is used, not converted at each use
  (4.7, added 2026-12-06 after y-snap F1);
- `// SAFETY:` only where soundness is not obvious, release calls may be
  ignored without a comment (amended after the core review).
