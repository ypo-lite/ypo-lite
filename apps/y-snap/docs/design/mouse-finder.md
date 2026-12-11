# Mouse finder

Helps the user find a lost pointer, mostly on several monitors: a short
animated indicator drawn around the cursor, started by an action (hotkey,
mouse shortcut, tray entry), by tapping a modifier, or by shaking the mouse.
This note is the design; the attributes are in the
[configuration reference](../configuration.md), the use in the
[user manual](../user-manual.md), and the code map in
[development](../development.md). Not built yet: [`../todo/finder.md`](../todo/finder.md),
[`../todo/finder-patterns.md`](../todo/finder-patterns.md).

Windows has "show location of pointer when I press CTRL" (`SPI_GETMOUSESONAR`).
The finder is meant to be more useful than that: it says **which monitor** the
pointer is on, can be summoned without a keyboard, and stays out of the way of
games. The overlap with the Windows feature is documented, not detected.

## Decisions

1. **The real cursor is never resized, nor copied.** Enlarging it means
   `SetSystemCursor` on every cursor role: global state a crash leaves behind,
   and applications that draw their own cursor ignore it. A 4× copy of the
   cursor was tried and dropped: cursors are 32×32 bitmaps (pixelated), and a
   text cursor is a monochrome AND/XOR image with no alpha to recover. The finder
   draws **its own shapes only**, centred on the pointer.
2. **Nothing exists while idle.** `finder::Player` creates its layered overlay
   when a style plays and destroys it when it ends; the only timer (`WM_TIMER` id
   4, 16 ms) runs while animating. The idle cost is the trigger detectors.
3. **Detection is in the hooks, drawing is not.** Detectors are allocation- and
   lock-free (`thread_local!`, fixed arrays) and post `WM_FINDER_TRIGGER`
   (`wParam` = style index); the animation runs on the message loop.
4. **Triggers are opt-in.** A trigger exists by being declared (`<tap>`,
   `<shake>`); there are no `enabled` flags. A double Ctrl collides with the
   Windows feature, and a shake can false-fire during fast window drags.
   With no style, `find-mouse` plays the `<finder>` look.
5. **Injected events are ignored** (`LLMHF_INJECTED`, `LLKHF_INJECTED`): the
   opposite of the mouse shortcuts, where remapped buttons from mouse software
   must count. Remote-control tools and macros must not start a beacon.
6. **A trigger during an animation restarts it** (one overlay, never two), after
   a cooldown so a continuing shake does not restart it forever.
7. **The finder never takes focus or input**: click-through, non-activating, and
   the keyboard hook swallows nothing.
8. **It lives in y-snap**, on the two hooks y-snap installs anyway. A standalone
   app is not worth a third hook installer.
9. **`find-mouse` is not `center-cursor`.** The latter warps the pointer to the
   middle of the target window; the finder only shows, unless `recall="center"`.

## Configuration model

`<finder>` holds the defaults every style inherits, a global `<exclude>` list and
named `<style>`s, each with its own triggers. The **look** (`shape`, `duration`,
`size`, `color`, `auto-color`, `dim`, `recall`, `all-monitors`) cascades:
`Look::default()` → `<finder>` → `<style>`. Everything is in `config/finder.rs`
(reader, writer that omits defaults, ranges in `config::finder::range`, tests).

* `<tap key side count hold gap>`: a modifier tapped 2 to 4 times.
* `<shake mod shapes window segment speed reversals dominance degrees
  circle-speed cooldown>`: the defaults depend on `mod`: no modifier, strict
  (3000 px/s, 3 reversals); any modifier held, relaxed (1200 px/s, 2 reversals),
  because holding Ctrl already says "I am looking for the pointer".
* Duplicates (same tap, same modifiers and shape, same style name, a second
  `default`) are warnings; the first wins. A `style="name"` on a `<hotkey>` or
  `<shortcut>` is stored as an index into `finder.styles` (a warning on any other
  action or an unknown name); `<finder>` is read before the bindings for that.
* Severity split as everywhere: a malformed document aborts, the rest warns.
* `auto-color` is its own attribute: the configured colour is the base that the
  automatic mode darkens or lightens.

## Detection (`finder/detect.rs`, `finder/input.rs`)

Pure and tested. The keyboard hook (`WH_KEYBOARD_LL`) exists only if a `<tap>`
is declared; shakes are fed from the mouse hook that already runs
(`finder::input::on_move`/`on_button`, a no-op without a `<shake>`). The keyboard
hook has no watchdog.

* **`Taps`**: each press held ≤ `hold` (default 200 ms), down-to-down ≤ `gap`
  (400 ms); any other key, mouse button, modifier or a different side resets;
  it fires on the release of the last tap, so a held key never fires;
  auto-repeat is ignored; a press older than 1 s with no release counts as a lost
  release (`STALE_MS`).
* **`Shakes`**: a fixed 320-sample ring, samples merged within 5 ms, judged at
  most every 10 ms. A reversal needs a segment of travel back; a smooth corner
  (< 120°) adds to the turning angle, a sharp one does not. Kinds:
  `horizontal` (≥ `reversals` on x and x travel ≥ `dominance` × y travel),
  `vertical` (its mirror, never seen to fire with a mouse) and `circle`
  (≥ `degrees` of smooth turning, with at most one sharp corner, and its own
  speed gate since a circle is slower than a shake). A `chaotic` kind was
  dropped: it blurred the others, and a scribble that is no kind does nothing.
  A button down clears the history; the modifier match is exact; each trigger
  has a cooldown.
* Tuned from live runs, **in physical pixels** (not DPI scaled): `window` 700 ms,
  `segment` 120 px, `speed` 3000 px/s, `reversals` 3, `dominance` 1.5,
  `degrees` 450, `cooldown` 1000 ms; relaxed profile 1200 px/s and 2 reversals.
  The speed gate is the main false-positive knob. `circle-speed` (1500 px/s) was
  never tuned.

## Drawing (`finder/overlay.rs`, `finder/capture.rs`, `finder.rs`)

Seven shapes: `beacon`, `halo`, `crosshair`, `spotlight`, `monitor` (border and
a map of every monitor), `negative`, `contrast`. `overlay.rs` is pure pixel code.

* **The surface is bound to one monitor and DPI**, so the player rebuilds it when
  the pointer changes monitor. A monitor-sized layered surface is about 33 MB at
  4K: acceptable for a one-second effect destroyed afterwards, not for anything
  persistent.
* **Reading what is behind** (`auto-color`, `negative`, `contrast`) is a `BitBlt`
  from the screen through `Capturer`, a reusable copy of a region built on
  `y_core::gdi` (the DIB is selected into the DC only for the length of a grab).
  It works because the overlay sets `WDA_EXCLUDEFROMCAPTURE`: it never sees
  itself. `auto-color` darkens the colour on a light backdrop and lightens it on
  a dark one, smoothed over a few frames; `contrast` paints a ring black or
  white pixel by pixel; `negative` shows the backdrop inverted, with a thin ring
  since a mid-grey inverts to itself.
* **Persistent shapes** (`halo`, `negative`, `contrast`) play 4× `duration`,
  capped at 10 s, with a 0.3 s fade in and out.
* **`recall="center"`** is applied in `main.rs::find_mouse`, so every way of
  playing a style gets it, after the guard: the pointer moves to the middle of
  `y_core::target::focused()` with `window::center_cursor` (the `center-cursor`
  code). With no such window the pointer stays. The Test button never moves it.
* **`all-monitors`** (shapes that honour it, `Shape::spreads`): `Spread` says what
  the other monitors show. `monitor` (`Spread::Map`) drops the pulsing border and
  gives every monitor a docked surface with just the map panel at that monitor's
  scale (`map_panel_size`). `spotlight` (`Spread::Glow`) keeps its spotlight on
  the pointer's monitor and gives each other monitor a strip along the side that
  faces the pointer (`glow_strip`, `glow_depth` ≈ 0.6 × radius, about 1 MB on
  2560×1440 instead of 14.7 MB), with a soft light centred on the nearest border
  point (`facing`), brighter and deeper the closer the pointer. The side changes
  only when another is clearly better (48 px + 10 %), so a pointer near the
  diagonal does not flicker. Other monitors are not dimmed: it would need a
  full-size surface, and the user may be working there.
* `cargo run -p y-snap --example finder_lab` plays a look live.

## The guard

See [`guard.md`](guard.md). In short: automatic triggers are quiet when the
pointer is confined, a full-screen window covers its monitor, or the foreground
process is excluded; an explicit `find-mouse` ignores the last two.

## The Test button

`y-snap-config` plays an unsaved look in the running y-snap through a second
registered message, `ipc::finder_test_message()`, broadcast like the reload one
(`y_core::single_instance::notify_running_instance_with`). The look travels in the
two message parameters (`ipc::pack_look`: shape, auto colour, dimming, duration,
size and `all-monitors` in `wParam`, the colour in `lParam`; `recall` is left
out). No shared memory, no pipe. y-snap plays it as `Style::new("test", look)`
through the same `Player`, past the guard. Any process can post the message, so
`ipc::unpack_look` refuses an unknown shape or a number outside the ranges the file
obeys (tested, with the round trip).

## The settings screen

`apps/y-snap-config/src/finder.rs`, a page after Mouse shortcuts: the guard
switch, the excluded applications (normalised as y-snap compares them: lower
case, no `.exe`), an editor for the default look, and a styles `Table` (name,
look, trigger summary, Default, delete, reorder) with an inline editor (look,
Test button, `<tap>` and `<shake>` cards with all the tuning values). Every
change is a pure function (`apply_look/tap/shake`, `add_style`, `delete_style`,
`add_exclude`, `style_problem`, `move_style`) that says whether it changed
anything. Reordering swaps styles and remaps the default and every binding's
`style` with them, because the file's order matters: the first style is the
default unless one says `default="true"`, and an earlier style wins a duplicate
trigger. A `find-mouse` hotkey or shortcut picks its style in the Target cell
(`finder::style_combo`).

## Probe results kept

Measured with throwaway probes (removed; in git history, the last in the commit
that added `examples/finder_probe.rs`), on a game (Unreal Engine) and a VLC
full-screen video:

| situation | confined | covers monitor | QUNS | cursor shown |
| --- | --- | --- | --- | --- |
| game in play | **true** | true | 2 (busy) | false |
| game in its menus | false | true | 2 | true |
| game just left (explorer) | false | false | 2 for ~3 s, then 5 | true |
| VLC full-screen video | false | **true** | 5 | true |
| VLC windowed / normal apps | false | false | 5 | true |
| Start menu / search | false | false | 7 (app) | true |

The Ctrl-tap probe showed that without limits "press, hold, press again"
counted, hence the hold and gap rules. A held shake run: 11 shakes fired, all
`horizontal`; the near misses were slow wiggles (1800–2900 px/s) that the speed
gate rightly refused.
