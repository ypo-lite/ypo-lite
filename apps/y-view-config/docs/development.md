# Y-View-config: development

How the settings app is built. To use it, see the [user manual](user-manual.md);
what was decided and why is in [`design/plan.md`](design/plan.md); what to look at
in a real window is in [`todo/`](todo/). Read
[`crates/ui-kit/docs/ui-toolkit.md`](../../../crates/ui-kit/docs/ui-toolkit.md)
before adding or changing a screen.

```sh
cargo run -p y-view-config      # the app, on the real y-view.xml
cargo test -p y-view-config     # the screens' logic, no window needed
```

## Where things are

| File | Role |
| --- | --- |
| `src/main.rs` | `ConfigApp` (the settings as loaded and as edited, the page-local state), `Msg`, `update`, the shell: navigation, banner, the bar (Save, Reload, Undo) |
| `src/edit.rs` | every edit the screens make, as plain data (`Edit`) and one function (`apply`); an unchanged value is not an edit |
| `src/simple.rs` | General, Browser, Picture, Memory, Mouse: a function per section |
| `src/keys_view.rs` | Keys: what is listed, and the dialog that chooses a key (a draft until OK) |
| `src/keys.rs` | what an edit does to `<keys>`: a key is taken from the action that had it, an entry equal to the defaults is dropped |
| `src/prefs.rs` | the last screen, in `y-view-config.ini` next to the XML |

Everything that is not window code is in the `y-view` library: reading and writing
the file (`config`), the actions, their names, titles and default keys
(`command`), and the ipc names with the reload message (`ipc`).

## How a save works

The app keeps the settings as loaded beside those being edited.
`config::save_changes` writes the difference into the file's text, through a
temporary file renamed over it, then `ipc::request_reload` tells every open
Y-View, which reads the file again (`y-view/src/ui/settings.rs`). The app then
reads it back too.

So there is no full writer of `y-view.xml`, and no kept copy of comments: what is
not edited is never rewritten.

## Adding a setting

1. Read it in `y_view::config`, with its default.
2. Add it to `attributes` in `config/write.rs`: it takes the settings apart field
   by field, so a new field does not compile without this.
3. Add an `Edit`, its arm in `apply`, and a control on a screen.
4. Describe it in the shipped `y-view.xml` and in the manual.

A new action needs its name and its title (`command/titles.rs`; the match is
exhaustive); the Keys screen then lists it.

## Problem markers

Controls cannot produce a value Y-View refuses, except two, marked where they are
typed or chosen: the zoom sizes (said under the box) and a key two actions have
(said on the action that goes without it). What else is wrong in the file is in
the banner.

## Limits found

- `windows-reactor` has no key events: keys are picked, not typed, and there is no
  Ctrl+S. Every action is a real control, so all are reached with Tab and used
  with Enter or Space.
