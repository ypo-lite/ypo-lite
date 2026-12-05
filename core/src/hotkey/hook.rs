//! The low-level keyboard hook behind [`Fallback::LowLevelHook`] and
//! [`Fallback::HookOnly`]: the hook procedure and the state it reads, which
//! decides for each keystroke whether it fires a hotkey, is swallowed or
//! passes on. See the [`hotkey`](super) module for what the hook costs.
//!
//! [`Fallback::LowLevelHook`]: super::Fallback::LowLevelHook
//! [`Fallback::HookOnly`]: super::Fallback::HookOnly

use std::cell::RefCell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, HC_ACTION, KBDLLHOOKSTRUCT, PostMessageW, WM_HOTKEY, WM_KEYDOWN, WM_KEYUP,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::Hotkey;
use crate::keyboard::absorb_modifier_tap;

/// State reachable from the hook procedure, which is a bare C callback with
/// nowhere to carry a `self`.
///
/// A thread local rather than a global mutex: the procedure is only ever
/// called on the thread that installed the hook, which is also the only
/// thread a [`HotkeyManager`](super::HotkeyManager) lives on, so there is nothing to synchronise —
/// and no lock a keystroke could ever block on.
pub(super) struct HookState {
    owner: HWND,
    overrides: Vec<Override>,
}

struct Override {
    id: u32,
    hotkey: Hotkey,
    /// Tracks auto-repeat, and marks the key-up we owe a swallow to.
    pressed: bool,
}

thread_local! {
    static HOOK_STATE: RefCell<HookState> = const {
        RefCell::new(HookState {
            owner: HWND(std::ptr::null_mut()),
            overrides: Vec::new(),
        })
    };
}

/// Runs `body` against the hook state, returning its default value if the
/// state is already borrowed — see [`keyboard_hook`].
pub(super) fn state<T: Default>(body: impl FnOnce(&mut HookState) -> T) -> T {
    HOOK_STATE.with(|state| match state.try_borrow_mut() {
        Ok(mut state) => body(&mut state),
        Err(_) => T::default(),
    })
}

/// Registered with [`watch_foreground`](crate::keyboard::watch_foreground) for as long as
/// `HotkeyManager::install_hook` has the keyboard hook up. Clears any
/// override's `pressed` flag whose key is not actually held any more per
/// [`GetAsyncKeyState`] — see [`crate::keyboard`] for the gap this
/// closes. Left uncorrected, a `pressed` flag stuck `true` would either
/// swallow the next legitimate press as bogus auto-repeat (for a
/// `MOD_NOREPEAT` hotkey) or swallow its key-up outright (for one that
/// isn't), depending on which the hotkey was registered with.
pub(super) fn reconcile_overrides() {
    state(|state| {
        for entry in &mut state.overrides {
            if entry.pressed
                && unsafe { GetAsyncKeyState(entry.hotkey.key.0 as i32) } as u16 & 0x8000 == 0
            {
                entry.pressed = false;
            }
        }
    });
}

impl HookState {
    pub(super) fn add(&mut self, owner: HWND, id: u32, hotkey: Hotkey) {
        self.owner = owner;
        self.remove(id);
        self.overrides.push(Override {
            id,
            hotkey,
            pressed: false,
        });
    }

    pub(super) fn remove(&mut self, id: u32) {
        self.overrides.retain(|entry| entry.id != id);
    }

    pub(super) fn clear(&mut self) {
        self.overrides.clear();
    }

    pub(super) fn is_empty(&self) -> bool {
        self.overrides.is_empty()
    }

    /// Returns `Some(())` when the keystroke was consumed and must not reach
    /// the rest of the system.
    fn on_key(&mut self, message: u32, key: VIRTUAL_KEY) -> Option<()> {
        let down = message == WM_KEYDOWN || message == WM_SYSKEYDOWN;
        let up = message == WM_KEYUP || message == WM_SYSKEYUP;

        // The keyboard state is only read for a press: a release is matched
        // on what we remember, not on what is held now.
        let held = if down { Held::read() } else { Held::default() };

        match self.decide(down, up, key, held) {
            Outcome::Pass => None,
            Outcome::Swallow => Some(()),
            Outcome::Fire {
                id,
                modifiers,
                absorb_tap,
            } => {
                // Same message the system would have posted, so the
                // application's WM_HOTKEY handler cannot tell the two routes
                // apart.
                let _ = unsafe {
                    PostMessageW(
                        Some(self.owner),
                        WM_HOTKEY,
                        WPARAM(id as usize),
                        LPARAM(((key.0 as isize) << 16) | modifiers as isize),
                    )
                };
                if absorb_tap {
                    absorb_modifier_tap();
                }
                Some(())
            }
        }
    }

    /// What to do with one keystroke, given which modifiers are held. Pure
    /// but for the `pressed` marks it keeps, so it runs in tests.
    ///
    /// A press is matched on the key **and** the held modifiers, so `VolumeUp`
    /// and `Ctrl+VolumeUp` can both be registered and each fires on its own
    /// combination. A release is matched on the entries marked `pressed` for
    /// that key, whatever is held now: the user may let go of `Ctrl` first,
    /// and the key-up we owe a swallow to is still the one of the entry that
    /// fired.
    fn decide(&mut self, down: bool, up: bool, key: VIRTUAL_KEY, held: Held) -> Outcome {
        if up {
            // Swallow the release of a key whose press we swallowed, so no
            // application sees half a keystroke. A release we did not cause
            // travels on. Every entry of the key is cleared, not the first:
            // releasing `Ctrl` while holding the key and letting auto-repeat
            // fire the bare entry marks two, and one left marked would
            // swallow the next real press as auto-repeat.
            let mut owed = false;
            for entry in &mut self.overrides {
                if entry.hotkey.key == key && entry.pressed {
                    entry.pressed = false;
                    owed = true;
                }
            }
            return if owed {
                Outcome::Swallow
            } else {
                Outcome::Pass
            };
        }

        if !down {
            return Outcome::Pass;
        }

        let Some(entry) = self
            .overrides
            .iter_mut()
            .find(|entry| entry.hotkey.key == key && held.matches(entry.hotkey.modifiers))
        else {
            return Outcome::Pass;
        };

        if entry.pressed && entry.hotkey.has(MOD_NOREPEAT) {
            return Outcome::Swallow; // auto-repeat: swallowed, not reported
        }
        entry.pressed = true;

        Outcome::Fire {
            id: entry.id,
            modifiers: entry.hotkey.modifiers.0 & !MOD_NOREPEAT.0,
            absorb_tap: entry.hotkey.has(MOD_WIN),
        }
    }
}

/// What the hook does with a keystroke.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// Not ours: on to the rest of the system.
    Pass,
    /// Ours, and nothing to report: auto-repeat, or the release of a press we
    /// swallowed.
    Swallow,
    /// Ours, and a hotkey fired.
    Fire {
        id: u32,
        /// The combination's modifiers, without `MOD_NOREPEAT`.
        modifiers: u32,
        /// The combination holds `Win`: cancel the Start menu tap.
        absorb_tap: bool,
    },
}

/// Which modifiers are held down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Held {
    win: bool,
    ctrl: bool,
    alt: bool,
    shift: bool,
}

impl Held {
    /// Reads the real hardware state, regardless of what messages arrived.
    fn read() -> Self {
        let held =
            |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } as u16 & 0x8000 != 0;
        Self {
            win: held(VK_LWIN) || held(VK_RWIN),
            ctrl: held(VK_CONTROL),
            alt: held(VK_MENU),
            shift: held(VK_SHIFT),
        }
    }

    /// True when exactly the requested modifiers are held down.
    ///
    /// The match is exact, like `RegisterHotKey`: with `Win+X` registered,
    /// `Win+Ctrl+X` is somebody else's business.
    fn matches(self, modifiers: HOT_KEY_MODIFIERS) -> bool {
        let expected = |modifier: HOT_KEY_MODIFIERS| modifiers.0 & modifier.0 != 0;
        self.win == expected(MOD_WIN)
            && self.ctrl == expected(MOD_CONTROL)
            && self.alt == expected(MOD_ALT)
            && self.shift == expected(MOD_SHIFT)
    }
}

pub(super) unsafe extern "system" fn keyboard_hook(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Anything other than HC_ACTION must be passed on untouched.
    if code == HC_ACTION as i32 {
        // SAFETY: for `HC_ACTION`, `lparam` points to the system's
        // `KBDLLHOOKSTRUCT`, valid for the duration of this call.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let key = VIRTUAL_KEY(info.vkCode as u16);

        // Injected keystrokes are handled like typed ones (`LLKHF_INJECTED` is
        // not looked at): on-screen keyboards, remote desktop, macro tools and
        // some laptop Fn keys all inject, and a hotkey that ignored them would
        // mysteriously not work for those users. The Right Shift tap that
        // `absorb_modifier_tap` injects comes through here too, and passes:
        // no key name gives Right Shift, so only a hotkey written as a raw
        // `0xA1` could catch it.
        //
        // `state` yields `None` if the state is already borrowed, which
        // would mean this procedure re-entered itself. It cannot happen
        // on one thread, and a dropped keystroke beats a panic across an
        // `extern "system"` boundary if it ever did.
        if state(|state| state.on_key(wparam.0 as u32, key)).is_some() {
            return LRESULT(1); // consumed
        }
    }

    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
    };

    use super::*;

    /// A hook state with the given registrations, ids in order from 1.
    fn state_with(hotkeys: &[&str]) -> HookState {
        let mut state = HookState {
            owner: HWND(std::ptr::null_mut()),
            overrides: Vec::new(),
        };
        for (index, text) in hotkeys.iter().enumerate() {
            let hotkey = Hotkey::parse(text).expect("valid");
            state.add(state.owner, index as u32 + 1, hotkey);
        }
        state
    }

    const NONE: Held = Held {
        win: false,
        ctrl: false,
        alt: false,
        shift: false,
    };
    const CTRL: Held = Held { ctrl: true, ..NONE };

    fn fired(id: u32, modifiers: u32, absorb_tap: bool) -> Outcome {
        Outcome::Fire {
            id,
            modifiers,
            absorb_tap,
        }
    }

    #[test]
    fn a_bare_key_and_the_same_key_with_a_modifier_each_fire_on_their_own() {
        let mut state = state_with(&["VolumeUp", "Ctrl+VolumeUp"]);
        let key = VK_VOLUME_UP;

        assert_eq!(state.decide(true, false, key, NONE), fired(1, 0, false));
        assert_eq!(state.decide(false, true, key, NONE), Outcome::Swallow);

        // The bug this guards against: the first entry for the key was taken,
        // its modifiers did not match, and the second was never looked at.
        assert_eq!(
            state.decide(true, false, key, CTRL),
            fired(2, MOD_CONTROL.0, false)
        );
        assert_eq!(state.decide(false, true, key, CTRL), Outcome::Swallow);
    }

    #[test]
    fn the_order_of_registration_does_not_matter() {
        let mut state = state_with(&["Ctrl+VolumeUp", "VolumeUp"]);
        assert_eq!(
            state.decide(true, false, VK_VOLUME_UP, NONE),
            fired(2, 0, false)
        );
        state.decide(false, true, VK_VOLUME_UP, NONE);
        assert_eq!(
            state.decide(true, false, VK_VOLUME_UP, CTRL),
            fired(1, MOD_CONTROL.0, false)
        );
    }

    #[test]
    fn a_combination_nobody_registered_passes() {
        let mut state = state_with(&["Ctrl+VolumeUp"]);
        let shift = Held {
            shift: true,
            ..NONE
        };
        let both = Held {
            shift: true,
            ..CTRL
        };
        assert_eq!(state.decide(true, false, VK_VOLUME_UP, NONE), Outcome::Pass);
        assert_eq!(
            state.decide(true, false, VK_VOLUME_UP, shift),
            Outcome::Pass
        );
        assert_eq!(state.decide(true, false, VK_VOLUME_UP, both), Outcome::Pass);
        assert_eq!(
            state.decide(true, false, VK_VOLUME_DOWN, CTRL),
            Outcome::Pass
        );
    }

    #[test]
    fn the_release_is_swallowed_even_if_the_modifier_was_let_go_first() {
        let mut state = state_with(&["Ctrl+VolumeUp"]);
        assert!(matches!(
            state.decide(true, false, VK_VOLUME_UP, CTRL),
            Outcome::Fire { .. }
        ));
        // Ctrl is released before the key: the release is still ours.
        assert_eq!(
            state.decide(false, true, VK_VOLUME_UP, NONE),
            Outcome::Swallow
        );
        // And a release we did not cause travels on.
        assert_eq!(state.decide(false, true, VK_VOLUME_UP, NONE), Outcome::Pass);
    }

    #[test]
    fn letting_go_of_the_modifier_mid_repeat_leaves_nothing_stuck() {
        // Hold Ctrl+VolumeUp, release Ctrl, keep holding: auto-repeat now
        // matches the bare entry too, so two entries are marked. One release
        // has to clear both, or the next press would be eaten as a repeat.
        let mut state = state_with(&["VolumeUp", "Ctrl+VolumeUp"]);
        state.decide(true, false, VK_VOLUME_UP, CTRL);
        assert!(matches!(
            state.decide(true, false, VK_VOLUME_UP, NONE),
            Outcome::Fire { id: 1, .. }
        ));
        assert_eq!(
            state.decide(false, true, VK_VOLUME_UP, NONE),
            Outcome::Swallow
        );

        assert!(matches!(
            state.decide(true, false, VK_VOLUME_UP, NONE),
            Outcome::Fire { id: 1, .. }
        ));
    }

    #[test]
    fn auto_repeat_is_swallowed_only_when_the_hotkey_asks_for_it() {
        // `parse` sets MOD_NOREPEAT.
        let mut state = state_with(&["VolumeMute"]);
        assert!(matches!(
            state.decide(true, false, VK_VOLUME_MUTE, NONE),
            Outcome::Fire { .. }
        ));
        assert_eq!(
            state.decide(true, false, VK_VOLUME_MUTE, NONE),
            Outcome::Swallow
        );

        // Without it, every repeat fires.
        let mut state = HookState {
            owner: HWND(std::ptr::null_mut()),
            overrides: Vec::new(),
        };
        let bare = Hotkey::new(HOT_KEY_MODIFIERS(0), VK_VOLUME_UP);
        state.add(state.owner, 1, bare);
        for _ in 0..2 {
            assert!(matches!(
                state.decide(true, false, VK_VOLUME_UP, NONE),
                Outcome::Fire { .. }
            ));
        }
    }

    #[test]
    fn only_a_win_combination_asks_for_the_start_menu_tap_to_be_cancelled() {
        let mut state = state_with(&["Win+X", "Ctrl+X"]);
        let win = Held { win: true, ..NONE };
        let x = VIRTUAL_KEY(0x58);
        assert_eq!(state.decide(true, false, x, win), fired(1, MOD_WIN.0, true));
        assert_eq!(
            state.decide(true, false, x, CTRL),
            fired(2, MOD_CONTROL.0, false)
        );
    }

    #[test]
    fn held_modifiers_match_exactly() {
        assert!(NONE.matches(MOD_NOREPEAT));
        assert!(CTRL.matches(HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_NOREPEAT.0)));
        assert!(!CTRL.matches(HOT_KEY_MODIFIERS(0)));
        assert!(!NONE.matches(MOD_CONTROL));
    }
}
