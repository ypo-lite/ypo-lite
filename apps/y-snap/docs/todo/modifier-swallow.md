# Alt/Win swallowing: what is left

What is built (scoped keyboard hook firing at the real key-up, the foreground
recovery net, the mouse-hook watchdog): [`../design/modifier-swallow.md`](../design/modifier-swallow.md).

## Deferred activation (click versus drag)

A usability gap independent of Alt/Win, from PowerToys' click-versus-drag
threshold ([`../design/powertoys-grabandmove-analysis.md`](../design/powertoys-grabandmove-analysis.md) §4):
a configured gesture activates the instant the button goes down, with no way to
tell a click from the start of a drag. Gate activation on
`GetSystemMetrics(SM_CXDRAG/SM_CYDRAG)` and replay a swallowed press as an
ordinary click if the threshold is never crossed. A bigger change to `Gesture`'s
state machine than anything built, touching every gesture, not only the
Alt/Win-modified ones; a piece of work of its own.

## If the scoped hook proves not enough

Escalate to PowerToys' absorb-on-keydown design **in full**, not piecemeal:

* the keyboard hook becomes permanent (installed whenever any configured gesture
  uses Alt/Win, not scoped to "while a gesture is active");
* every plain Alt/Win keydown is swallowed and its identity stashed, gated the way
  PowerToys gates it (no other modifier or ordinary key already held, not
  suppressed by an exclusion list), otherwise every keystroke on the machine pays
  a hook round-trip for a feature only relevant during a drag;
* at key-up, replay (nothing consumed it) or drop for good (a gesture did): never
  disguise-and-let-through;
* only with the foreground recovery net in place (it is), since a permanently armed
  absorb state is exactly what the elevated-focus gap can strand.

This was the direct cause of a regression when tried without PowerToys'
surrounding machinery (deferred activation, held-key tracking, the `WinEventHook`
net). The scoped design has not needed it yet.
