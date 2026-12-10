//! Y-Snap — window management by hotkey, mouse gesture and overlay.
//!
//! The Rust rewrite of HulK. This is the message pump and the dispatch: it
//! reads `y-snap.xml`, registers what it says, and turns `WM_HOTKEY` into an
//! [`Action`] on a window. The actions themselves live in [`window`], the
//! choice of window in [`y_core::target`].
//!
//! Windows hidden by `iconize`/`traynize` are kept in [`hidden`]; this file
//! owns the tray icon and the *About* balloon ([`about`]); the menus are in
//! [`tray_menu`] and the launcher of the settings app in [`settings_app`].

#![windows_subsystem = "windows"]

mod about;
mod actions;
mod glyphs;
mod guard;
mod hidden;
mod messages;
mod min_overlay;
mod mouse;
mod overlay;
mod settings_app;
mod tray_menu;
mod window;

// `action` and `config` live in this package's library target (`src/lib.rs`)
// instead, so `y-snap-config` can read and write `Settings` too — see there.
use y_snap::action;
use y_snap::config;
use y_snap::finder;
use y_snap::ipc;

use windows::Win32::UI::WindowsAndMessaging::{
    IsWindow, PostMessageW, WM_CLOSE, WM_HOTKEY, WM_TIMER,
};

use y_core::{
    app::TrayApp,
    hotkey::{Fallback, HotkeyManager},
    ids::{IDH_FIRST, TRAY_ICON_ID, WM_TRAY_CALLBACK},
    memory, monitor,
    prelude::*,
    resources::{IconSize, app_icon_or_stock, product_version},
    tray::{Notification, Notify, TrayEvent},
};

use crate::action::Action;
use crate::actions::Status;
use crate::config::{Recall, Settings};
use crate::hidden::{Hidden, Mode};

const APP: AppInfo = AppInfo::new("Y-Snap", ipc::CLASS).single_instance();

/// How many warnings a balloon shows before giving up and pointing at the
/// file. A notification the user cannot read is a notification wasted.
const MAX_REPORTED: usize = 6;

/// Everything one loaded configuration set up. It exists as a whole or not at
/// all: a failed load leaves [`YSnap::armed`] empty, and a reload drops the
/// old one before building the next, which unregisters everything the
/// previous configuration had claimed.
///
/// The fields drop in the order written: the hotkeys, the mouse hook and the
/// overlays' own hooks come down first, and `settings` is the last to go.
struct Armed {
    /// Held only for its `Drop`, which unregisters the keys.
    _hotkeys: HotkeyManager,
    /// Uninstalling and reinstalling is how a mouse gesture change in the
    /// configuration takes effect; `None` when no feature needs the mouse.
    mouse_hook: Option<mouse::MouseHook>,
    /// The minimize-button popup: its tile list comes from the configuration.
    min_overlay: min_overlay::MinOverlay,
    /// The keyboard-driven action overlay: its grid is laid out from
    /// `settings.overlay` once, at construction.
    action_overlay: overlay::ActionOverlay,
    /// The hooks behind the finder's automatic triggers, when any is declared.
    _finder_input: Option<finder::input::FinderInput>,
    settings: Settings,
}

struct YSnap {
    tray: Option<TrayIcon>,
    /// The loaded configuration and what it set up; `None` while there is
    /// none, see [`Self::problem`].
    armed: Option<Armed>,
    /// The mouse finder's animation; its window exists only while it plays.
    finder: finder::Player,
    /// Why there is no configuration, when there is none. Shown in the menu,
    /// because a balloon at start-up is gone by the time the user looks.
    problem: Option<String>,
    /// [`ipc::reload_message`]'s id, looked up once: `y-snap-config` sends
    /// it after saving, so a change applies without the tray menu.
    reload_message: u32,
    /// [`ipc::finder_test_message`]'s id: the settings app's Test button.
    finder_test_message: u32,
    /// The windows `iconize` and `traynize` took off the screen.
    hidden: Hidden,
    /// y-snap's own window: where the tray callbacks of hidden windows and
    /// the purge timer are addressed. Set in `on_create`.
    owner: HWND,
    /// What the last balloon was for, so that a click on it can do something.
    /// Only one balloon is live at a time.
    balloon: Balloon,
}

/// What a balloon invited the user to do by clicking it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Balloon {
    /// Nothing: a plain message.
    Plain,
    /// *About*: a click opens the settings app.
    About,
}

impl YSnap {
    fn new() -> Self {
        Self {
            hidden: Hidden::new(),
            owner: HWND::default(),
            balloon: Balloon::Plain,
            tray: None,
            armed: None,
            finder: finder::Player::new(HWND::default()),
            problem: None,
            reload_message: ipc::reload_message(),
            finder_test_message: ipc::finder_test_message(),
        }
    }

    /// The loaded configuration, if there is one.
    fn settings(&self) -> Option<&Settings> {
        self.armed.as_ref().map(|armed| &armed.settings)
    }

    /// Reads the configuration and registers what it asks for, replacing
    /// whatever was registered before.
    fn load(&mut self, hwnd: HWND) {
        // Before anything else: the old registrations have to go, or the new
        // ones will collide with them and every hotkey will look taken.
        self.armed = None;
        self.finder.stop();
        self.problem = None;
        // Icons, fonts and colours may all be about to change.
        y_core::overlay::forget_color_text();

        let settings = match Settings::load() {
            Ok(settings) => settings,
            Err(error) => {
                let message = error.to_string();
                self.notify("Configuration", &message, Notify::Error);
                self.problem = Some(message);
                return;
            }
        };

        // Before anything draws: the emoji come from a copy of y-snap that exits,
        // not from DirectX loaded in this process. Whatever it cannot supply is
        // drawn here when first needed.
        if let Err(reason) = glyphs::fetch(&settings) {
            y_core::log::line(format_args!("no emoji helper: {reason}"));
        }

        let mut manager = HotkeyManager::new(hwnd);
        let mut refused = Vec::new();

        for (index, binding) in settings.hotkeys.iter().enumerate() {
            let fallback = if binding.steal {
                Fallback::LowLevelHook
            } else {
                Fallback::None
            };

            if manager
                .register(IDH_FIRST + index as u32, binding.hotkey, fallback)
                .is_err()
            {
                refused.push(binding.hotkey.to_string());
            }
        }

        // No hook, no watchdog timer, when no feature needs the mouse: an
        // unused y-snap must not sit in the path of every pointer event.
        let wants_shakes = settings.finder.styles.iter().any(|s| !s.shakes.is_empty());
        let mouse_hook = if mouse::MouseHook::needed(
            &settings.mouse,
            &settings.mouse_shortcuts,
            &settings.min_button,
            wants_shakes,
        ) {
            match mouse::MouseHook::install(
                hwnd,
                settings.mouse,
                &settings.mouse_shortcuts,
                &settings.min_button,
            ) {
                Ok(hook) => Some(hook),
                Err(error) => {
                    let message = format!("Could not install the mouse hook: {error}");
                    self.notify(APP.name, &message, Notify::Error);
                    None
                }
            }
        } else {
            None
        };
        let min_overlay = min_overlay::MinOverlay::new(
            hwnd,
            settings.min_button.items.clone(),
            settings.min_button.columns,
        );
        let action_overlay = overlay::ActionOverlay::new(hwnd, settings.overlay.clone());
        let finder_input = finder::input::FinderInput::install(hwnd, &settings.finder);

        self.report(&settings, &refused);
        self.armed = Some(Armed {
            _hotkeys: manager,
            mouse_hook,
            min_overlay,
            action_overlay,
            _finder_input: finder_input,
            settings,
        });

        // Loading allocates a document, a tree and a lot of small strings,
        // all dropped by now. Hand the pages back rather than sit on them.
        let _ = memory::trim_working_set(); // best effort: a page kept is only memory
    }

    /// Tells the user what the configuration got wrong, once, in one balloon.
    fn report(&mut self, settings: &Settings, refused: &[String]) {
        let mut lines = Vec::new();

        if !refused.is_empty() {
            lines.push(format!(
                "Already taken by another application: {}",
                refused.join(", ")
            ));
            // The fix is a configuration change, so name it here rather than
            // leave the user to guess why a key does nothing.
            lines.push("Add steal-from-shell=\"true\" to claim one anyway.".to_owned());
        }

        lines.extend(settings.warnings.iter().take(MAX_REPORTED).cloned());
        if settings.warnings.len() > MAX_REPORTED {
            lines.push(format!(
                "…and {} more, see {}",
                settings.warnings.len() - MAX_REPORTED,
                settings.path.display()
            ));
        }

        if !lines.is_empty() {
            self.notify("Configuration", &lines.join("\n"), Notify::Warning);
        }
    }

    fn notify(&mut self, title: &str, message: &str, level: Notify) {
        self.balloon = Balloon::Plain;
        if let Some(tray) = self.tray.as_mut()
            && let Err(error) = tray.notify(&Notification::new(title, message).level(level))
        {
            y_core::log::line(format_args!("balloon \"{title}\" failed: {error}"));
        }
    }

    /// The *About* balloon: version, what is loaded, what it costs. Clicking
    /// it opens the settings app.
    fn show_about(&mut self) {
        let version = product_version().unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
        let title = format!("{} {version}", APP.name);

        let config_path = self
            .settings()
            .map_or_else(config::path, |settings| settings.path.clone());
        let body = about::body(&about::Facts {
            loaded: self
                .settings()
                .map(|settings| (settings.hotkeys.len(), settings.overlay.items.len())),
            config: &config_path,
            working_set: memory::working_set_bytes(),
            settings_app: self.settings_app().is_some(),
        });

        self.balloon = Balloon::About;
        if let Some(tray) = self.tray.as_mut() {
            let icon = app_icon_or_stock(IconSize::Large);
            let about = Notification::new(&title, &body)
                .level(Notify::User(icon))
                .large_icon();
            if let Err(error) = tray.notify(&about) {
                y_core::log::line(format_args!("the About balloon failed: {error}"));
            }
        }
    }

    /// Hides `target` behind an icon of its own or in the menu, and says why
    /// when it cannot.
    fn hide(&mut self, target: Option<HWND>, mode: Mode) {
        let Some(target) = target else { return };

        if let Err(refusal) = self.hidden.hide(self.owner, target, mode)
            && let Some(message) = refusal.message()
        {
            self.notify(APP.name, &message, Notify::Warning);
        }
    }

    /// Leaves through the window's normal shutdown (`WM_CLOSE` →
    /// `on_destroy`), so that hidden windows are brought back first.
    /// Quitting the message loop directly would skip `on_destroy` and strand
    /// them.
    fn quit(&self, hwnd: HWND) {
        if let Err(error) = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) } {
            y_core::log::line(format_args!("could not post the close request: {error}"));
        }
    }

    /// A hotkey fired: find what it was bound to and do it.
    fn on_hotkey(&mut self, hwnd: HWND, id: u32) {
        let Some(index) = id.checked_sub(IDH_FIRST) else {
            return;
        };
        let Some(binding) = self
            .settings()
            .and_then(|settings| settings.hotkeys.get(index as usize))
            .copied()
        else {
            return;
        };

        // A confined pointer (a game in play): y-snap is suspended. Leaving
        // and reloading stay possible.
        if guard::confined() && !matches!(binding.action, Action::Quit | Action::Reload) {
            return;
        }

        let window = binding
            .action
            .needs_window()
            .then(|| y_core::target::resolve(binding.target))
            .flatten();

        self.fire(
            hwnd,
            binding.action,
            window,
            binding.desktop,
            binding.style,
            false,
        );
    }

    /// A mouse shortcut fired. The hook already chose the window, at the
    /// press (`window` is null for an action that needs none).
    fn on_mouse_shortcut(&mut self, hwnd: HWND, index: usize, window: HWND) {
        // A reload may have shortened the list between the post and now.
        let Some(binding) = self
            .settings()
            .and_then(|settings| settings.mouse_shortcuts.get(index))
            .copied()
        else {
            return;
        };

        let window = if binding.action.needs_window() {
            // `close` can race the next click: the window may be gone.
            if !unsafe { IsWindow(Some(window)) }.as_bool() {
                return;
            }
            Some(window)
        } else {
            None
        };
        self.fire(
            hwnd,
            binding.action,
            window,
            binding.desktop,
            binding.style,
            true,
        );
    }

    /// Does `action`, whichever way it was triggered. `window` is the
    /// already-resolved target, `None` when the action needs none or nothing
    /// eligible was found. `from_mouse` is a trigger with no input of its own
    /// for Windows to grant the foreground by — see [`overlay::ActionOverlay::show`].
    fn fire(
        &mut self,
        hwnd: HWND,
        action: Action,
        window: Option<HWND>,
        desktop: u32,
        style: Option<u16>,
        from_mouse: bool,
    ) {
        match action {
            Action::Quit => self.quit(hwnd),
            Action::Reload => self.load(hwnd),
            Action::FindMouse => self.find_mouse(style),

            // Needs the owner window and the overlay's own state, not just
            // a target — same reason Quit/Reload are handled here rather
            // than in `actions::dispatch`.
            Action::Overlay => {
                let Some(window) = window else {
                    return;
                };
                if let Some(armed) = self.armed.as_mut()
                    && let Err(error) = armed.action_overlay.show(window, from_mouse)
                {
                    y_core::log::line(format_args!("could not show the overlay: {error}"));
                }
            }

            action => self.perform(action, window, desktop),
        }
    }

    /// An automatic trigger fired: plays the style unless the guard says the
    /// user is busy with something else, see [`guard`].
    fn on_finder_trigger(&mut self, style: u16) {
        let Some(settings) = self.settings() else {
            return;
        };
        let pointer = monitor::cursor_position().unwrap_or_default();
        let signals = guard::read(pointer);
        if guard::blocks(&signals, &settings.finder.exclude, settings.finder.guard).is_some() {
            return;
        }
        self.find_mouse(Some(style));
    }

    /// Plays a finder style around the pointer: the one a binding named, the
    /// default one otherwise, the built-in look when there are no styles. An
    /// explicit request always shows, whatever the guard says.
    fn find_mouse(&mut self, style: Option<u16>) {
        let Some(settings) = self.settings() else {
            return;
        };
        let finder = &settings.finder;
        let style = match style.and_then(|index| finder.styles.get(index as usize)) {
            Some(style) => style.clone(),
            None => finder.style(None),
        };
        // `recall="center"`: bring the pointer to the active window first, so
        // the indicator plays where the pointer now is. Nothing to go to (no
        // focused application window) leaves it where it is.
        if style.look.recall == Recall::Center
            && let Some(window) = y_core::target::focused()
        {
            window::center_cursor(window);
        }
        self.finder.play(&style);
    }

    /// Runs `action` on `target` and tells the user when it is not written
    /// yet — the one thing a hotkey and a minimize-button tile both need.
    /// `desktop` is the 1-based `desktop` attribute, `0` for a caller with
    /// no such attribute to give (only [`Action::DesktopMove`] reads it).
    fn perform(&mut self, action: Action, target: Option<HWND>, desktop: u32) {
        // The actions that act on the list of hidden windows, not on a window
        // alone, so `actions::dispatch` cannot do them.
        match action {
            Action::Iconize => return self.hide(target, Mode::Iconized),
            Action::Traynize => return self.hide(target, Mode::Traynized),
            Action::FindMouse => return self.find_mouse(None),
            Action::Uniconize => return self.hidden.restore_last(),
            Action::UniconizeAll => return self.hidden.restore_all(),
            _ => {}
        }

        match actions::dispatch(action, target, desktop) {
            // Nothing under the pointer worth acting on. Silence is the
            // right answer: the user pressed a key over the desktop, they do
            // not need to be told.
            Status::Done | Status::NoTarget => {}
            Status::Pending => {
                let message = format!("{action} is not implemented yet");
                self.notify(APP.name, &message, Notify::Info);
            }
        }
    }

    /// The window under a window's minimize button changed — hide whatever
    /// the popup was showing (for the button just left, or for none). It
    /// comes back, for whichever button is hovered now, only once
    /// [`Self::on_min_hover_dwell`] fires — see [`mouse::hover`]'s doc
    /// comment for why showing does not happen here.
    fn on_min_hover(&mut self) {
        if let Some(armed) = self.armed.as_mut() {
            armed.min_overlay.hide();
        }
    }

    /// The pointer sat still over a minimize button for the configured
    /// delay — `target` is whichever window that button belongs to, read
    /// fresh by [`mouse::take_min_hover_target`] at the moment the dwell
    /// timer fired; invalid if the button was left in between.
    fn on_min_hover_dwell(&mut self, target: HWND) {
        if target.is_invalid() {
            return;
        }
        let Some(Armed {
            min_overlay,
            settings,
            ..
        }) = self.armed.as_mut()
        else {
            return;
        };

        // A dwell timer armed just before the pointer entered the popup can
        // still fire while it is over a tile. The popup is already up for
        // this window: re-showing would re-measure from a pointer that is no
        // longer on the button (the probe fails, the estimate differs) and
        // move the popup from under the pointer.
        if min_overlay.is_showing_for(target) {
            return;
        }

        // One bounded, one-time check against the real window — see
        // `mouse::confirm_min_button`'s own doc comment for why this is the
        // one place it is safe to ask, and why an unreadable cursor position
        // is treated the same as a rejection rather than shown anyway.
        let Ok(position) = monitor::cursor_position() else {
            return;
        };
        if !mouse::confirm_min_button(target, position) {
            return;
        }
        // Ask the window where its button really is, so the popup lands
        // right under it whatever the application draws in its title bar.
        let measured = mouse::probe_min_button(target, position);

        if let Err(error) = min_overlay.show(target, &settings.overlay, measured) {
            y_core::log::line(format_args!("could not show the popup: {error}"));
        }
    }

    /// A plain right-click landed on a minimize button — fire the
    /// configured default action directly, no popup involved.
    ///
    /// The hook only swallowed the click on the fast geometric guess (see
    /// `mouse::hover::on_right_down`/`on_right_up`) — there was nothing to
    /// synchronise there beyond that, so the one bounded, "could be wrong"
    /// check belongs entirely here, off the hook, the same as
    /// [`Self::on_min_hover_dwell`]'s.
    fn on_min_rightclick(&mut self, target: HWND) {
        if let Some(armed) = self.armed.as_mut() {
            armed.min_overlay.hide();
        }

        let confirmed = monitor::cursor_position()
            .is_ok_and(|position| mouse::confirm_min_button(target, position));
        if !confirmed {
            return;
        }

        let Some(action) = self
            .settings()
            .and_then(|settings| settings.min_button.right_click_action)
        else {
            return;
        };
        // `<minbutton>` tiles have no `desktop` attribute of their own —
        // see `config::QuickAction` — so `desktop-move` is a no-op from here.
        self.perform(action, Some(target), 0);
    }

    /// A tile of the minimize-button popup was clicked.
    fn on_min_action(&mut self, index: usize) {
        let Some(armed) = self.armed.as_mut() else {
            return;
        };

        let action = armed.min_overlay.action_at(index);
        armed.min_overlay.hide();

        if let Some((action, target)) = action {
            self.perform(action, Some(target), 0);
        }
    }

    /// The pointer moved onto, off, or between tiles of the minimize-button
    /// popup. `usize::MAX` means off every tile.
    fn on_min_tile_hover(&mut self, index: usize) {
        if let Some(armed) = self.armed.as_mut() {
            let index = (index != usize::MAX).then_some(index);
            // A tile that is not highlighted is cosmetic.
            let _ = armed.min_overlay.set_hover(index, &armed.settings.overlay);
        }
    }

    /// A tile of the action overlay was activated, by click or by key.
    fn on_overlay_action(&mut self, index: usize) {
        let Some(armed) = self.armed.as_mut() else {
            return;
        };

        let action = armed.action_overlay.action_at(index);
        armed.action_overlay.close();

        if let Some((action, target, desktop)) = action {
            self.perform(action, Some(target), desktop);
        }

        // `close` destroyed the popup and released Direct2D and DirectWrite,
        // whose pages are idle now if this open needed them — exactly the
        // burst-is-over case `y_core::memory`'s own doc comment calls out,
        // not the hot-loop one it warns against: the overlay now sits
        // closed for as long as the user is doing something else, almost
        // always far longer than the page fault it costs to bring back.
        let _ = memory::trim_working_set(); // best effort: a page kept is only memory
    }

    /// `Escape`, or a stale activation the overlay already closed itself
    /// for — [`overlay::ActionOverlay::close`] is safe to call either way.
    fn on_overlay_close(&mut self) {
        if let Some(armed) = self.armed.as_mut() {
            armed.action_overlay.close();
        }
        // See `on_overlay_action`'s own comment on this call.
        let _ = memory::trim_working_set(); // best effort: a page kept is only memory
    }

    /// The pointer moved onto, off, or between tiles of the action overlay.
    /// `usize::MAX` (see [`messages::WM_OVERLAY_HOVER`]) means off every tile.
    fn on_overlay_hover(&mut self, index: usize) {
        if let Some(armed) = self.armed.as_mut() {
            let index = (index != usize::MAX).then_some(index);
            // A tile that is not highlighted is cosmetic.
            let _ = armed.action_overlay.set_hover(index);
        }
    }
}

impl TrayApp for YSnap {
    fn on_create(&mut self, hwnd: HWND) -> Result<()> {
        self.owner = hwnd;
        self.finder = finder::Player::new(hwnd);
        self.tray = Some(TrayIcon::new(
            hwnd,
            TRAY_ICON_ID,
            WM_TRAY_CALLBACK,
            app_icon_or_stock(IconSize::Small),
            APP.name,
        )?);

        // After the tray icon exists, so a configuration error has somewhere
        // to be reported.
        self.load(hwnd);
        Ok(())
    }

    fn on_taskbar_created(&mut self) {
        if let Some(tray) = self.tray.as_mut()
            && let Err(error) = tray.restore()
        {
            y_core::log::line(format_args!("could not restore the tray icon: {error}"));
        }
        // The icons of iconized windows went with the old taskbar too.
        self.hidden.restore_tray_icons();
    }

    fn on_activate(&mut self, hwnd: HWND) {
        // A second copy was started. y-snap has no window to bring forward,
        // so show the menu where the user's pointer is: it is the only thing
        // they could have wanted.
        if let Ok(position) = monitor::cursor_position() {
            self.show_menu(hwnd, position);
        }
    }

    #[allow(clippy::too_many_lines)] // flat dispatch on messages, one short arm each
    fn on_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_HOTKEY => {
                self.on_hotkey(hwnd, wparam.0 as u32);
                Some(LRESULT(0))
            }

            WM_TRAY_CALLBACK => {
                let (event, position) = TrayEvent::decode(wparam, lparam);
                let id = TrayEvent::icon_id(lparam);

                if id == TRAY_ICON_ID {
                    match event {
                        TrayEvent::ContextMenu => self.show_menu(hwnd, position),
                        // The conventional default action of a tray icon.
                        TrayEvent::DoubleClick => self.open_settings(),
                        TrayEvent::BalloonClicked if self.balloon == Balloon::About => {
                            self.balloon = Balloon::Plain;
                            self.open_settings();
                        }
                        _ => {}
                    }
                } else if let Some(slot) = hidden::slot_of_tray_id(id) {
                    // The icon of a hidden window. A double click arrives
                    // after the first click already brought the window back
                    // and removed the icon, so it finds nothing: harmless.
                    match event {
                        TrayEvent::Select | TrayEvent::DoubleClick => {
                            self.hidden.restore(slot);
                        }
                        TrayEvent::ContextMenu => self.show_entry_menu(hwnd, slot, position),
                        _ => {}
                    }
                }
                Some(LRESULT(0))
            }

            messages::WM_MIN_HOVER => {
                self.on_min_hover();
                Some(LRESULT(0))
            }

            messages::WM_MIN_RIGHTCLICK => {
                self.on_min_rightclick(HWND(wparam.0 as *mut _));
                Some(LRESULT(0))
            }

            messages::WM_MOUSE_SHORTCUT => {
                self.on_mouse_shortcut(hwnd, wparam.0, HWND(lparam.0 as *mut _));
                Some(LRESULT(0))
            }

            messages::WM_APPLY_GESTURE => {
                mouse::apply_pending_gesture();
                Some(LRESULT(0))
            }

            messages::WM_GESTURE_MONITOR => {
                mouse::apply_pending_monitor();
                Some(LRESULT(0))
            }

            WM_TIMER if wparam.0 == messages::REHOOK_TIMER_ID => {
                if let Some(hook) = self
                    .armed
                    .as_mut()
                    .and_then(|armed| armed.mouse_hook.as_mut())
                {
                    hook.check_liveness();
                }
                Some(LRESULT(0))
            }

            messages::WM_FINDER_TRIGGER => {
                self.on_finder_trigger(wparam.0 as u16);
                Some(LRESULT(0))
            }

            WM_TIMER if wparam.0 == messages::FINDER_TIMER_ID => {
                self.finder.tick();
                Some(LRESULT(0))
            }

            WM_TIMER if wparam.0 == messages::PURGE_TIMER_ID => {
                self.hidden.purge();
                Some(LRESULT(0))
            }

            WM_TIMER if wparam.0 == messages::MIN_HOVER_TIMER_ID => {
                let target = mouse::take_min_hover_target();
                self.on_min_hover_dwell(target);
                Some(LRESULT(0))
            }

            messages::WM_MIN_ACTION => {
                self.on_min_action(wparam.0);
                Some(LRESULT(0))
            }

            messages::WM_MIN_TILE_HOVER => {
                self.on_min_tile_hover(wparam.0);
                Some(LRESULT(0))
            }

            messages::WM_OVERLAY_ACTION => {
                self.on_overlay_action(wparam.0);
                Some(LRESULT(0))
            }

            messages::WM_OVERLAY_CLOSE => {
                self.on_overlay_close();
                Some(LRESULT(0))
            }

            messages::WM_OVERLAY_HOVER => {
                self.on_overlay_hover(wparam.0);
                Some(LRESULT(0))
            }
            // Registered at run time, so a guard rather than a constant pattern;
            // 0 means registration failed, and 0 is also `WM_NULL`.
            msg if msg != 0 && msg == self.reload_message => {
                self.load(hwnd);
                Some(LRESULT(0))
            }
            // A look from the settings app, saved or not: plays it once. Any
            // process can send this, so `unpack_look` checks what it gets.
            msg if msg != 0 && msg == self.finder_test_message => {
                if let Some(look) = ipc::unpack_look(wparam.0, lparam.0) {
                    self.finder.play(&config::Style::new("test", look));
                }
                Some(LRESULT(0))
            }

            _ => None,
        }
    }

    fn on_destroy(&mut self) {
        // First, while the message loop still runs: a hidden window has no
        // other way back once y-snap is gone.
        self.hidden.restore_all();

        // Order matters: the hotkeys, the mouse hook and the action
        // overlay's own keyboard hook all hold hooks that must come down
        // while the message loop is still running. There is deliberately no
        // `virtual_desktop` teardown call here — see that module's own
        // "Never released" doc section for why releasing its COM interfaces
        // at shutdown is exactly what must not happen.
        self.armed = None;
        self.finder.stop();
        // A paint may have run since the last close. Left to process exit,
        // tearing Direct2D/DirectWrite down takes seconds once anything has
        // been drawn.
        y_core::overlay::release_color_text();
        self.tray = None;
    }
}

fn main() -> ! {
    // A helper copy: no window, no tray, no single-instance, no log. See `glyphs`.
    if std::env::args().nth(1).as_deref() == Some(glyphs::ARGUMENT) {
        glyphs::serve();
    }

    // Next to y-snap.xml, like y-pop's: where the user already looks. A
    // read-only folder is no reason not to start: `line` then writes nowhere.
    let _ = y_core::log::init(&config::path().with_file_name("y-snap.log"));
    y_core::log::line("y-snap starting");

    y_core::app::start(&APP, || YSnap::new().into_handler(&APP))
}
