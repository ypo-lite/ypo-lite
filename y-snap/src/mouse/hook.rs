//! The hook itself: installing it, the watchdog that reinstalls it, the hook
//! procedure, and the state it routes events to.
//!
//! See [`super`]'s doc comment for why one hook serves gestures, shortcuts
//! and the minimize-button hover, and why the procedure stays cheap.

use std::cell::{Cell, RefCell};

use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::Input::KeyboardAndMouse::HOT_KEY_MODIFIERS,
    UI::WindowsAndMessaging::{
        CallNextHookEx, GetCursorPos, HC_ACTION, HHOOK, KillTimer, MSLLHOOKSTRUCT, PostMessageW,
        SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, WH_MOUSE_LL, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_RBUTTONDOWN,
        WM_RBUTTONUP, WM_XBUTTONDOWN, WM_XBUTTONUP,
    },
};
use windows::core::Result;
use y_core::hotkey::modifiers_held;
use y_core::target;

use super::pending::{queue_apply, queue_monitor};
use super::{gesture, hover, shortcut};
use crate::action::Target;
use crate::config::{Button, Mouse, MouseShortcut, MouseTrigger};
use crate::messages::{MIN_HOVER_TIMER_ID, REHOOK_TIMER_ID, WM_MOUSE_SHORTCUT};

/// How often the watchdog polls. Frequent enough to notice a dropped hook
/// well inside the time it would take a user to get confused by it; rare
/// enough that `GetCursorPos` once per tick is nowhere near worth counting.
const REHOOK_INTERVAL_MS: u32 = 5_000;

thread_local! {
    /// The last point [`mouse_hook`]'s own `WM_MOUSEMOVE` arm recorded, kept
    /// outside [`HookState`] since the watchdog needs it whether or not a
    /// gesture or hover is using it — see [`MouseHook::check_liveness`].
    static LAST_POINT: Cell<Option<POINT>> = const { Cell::new(None) };
}

/// Owns the hook for as long as it lives. Uninstalled on drop.
pub struct MouseHook {
    owner: HWND,
    hook: Option<HHOOK>,
}

impl MouseHook {
    /// Whether the configuration uses the mouse at all: a drag or resize
    /// gesture, a shortcut, the minimize-button popup or right-click, or a
    /// finder shake (`shakes`, fed by this hook). When none is, y-snap installs
    /// no `WH_MOUSE_LL` hook and arms no watchdog, so it costs the system
    /// nothing per mouse event.
    pub fn needed(
        mouse: &Mouse,
        shortcuts: &[MouseShortcut],
        min_button: &crate::config::MinButton,
        shakes: bool,
    ) -> bool {
        mouse.drag.is_some()
            || mouse.resize.is_some()
            || !shortcuts.is_empty()
            || !min_button.items.is_empty()
            || min_button.right_click_action.is_some()
            || shakes
    }

    /// Installs the hook. `owner` is where [`WM_MIN_HOVER`] is posted, and
    /// where [`REHOOK_TIMER_ID`] and [`MIN_HOVER_TIMER_ID`] are armed.
    ///
    /// Callers check [`MouseHook::needed`] first: with nothing to watch, no
    /// hook (and no watchdog timer) should exist at all.
    pub fn install(
        owner: HWND,
        mouse: Mouse,
        shortcuts: &[MouseShortcut],
        min_button: &crate::config::MinButton,
    ) -> Result<Self> {
        STATE.with(|cell| {
            *cell.borrow_mut() = Some(HookState {
                owner,
                gesture: gesture::Gesture::new(mouse),
                shortcuts: shortcut::Shortcuts::new(shortcuts),
                hover: hover::Hover::new(
                    owner,
                    min_button.hover_delay_ms,
                    !min_button.items.is_empty(),
                    min_button.right_click_action.is_some(),
                ),
            });
        });
        LAST_POINT.with(|cell| cell.set(None));

        let hook = install_hook()?;

        // Ignored beyond firing WM_TIMER at `owner`; failure here just means
        // no watchdog, not a broken hook, so it is not itself fatal.
        unsafe { SetTimer(Some(owner), REHOOK_TIMER_ID, REHOOK_INTERVAL_MS, None) };

        Ok(Self {
            owner,
            hook: Some(hook),
        })
    }

    /// Handles `WM_TIMER(REHOOK_TIMER_ID)` — see this module's doc comment.
    /// A no-op on every ordinary tick; only does anything on the tick where
    /// the hook has actually gone missing.
    pub fn check_liveness(&mut self) {
        let mut cursor = POINT::default();
        if unsafe { GetCursorPos(&mut cursor) }.is_err() {
            return;
        }
        if LAST_POINT.with(|cell| cell.get()) == Some(cursor) {
            return;
        }

        // The cursor moved since the hook's own record of it last changed —
        // a live hook would have caught up already. Reinstall from scratch;
        // HookState (gesture, hover) is untouched, it simply starts
        // receiving events again.
        if let Some(old) = self.hook.take() {
            let _ = unsafe { UnhookWindowsHookEx(old) };
        }
        if let Ok(hook) = install_hook() {
            self.hook = Some(hook);
        }

        // Whether or not the reinstall above succeeded, this is the truth
        // as of right now — recording it avoids re-triggering on every tick
        // until the next real move, which would otherwise happen since
        // nothing updates `LAST_POINT` while the cursor stays put.
        LAST_POINT.with(|cell| cell.set(Some(cursor)));
    }
}

/// Ignored for a low-level hook per its own documentation, but every other
/// hook in this codebase passes it, and there is no cost to matching that.
fn install_hook() -> Result<HHOOK> {
    let instance = unsafe { GetModuleHandleW(None)? };
    unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), Some(instance.into()), 0) }
}

impl Drop for MouseHook {
    fn drop(&mut self) {
        let _ = unsafe { KillTimer(Some(self.owner), REHOOK_TIMER_ID) };
        if let Some(hook) = self.hook.take() {
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
        STATE.with(|cell| *cell.borrow_mut() = None);
    }
}

/// The window currently shown by [`crate::min_overlay::MinOverlay`]. See
/// [`hover::Hover::set_overlay`].
pub fn set_overlay_hwnd(hwnd: HWND) {
    with_state(|state| state.hover.set_overlay(hwnd));
}

/// Handles `WM_TIMER(MIN_HOVER_TIMER_ID)`: the window whose minimize button
/// the dwell delay just elapsed for, and stops the timer so it does not fire
/// again on its own — [`hover::Hover::update`] is what re-arms it, on the
/// next move that still warrants one. A null `HWND` means the button was
/// left in the time it took this message to be handled.
pub fn take_min_hover_target() -> HWND {
    let mut target = HWND::default();
    with_state(|state| {
        target = state.hover.hovered();
        let _ = unsafe { KillTimer(Some(state.owner), MIN_HOVER_TIMER_ID) };
    });
    target
}

struct HookState {
    owner: HWND,
    gesture: gesture::Gesture,
    shortcuts: shortcut::Shortcuts,
    hover: hover::Hover,
}

thread_local! {
    static STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

/// Runs `body` against the hook state, doing nothing if the state is absent
/// or already borrowed — see [`super::hotkey`]'s identical rationale: this
/// can only happen from a reentrant call into the hook, on the one thread it
/// ever runs on.
fn with_state(body: impl FnOnce(&mut HookState)) {
    STATE.with(|cell| {
        if let Ok(mut state) = cell.try_borrow_mut()
            && let Some(state) = state.as_mut()
        {
            body(state);
        }
    });
}

/// Same, but for a check that decides whether to swallow the event —
/// defaults to "let it through" when the state is unavailable.
fn with_state_bool(body: impl FnOnce(&mut HookState) -> bool) -> bool {
    STATE.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut state| state.as_mut().map(body))
            .unwrap_or(false)
    })
}

impl HookState {
    /// A mouse button went down. True when a shortcut claims the press.
    fn on_press(&mut self, trigger: MouseTrigger, pt: POINT) -> bool {
        if !self.shortcuts.uses(trigger) {
            return false;
        }
        let modifiers = modifiers_held();
        match self
            .shortcuts
            .press(trigger, modifiers, self.gesture.active())
        {
            shortcut::Press::Pass => false,
            shortcut::Press::Swallow => true,
            shortcut::Press::Fire(index) => self.fire(index, trigger, modifiers, Some(pt)),
        }
    }

    /// The wheel was tilted. True when a shortcut claims the event.
    fn on_tilt(&mut self, trigger: MouseTrigger, time: u32) -> bool {
        if !self.shortcuts.uses(trigger) {
            return false;
        }
        let modifiers = modifiers_held();
        match self
            .shortcuts
            .tilt(trigger, modifiers, time, self.gesture.active())
        {
            shortcut::Press::Pass => false,
            shortcut::Press::Swallow => true,
            shortcut::Press::Fire(index) => self.fire(index, trigger, modifiers, None),
        }
    }

    /// Resolves the window and posts [`WM_MOUSE_SHORTCUT`]: the part of a
    /// shortcut that cannot be pure. A slice scan and a `PostMessageW`, as the
    /// hook's time budget requires. `pt` is the press position, absent for a
    /// tilt, which has to use the cursor.
    fn fire(
        &mut self,
        index: usize,
        trigger: MouseTrigger,
        modifiers: HOT_KEY_MODIFIERS,
        pt: Option<POINT>,
    ) -> bool {
        let Some(binding) = self.shortcuts.binding(index).copied() else {
            return false;
        };

        // Armed before anything can pass the click on: a lone `Win` or `Alt`
        // release left behind would open Start or the system menu.
        y_core::modifier_guard::arm(modifiers);

        let mut window = HWND::default();
        if binding.action.needs_window() {
            let found = match (binding.target, pt) {
                (Target::Pointed, Some(pt)) => target::at(pt),
                (Target::Pointed, None) => target::pointed(),
                (Target::Focused, _) => target::focused(),
            };
            match found {
                Some(found) => window = found,
                None => {
                    // Nothing eligible: the event goes through untouched.
                    self.shortcuts.unclaim(trigger);
                    return false;
                }
            }
        }

        let _ = unsafe {
            PostMessageW(
                Some(self.owner),
                WM_MOUSE_SHORTCUT,
                WPARAM(index),
                LPARAM(window.0 as isize),
            )
        };
        true
    }

    /// A drag or resize in progress owns the pointer entirely; hover
    /// tracking only runs when neither is.
    fn on_move(&mut self, pt: POINT) {
        match self.gesture.on_move(pt) {
            gesture::Step::Apply(window, rect) => queue_apply(self.owner, window, rect),
            gesture::Step::Monitor(window, pt) => queue_monitor(self.owner, window, pt),
            // A pinned gesture owns the pointer too: no popup meanwhile.
            gesture::Step::Claimed => {}
            // Hit-testing every move is the costly part: skipped when neither
            // the popup nor the right-click action is configured.
            gesture::Step::Idle if self.hover.enabled() => self.hover.update(pt),
            gesture::Step::Idle => {}
        }
    }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: for `HC_ACTION`, Windows passes a pointer to an `MSLLHOOKSTRUCT`
        // that stays valid for the duration of this call.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        let message = wparam.0 as u32;
        // The pointer is confined (a game in play, a remote desktop...): y-snap
        // stays out of it, unless a drag it started is still going on. The
        // watchdog still needs to see the pointer move.
        if crate::guard::confined_cached(info.time)
            && !with_state_bool(|state| state.gesture.active())
        {
            if message == WM_MOUSEMOVE {
                LAST_POINT.with(|cell| cell.set(Some(info.pt)));
            }
            return unsafe { CallNextHookEx(None, code, wparam, lparam) };
        }
        if matches!(
            message,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        ) {
            y_snap::finder::input::on_button();
        }

        let consumed = match message {
            WM_MOUSEMOVE => {
                LAST_POINT.with(|cell| cell.set(Some(info.pt)));
                y_snap::finder::input::on_move(
                    info.pt.x,
                    info.pt.y,
                    info.time,
                    info.flags & 1 != 0,
                );
                with_state(|state| state.on_move(info.pt));
                false
            }
            WM_LBUTTONDOWN => with_state_bool(|state| {
                state.on_press(MouseTrigger::Left, info.pt)
                    || state.gesture.on_button_down(Button::Left, info.pt)
            }),
            WM_LBUTTONUP => with_state_bool(|state| {
                state.shortcuts.release(MouseTrigger::Left)
                    || state.gesture.on_button_up(Button::Left)
            }),
            // A minimize-button right-click gets first refusal — it only
            // ever claims the event when it actually hits a button and the
            // feature is configured on, so an Alt+Right resize started over
            // one (an edge case, not the common shape of either gesture) is
            // never shadowed by it.
            WM_RBUTTONDOWN => with_state_bool(|state| {
                state.on_press(MouseTrigger::Right, info.pt)
                    || state.hover.on_right_down(info.pt)
                    || state.gesture.on_button_down(Button::Right, info.pt)
            }),
            WM_RBUTTONUP => with_state_bool(|state| {
                state.shortcuts.release(MouseTrigger::Right)
                    || state.hover.on_right_up(info.pt)
                    || state.gesture.on_button_up(Button::Right)
            }),
            WM_MBUTTONDOWN => with_state_bool(|state| {
                state.on_press(MouseTrigger::Middle, info.pt)
                    || state.gesture.on_button_down(Button::Middle, info.pt)
            }),
            WM_MBUTTONUP => with_state_bool(|state| {
                state.shortcuts.release(MouseTrigger::Middle)
                    || state.gesture.on_button_up(Button::Middle)
            }),
            // Which side button is in the high word of `mouseData`.
            WM_XBUTTONDOWN => match side_button(info.mouseData) {
                Some(trigger) => with_state_bool(|state| state.on_press(trigger, info.pt)),
                None => false,
            },
            WM_XBUTTONUP => match side_button(info.mouseData) {
                Some(trigger) => with_state_bool(|state| state.shortcuts.release(trigger)),
                None => false,
            },
            // The high word is the signed delta, positive for right. Plain
            // `WM_MOUSEWHEEL` is left alone, so ordinary scrolling costs
            // nothing new.
            WM_MOUSEHWHEEL => match (info.mouseData >> 16) as i16 {
                0 => false,
                delta => {
                    let trigger = if delta > 0 {
                        MouseTrigger::WheelRight
                    } else {
                        MouseTrigger::WheelLeft
                    };
                    with_state_bool(|state| state.on_tilt(trigger, info.time))
                }
            },
            _ => false,
        };

        if consumed {
            return LRESULT(1);
        }
    }

    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// `XBUTTON1` or `XBUTTON2`, from the high word of a `WM_XBUTTON*` event's
/// `mouseData`.
fn side_button(mouse_data: u32) -> Option<MouseTrigger> {
    match mouse_data >> 16 {
        1 => Some(MouseTrigger::X1),
        2 => Some(MouseTrigger::X2),
        _ => None,
    }
}
