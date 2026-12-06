//! Two keyboard tools shared by [`crate::hotkey`] and
//! [`crate::modifier_guard`]: cancelling the Start menu (or menu bar) that a
//! lone Win (or Alt) tap would open, and a watch on foreground switches that
//! repairs key state a hook missed.
//!
//! # The elevated-focus gap, and its recovery net
//!
//! A process without UIAccess cannot hook keystrokes destined for an
//! elevated application. If the user presses a key, focus then switches to an
//! elevated window *while the key is still held*, and the key is released
//! only after that switch, a low-level hook never sees the matching key-up at
//! all: not delayed, just gone. Anything that tracks state across a key-down
//! and a later key-up (the hotkey hook's own `Override::pressed`;
//! `modifier_guard`, armed at gesture start and waiting for the modifier's
//! real key-up) is exposed to being left stuck, waiting permanently for an
//! event that already happened and that nothing will ever deliver.
//!
//! [`watch_foreground`] is the recovery net PowerToys uses for exactly this
//! (`SetWinEventHook(EVENT_SYSTEM_FOREGROUND, ...)`): cheap (one event per
//! foreground switch, not per keystroke) and independent of the keyboard
//! hook entirely, since it doesn't rely on a key event to fire. A caller
//! registers a callback that reconciles its own tracked state against
//! `GetAsyncKeyState` (real hardware state, regardless of whether a message
//! ever arrived) every time the foreground window changes, and force-clears
//! whatever the keyboard hook missed.

use std::cell::RefCell;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_RSHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_FOREGROUND, GetMessageExtraInfo, WINEVENT_OUTOFCONTEXT,
};

/// Whether `key` is held, as the message being handled saw it: the state
/// follows the thread's own message queue, so it matches the event in hand
/// (`GetAsyncKeyState` is the hardware's, now).
pub fn is_down(key: VIRTUAL_KEY) -> bool {
    // SAFETY: no pointer.
    let state = unsafe { GetKeyState(i32::from(key.0)) };
    state < 0
}

/// Cancels the system gesture that fires when Alt or Win is pressed and
/// released with nothing else happening in between — the Start menu for Win,
/// the menu bar's keyboard focus for Alt.
///
/// Swallowing `Win+X` (or catching `Alt+X` before it reaches a window) leaves
/// the shell seeing a lone press-then-release of the modifier, which is
/// exactly that gesture. Injecting a keystroke the shell does not act on
/// breaks the pair. Right shift is a safe filler: no shell gesture is bound
/// to it, and it does not change the meaning of anything the user types next.
///
/// The same trick [`crate::hotkey`] uses for an overridden `Win+…` hotkey;
/// `y-snap`'s `modifier_guard` calls it too, for an Alt- or Win-modified drag
/// or resize, which has exactly the same problem the moment the modifier key
/// comes back up. In both cases the call has to land synchronously in the
/// keyboard-hook callback that observes the modifier's real key-up,
/// immediately before that key-up is allowed to continue down the chain —
/// not at some earlier or unrelated point (mouse-button time, in y-snap's
/// case). Timing, not the choice of filler key, is what makes this work.
///
/// This is HulK's own `key_press_code(VK_RSHIFT)`, reproduced call for call
/// rather than reasoned out from scratch: two separate `SendInput` calls, one
/// event each, both carrying `KEYEVENTF_EXTENDEDKEY`. All three details
/// looked like they should not matter and turned out to. `wScan` is `0`: it
/// is `wVk`, not the scan code, that identifies the key here, so nothing
/// reads it. `KEYEVENTF_EXTENDEDKEY` looks wrong for a Shift key — Right
/// Shift is not an `0xE0`-prefixed key on a real keyboard — but HulK sets it
/// for `VK_RSHIFT` regardless, and dropping it is what stopped this from
/// working during development. And two `SendInput` calls is not the same
/// thing as one call given both events: batching them (as a single call with
/// a two-element array, the documentation's own preferred form for a key
/// tap) was tried here first and did not cancel the tap either.
///
/// One filler, always: earlier revisions of this function varied the filler
/// by which modifier was being cancelled (a `Ctrl`-`[modifier]`-`Ctrl`
/// sandwich borrowed from AltSnap). That was two designs layered on top of
/// each other where either alone is known to work from a reference
/// implementation; this is the single one, HulK's.
pub fn absorb_modifier_tap() {
    let extra_info: usize = unsafe { GetMessageExtraInfo().0 as usize };

    let key = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VK_RSHIFT,
                wScan: 0,
                dwFlags: flags,
                time: 0,
                // The current message's own extra info, as HulK passes it.
                dwExtraInfo: extra_info,
            },
        },
    };

    // Two separate SendInput calls, not one batched call — see doc comment.
    unsafe {
        SendInput(
            &[key(KEYBD_EVENT_FLAGS(KEYEVENTF_EXTENDEDKEY.0))],
            size_of::<INPUT>() as i32,
        )
    };
    unsafe {
        SendInput(
            &[key(KEYBD_EVENT_FLAGS(
                KEYEVENTF_EXTENDEDKEY.0 | KEYEVENTF_KEYUP.0,
            ))],
            size_of::<INPUT>() as i32,
        )
    };
}

/// The `WinEventHook` recovery net — see this module's doc comment.
struct ForegroundWatch {
    hook: Option<HWINEVENTHOOK>,
    /// Every caller currently relying on the watch, run in registration
    /// order on each foreground switch. A `Vec` of plain function pointers
    /// rather than boxed closures: every reconciler so far reaches its own
    /// state through its own thread local, so there is nothing to capture.
    reconcilers: Vec<fn()>,
}

thread_local! {
    static FOREGROUND: RefCell<ForegroundWatch> = const {
        RefCell::new(ForegroundWatch {
            hook: None,
            reconcilers: Vec::new(),
        })
    };
}

/// Registers `reconcile` to run every time the foreground window changes,
/// installing the `WinEventHook` watchdog on this thread if it is not
/// already up. Idempotent for a given function pointer — calling this twice
/// with the same `reconcile` does not run it twice per switch.
///
/// `reconcile` should compare whatever state its caller tracks across a
/// key-down and a later key-up against `GetAsyncKeyState` and force-clear
/// what disagrees — see this module's doc comment for why a foreground
/// switch is the right moment to do that, and [`unwatch_foreground`] for
/// letting go once that state has nothing left to reconcile.
pub fn watch_foreground(reconcile: fn()) {
    FOREGROUND.with(|cell| {
        let mut watch = cell.borrow_mut();
        if !watch
            .reconcilers
            .iter()
            .any(|&registered| std::ptr::fn_addr_eq(registered, reconcile))
        {
            watch.reconcilers.push(reconcile);
        }

        if watch.hook.is_none() {
            let hook = unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(foreground_switch),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if !hook.0.is_null() {
                watch.hook = Some(hook);
            }
        }
    });
}

/// Unregisters `reconcile`, uninstalling the watchdog once nothing is left
/// watching. A caller that never lets its armed/pressed state go fully idle
/// should still call this on the same lifecycle as it calls
/// [`watch_foreground`] — the hook is cheap, but not free, and there is no
/// reason to keep watching foreground switches on behalf of a hotkey the
/// user has since unregistered.
pub fn unwatch_foreground(reconcile: fn()) {
    FOREGROUND.with(|cell| {
        let mut watch = cell.borrow_mut();
        watch
            .reconcilers
            .retain(|&registered| !std::ptr::fn_addr_eq(registered, reconcile));
        if watch.reconcilers.is_empty()
            && let Some(hook) = watch.hook.take()
        {
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    });
}

unsafe extern "system" fn foreground_switch(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // Snapshotted rather than run under the borrow: a reconciler that goes
    // fully idle calls `unwatch_foreground`, which needs its own mutable
    // borrow of the same thread local, and this procedure cannot know in
    // advance which of its callers will do that.
    let reconcilers = FOREGROUND.with(|cell| cell.borrow().reconcilers.clone());
    for reconcile in reconcilers {
        reconcile();
    }
}
