//! Y-Coustic - volume control by hotkey, mouse and overlay.
//!
//! The tray application: it owns the message window, registers the hotkeys and
//! the mouse hook, turns what they report into volume changes and shows the
//! result. The files divide the work: `audio` and `mixer` are the COM side
//! (devices, sessions, rows), `hud` and `panel` the two windows, `mouse` the
//! hook, `tray_menu` and `tray_clicks` the tray icon, `messages` the private
//! messages and timers. The settings, the keys and the arithmetic are in the
//! `y_coustic` library (`config`, `controls`, `input`, `model`, `paint`).

#![windows_subsystem = "windows"]

mod audio;
mod hud;
mod messages;
mod mixer;
mod mouse;
mod panel;
mod tray_clicks;
mod tray_menu;

use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, HOT_KEY_MODIFIERS, MOD_NOREPEAT,
};
use windows::Win32::UI::WindowsAndMessaging::{HICON, IDI_ERROR, LoadIconW, WM_HOTKEY, WM_TIMER};

use y_core::app::TrayApp;
use y_core::hotkey::{Fallback, Hotkey, HotkeyManager};
use y_core::ids::{IDH_FIRST, IDM_FIRST, TRAY_ICON_ID, WM_TRAY_CALLBACK};
use y_core::memory;
use y_core::monitor;
use y_core::prelude::*;
use y_core::resources::{IconSize, app_icon_or_stock, load_icon, product_version};
use y_core::shell;
use y_core::startup;
use y_core::tray::{Notification, Notify, TrayEvent};
use y_core::window::{self, kill_timer, set_timer};

use y_coustic::appearance::{self, Appearance, Inputs};
use y_coustic::config::{self, Binding, LoadError, Settings, TrayAction, WatchMode};
use y_coustic::input;
use y_coustic::ipc;
use y_coustic::model::{Action, Change, Kind, Target};

use crate::audio::watch::Watchers;
use crate::audio::{Flow, Microphones};
use crate::hud::{Hud, Reading, Request as HudRequest, WheelHook, take_tray_wheel};
use crate::messages::{
    HUD_FADE_TIMER, HUD_HIDE_TIMER, PANEL_REFRESH_TIMER, TRAY_CLICK_TIMER, TRAY_HOVER_TIMER,
    WM_DEFAULT_DEVICE_CHANGED, WM_ENDPOINT_CHANGED, WM_MOUSE_ACTION, WM_MOUSE_WHEEL, WM_TRAY_WHEEL,
};
use crate::mixer::RowId;
use crate::mouse::MouseHook;
use crate::panel::{OpenWith, Panel, Request};
use crate::tray_clicks::TrayClicks;

const APP: AppInfo = AppInfo::new("Y-Coustic", ipc::CLASS).single_instance();

const IDM_RELOAD: u32 = IDM_FIRST;
const IDM_OPEN_CONFIG: u32 = IDM_FIRST + 1;
const IDM_STARTUP: u32 = IDM_FIRST + 2;
const IDM_ABOUT: u32 = IDM_FIRST + 3;
const IDM_EXIT: u32 = IDM_FIRST + 4;
const IDM_REPLACE_VOLUME: u32 = IDM_FIRST + 5;
const IDM_SETTINGS: u32 = IDM_FIRST + 6;

/// The `Run` value name of "Start with Windows".
const STARTUP_NAME: &str = ipc::STARTUP_NAME;

/// The resource id of the tray icon shown while the microphone is muted.
const IDI_MIC_MUTED: u16 = 102;

/// How many warnings a balloon shows before pointing at the file.
const MAX_REPORTED: usize = 6;

struct YCoustic {
    tray: Option<TrayIcon>,
    /// Dropped and rebuilt on every load, which unregisters what it held.
    hotkeys: Option<HotkeyManager>,
    /// Learns of changes made outside y-coustic; rebuilt on every load.
    watchers: Option<Watchers>,
    settings: Option<Settings>,
    /// What is registered, in registration order: a hotkey id is an index here
    /// plus `IDH_FIRST`. The expansion of the configuration's keys and layers.
    bindings: Vec<Binding>,
    hud: Option<Hud>,
    /// The mouse hook, installed only while `<mouse>` has bindings.
    mouse: Option<MouseHook>,
    /// Where the pointer's clicks on the tray icon stand between two messages.
    clicks: TrayClicks,
    /// The wheel hook scoped to the tray icon, while the pointer is on it.
    tray_wheel: Option<WheelHook>,
    /// The panel; created with the window, open only on demand.
    panel: Option<Panel>,
    /// What the tray icon currently shows.
    appearance: Appearance,
    /// [`ipc::reload_message`]'s id, looked up once: the settings app sends it
    /// after a save.
    reload_message: u32,
}

impl YCoustic {
    fn new() -> Self {
        Self {
            tray: None,
            hotkeys: None,
            watchers: None,
            settings: None,
            bindings: Vec::new(),
            hud: None,
            mouse: None,
            panel: None,
            clicks: TrayClicks::default(),
            tray_wheel: None,
            appearance: Appearance::Normal,
            reload_message: ipc::reload_message(),
        }
    }

    /// Reads the configuration and registers its hotkeys, replacing what was
    /// registered before. A missing file is not an error: the shipped default
    /// applies, so a fresh install works with nothing to copy.
    fn load(&mut self, hwnd: HWND) {
        // First: the old registrations must go or the new ones collide.
        // The panel was opened on the old settings.
        if let Some(panel) = self.panel.as_mut() {
            panel.close();
        }
        self.hotkeys = None;
        self.mouse = None;
        self.watchers = None;
        self.settings = None;
        self.bindings.clear();

        let settings = match Settings::load() {
            Ok(settings) => settings,
            Err(LoadError::Missing(path)) => Settings::parse(path, config::DEFAULT_XML)
                .expect("the shipped default configuration is well-formed"),
            Err(error) => {
                self.notify("Configuration", &error.to_string(), Notify::Error);
                return;
            }
        };

        let mut manager = HotkeyManager::new(hwnd);
        let mut refused = Vec::new();
        let bindings = settings.bindings();
        for (index, binding) in bindings.iter().enumerate() {
            let hotkey = repeat_for(binding.action, binding.hotkey);
            // A media key goes through the keyboard hook only: it is the one
            // route that behaves the same on every keyboard, and it swallows
            // the key before Windows shows its flyout. With no media binding
            // there is no hook at all.
            let fallback = if binding.hook_only {
                Fallback::HookOnly
            } else {
                Fallback::None
            };
            if manager
                .register(IDH_FIRST + index as u32, hotkey, fallback)
                .is_err()
            {
                refused.push(binding.hotkey.to_string());
            }
        }

        self.report(&settings, &refused);
        if !settings.mouse.is_empty() {
            match MouseHook::install(hwnd, &settings.mouse) {
                Ok(hook) => self.mouse = Some(hook),
                Err(error) => {
                    let message = format!("The mouse bindings are off: {error}");
                    self.notify("Mouse", &message, Notify::Error);
                }
            }
        }
        // With the hover on, the HUD is the icon's tooltip and the shell's own
        // is off (it would otherwise open on top of it, and the shell only
        // reports the pointer entering and leaving an icon without one).
        if let Some(tray) = self.tray.as_mut() {
            let hover = settings.tray.hover_delay > 0 && settings.hud.interactive;
            // A refusal leaves the shell's tooltip on, which only doubles the HUD's.
            let _ = tray.set_standard_tooltip(!hover);
        }
        self.watchers = Self::watch(hwnd, &settings);
        self.bindings = bindings;
        self.hotkeys = Some(manager);
        self.settings = Some(settings);
        self.refresh_tray_icon();

        // Loading allocates a document and a tree, all dropped by now.
        trim_memory();
    }

    /// The watchers the configuration asks for: the microphone unless `off`,
    /// the master only with `hud` (a master `tray` has no icon variant to keep
    /// true, so nothing is resident for it).
    fn watch(hwnd: HWND, settings: &Settings) -> Option<Watchers> {
        let mut flows = Vec::new();
        if settings.watch.master == WatchMode::Hud {
            flows.push(Flow::Render);
        }
        if settings.watch.microphone != WatchMode::Off {
            flows.push(Flow::Capture);
        }
        (!flows.is_empty()).then(|| Watchers::new(hwnd, &flows))
    }

    /// Tells the user what the configuration got wrong, once, in one balloon.
    fn report(&mut self, settings: &Settings, refused: &[String]) {
        let mut lines = Vec::new();
        if !refused.is_empty() {
            lines.push(format!(
                "Already taken by another application: {}",
                refused.join(", ")
            ));
        }
        lines.extend(settings.warnings.iter().take(MAX_REPORTED).cloned());
        if settings.warnings.len() > MAX_REPORTED {
            lines.push(format!(
                "...and {} more, see {}",
                settings.warnings.len() - MAX_REPORTED,
                settings.path.display()
            ));
        }
        if !lines.is_empty() {
            self.notify("Configuration", &lines.join("\n"), Notify::Warning);
        }
    }

    fn notify(&mut self, title: &str, message: &str, level: Notify) {
        if let Some(tray) = self.tray.as_mut() {
            // A balloon that cannot be shown is a message lost, and there is no better place to say so.
            let _ = tray.notify(&Notification::new(title, message).level(level));
        }
    }

    /// A hotkey fired: find what it was bound to and do it.
    fn on_hotkey(&mut self, id: u32) {
        // A reload may have shortened the list between the post and now.
        let Some(binding) = id
            .checked_sub(IDH_FIRST)
            .and_then(|index| self.bindings.get(index as usize))
            .copied()
        else {
            return;
        };
        self.run_binding(binding.target, binding.action);
        trim_memory();
    }

    /// What a binding does, from a key or a mouse button: the panel's toggle,
    /// the selected row's step or mute while the panel is open (the volume keys
    /// and layers then act on what the panel shows), else the binding's own
    /// target.
    fn run_binding(&mut self, target: Target, action: Action) {
        if action == Action::Mixer {
            self.toggle_panel(false);
            return;
        }
        if matches!(action, Action::VolumeUp | Action::VolumeDown | Action::Mute)
            && let Some(row) = self
                .panel
                .as_ref()
                .and_then(|panel| panel.selected())
                .cloned()
        {
            self.carry_out(vec![Request::Change {
                row,
                change: Change::Action(action),
            }]);
            return;
        }
        self.run(target, action);
    }

    /// Applies `action` to `target` and shows the outcome on the HUD: what the
    /// device reports afterwards, or that there is no such device. A hotkey
    /// that finds nothing still consumed its key, as any bound combination
    /// does.
    fn run(&mut self, target: Target, action: Action) {
        self.run_change(target, Change::Action(action));
    }

    /// [`run`](Self::run) for anything a binding can change, a wheel's
    /// notches included. False only when the target is an application with no
    /// audio and `change` is a wheel's: the caller then gives the wheel back
    /// to whoever was under the pointer, and nothing is shown.
    fn run_change(&mut self, target: Target, change: Change) -> bool {
        let Some(settings) = self.settings.as_ref() else {
            return true;
        };
        let step = settings.step as f32;
        let kind = target.kind();
        let reading = match target {
            Target::Master => Some(
                mixer::apply_to_master(change, step)
                    .map_or(Reading::missing(kind), |state| Reading::new(kind, state)),
            ),
            Target::Mic => Some(
                mixer::apply_to_microphone(change, step)
                    .map_or(Reading::missing(kind), |state| Reading::new(kind, state)),
            ),
            Target::Focused | Target::Pointed => mixer::apply_to_application(target, change, step)
                .map(|(row, app, state)| Reading::application(row, app, state)),
        };
        let Some(reading) = reading else {
            // No audio under that window. A key or a click says so; a wheel
            // that did nothing has no right to flash a bar on every notch.
            if matches!(change, Change::Scroll(_)) {
                return false;
            }
            if let Some(hud) = self.hud.as_mut() {
                hud.show(Reading::missing(Kind::App), &settings.hud);
            }
            return true;
        };
        if let Some(hud) = self.hud.as_mut() {
            hud.show(reading, &settings.hud);
        }
        if target == Target::Mic {
            self.refresh_tray_icon();
        }
        true
    }

    /// A wheel binding has delta waiting: the sum of the notches since the
    /// last turn through the message loop, as one proportional change.
    fn on_mouse_wheel(&mut self, index: usize) {
        let delta = mouse::take_wheel(index);
        let Some(binding) = mouse::binding(index) else {
            return;
        };
        if delta != 0 {
            let notches = input::notches(delta, binding.invert);
            if !self.run_change(binding.target, Change::Scroll(notches)) {
                mouse::reinject(binding.input, delta);
            }
        }
        trim_memory();
    }

    /// A button binding fired, on the release.
    fn on_mouse_action(&mut self, index: usize) {
        if let Some(binding) = mouse::binding(index)
            && let Some(action) = binding.action
        {
            self.run_binding(binding.target, action);
        }
        trim_memory();
    }

    /// A watched endpoint changed from outside (never from our own writes: the
    /// callback filters those). Does what `<watch>` says for that flow.
    fn on_endpoint_changed(&mut self, flow: Flow) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        let (target, mode) = match flow {
            Flow::Render => (Target::Master, settings.watch.master),
            Flow::Capture => (Target::Mic, settings.watch.microphone),
        };
        match mode {
            WatchMode::Off => {}
            WatchMode::Tray => {
                if target == Target::Mic {
                    self.refresh_tray_icon();
                }
            }
            // Reads the device back and shows it; `Panel` changes nothing.
            WatchMode::Hud => self.run(target, Action::Mixer),
        }
        trim_memory();
    }

    /// The default device of `flow` changed: the watcher moves onto the new
    /// one, and the tray icon follows the new microphone's state. No HUD: a
    /// headset plugged in is not a volume change.
    fn on_default_device_changed(&mut self, flow: Flow) {
        if let Some(watchers) = self.watchers.as_mut() {
            watchers.rewatch(flow);
        }
        if flow == Flow::Capture {
            self.refresh_tray_icon();
        }
    }
    /// The pointer used the HUD: the wheel over it, a click or a drag on its bar,
    /// a click on its glyph or anywhere else. What it asks for is done here (the
    /// HUD touches no audio) and what came of it is drawn in place.
    fn on_hud_message(&mut self, msg: u32, lparam: LPARAM) {
        let Some(request) = self
            .hud
            .as_mut()
            .and_then(|hud| hud.on_message(msg, lparam))
        else {
            return;
        };
        match request {
            HudRequest::OpenPanel => self.toggle_panel(false),
            HudRequest::Change { row, change } => {
                let Some(step) = self.settings.as_ref().map(|settings| settings.step as f32) else {
                    return;
                };
                if let Ok(state) = mixer::apply_row(&row, change, step) {
                    if let Some(hud) = self.hud.as_mut() {
                        hud.redraw(state);
                    }
                    if row == RowId::Mic {
                        self.refresh_tray_icon();
                    }
                }
            }
        }
    }

    /// Opens the panel, or closes it when it is open. What it selects first is
    /// the row of the application in front, else the one under the pointer,
    /// else the master: read **before** the panel takes the focus, which would
    /// change the answer.
    fn toggle_panel(&mut self, from_tray: bool) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        if panel.is_open() {
            panel.close();
            trim_memory();
            return;
        }

        // The tray click that has just taken the focus from the panel is the
        // click that closes it.
        if from_tray && panel.just_lost_focus() {
            return;
        }

        let select =
            mixer::row_of_window(Target::Focused).or_else(|| mixer::row_of_window(Target::Pointed));
        let with = OpenWith {
            config: &settings.mixer,
            tray: self.tray.as_ref().and_then(|tray| tray.rect()),
            hud_position: settings.hud.position,
            look: &settings.hud,
            rows: mixer::read_rows(settings.mixer.system_sounds),
            select,
        };
        // The panel says it all: a bar held for the pointer on the icon goes.
        if let Some(hud) = self.hud.as_mut() {
            hud.hide();
        }
        if panel.open(with).is_err() {
            self.notify("Mixer", "The mixer could not be opened", Notify::Error);
        }
    }

    /// Re-reads the rows into the open panel.
    fn refresh_panel(&mut self) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        let rows = mixer::read_rows(settings.mixer.system_sounds);
        if let Some(panel) = self.panel.as_mut() {
            panel.update(rows);
        }
    }

    /// Does what the panel asked for, then shows it the result.
    fn carry_out(&mut self, requests: Vec<Request>) {
        let Some(settings) = self.settings.as_ref() else {
            return;
        };
        let step = settings.step as f32;
        let mut microphone = false;
        for Request::Change { row, change } in &requests {
            microphone |= *row == RowId::Mic;
            // A row that has gone away since the last refresh just fails.
            let _ = mixer::apply_row(row, *change, step);
        }
        if !requests.is_empty() {
            self.refresh_panel();
        }
        if microphone {
            self.refresh_tray_icon();
        }
    }

    fn on_panel_message(&mut self, msg: u32, wparam: WPARAM, lparam: LPARAM) {
        let Some(step) = self.settings.as_ref().map(|settings| settings.step as f32) else {
            return;
        };
        let Some(panel) = self.panel.as_mut() else {
            return;
        };
        let requests = panel.on_message(msg, wparam, lparam, step);
        let closed = !panel.is_open();
        self.carry_out(requests);
        if closed {
            // Closing drops the window and the rows: back to nothing resident.
            trim_memory();
        }
    }

    /// The panel's second: the rows are read again, unless a bar is being
    /// dragged, which they would move under the pointer.
    fn on_panel_timer(&mut self) {
        if self
            .panel
            .as_ref()
            .is_some_and(|panel| !panel.is_dragging())
        {
            self.refresh_panel();
        }
    }
}

/// Gives the pages of a finished load or a closed window back to Windows. Best
/// effort: a working set that stays large costs memory and nothing else.
fn trim_memory() {
    let _ = memory::trim_working_set();
}

/// `Hotkey::parse` adds `MOD_NOREPEAT`. Holding a volume key should keep
/// stepping, so a step action gets auto-repeat back; mute keeps the flag, or
/// holding it would flap the switch.
fn repeat_for(action: Action, hotkey: Hotkey) -> Hotkey {
    if action.notches().is_some() {
        Hotkey::new(
            HOT_KEY_MODIFIERS(hotkey.modifiers.0 & !MOD_NOREPEAT.0),
            hotkey.key,
        )
    } else {
        hotkey
    }
}

/// The tray icon while the microphone is muted: `rsc/y-coustic-mic-muted.ico`
/// when it is compiled in (resource 102), else a stock icon so nothing waits
/// on the art.
fn muted_icon() -> HICON {
    load_icon(IDI_MIC_MUTED, IconSize::Small).unwrap_or_else(|_| {
        unsafe { LoadIconW(None, IDI_ERROR) }.unwrap_or_else(|_| app_icon_or_stock(IconSize::Small))
    })
}

impl TrayApp for YCoustic {
    fn on_create(&mut self, hwnd: HWND) -> Result<()> {
        audio::init()?;
        self.hud = Some(Hud::new(hwnd));
        self.panel = Some(Panel::new(hwnd));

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
        if let Some(tray) = self.tray.as_mut() {
            // The shell refused: the icon stays missing until the taskbar restarts again; nothing else to try.
            let _ = tray.restore();
        }
    }

    fn on_activate(&mut self, hwnd: HWND) {
        // A second instance started: show what the user came for. For now,
        // the menu, where the cursor is.
        if let Ok(position) = monitor::cursor_position() {
            self.show_context_menu(hwnd, position);
        }
    }

    fn on_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_HOTKEY => {
                self.on_hotkey(wparam.0 as u32);
                Some(LRESULT(0))
            }
            WM_MOUSE_WHEEL => {
                self.on_mouse_wheel(wparam.0);
                Some(LRESULT(0))
            }
            WM_MOUSE_ACTION => {
                self.on_mouse_action(wparam.0);
                Some(LRESULT(0))
            }
            WM_ENDPOINT_CHANGED => {
                if let Some(flow) = Flow::from_wparam(wparam.0) {
                    self.on_endpoint_changed(flow);
                }
                Some(LRESULT(0))
            }
            WM_DEFAULT_DEVICE_CHANGED => {
                if let Some(flow) = Flow::from_wparam(wparam.0) {
                    self.on_default_device_changed(flow);
                }
                Some(LRESULT(0))
            }
            // Registered at run time, so a guard rather than a constant pattern; 0
            // means registration failed, and 0 is also `WM_NULL`.
            msg if msg != 0 && msg == self.reload_message => {
                self.load(hwnd);
                Some(LRESULT(0))
            }
            WM_TRAY_WHEEL => {
                self.on_tray_wheel();
                Some(LRESULT(0))
            }
            _ if hud::is_message(msg) => {
                self.on_hud_message(msg, lparam);
                Some(LRESULT(0))
            }
            _ if Panel::is_message(msg) => {
                self.on_panel_message(msg, wparam, lparam);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == TRAY_CLICK_TIMER => {
                self.on_click_timer(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == TRAY_HOVER_TIMER => {
                self.on_hover_timer(hwnd);
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == PANEL_REFRESH_TIMER => {
                self.on_panel_timer();
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == HUD_FADE_TIMER => {
                if let Some(hud) = self.hud.as_mut() {
                    hud.on_fade_timer();
                }
                Some(LRESULT(0))
            }
            WM_TIMER if wparam.0 == HUD_HIDE_TIMER => {
                if let Some(hud) = self.hud.as_mut() {
                    hud.on_timer();
                }
                trim_memory();
                Some(LRESULT(0))
            }
            WM_TRAY_CALLBACK => {
                let (event, position) = TrayEvent::decode(wparam, lparam);
                match event {
                    TrayEvent::ContextMenu => self.show_context_menu(hwnd, position),
                    TrayEvent::Select => self.on_tray_select(hwnd),
                    TrayEvent::DoubleClick => self.on_tray_double_click(hwnd),
                    TrayEvent::MiddleClick => {
                        let action = self
                            .settings
                            .as_ref()
                            .map(|settings| settings.tray.middle_click);
                        if let Some(action) = action {
                            self.run_tray_action(hwnd, action, false);
                        }
                    }
                    TrayEvent::PopupOpen => self.on_tray_popup_open(hwnd),
                    TrayEvent::PopupClose => self.on_tray_popup_close(hwnd),
                    _ => {}
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    fn on_destroy(&mut self) {
        self.watchers = None; // unregisters before the audio objects go
        self.hotkeys = None; // gives the keys back
        self.mouse = None; // unhooks
        self.panel = None;
        self.hud = None;
        self.tray = None; // removes the icon from the notification area
    }
}

fn main() -> ! {
    y_core::app::start(&APP, || YCoustic::new().into_handler(&APP))
}
