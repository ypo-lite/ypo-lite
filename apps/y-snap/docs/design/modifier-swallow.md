# Alt and Win after a drag: keeping the shell out

Releasing `Alt` or `Win` alone opens the window's system menu or the Start menu.
After an `Alt`/`Win` drag, resize or mouse shortcut that must not happen. The two
research notes behind the design: [`altsnap-hooks-analysis.md`](altsnap-hooks-analysis.md)
and [`powertoys-grabandmove-analysis.md`](powertoys-grabandmove-analysis.md).
What is not built: [`../todo/modifier-swallow.md`](../todo/modifier-swallow.md).

## What matters

1. **Timing, not the filler key.** AltSnap and HulK use different filler keys with
   different flags and both work; y-snap tried several combinations fired at
   mouse-button time and none worked. What both references do is fire the
   correction **synchronously inside the keyboard-hook callback that observes the
   modifier's real key-up**, immediately before letting that key-up continue.
2. **The keyboard hook must outlive the mouse gesture**: the user may release
   `Alt` seconds after the mouse button, so nothing keyed off `WM_LBUTTONUP` can
   be there at the moment that matters.

## As built

* **`y_core::modifier_guard`** (`crates/core/src/modifier_guard.rs`): a
  `WH_KEYBOARD_LL` hook **armed** (`arm(modifiers)`) at the start of an
  Alt/Win-modified gesture or mouse shortcut and installed only while something is
  armed, not for the process's lifetime. On the real key-up of the armed family
  (`VK_LMENU`/`VK_RMENU`/`VK_MENU`, `VK_LWIN`/`VK_RWIN`; `vkCode` reports the
  side-specific code) it calls `absorb_modifier_tap()` and then **always**
  `CallNextHookEx`: it never swallows the real key-up, which would leave every
  application thinking the key is still held (the bug of the first attempt).
* **`y_core::keyboard::absorb_modifier_tap`** injects one filler tap (Right Shift,
  HulK's choice), called from exactly one place. It is also what gives the
  foreground to the action overlay after a mouse shortcut
  ([`mouse-shortcuts.md`](mouse-shortcuts.md)).
* **Recovery net** (`keyboard::watch_foreground`, `SetWinEventHook(
  EVENT_SYSTEM_FOREGROUND)`, ported from PowerToys): `WH_KEYBOARD_LL` can lose a
  key-up outright when focus crosses an elevation boundary while the key is held.
  On every foreground switch `modifier_guard` reconciles its armed bits against
  `GetAsyncKeyState` and force-clears (and uninstalls) what the hook missed. One
  event per foreground switch, nothing per keystroke.
* **Mouse-hook watchdog** (separate bug, same root cause: Windows silently drops a
  low-level hook that misses `LowLevelHooksTimeout`; it showed as "the drag
  continues after mouse-up"). `REHOOK_TIMER_ID`, five seconds, runs
  `MouseHook::check_liveness`: `GetCursorPos` against the last point the hook
  recorded, reinstalling the hook if the pointer moved without a `WM_MOUSEMOVE`.
  Chosen over a per-move `GetAsyncKeyState` self-heal, which raced right after
  activation and did not cover the loss of the hook itself.
* The experimental scaffolding of the first attempts (`WM_ABSORB_MODIFIER`,
  `absorb_modifier_tap_held`, `type_test_string`) was deleted.
