//! The smallest tray application: an icon near the clock, a menu on
//! right-click and a notification.
//!
//! ```text
//! cargo run -p y-core --example tray_app
//! ```

#![windows_subsystem = "windows"]

use y_core::app::TrayApp;
use y_core::ids::{IDM_FIRST, TRAY_ICON_ID, WM_TRAY_CALLBACK};
use y_core::prelude::*;
use y_core::resources::{IconSize, app_icon_or_stock};
use y_core::tray::{Notification, Notify, TrayEvent};
use y_core::window;

const APP: AppInfo = AppInfo::new("Tray example", "YpoLite.Example.Tray").single_instance();

const IDM_HELLO: u32 = IDM_FIRST;
const IDM_EXIT: u32 = IDM_FIRST + 1;

#[derive(Default)]
struct Example {
    tray: Option<TrayIcon>,
}

impl Example {
    fn show_menu(&mut self, hwnd: HWND, position: POINT) {
        let Ok(menu) = PopupMenu::new() else { return };
        let _ = menu.add_item(IDM_HELLO, "Say hello");
        let _ = menu.add_separator();
        let _ = menu.add_item(IDM_EXIT, "Exit");

        match menu.track(hwnd, position) {
            Some(IDM_HELLO) => self.say_hello(),
            Some(IDM_EXIT) => window::quit(0),
            _ => {}
        }
    }

    fn say_hello(&mut self) {
        if let Some(tray) = self.tray.as_mut() {
            let hello = Notification::new("Tray example", "Hello!").level(Notify::Info);
            let _ = tray.notify(&hello);
        }
    }
}

impl TrayApp for Example {
    fn on_create(&mut self, hwnd: HWND) -> Result<()> {
        self.tray = Some(TrayIcon::new(
            hwnd,
            TRAY_ICON_ID,
            WM_TRAY_CALLBACK,
            app_icon_or_stock(IconSize::Small),
            APP.name,
        )?);
        Ok(())
    }

    /// Explorer restarted: the icon must be added again.
    fn on_taskbar_created(&mut self) {
        if let Some(tray) = self.tray.as_mut() {
            let _ = tray.restore();
        }
    }

    fn on_message(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        if msg != WM_TRAY_CALLBACK {
            return None;
        }
        let (event, position) = TrayEvent::decode(wparam, lparam);
        if event == TrayEvent::ContextMenu {
            self.show_menu(hwnd, position);
        }
        Some(LRESULT(0))
    }

    fn on_destroy(&mut self) {
        self.tray = None; // removes the icon
    }
}

fn main() -> ! {
    y_core::app::start(&APP, || Example::default().into_handler(&APP))
}
