# y-snap — development

How y-snap is built. To use it, see the [user manual](user-manual.md) and the
[configuration reference](configuration.md). Building the workspace is on the
[main page](../../README.md#build-from-source).

```sh
cargo run -p y-snap      # debug run
cargo test -p y-snap
cargo test -p y-snap config::tests::the_default_configuration_is_valid  # one test
```

## Layout

| | |
| --- | --- |
| `main.rs` | the tray app: the message loop, hotkey registration, dispatch |
| `messages.rs` | every private window message and timer id, in one table (a test fails on a duplicate) |
| `tray_menu.rs` | the tray menus: the main one, and that of a hidden window's own icon |
| `settings_app.rs` | opening the settings app, or the configuration file |
| `hidden.rs` | the windows `iconize`/`traynize` hid: the registry, the tray icons, the purge |
| `about.rs` | the text of the *About* balloon, built to the balloon's size limit |
| `action.rs` | the action vocabulary, shared by hotkeys and the overlay |
| `config.rs` | `y-snap.xml`: the settings types, loading and saving, where the file lives; `config/read.rs` reads it, `config/write.rs` writes it |
| `ipc.rs` | what another process can ask of a running y-snap |
| `actions.rs` | action → Win32 call, in one place |
| `y_core::target` | choosing the window, and refusing the shell's (moved to `y-core`, shared with y-coustic) |
| `window.rs` | what gets done to a window, and how to undo it |
| `mouse/` | the low-level mouse hook: drag, resize (`gesture`), minimize-button hover (`hover`), mouse shortcuts (`shortcut`, a pure state machine) |
| `min_overlay.rs` | the minimize-button popup, and turning a click into an action |
| `overlay.rs` | the action overlay: tile grid, hover, click, key, focus-driven close |
| `finder.rs` | the mouse finder's player: one style around the pointer (or, with `all-monitors`, the map on each monitor), a timer only while it plays. Its submodules (`detect`, `input`, `overlay`) are in `finder/`, all in the library |
| `finder/overlay.rs` | its drawing: the seven shapes, and reading what is behind (backdrop brightness, auto colour) |
| `finder/capture.rs` | `Capturer`: a reusable copy of a screen region, for the shapes that read the backdrop |
| `finder/detect.rs` | taps and shakes recognised from key and move events, pure and tested |
| `finder/input.rs` | the hooks that feed it, and the message posted on a hit |
| `guard.rs` | when y-snap stays out of the way: confined pointer, full-screen window, excluded application |
| `config/finder.rs` | `<finder>`: styles, triggers, ranges, the writer |

`action`, `config`, `ipc`, `finder` (with its `detect`, `input` and `overlay`) are the `y_snap` library, so `y-snap-config` reads
and writes the same `Settings` without linking the message loop or the hooks. The
rest is the binary. Everything Win32 that is not specific to window management
(the hidden message window, the tray icon, menus, hotkey registration, the XML
reader, the overlay surface) is in [`y-core`](../../core/README.md).

## How it works

**The mouse hook.** Drag, resize, the minimize button and mouse shortcuts share
one `WH_MOUSE_LL` hook, installed on y-snap's own thread. HulK needed a DLL
injected into other processes for this; a low-level hook does not. Windows
silently removes a hook slower than `LowLevelHooksTimeout` (300 ms), so the hook
does no drawing or window moves itself: it posts them to the owner window. A
timer checks that the hook is still alive and reinstalls it if not. See the
module doc of `mouse/mod.rs`.

**Maximized windows and monitors.** With `allow-maximized` off, a press on a
maximized window starts a `Pinned` gesture (`mouse/gesture.rs`): claimed, with the
modifier guard armed, but the window does not follow. A pinned drag only watches
`handle_at(pt)` (a bare `MonitorFromPoint`, hook-safe) and, when the monitor
changes, posts `WM_GESTURE_MONITOR` with the point; the move runs on the message
loop (`apply_pending_monitor`, latest wins, a no-op if the window is already
there). `window::move_to_monitor` does the work for the four `monitor-*` actions
too. A maximized window is carried by `move_maximized`: `SetWindowPos` while still
maximized, then `SetWindowPlacement` to record where it restores to. It was chosen
by a probe over restore-then-maximize variants (B, C), which landed right but
showed the restore/maximize animation, and over a single placement call, which
failed. `rcNormalPosition` is in workspace coordinates, shifted by a taskbar on the
top or left, except for tool windows (what `hide-taskbar` makes). Design notes and
results: [`design/multi-monitor-plan.md`](design/multi-monitor-plan.md).

**The minimize button.** Its position is estimated from the window's frame and
the caption metrics (`mouse::hover::min_button_rect`), because hit-testing another
process's window from inside a low-level hook risks that same timeout. Detection
uses a looser rectangle, and one bounded check against the real window confirms
it before the popup shows.

**Choosing the window.** There is no Win32 flag meaning "not a real application
window", so `y_core::target` (`core/src/target.rs`) refuses the shell's windows by class name. Extend its
`BANISHED` list by observation, erring toward refusing.

**Virtual desktops.** Windows has no public interface for moving a window between
desktops. [`y-core`'s `virtual_desktop` module](../../core/src/virtual_desktop.rs)
wraps the undocumented COM interface and handles the differences between Windows
versions.

**Hidden windows.** A window is minimized, then hidden, so a maximized one comes
back maximized. A purge runs every five seconds, only while something is hidden.
If y-snap is killed, hidden windows stay hidden;
[`design/iconize-traynize-plan.md`](design/iconize-traynize-plan.md) describes the
opt-in cache file planned for that.

**The mouse finder.** Design notes and the live measurements are in
[`design/mouse-finder-plan.md`](design/mouse-finder-plan.md); the outline:

* *Detection is in the hooks, drawing is not.* Shakes are fed from the mouse hook
  that already runs (`finder::input::on_move`, a no-op unless a shake is declared);
  taps need a `WH_KEYBOARD_LL` hook of their own, installed only when a `<tap>`
  exists. Both are allocation- and lock-free (`thread_local!`, a fixed 320-sample
  ring), swallow nothing, ignore injected events, and post `WM_FINDER_TRIGGER`; the
  animation runs on the message loop. The keyboard hook has no watchdog yet.
* *No window, bitmap or timer exists while idle.* `finder::Player` creates its
  layered overlay when a style plays and destroys it when it ends. The surface is
  fixed to one monitor and DPI, so it is rebuilt when the pointer crosses to another.
* *Reading what is behind the effect* (auto colour, `negative`, `contrast`) is a
  `BitBlt` from the screen, which works because the overlay sets
  `WDA_EXCLUDEFROMCAPTURE`: it never sees itself.
* *The real cursor is never resized*: `SetSystemCursor` is global state a crash
  leaves behind, and applications that draw their own cursor ignore it.
* *The guard* (`guard.rs`) uses two signals, from a probe program (since removed) run
  against a game and a full-screen video: `GetClipCursor` smaller than the virtual
  screen (confined), and a foreground window covering the pointer's monitor with no
  `WS_CAPTION` and not the shell. `SHQueryUserNotificationState` was rejected (it
  said "busy" for a whole game and seconds after, and "app" for the Start menu) and
  so was "the cursor is hidden" (text fields flip it). A confined pointer is checked
  in the mouse hook at most every 250 ms (`guard::confined_cached`).
* *Tuning* is in physical pixels, from live use on one machine; `circle-speed` was
  never tuned. Detection thresholds are all settings, ranges in `config::finder::range`.
* *Test button.* `y-snap-config` plays an unsaved look through a second registered
  message, `ipc::finder_test_message`, whose two parameters carry the look
  (`ipc::pack_look`); y-snap checks the ranges, since any process can post it.

**Talking to the running app.** `y-snap-config` asks for a reload with a registered
window message broadcast to top-level windows, which is why y-snap's main window
is a hidden top-level window rather than a message-only one. See `ipc.rs`.

**Trying a finder look.** `cargo run -p y-snap --example finder_lab` plays the real
`finder::Player` from a console: take a style of `y-snap.xml` (`style <name>`,
`reload` after editing the file), change it (`set shape=monitor all-monitors=true`),
play it (empty line, or `in 3` to move the pointer first) and print the attributes to
paste back (`show`). `help` lists the commands. It plays looks only: taps, shakes and
`recall` are tried in the application.
