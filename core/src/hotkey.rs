//! System-wide hotkeys, with an optional low-level-hook fallback.
//!
//! Two ways to catch a key combination system wide:
//!
//! * `RegisterHotKey` — the polite one. The shell arbitrates, the combination
//!   is reserved for us, and `WM_HOTKEY` arrives in the normal message loop.
//!   It fails when someone else already owns the combination, and the shell
//!   itself owns most of the interesting `Win+key` ones.
//! * `WH_KEYBOARD_LL` — the rude one. We see every keystroke before the
//!   system does and can swallow the ones we want, stealing combinations the
//!   shell reserved. This is how an application overrides `Win+X`.
//!
//! [`HotkeyManager::register`] takes the system route and, when asked with
//! [`Fallback::LowLevelHook`], falls back to the hook. Either way the owner
//! window receives the same `WM_HOTKEY`, so the application code that reacts
//! to a hotkey never needs to know which route was taken.
//!
//! # Cost of the hook
//!
//! The hook procedure runs on the thread that installed it, inside the
//! message loop, for **every keystroke on the machine**. Windows removes
//! hooks that take longer than `LowLevelHooksTimeout` (300 ms by default), so
//! the procedure below allocates nothing, takes no lock that another thread
//! could hold, and bails out rather than blocking. Install it only when a
//! hotkey actually needs it.
//!
//! Note also that a process without UIAccess cannot hook keystrokes destined
//! for an elevated application, and the hook is silently inactive on the
//! secure desktop (UAC prompt, lock screen).
//!
//! A key held while focus moves to an elevated window can leave the hook
//! waiting for a key-up it will never see; [`crate::keyboard`] explains the
//! gap and the foreground watch that repairs it.

use std::fmt;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HHOOK, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL,
};
use windows::core::Result;

use crate::keyboard::{unwatch_foreground, watch_foreground};
use hook::{keyboard_hook, reconcile_overrides, state};

mod hook;
mod names;

pub use names::{key_from_name, key_name};

/// A key combination: modifiers plus a virtual-key code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hotkey {
    pub modifiers: HOT_KEY_MODIFIERS,
    pub key: VIRTUAL_KEY,
}

impl Hotkey {
    pub const fn new(modifiers: HOT_KEY_MODIFIERS, key: VIRTUAL_KEY) -> Self {
        Self { modifiers, key }
    }

    /// Parses `"Win+Shift+F12"`, as written in a settings file.
    ///
    /// Accepted modifiers: `Win`, `Ctrl` (`Control`), `Alt`, `Shift`, in any
    /// order and any case, separated by `+`. Accepted keys: `A`-`Z`, `0`-`9`,
    /// `F1`-`F24`, and the named keys of [`key_from_name`].
    ///
    /// `MOD_NOREPEAT` is added: a hotkey held down should fire once. Strip it
    /// if the application wants auto-repeat.
    ///
    /// Returns `None` on anything it does not understand, which a caller
    /// should report as a settings error rather than silently ignore.
    pub fn parse(text: &str) -> Option<Self> {
        let mut modifiers = MOD_NOREPEAT.0;
        let mut key = None;

        for part in text.split('+') {
            let part = part.trim();
            if part.is_empty() {
                return None;
            }

            match part.to_ascii_lowercase().as_str() {
                "win" | "windows" | "super" | "meta" => modifiers |= MOD_WIN.0,
                "ctrl" | "control" => modifiers |= MOD_CONTROL.0,
                "alt" => modifiers |= MOD_ALT.0,
                "shift" => modifiers |= MOD_SHIFT.0,
                // The last non-modifier wins nothing: a second one is a typo,
                // not a hotkey.
                _ if key.is_some() => return None,
                _ => key = Some(key_from_name(part)?),
            }
        }

        Some(Self::new(HOT_KEY_MODIFIERS(modifiers), key?))
    }

    /// The same modifiers on another key — what a key picker's click does.
    pub const fn with_key(self, key: VIRTUAL_KEY) -> Self {
        Self { key, ..self }
    }

    /// The same key with `modifier` switched on if it was off, and off if it
    /// was on — what a key picker's modifier chip does.
    pub const fn toggled(self, modifier: HOT_KEY_MODIFIERS) -> Self {
        Self {
            modifiers: HOT_KEY_MODIFIERS(self.modifiers.0 ^ modifier.0),
            ..self
        }
    }

    fn has(&self, modifier: HOT_KEY_MODIFIERS) -> bool {
        self.modifiers.0 & modifier.0 != 0
    }
}

/// Renders the combination the way [`Hotkey::parse`] reads it back.
impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (modifier, name) in [
            (MOD_WIN, "Win"),
            (MOD_CONTROL, "Ctrl"),
            (MOD_ALT, "Alt"),
            (MOD_SHIFT, "Shift"),
        ] {
            if self.has(modifier) {
                write!(f, "{name}+")?;
            }
        }
        write!(f, "{}", key_name(self.key))
    }
}

/// The modifier keys held right now, in `RegisterHotKey`'s vocabulary.
pub fn modifiers_held() -> HOT_KEY_MODIFIERS {
    let held = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(key.0 as i32) } as u16 & 0x8000 != 0;

    let mut modifiers = 0;
    if held(VK_LWIN) || held(VK_RWIN) {
        modifiers |= MOD_WIN.0;
    }
    if held(VK_CONTROL) {
        modifiers |= MOD_CONTROL.0;
    }
    if held(VK_MENU) {
        modifiers |= MOD_ALT.0;
    }
    if held(VK_SHIFT) {
        modifiers |= MOD_SHIFT.0;
    }
    HOT_KEY_MODIFIERS(modifiers)
}

/// What to do when `RegisterHotKey` refuses the combination.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Fallback {
    /// Report the failure. The right default: a combination owned by another
    /// application belongs to that application.
    #[default]
    None,
    /// Install a low-level keyboard hook and swallow the combination before
    /// the system sees it. Use it for combinations the shell reserved and the
    /// user explicitly asked to reclaim.
    LowLevelHook,
    /// Skip `RegisterHotKey` and capture the combination with the hook from
    /// the start.
    ///
    /// For keys `RegisterHotKey` cannot be trusted with: a media key such as
    /// `VolumeUp` is not delivered as `WM_HOTKEY` on every keyboard and
    /// driver, and when it is, the shell has already shown its own flyout by
    /// the time the message arrives. Going straight to the hook gives one
    /// route whose behaviour does not depend on the machine, and the key is
    /// swallowed before the shell sees it. Costs what any override costs, see
    /// the module documentation.
    HookOnly,
}

/// Which route a successful [`HotkeyManager::register`] ended up taking.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Registration {
    /// Registered through `RegisterHotKey`.
    System,
    /// Captured by the low-level keyboard hook.
    Override,
}

/// Owns every hotkey registered for a window, by both routes.
///
/// Must be created, used and dropped on the thread that runs the message
/// loop: that is where `WM_HOTKEY` is delivered and where the hook procedure
/// is called.
pub struct HotkeyManager {
    owner: HWND,
    /// Ids registered through `RegisterHotKey`, in registration order.
    system: Vec<u32>,
    hook: Option<HHOOK>,
}

impl HotkeyManager {
    pub fn new(owner: HWND) -> Self {
        Self {
            owner,
            system: Vec::new(),
            hook: None,
        }
    }

    /// Registers `hotkey` under `id`, which the owner window receives as the
    /// `wParam` of `WM_HOTKEY`. Ids are the application's to choose and must
    /// be unique per window (`0..=0xBFFF`).
    ///
    /// Pass `MOD_NOREPEAT` in the modifiers to ignore auto-repeat; the
    /// fallback path honours it too.
    pub fn register(
        &mut self,
        id: u32,
        hotkey: Hotkey,
        fallback: Fallback,
    ) -> Result<Registration> {
        if fallback != Fallback::HookOnly {
            let attempt = unsafe {
                RegisterHotKey(
                    Some(self.owner),
                    id as i32,
                    hotkey.modifiers,
                    hotkey.key.0 as u32,
                )
            };

            match attempt {
                Ok(()) => {
                    self.system.push(id);
                    return Ok(Registration::System);
                }
                Err(error) if fallback == Fallback::None => return Err(error),
                Err(_) => {}
            }
        }

        self.install_hook()?;
        state(|state| state.add(self.owner, id, hotkey));
        Ok(Registration::Override)
    }

    /// Releases the hotkey registered under `id`, whichever route it took.
    /// Unknown ids are ignored.
    pub fn unregister(&mut self, id: u32) {
        if let Some(index) = self.system.iter().position(|&known| known == id) {
            let _ = unsafe { UnregisterHotKey(Some(self.owner), id as i32) };
            self.system.remove(index);
            return;
        }

        state(|state| state.remove(id));
        self.uninstall_hook_if_idle();
    }

    /// Releases every hotkey and the hook. Called on drop.
    pub fn unregister_all(&mut self) {
        for id in self.system.drain(..) {
            let _ = unsafe { UnregisterHotKey(Some(self.owner), id as i32) };
        }

        state(|state| state.clear());
        self.uninstall_hook_if_idle();
    }

    fn install_hook(&mut self) -> Result<()> {
        if self.hook.is_some() {
            return Ok(());
        }

        // For WH_KEYBOARD_LL the hook procedure lives in this process, so the
        // module handle is only used to keep it loaded.
        let instance = unsafe { GetModuleHandleW(None)? };
        let hook = unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(keyboard_hook),
                Some(instance.into()),
                0,
            )?
        };

        self.hook = Some(hook);
        watch_foreground(reconcile_overrides);
        Ok(())
    }

    /// Keystrokes are cheap to let through but not free: drop the hook as
    /// soon as no override needs it.
    fn uninstall_hook_if_idle(&mut self) {
        if state(|state| state.is_empty())
            && let Some(hook) = self.hook.take()
        {
            let _ = unsafe { UnhookWindowsHookEx(hook) };
            unwatch_foreground(reconcile_overrides);
        }
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        self.unregister_all();
    }
}

#[cfg(test)]
mod tests;
