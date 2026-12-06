//! The tray menus: the main menu on the icon, and the small one of a hidden
//! window's own icon.
//!
//! Both are `impl YSnap` blocks: they read the application's state and call
//! back into it with the command the user chose.
//!
//! Adding an item ignores the result throughout: an item that could not be
//! added is missing from the menu, which is cosmetic, and there is nothing
//! to retry while the menu is being built.

use windows::Win32::Foundation::{HWND, POINT};
use y_core::{
    icon::Bitmap,
    ids::IDM_FIRST,
    memory,
    menu::{ICON_SIZE, PopupMenu},
    tray::Notify,
};

use crate::hidden;
use crate::{APP, YSnap, ipc};

const IDM_RELOAD: u32 = IDM_FIRST;
const IDM_OPEN_CONFIG: u32 = IDM_FIRST + 1;
const IDM_EXIT: u32 = IDM_FIRST + 2;
const IDM_SETTINGS: u32 = IDM_FIRST + 3;
const IDM_ABOUT: u32 = IDM_FIRST + 4;
const IDM_RESTORE_ALL: u32 = IDM_FIRST + 5;
// The menu of a hidden window's own icon. The commands of the traynized
// entries start at `hidden::IDM_ENTRY_FIRST`, well clear of these.
const IDM_ENTRY_OPEN: u32 = IDM_FIRST + 6;
const IDM_ENTRY_CLOSE: u32 = IDM_FIRST + 7;
const IDM_STARTUP: u32 = IDM_FIRST + 8;
const IDM_FIND_MOUSE: u32 = IDM_FIRST + 9;

impl YSnap {
    /// The main menu: what is hidden, the state of the configuration, then the
    /// commands. Runs its own message loop until the user picks or dismisses.
    pub(crate) fn show_menu(&mut self, hwnd: HWND, position: POINT) {
        // Declared before the menu so it is dropped after it: Windows does
        // not free an item's bitmap, and the menu reads it until it is gone.
        let mut icons: Vec<Bitmap> = Vec::new();
        let Ok(mut menu) = PopupMenu::new() else {
            return;
        };

        let _ = menu.add_disabled_item(APP.name);
        let _ = menu.add_separator();

        self.add_hidden_section(&menu, &mut icons);

        match (&self.problem, self.settings()) {
            (Some(problem), _) => {
                let _ = menu.add_disabled_item(problem);
            }
            (None, Some(settings)) => {
                let summary = format!(
                    "{} hotkeys, {} overlay actions",
                    settings.hotkeys.len(),
                    settings.overlay.items.len()
                );
                let _ = menu.add_disabled_item(&summary);
            }
            (None, None) => {}
        }

        let _ = menu.add_item(IDM_FIND_MOUSE, "Find the mouse pointer");
        let _ = menu.add_separator();

        // Kept in a submenu so the tray menu itself stays short.
        if let Ok(configuration) = PopupMenu::new() {
            let _ = configuration.add_item(IDM_SETTINGS, "Settings…");
            let _ = configuration.add_item(IDM_OPEN_CONFIG, "Edit y-snap.xml");
            let _ = configuration.add_item(IDM_RELOAD, "Reload configuration");
            let _ = configuration.add_separator();
            let startup = y_core::startup::is_enabled(ipc::STARTUP_NAME);
            let _ = configuration.add_check_item(IDM_STARTUP, "Start with Windows", startup);
            let _ = menu.add_submenu("Configuration", configuration);
        }
        let _ = menu.add_separator();
        let _ = menu.add_item(IDM_ABOUT, "About");
        let _ = menu.add_item(IDM_EXIT, "Exit");

        match menu.track(hwnd, position) {
            Some(IDM_FIND_MOUSE) => self.find_mouse(None),
            Some(IDM_SETTINGS) => self.open_settings(),
            Some(IDM_RELOAD) => self.load(hwnd),
            Some(IDM_OPEN_CONFIG) => self.open_config(),
            Some(IDM_STARTUP) => self.toggle_startup(),
            Some(IDM_ABOUT) => self.show_about(),
            Some(IDM_RESTORE_ALL) => self.hidden.restore_all(),
            Some(IDM_EXIT) => self.quit(hwnd),
            Some(id) => {
                if let Some(slot) = hidden::slot_of_menu_id(id) {
                    self.hidden.restore(slot);
                }
            }
            None => {}
        }

        let _ = memory::trim_working_set(); // best effort: a page kept is only memory
    }

    /// Flips the `Run` registration, telling the user when it fails.
    fn toggle_startup(&mut self) {
        let enable = !y_core::startup::is_enabled(ipc::STARTUP_NAME);
        if let Err(error) = y_core::startup::set_enabled(ipc::STARTUP_NAME, enable) {
            let message = format!("Could not change Start with Windows: {error}");
            self.notify(APP.name, &message, Notify::Error);
        }
    }

    /// The traynized windows at the top of the menu, one item each with the
    /// window's own icon, and a way to bring everything back. Nothing at all
    /// when nothing is hidden.
    ///
    /// `icons` receives the item bitmaps, which the caller must keep alive
    /// until the menu is closed.
    fn add_hidden_section(&self, menu: &PopupMenu, icons: &mut Vec<Bitmap>) {
        let mut any = false;

        for entry in self.hidden.traynized() {
            if !any {
                let _ = menu.add_titled_separator("Hidden windows");
                any = true;
            }

            let id = hidden::menu_id(entry.slot);
            let _ = menu.add_item(id, &menu_label(&entry.title, &entry.app));

            if let Some(bitmap) = entry
                .icon
                .as_ref()
                .and_then(|icon| icon.to_bitmap(ICON_SIZE))
            {
                let _ = menu.set_item_icon(id, bitmap.handle());
                icons.push(bitmap);
            }
        }

        // Iconized windows are not listed (their icon is the way back), but
        // "restore all" is worth offering whatever is hidden.
        if !self.hidden.is_empty() {
            let _ = menu.add_item(IDM_RESTORE_ALL, "Restore all hidden windows");
            let _ = menu.add_separator();
        }
    }

    /// The right-click menu of an iconized window's own icon: the window's
    /// application as a heading, then *Open* and *Close*.
    pub(crate) fn show_entry_menu(&mut self, hwnd: HWND, slot: usize, position: POINT) {
        let Some(entry) = self.hidden.get(slot) else {
            return;
        };
        let window = entry.window;
        let heading = if entry.app.is_empty() {
            entry.title.clone()
        } else {
            entry.app.clone()
        };

        let Ok(menu) = PopupMenu::new() else { return };
        let _ = menu.add_titled_separator(&heading.replace('&', "&&"));
        let _ = menu.add_item(IDM_ENTRY_OPEN, "Open");
        let _ = menu.add_item(IDM_ENTRY_CLOSE, "Close");

        let chosen = menu.track(hwnd, position);

        // The menu runs its own message loop, and the window may have gone
        // (or the slot been reused) while it was open: act only on the same
        // window.
        if self.hidden.get(slot).map(|entry| entry.window) != Some(window) {
            return;
        }
        match chosen {
            Some(IDM_ENTRY_OPEN) => {
                self.hidden.restore(slot);
            }
            Some(IDM_ENTRY_CLOSE) => self.hidden.close(slot),
            _ => {}
        }
    }
}

/// What a traynized window's menu item says: its title, cut to a reasonable
/// width, or the application's name for a window with none. `&` is doubled,
/// because a menu reads it as a mnemonic marker and a title such as
/// "Q&A — Notes" would lose a letter.
fn menu_label(title: &str, app: &str) -> String {
    let text = if title.is_empty() { app } else { title };
    hidden::shorten(text, hidden::MENU_TITLE_MAX).replace('&', "&&")
}
