# Y-View-config: plan

The settings app for Y-View, on the stack of the other config apps
(`windows-reactor`, `ui-kit`, `y_core`), following
[`docs/design/config-apps.md`](../../../../docs/design/config-apps.md) and
copying `y-coustic-config`, except where said below. Y-View's release waits on it
(decided 2026-12-20). What Y-View does: `apps/y-view/docs/design/spec.md`.

Status: ⬜ todo · 🔨 in progress · ✅ done · 👁 done, verify live.
**Where we are:** all phases built 2026-12-20. Left: the user's live pass
(`../todo/live-checks.md`).

## What the editor has to cover

All of `y-view.xml`. No mockup: every screen is a form, or the table of keys.

| Screen | Edits | Notes |
| --- | --- | --- |
| General | `<window>` `background`, `status-bar`, `open`, `tabs`; `<folder>` `confirm-delete` | also *Open folder* and *Edit XML…* |
| Browser | `<window>` `sidebar`, `sidebar-view`, `sidebar-width`; `<folder>` `show`, `hidden`, `names`, `sort`, `order`; `<mouse>` `double-click`, `middle-click` | `names` has three values: automatic, yes, no |
| Picture | `<picture>` `transparency`, `enlarge`, `zoom`, `zoom-stops`; `<window>` `strip`, `strip-side` | the zoom stops are one text box, checked as typed, with *Default* |
| Memory | `<folder>` `ahead`; `<picture>` `bits`, `underlay` | each choice says what it costs, in words; figures only where they were measured |
| Mouse | `<mouse>` `wheel`, `ctrl-wheel`, `shift-wheel` | |
| Keys | `<keys>` | every action with its keys, a filter, *Default* per row, clashes marked; after `y-plore-config/src/keys_view.rs` |

## Decisions

1. **Save writes only what was edited** (the user, 2026-12-20). The editor
   compares its settings with those it loaded and changes those values in the
   file's text, as Y-View does for a choice made in its menu (`config/edit.rs`).
   Comments, layout and unknown content stay byte for byte, and a value Y-View
   wrote meanwhile is kept unless the same one was edited here. There is no
   `Kept` and no full writer: this is where the recipe is not followed.
   `<keys>` is replaced as one block when a key was edited; **comments inside it
   are lost then**, and the Keys screen says so.
2. **The Keys screen is in the first version** (the user, 2026-12-20).
3. **Reload by message, not by watching the file**: watching would cost every
   Y-View a thread. `y_view::ipc` registers one message and broadcasts it, so
   every open window reads the file again. Y-View is often not running: the
   status then says the settings apply when it is next opened.
4. **A change that applies to what is on screen does so at once** (background,
   strip, sidebar, what is listed, sort, memory, keys, wheel). `tabs` and `open`
   apply to what is opened next.
5. **Safe save**, for the editor and for Y-View's own writes: a temporary file
   renamed over the original; the editor keeps `y-view.xml.bak` from before its
   first save of a run.
6. **A malformed file** is shown with its line and is never written.
7. In Y-View the menu's entry becomes **Settings…**: it starts
   `y-view-config.exe` from next to `y-view.exe`, else opens the XML as today.

## Phases

| | Delivers | Status |
| --- | --- | --- |
| 1.1 | `Config: Clone`; `config::SIDEBAR_WIDTH`, `zoom::LIMITS`, `config::percents`, `config::read` | ✅ |
| 1.2 | `config/edit.rs`: remove an attribute (`names` automatic); replace the `<keys>` block; cope with `'single quotes'`, spaces around `=`, a repeated element; escape values | ✅ |
| 1.3 | `config::save_changes(path, loaded, edited, backup)` (`config/write.rs`; temp, rename, `.bak`); Y-View's own writes go the same way | ✅ |
| 1.4 | Golden tests: the shipped file, every setting changed → loads with no warnings and equal values, comments intact; no change → identical bytes | ✅ |
| 2.1 | `y_view::ipc` (`CLASS`, `CONFIG_EXE`, `CONFIG_INSTANCE`, `CONFIG_TITLE`, reload message) | ✅ |
| 2.2 | Y-View reads the file again on the message and applies it (decision 4); a broken file keeps the settings in use and says why (`ui/settings.rs`) | 👁 |
| 2.3 | *All settings…* (decision 7; so named, being under the menu's *Settings*) | 👁 |
| 3 | The crate and its shell: navigation, banner, Save, Reload, `.ini` for the last screen; screens as placeholders; tests (`src/tests.rs`). **As built:** Undo comes with the first destructive edit (phase 4); `dirty` is the settings differing from those loaded | 👁 |
| 4 | General, Browser, Picture, Memory, Mouse (`simple.rs`, edits in `edit.rs`); Undo after *Default* zoom sizes | 👁 |
| 5 | Keys | 👁 |
| 6 | Problem markers, keyboard paths, README, user manual, `development.md`, `todo/live-checks.md`, the live pass. **As built:** no marker beyond the zoom box, key clashes and the banner, controls making no other wrong value; every action is a real control | 👁 |

## Changes outside the new crate

- `apps/y-view`: `config.rs`, `config/edit.rs`, new `ipc.rs`, the reload, the
  menu entry.
- Root `Cargo.toml`: the new member.
- Not listed yet: `installer/`, `scripts/release.ps1`, winget. They belong to
  Y-View's release step.

## Risks

- **Changing text in place** has to hold for files edited by hand: phase 1.2
  and its tests come first.
- **Applying a reload** touches most of the window's state (phase 2.2). The
  menu commands already apply each value; the reload goes through the same
  functions rather than setting fields.
- `windows-reactor` has no key events: keys are picked, not typed (`key_picker`).
