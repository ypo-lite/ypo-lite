# y-editor — code review, 2026-12-14

Scope: `crates/y-editor` and `apps/y-dit`, after steps 1–3 of the split.
`y-textedit` and `y-dit-config` were not reviewed. All of `y-editor` was
measured, linted and searched; the files of the window (`app/`), the menus,
the commands and the names were read; `config/`, the popups and the pure
modules were not read line by line. Nothing was found in `apps/y-dit`.

## Summary

No file is over the size limit (the largest, `contextmenu.rs`, has 721
lines of code), every module has its `//!`, no test module is too long. The
difficulty is elsewhere: one `App` of about 50 fields that 30 files add
methods to, and "who has the keys, who holds the mouse" spread over separate
flags, to which the host added a third participant (F1, F2). Line numbers are
those after `cargo fmt` (`0836f1b`).

Proposed order: F1, then F8, F6, F3, F11, F12, F16; then F2 and F10 before
step 4 if wanted.

## Findings

Risky for behaviour first, then structure, design, detail.

### F1. Bug: the clipboard list and the host's panel can both have the keys (5.3)
- **Where**: `app/input.rs:198-203`, `app/host_input.rs:75`
- **What**: a press on the host's panel sets `around.keys` and returns before
  `click_clipboard_panel`, which is what takes `clip.panel.keys` away. The
  host gets the typing while the clipboard list is still drawn as focused.
  Latent: it needs a host with a panel, so it cannot happen in Y-Dit.
- **Proposal**: clear `clip.panel.keys` in `press_host` (or let F2 remove the
  case).
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: `press_host` takes the keys from the list, for
  a press on the panel or on a host's tab (the tab had the same fault: its
  typing and keys stayed with the list). No test: it needs a window and a
  host.

### F2. Who has the keys and who holds the mouse are separate flags (5.3)
- **Where**: keys: `preview_focus`, `clip.panel.keys`, `around.keys`, "the
  active tab is the host's"; mouse: `host_holds`, `split.dragging`,
  `clip.panel.dragging`, the preview's and the editor's drags. Tested in
  `app/input.rs` (`on_key`, `on_char`, `on_mouse_move`, `on_button_down`,
  `on_button_up`), `app/paint.rs:80, 132-136`.
- **What**: the order of the `if`s decides the winner, and each place lists
  its own subset. `on_column_key`, for one, asks only about the preview.
  This is most of what makes the input code hard to follow.
- **Proposal**: an `enum Focus { Editor, Preview, Clipboard, HostPanel }` and
  an `enum Grab { Divider, ClipboardEdge, Preview, Editor, Host(..) }` owned
  by the window, with one place that changes each.
- **Effort**: L   **Risk**: medium (behaviour of every click and key; needs a
  live pass)
- **Decision**: yes. **Done** (`app/focus.rs`): `Focus { Document, Clipboard,
  HostPanel }` and `Option<Grab>`. Changed from the proposal: the editor or
  preview side stays in `preview_focus`, which is kept while a panel has the
  keys. The host's `Room::keys` became `Ask::FocusPanel`, `Ask::FocusText`
  and `Cx::has_keys`. `on_column_key` still asks only about the preview: a
  change of behaviour, not made here. Live pass to do.

### F3. Errors dropped without saying why (4.5)
- **Where**, the ones that matter:
  - `session.rs:182`: if the rename fails, the message still says the file was
    "kept as" the `.bad` one;
  - `app/clipboard.rs:84, 97`: the user asked not to keep the clipboard; if
    the removal fails its text stays on disk, silently;
  - `app/session.rs:305`: `view.reopen(encoding)`.
- **Also**, with no comment: `SetWindowPos` (`palette.rs:215-216`,
  `tablepicker.rs:86`, `zoompanel.rs:157`, `app/moving.rs:84`),
  `SetWindowSubclass` (`palette.rs:103`, `findbar.rs:420`; if it fails the box
  loses its keys), `remove_dir_all` (`transfer.rs:31, 67`),
  `session.rs:229`, `config/write.rs:162`.
- **Proposal**: fix the message of the first, a notice for the second, one
  line of reason for the rest. The first two change behaviour: their own
  steps.
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: the message is true when the rename fails; a
  clipboard list that cannot be removed is said in the status bar; so is a
  recent-files list that cannot be emptied (it used `let _` past the method
  that reports it). The others have their reason.

### F4. The menu's `Context` can hold contradictions (5.3)
- **Where**: `contextmenu.rs:65`, `app/menu.rs:107-160`
- **What**: about 22 fields. With `no_text` set, the text's flags mean
  nothing; `editing_context` fills `has_recent`, `several`, `no_text` and
  `host_off` with placeholders that `command_context` overwrites.
- **Proposal**: `text: Option<TextState>` for what needs a text, the rest
  beside it.
- **Effort**: M   **Risk**: low (`contextmenu` has tests)
- **Decision**: yes. **Done**: `Context { text: Option<TextState>, … }`, six
  fields, each filled once. `internal_clipboard` went beside the text: on a
  host's tab its tick now says the real state.

### F5. A host with more than 64 commands (5.3, 4.5)
- **Where**: `app/host.rs:239` (`1 << place`), `contextmenu.rs:147`
  (`checked_shl`)
- **What**: the limit is in a doc comment and in a test that the editor alone
  cannot make fail. Past it, a debug build panics and a release build marks
  the wrong command off.
- **Proposal**: ask `can_run` for the one command (a closure or a `Vec<u16>`
  of those that are off) instead of a mask.
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: `Context::host_off` is the list of the places
  that are off; the limit is gone, with its doc comments and its test.

### F6. `pub` everywhere in private modules (2.6, 4.4)
- **Where**: most modules under `src/` (`clipboard`, `contextmenu`, `findbar`,
  `palette`, `search`, `session`, `split`, `tablist`, `transfer`, …)
- **What**: since `y-editor` is a library, `pub` should mean "its interface".
  `-W unreachable_pub` reports hundreds of items. Among the real public items
  (`commands`, `config`, `app/host.rs`), many fields and variants have no
  `///`.
- **Proposal**: `pub(crate)` for the former (mechanical), then turn on
  `unreachable_pub` for the crate; document the latter.
- **Effort**: M   **Risk**: low
- **Decision**: yes. **Done**: `pub(crate)` by the lint's own fixes, both
  feature sets; the public items documented; `lib.rs` warns on
  `unreachable_pub` and `missing_docs`, so both stay so.

### F7. Not formatted with `rustfmt` (1)
- **Where**: the whole crate: `cargo fmt -p y-editor -- --check` reports 308
  places (`y-core` 42, `y-plore` 1).
- **What**: the rule says `rustfmt` with default settings.
- **Proposal**: either `cargo fmt -p y-editor -p y-dit` as one commit of its
  own, or, if the wider lines are wanted, a `rustfmt.toml` with `max_width`
  and the rule amended. **Your choice.**
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done** by the user (`0836f1b`, default settings, the
  whole workspace); clippy and the tests of the three crates pass.

### F8. Comments that are no longer true (4.3, 4.4)
- **Where**: `app.rs:1-10` (the module's map omits `bookmarks`, `clipboard`,
  `closing`, `content`, `host`, `host_input`, `instance`, `moving`, `named`,
  `recent`, `session`, `tables`); "Y-Dit" or "`y-dit.xml`" for "the editor" in
  about 30 places (`config*`, `instance.rs`, `ipc.rs`, `session.rs`,
  `identity.rs`, `app.rs:158`, …); `close_hidden_find` (says editor, also
  closes on a host's tab); `app/host.rs` (cites the steps of a plan).
- **Proposal**: rewrite them; keep "Y-Dit" only where Y-Dit is meant.
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: the module map of `app.rs` rewritten and the
  comments reworded; "Y-Dit" stays where Y-Dit is meant (examples, links to
  its design docs, the test identity).

### F9. The names of the application (5.1, 2.7, 4.1)
- **Where**: `names.rs:65-80`, `identity.rs`
- **What**: the test identity is a copy of Y-Dit's, and the library reads
  `apps/y-dit/rsc/y-dit.xml`. `names::Identity` and `identity.rs`
  (`y_core::frame::FrameIdentity`, message numbers) are two "identities".
- **Proposal**: a neutral test identity with its own default settings file in
  the crate, the check "Y-Dit's shipped file matches the defaults" moving to
  `y-dit`; rename `names::Identity` to `names::Names`.
- **Effort**: M   **Risk**: low
- **Decision**: yes. **Done**: `names::Names` (`y_dit::names::NAMES`); the
  tests here run under `test-editor`, whose settings are an empty root (no
  second file); the check of `y-dit.xml` is in `y-dit`. The `test-names`
  feature is gone: `y-dit-config`'s tests set `y-dit`'s names themselves.

### F10. `App` holds everything (5.4)
- **Where**: `app.rs:107`
- **What**: about 50 fields, visible to every file of `app/`. Some groups
  already travel together: zoom (4 fields), table picker and palette (both
  popups), host (`host`, `around`, `host_holds`, `host_under`), preview
  (`preview`, `preview_focus`, `menu_link`, `menu_picture`, `backdrop`,
  `split`), what another start asked (`asked`, `asked_line`).
- **Proposal**: one struct per group, one group per step. F2 takes out the
  input flags.
- **Effort**: L   **Risk**: medium
- **Decision**: yes. **Done**: `App` has 27 fields. Grouped: `host`, `reading`,
  `zoom`, `asked`, `quit`, `caret`, and `Popup` (a window and the area it was
  put over) for the zoom, the table's grid and the palette's card. Each group
  is next to the code that runs it. The methods still take `&mut self` of
  `App`: moving them onto the groups is not done.

### F11. Four openers of the same list card (5.1)
- **Where**: `app/palette.rs`, `app/recent.rs`, `app/named.rs`,
  `app/bookmarks.rs`
- **What**: each builds the same `Look` (`area`, `dpi`, `colors`, plus
  `toggle`, `cue`, `none`, `typed`) and the same `Row`s, and handles the
  result the same way.
- **Proposal**: `App::open_card(hwnd, list, toggle, cue, none, typed)` and a
  `Row::new(command, title)`.
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: `App::open_card(hwnd, list, Card)` in
  `app/palette.rs`, and `Row::new`.

### F12. Small repeated idioms (5.1)
- **Where / What**:
  - `let main = hwnd.0 as isize; window::defer(… window::focus …)`: 6 times
    (`input`, `menu` ×2, `find`, `tabs`, `clipboard`);
  - `documents.get_mut(active).and_then(Document::text_mut)`: about 25 times;
  - "is the point in this area", written in `host_input` and `reading`;
  - `with_host` and `with_host_tab` build the same `Cx`.
- **Proposal**: `focus_back(hwnd)`; `documents` and `active` in one struct with
  `active_text_mut()` (a method on `App` would borrow all of it);
  `Area::holds` in `y-textedit`; one `Cx` constructor.
- **Effort**: M   **Risk**: low
- **Decision**: yes. **Done**: `focus_later`, `Area::holds` in `y-textedit`
  and `Cx::new`. Changed: `text_at` / `text_at_mut` take the documents as
  arguments, in place of a struct holding `documents` and `active`, which
  belongs to F10.

### F13. A command is described in many places (5.1)
- **Where**: `commands.rs` (the enum, `NAMES`, `title`, the default keys),
  `contextmenu.rs` (`needs_text`, `allows`, the glyphs, `items`),
  `app/commands.rs` (`run_command`)
- **What**: adding one touches most of these, and nothing says when one is
  forgotten. `items` (the right-click menu) also decides "enabled" by itself,
  beside `allows`.
- **Proposal**: one row per command (name, group, label, needs a text), as
  `HostCommand` already is for the host's; `items` asks `allows`.
- **Effort**: M   **Risk**: medium (the names are what `<keys>` writes)
- **Decision**: yes. **Done**: `commands/table.rs` has a row a command (name,
  group, label, needs a text); `needs_text` and `title` read it; the right-click
  menu and the sub-menus ask `allows`. Names, codes and words compared before
  and after: the same. Lost: the compiler no longer asks for a new command's
  label. Found, not fixed: the app menu's other rows are always on (see F19).

### F14. The host's tabs have no user yet (5.5)
- **Where**: `HostTab`, `Content::Host`, `Ask::OpenTab`, `with_host_tab`,
  `Holds::Tab`, and their branches in `input`, `paint`, `session`, `files`
- **What**: built for Y-Code's diff view. Step 4 needs only the panel. None of
  it runs in Y-Dit and no test covers it; F1 shows what that lets through.
- **Proposal**: **your choice**: keep it, or take it out until the step that
  shows a diff (git keeps it).
- **Effort**: M   **Risk**: low
- **Decision**: **keep**: `y-code` is being prepared and needs them. What
  they cannot do yet is listed in the split plan; nothing to change now.

### F15. Where things are (2.3, 4.1)
- **Where**: `app/host.rs`; `src/` and `app/`
- **What**: `host.rs` is both the public interface (`Host`, `Cx`, `Ask`,
  `Mouse`) and the editor's side of it. Six names exist twice (`bookmarks`,
  `clipboard`, `instance`, `palette`, `recent`, `session`), pure logic in
  `src/`, window side in `app/`.
- **Proposal**: move the interface to `src/host.rs`, leaving the glue in
  `app/`. Leave the pairs as they are; have `app.rs`'s doc say the rule
  (with F8).
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: the interface is in `src/host.rs`, the window's
  side stays in `app/host.rs`; `app.rs`'s doc says the rule.

### F16. Long functions, mixed levels (3.1, 3.5)
- **Where**: `app.rs:338` `handle_message` (225 lines, 97 after the last
  review), `commands.rs:494` `title` (108), `app/input.rs:177`
  `on_button_down`, `app/paint.rs:115` `paint_to`
- **What**: `handle_message` is mostly flat, but Escape, the three mouse
  messages (9 relay calls) and `WM_CREATE` do the work in place. `paint_to`
  chooses themes in the middle of saying what is painted.
- **Proposal**: `on_escape`, `relay_tips`, `on_created`, and the results
  posted back (`WM_*_PICKED`, `WM_*_CLOSE`) in one `on_posted`; `paint_text`
  and `paint_panel_left` out of `paint_to`; `title` gets an `#[allow]` with
  its reason.
- **Effort**: M   **Risk**: low
- **Decision**: yes. **Done**: `on_created`, `relay_tips`, `on_escape`, the
  posted answers in `app/messages.rs`; `paint_text` and `paint_host_panel`;
  `press_text` out of `on_button_down`. `handle_message` and `title` are
  still over 100 lines, flat, and say so with an `#[allow]`.

### F17. Silent exceptions and bare numbers (3.2, 4.2, Exceptions)
- **Where**: `preview.rs:80`, `preview_none.rs:37`
  (`#[allow(clippy::too_many_arguments)]`, no reason);
  `app/clipboard.rs:75` (`2000.0`), `222` ("64 MB" written in the message),
  `479` (tooltip ids `10 + 4 * i`), `528` (3 rows a notch);
  `app.rs` timers numbered in two files, `RELEASE_TIMER` out of order.
- **Proposal**: a `struct` for what is painted with (8 arguments), named
  constants, the timer ids in one place.
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: `preview::Pane` for what the preview is painted
  with (no `allow` left); the timers are in `app/timers.rs`; the clipboard's
  numbers are named, and the message takes its "64 MB" from
  `y_textedit::COPY_MAX`, now public.

### F18. Names that do not say what the thing is (4.1)
- **Where**: `App`'s `finding`, `picking`, `keeping`, `around`, `clip`;
  `app/named.rs` (named sessions) beside `recent.rs`'s `fn named` (a path as
  a title); `app/reading.rs` (the preview); `app/tables.rs` beside
  `tablepicker.rs`
- **Proposal**: `search`, `cards`, `sessions`, `host_room`, `clipboard`;
  `app/named_sessions.rs`, `path_title`, `app/preview.rs`,
  `app/table_picker.rs`. Renames only.
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: fields `find`, `cards`, `sessions`, `clipboard`
  (`around` became `host.room` with F10), types `Cards`, `Sessions`,
  `Clipboard`; `app/named_sessions.rs`, `app/table_picker.rs`, `path_title`.
  Changed from the proposal: `app/reading.rs` is `app/preview_pane.rs`
  (`PreviewPane`), the crate having a `preview.rs` already.

### F19. The app menu turns on what cannot run (found while doing F13)
- **Where**: `contextmenu.rs`, `app_items` (`row(…, true)`)
- **What**: its *File*, *Search* and *Sessions* rows do not ask `allows`, as the
  palette does: the bookmarks' are on in the hex view, and *Save* or *Find*
  would be on in a host's tab. A change of behaviour, so not part of F13.
- **Proposal**: those rows ask `allows`.
- **Effort**: S   **Risk**: low
- **Decision**: yes. **Done**: every row of the app menu asks `allows`, with a
  test.
