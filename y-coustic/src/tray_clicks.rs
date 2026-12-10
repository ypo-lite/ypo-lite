//! What the pointer does on the tray icon: hover (the HUD against the icon),
//! click, double click, the debounce between them, and the wheel.

use super::*;

/// One click on the tray icon can reach us twice (`NIN_SELECT` and
/// `WM_LBUTTONUP`, which the shell sends for an icon in the overflow flyout
/// whatever version was negotiated). Two toggles in a row would open the panel
/// and close it again as the button comes up, so a click this soon after the
/// last is the same click.
const TRAY_DEBOUNCE: Duration = Duration::from_millis(500);

/// With a `double-click` configured, two click messages this close are one
/// physical click delivered twice (see [`TRAY_DEBOUNCE`]), not a double click.
const SAME_CLICK: Duration = Duration::from_millis(100);

/// What the tray icon's clicks have left to remember between two messages.
#[derive(Default)]
pub(super) struct TrayClicks {
    /// When the tray icon last toggled the panel: see [`TRAY_DEBOUNCE`].
    last_tray_click: Option<Instant>,
    /// A single click is waiting for a possible second one (`double-click` set).
    pending: bool,
    /// The pending click closed the mixer by taking its focus: it must not
    /// reopen it when its turn comes, a double-click time later.
    closed_mixer: bool,
    /// When a double click last acted, so its trailing messages do not act again.
    last_double_click: Option<Instant>,
}

impl YCoustic {
    /// The pointer came onto the tray icon: after `hover-delay` the HUD shows,
    /// against the icon. A one-shot timer that exists only while the pointer is
    /// on the icon. Not while the panel is open: it already says everything.
    pub(super) fn on_tray_popup_open(&mut self, hwnd: HWND) {
        // The wheel over the icon, from the moment the pointer is on it: the
        // hook takes the wheel inside the icon's rectangle, kept from now.
        let wheel = self
            .settings
            .as_ref()
            .is_some_and(|settings| settings.tray.wheel && settings.tray.hover_delay > 0);
        if wheel && let Some(rect) = self.tray.as_ref().and_then(|tray| tray.rect()) {
            // Without the hook the wheel over the icon does nothing; the hover and the clicks still work.
            self.tray_wheel = WheelHook::install_tray(hwnd, rect).ok();
        }

        let Some(delay) = self
            .settings
            .as_ref()
            // A HUD that cannot be used is not worth resting the pointer for.
            .filter(|settings| settings.hud.interactive)
            .map(|settings| settings.tray.hover_delay)
            .filter(|&delay| delay > 0)
        else {
            return;
        };
        if self.panel.as_ref().is_some_and(Panel::is_open) {
            return;
        }
        // Setting a timer on the same id replaces it.
        set_timer(hwnd, TRAY_HOVER_TIMER, delay);
    }

    /// The pointer left the icon before the delay: no HUD.
    pub(super) fn on_tray_popup_close(&mut self, hwnd: HWND) {
        self.tray_wheel = None;
        kill_timer(hwnd, TRAY_HOVER_TIMER);
        // A HUD shown for the pointer on the icon stayed while it was there; it
        // now goes after its usual timeout.
        if let Some(hud) = self.hud.as_mut() {
            hud.release();
        }
    }

    /// A left click on the icon. Without a `double-click` it acts at once, once
    /// per physical click; with one it waits the system's double-click time for
    /// a second click, and a second click acts as the double click.
    pub(super) fn on_tray_select(&mut self, hwnd: HWND) {
        let Some(tray) = self.settings.as_ref().map(|settings| settings.tray) else {
            return;
        };
        let now = Instant::now();
        let recently = |at: Option<Instant>, within: Duration| {
            at.is_some_and(|at| now.duration_since(at) < within)
        };

        if tray.double_click == TrayAction::None {
            let repeat = recently(self.clicks.last_tray_click, TRAY_DEBOUNCE);
            self.clicks.last_tray_click = Some(now);
            if !repeat {
                let closed = self.mixer_just_closed();
                self.run_tray_action(hwnd, tray.click, closed);
            }
            return;
        }

        // The one click arriving as two messages, or the tail of a double click
        // that has already acted.
        let double_time = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
        if recently(self.clicks.last_tray_click, SAME_CLICK)
            || recently(self.clicks.last_double_click, double_time)
        {
            return;
        }
        self.clicks.last_tray_click = Some(now);

        if self.clicks.pending {
            self.clicks.pending = false;
            kill_timer(hwnd, TRAY_CLICK_TIMER);
            self.clicks.last_double_click = Some(now);
            self.run_tray_action(hwnd, tray.double_click, false);
        } else {
            self.clicks.pending = true;
            self.clicks.closed_mixer = self.mixer_just_closed();
            set_timer(hwnd, TRAY_CLICK_TIMER, double_time.as_millis() as u32);
        }
    }

    /// `WM_LBUTTONDBLCLK`: the shell's own word for a double click. Usually
    /// already acted on through the second `Select`.
    pub(super) fn on_tray_double_click(&mut self, hwnd: HWND) {
        let Some(tray) = self.settings.as_ref().map(|settings| settings.tray) else {
            return;
        };
        if tray.double_click == TrayAction::None {
            return;
        }
        let double_time = Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }));
        if self
            .clicks
            .last_double_click
            .is_some_and(|at| at.elapsed() < double_time)
        {
            return;
        }
        self.clicks.pending = false;
        kill_timer(hwnd, TRAY_CLICK_TIMER);
        self.clicks.last_double_click = Some(Instant::now());
        self.run_tray_action(hwnd, tray.double_click, false);
    }

    /// The wait for a second click is over: the single click acts.
    pub(super) fn on_click_timer(&mut self, hwnd: HWND) {
        kill_timer(hwnd, TRAY_CLICK_TIMER);
        if !std::mem::take(&mut self.clicks.pending) {
            return;
        }
        let Some(action) = self.settings.as_ref().map(|settings| settings.tray.click) else {
            return;
        };
        let closed = self.clicks.closed_mixer;
        self.run_tray_action(hwnd, action, closed);
    }

    /// Whether the mixer closed a moment ago because this click took its focus:
    /// the click then only closes it, and must not open it again.
    fn mixer_just_closed(&self) -> bool {
        self.panel.as_ref().is_some_and(Panel::just_lost_focus)
    }

    pub(super) fn run_tray_action(
        &mut self,
        hwnd: HWND,
        action: TrayAction,
        mixer_just_closed: bool,
    ) {
        match action {
            TrayAction::None => {}
            TrayAction::Mixer => {
                if !mixer_just_closed {
                    self.toggle_panel(true);
                }
            }
            TrayAction::Hud => self.on_hover_timer(hwnd),
            TrayAction::Mute => self.run(Target::Master, Action::Mute),
            TrayAction::MuteMic => self.run(Target::Mic, Action::Mute),
            TrayAction::VolumeUp => self.run(Target::Master, Action::VolumeUp),
            TrayAction::VolumeDown => self.run(Target::Master, Action::VolumeDown),
        }
    }

    /// The delay has passed with the pointer still on the icon: shows where the
    /// master volume stands, against the icon, changing nothing.
    pub(super) fn on_hover_timer(&mut self, hwnd: HWND) {
        kill_timer(hwnd, TRAY_HOVER_TIMER);
        self.show_master_at_icon(Change::Action(Action::Mixer));
    }

    /// The wheel over the tray icon has delta waiting: steps the master and
    /// shows it against the icon, held while the pointer stays.
    pub(super) fn on_tray_wheel(&mut self) {
        let delta = take_tray_wheel();
        if delta != 0 {
            self.show_master_at_icon(Change::Scroll(input::notches(delta, false)));
        }
    }

    /// Applies `change` to the master (`Action::Mixer` changes nothing) and
    /// shows where it stands against the tray icon.
    fn show_master_at_icon(&mut self, change: Change) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        let kind = Kind::Master;
        let reading = mixer::apply_to_master(change, settings.step as f32)
            .map_or(Reading::missing(kind), |state| Reading::new(kind, state));
        let anchor = self.tray.as_ref().and_then(|tray| tray.rect());
        if let Some(hud) = self.hud.as_mut() {
            match anchor {
                Some(rect) => hud.show_against(reading, &settings.hud, rect),
                // The shell does not say where an icon in the overflow is: the
                // HUD goes where the settings put it.
                None => hud.show(reading, &settings.hud),
            }
        }
        trim_memory();
    }
}
