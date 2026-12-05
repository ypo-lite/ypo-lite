# Coding rules

> **Adopted 2026-12-05.** The decisions taken are listed at the end; change
> a rule by editing this file and noting why.

These rules apply to every crate of the workspace. They exist for one reason:
**the code is read, reviewed and changed by humans**, more often than it is
written. A rule that does not help the reader is not a rule here.

Each rule says *why* it exists and *how it is checked*: by `rustfmt`, by
`cargo clippy` (configured in the root `Cargo.toml` and `clippy.toml`), by
`scripts/check-rules` (house rules Clippy cannot express), or by review (the
checklist at the end).

A rule can be broken when following it would make the code harder to read.
Say so in place, with a comment or an `#[allow(...)]` carrying a reason (see
[Exceptions](#exceptions)).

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

*Checked by*: `scripts/check-rules`.

### 2.3 One topic per file

A file holds one main type with its methods, or one group of closely related
free functions. The file name says what that topic is: `tabs.rs`,
`search/layout.rs`. Avoid `utils.rs` and `helpers.rs`; name the helper by what it
helps with.

*Why*: a reader looking for something guesses the file from the name.

*Checked by*: review.

### 2.4 File size

| | Code lines (tests excluded) |
|---|---|
| Warning, consider splitting | **800** |
| Must split, or justify in the module doc | **1,500** |

"Code lines" count everything but blank lines, comments and the `tests` module.

How to split: by responsibility, not by cutting in half. Typical cuts:
drawing / input / state; parsing / validating / applying; one file per screen.

*Why*: past a certain size nobody reads the file as a whole any more; they
search inside it, and its structure is lost.

*Checked by*: `scripts/check-rules`.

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

*Checked by*: `scripts/check-rules` (size), review (names).

### 2.6 Visibility

Items are private by default. Use `pub(crate)` rather than `pub` for what only
the crate uses; `pub` is the library's interface and is documented.

*Checked by*: Clippy (`redundant_pub_crate` is noisy, so: review).

## 3. Functions

### 3.1 Size

At most **100 lines** in a body (Clippy's `too_many_lines`, default limit).

**Accepted exception**: a `match` that dispatches messages or actions to
one-line or short arms (the window procedure, `update(msg)`). It is long but
flat and reads like a table. It carries an `#[allow]` with that reason.

How to split: pull out a step that can be *named*. If the only name you
find is `part2`, the cut is wrong.

*Why*: past that size a reader can no longer hold the whole function in mind at
once.

### 3.2 Arguments

At most **7** arguments (Clippy's default). Past that, the arguments
that travel together become a `struct` (often they already exist as one).

*Checked by*: Clippy (`too_many_arguments`).

### 3.3 Nesting

At most **4** levels of indentation inside a function body. Prefer early
returns (`let Some(x) = … else { return };`, `?`) to `if` inside `if`.

*Checked by*: Clippy (`excessive_nesting`, configured in `clippy.toml`).

### 3.4 One job

A function does what its name says and nothing else. A function called
`load_config` does not also show a balloon; it returns the warnings and
lets the caller decide.

*Checked by*: review.

## 4. Readability

### 4.1 Names

- Names say what a thing **is** or **does**, in full words: `visible_rows`, not
  `vr`; `hit_test`, not `ht`. Short names are fine for a short scope (`i`, `x`,
  `rc` in a ten-line loop) and for Win32 names kept as is (`hwnd`, `lparam`).
- Booleans read as a question: `is_visible`, `has_focus`, `can_paste`.
- One word per concept across the repository: don't call the same thing
  `folder` in one file and `directory` in the next.

### 4.2 No magic numbers

A number whose meaning is not obvious gets a named constant with a comment
giving its unit and its source: `const HOVER_DELAY_MS: u32 = 400; // matches
Explorer`. `0`, `1`, `2`, and pixel offsets explained right beside them, are fine.

### 4.3 Comments say why

- The code says *what*. A comment says what the code cannot say: **why**, the
  constraint behind it, the Windows oddity it works around, the alternative
  that was tried and failed.
- No comment that repeats the code (`// increment i`).
- A deliberate simplification, or a behaviour of the GUIPro original that was
  dropped, is noted in place (see `CLAUDE.md`, *Porting from GUIPro*).
- A workaround for a Windows behaviour says what happens without it.
- A `TODO` says what is missing and, if known, where it is planned
  (`// TODO(roadmap phase 5): …`). No bare `TODO`.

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
- Every `unsafe { }` block has a `// SAFETY:` comment saying why it is sound.

*Checked by*: Clippy (`missing_errors_doc`, `missing_panics_doc`,
`missing_safety_doc`, `undocumented_unsafe_blocks`, `doc_markdown`), review.

### 4.5 Errors and panics

- Library code returns errors; it does not `unwrap()`. `expect("…")` is
  allowed where a failure is a bug, and its message says which invariant broke.
- Code reachable from a low-level hook never panics (see 5.2).

## 5. Architecture rules

These are already stated in `CLAUDE.md` and the READMEs; they are repeated
here so a review has them in one place.

1. **`unsafe` and Win32 plumbing live in `y-core`** or in a crate's own thin
   wrapper module (e.g. `y-snap/src/mouse.rs`). Application code is a plain
   `match` on messages and typed actions.
2. **Low-level hook procedures** (`WH_KEYBOARD_LL`, `WH_MOUSE_LL`) do not
   allocate, take a lock, create windows or do GDI work; their state is in a
   `thread_local!`. Anything expensive is posted as a `WM_APP` message.
3. **No cross-process call** (`SendMessage` to another process, …) from inside
   a hook.
4. **`ui-kit` never imports an app's `Msg`.** Dependencies go app → kit, never
   back.
5. **The `windows` crate features are listed once**, in the root `Cargo.toml`.
6. **Config loading**: a malformed document aborts with a line number; anything
   recognized-but-wrong is a warning and the rest loads.
7. **One version**, in `[workspace.package]`, changed by
   `scripts/bump-version.ps1`.

*Checked by*: review; rule 4 could be checked by `scripts/check-rules`.

## 6. What the tools check

### 6.1 Clippy

`[workspace.lints]` in the root `Cargo.toml`. They are warnings, and since
`clippy` must stay free of warnings, a warning is a failure. A crate takes
these lints by adding `[lints] workspace = true`, which it does only once it
passes them (see [Rollout](#rollout)):

```toml
[workspace.lints.clippy]
too_many_lines = "warn"
too_many_arguments = "warn"
excessive_nesting = "warn"
missing_errors_doc = "warn"
missing_panics_doc = "warn"
missing_safety_doc = "warn"
undocumented_unsafe_blocks = "warn"
doc_markdown = "warn"
```

No layout lint (`mod_module_files`, `self_named_module_files`): both layouts
are used on purpose (2.1), so `scripts/check-rules` checks it instead.

and `clippy.toml` (the other limits are Clippy's defaults):

```toml
excessive-nesting-threshold = 4
```

### 6.2 `scripts/check-rules`

A small script for what Clippy cannot express:

- `mod.rs` content (2.2),
- file size without tests (2.4),
- `tests` module size, and tests in sibling files (2.5),
- `ui-kit` importing from an app (5.4).

It prints one line per violation, with `file:line`, and passes files listed in
an allow list with a reason.

## Exceptions

An exception is written where it happens, with its reason:

```rust
#[allow(clippy::too_many_lines)] // flat dispatch on Msg, one arm per message
fn update(&mut self, msg: Msg) { … }
```

A file over the size limit says why in its `//!` comment. No silent
exceptions.

## Rollout

The rules apply to new code now. Existing code is brought in line **one crate
at a time**, so `cargo clippy` stays free of warnings at every step:

1. Add `[workspace.lints]`, `clippy.toml` and `scripts/check-rules`. No crate
   opts in yet, so nothing changes.
2. For one crate: run Clippy with the workspace lints and `scripts/check-rules`
   on it, fix what they report (split files, move tests out, turn oversized
   `mod.rs` into maps, document), then add `[lints] workspace = true` to its
   `Cargo.toml`.
3. Next crate. Proposed order, from the most shared code to the apps:
   `core`, `ui-kit`, `y-snap`, `y-pop`, `y-coustic`, `y-plore`, then the config
   apps and the placeholders.

The fixes in step 2 are refactors only: no change in behaviour, each crate's
tests pass before and after.

## Review checklist

When reviewing a file or a change:

- [ ] Does each file have one topic, and does its name say which?
- [ ] Is every `mod.rs` a table of contents?
- [ ] Are the tests in `tests.rs` if they are large?
- [ ] Can each long function be cut into named steps?
- [ ] Do names say what things are? Is one concept called by one word?
- [ ] Do comments say *why*? Any comment that only repeats the code?
- [ ] Are simplifications and Windows workarounds explained in place?
- [ ] Is every `unsafe` block justified with `// SAFETY:`?
- [ ] Do hook procedures stay free of allocation, locks and cross-process calls?
- [ ] Does the change keep `cargo clippy` and `scripts/check-rules` clean?

## Where the code stands (2026-12-05)

- Largest files: `y-pop/src/search/state.rs` 3,605 lines (2,131 of them tests),
  `y-coustic/src/config.rs` 2,572 (883), `y-pop/src/search_window.rs` 2,284.
- `mod.rs` files holding most of their module's code: `y-plore/src/ui/sidebar`
  (2,216), `tree` (1,756), `ui/frame` (1,567), `ui/ownlist` (1,459),
  `ui/navbar` (1,314), `listing` (1,201).
- About 110 functions over 100 lines (rough count).
- 19 `mod.rs` and 24 `foo.rs` + `foo/`; the `mod.rs` files above break 2.2.
- One sibling test file: `y-pop-config/src/menu_tests.rs`.

## Decisions

Decided 2026-12-05:

- file size 800 lines (warning) / 1,500 (must split), tests excluded;
- `mod.rs` holds at most 100 lines besides `mod`/`use`;
- `mod.rs` or `foo.rs` according to the file's role (2.1);
- tests move to `foo/tests.rs` past 200 lines;
- Clippy's default function limits (100 lines, 7 arguments);
- doc comments on every `pub` item, elsewhere when the name is not enough;
- lints as warnings, crates opted in one by one once clean.
