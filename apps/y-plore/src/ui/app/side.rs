//! The sidebar and what it holds: showing it and the keyboard focus, its
//! events and menus (the breadcrumb's menu is the same), the folder tree
//! view, the overlay of a drive, folder looks, the shelf and the favourites.

use windows::Win32::Foundation::{HWND, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, GetKeyState, VK_SHIFT};
use windows::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};
use windows::core::PCWSTR;
use y_core::menu::PopupMenu;
use y_core::monitor::cursor_position;
use y_core::window::{self, post_box};
use y_plore::arrange::{Arrangement, Entry, Group};
use y_plore::controls::text::wide;
use y_plore::folders;
use y_plore::look::Look;
use y_plore::model::history::TabSet;
use y_plore::model::is_start;
use y_plore::msgs::{WM_FAVOURITE_DONE, WM_SIDEBAR_COMMAND};
use y_plore::settings::favourites;

use crate::ui::navbar::{NavBar, Shortcut, with_key};
use crate::ui::settings_app::Screen;
use crate::ui::sidebar::{self, Event as SideEvent, Sidebar};
use crate::ui::tabmenu::TabCommand;
use crate::ui::view::Event as ViewEvent;
use crate::ui::{drivetip, lookpicker, toplevel};

use super::pane::Side;
use super::{App, DRIVE_TIP_MS, DRIVE_TIP_TIMER};

/// The commands of the bar's *…* menu, apart from the sidebar's.
const MORE_NEW_WINDOW: u32 = 20;
const MORE_SECOND_PANE: u32 = 21;
const MORE_GIT_PANEL: u32 = 22;
const MORE_EXIT: u32 = 23;

/// The commands that arrange the Places.
const PLACES_UP: u32 = 30;
const PLACES_DOWN: u32 = 31;
const PLACES_HIDE_GROUP: u32 = 32;
const PLACES_HIDE_ENTRY: u32 = 33;
const PLACES_SHOW_ALL: u32 = 34;
const PLACES_SETTINGS: u32 = 35;

/// A menu of commands about the folder `path` at `at` (screen): `items` are
/// (command, text), command 0 a separator. Modal, so it starts once the
/// handler has returned; the choice comes back as `WM_SIDEBAR_COMMAND` with
/// the command and `path`.
pub(super) fn command_menu(hwnd: HWND, path: String, at: POINT, items: &[(u32, &str)]) {
    let window = hwnd.0 as isize;
    let items: Vec<(u32, String)> = items
        .iter()
        .map(|(id, text)| (*id, text.to_string()))
        .collect();
    window::defer(move || {
        let hwnd = HWND(window as _);
        let Ok(menu) = PopupMenu::new() else { return };
        for (command, text) in &items {
            let _ = if *command == 0 {
                menu.add_separator()
            } else {
                menu.add_item(*command, text)
            };
        }
        let Some(command) = menu.track_below(hwnd, at) else {
            return;
        };
        let _ = post_box(hwnd, WM_SIDEBAR_COMMAND, WPARAM(command as usize), path);
    });
}

impl App {
    /// Ctrl+B, the bar's button: the sidebar shown or hidden. Hidden while it
    /// had the keyboard, the list gets it.
    pub(super) fn toggle_sidebar(&mut self, hwnd: HWND) {
        let Some(sidebar) = &mut self.sidebar else {
            return;
        };
        // Shown, but hidden for lack of room: hiding it would not be seen.
        if sidebar.is_squeezed() {
            self.notice =
                Some("No room for the sidebar beside two panes: widen the window".to_string());
            self.update_status(hwnd);
            return;
        }
        let had_keyboard = sidebar.is_active();
        sidebar.set_shown(!sidebar.is_shown());
        if sidebar.is_shown() {
            sidebar::refresh_if_stale(hwnd);
        }
        self.layout(hwnd);
        window::invalidate(hwnd, None);
        if had_keyboard {
            self.focus_list();
        }
        self.session_changed(hwnd);
    }

    pub(super) fn focus_list(&mut self) {
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.set_active(false);
        }
        // The focus pane's list (the main one while there is one pane).
        if let Some(list) = self.pane_window(self.focus_side()) {
            window::focus(list);
        }
    }

    /// The keyboard to the sidebar; the window itself holds the focus.
    pub(super) fn focus_sidebar(&mut self, hwnd: HWND) {
        if let Some(navbar) = &mut self.navbar {
            navbar.close_box(false);
        }
        if let Some(sidebar) = &mut self.sidebar {
            sidebar.set_active(true);
        }
        window::focus(hwnd);
        self.update_drive_tip(hwnd);
    }

    /// F6 / Shift+F6: the focus to the next part, the bar, the sidebar (if
    /// shown) and the list, around.
    pub(super) fn cycle_focus(&mut self, hwnd: HWND, forward: bool) {
        let shown = self.sidebar.as_ref().is_some_and(Sidebar::is_visible);
        let panel = self.git_panel_visible(hwnd);
        // Two panes: the second one is a part, right after the main one.
        let two = self.divider.is_some();
        // SAFETY: a plain query.
        let keyboard = unsafe { GetFocus() };
        let now = if self.navbar.as_ref().is_some_and(NavBar::is_open) {
            0
        } else if self.sidebar.as_ref().is_some_and(Sidebar::is_active) {
            1
        } else if self.git_panel_has_focus() {
            3
        } else if two && self.pane_window(Side::Second) == Some(keyboard) {
            4
        } else {
            2
        };
        let parts: Vec<usize> = [(0, true), (1, shown), (2, true), (4, two), (3, panel)]
            .into_iter()
            .filter_map(|(part, there)| there.then_some(part))
            .collect();
        let at = parts.iter().position(|&p| p == now).unwrap_or(0);
        let next = if forward {
            parts[(at + 1) % parts.len()]
        } else {
            parts[(at + parts.len() - 1) % parts.len()]
        };
        match next {
            0 => {
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.set_active(false);
                }
                if let Some(navbar) = &mut self.navbar {
                    navbar.open_from_location();
                }
            }
            1 => self.focus_sidebar(hwnd),
            4 | 2 if two => {
                if let Some(navbar) = &mut self.navbar {
                    navbar.close_box(false);
                }
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.set_active(false);
                }
                let side = if next == 4 { Side::Second } else { Side::Main };
                self.focus_pane_keyboard(hwnd, side);
            }
            3 => {
                if let Some(navbar) = &mut self.navbar {
                    navbar.close_box(false);
                }
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.set_active(false);
                }
                self.focus_git_panel();
            }
            _ => {
                if let Some(navbar) = &mut self.navbar {
                    navbar.close_box(false);
                }
                self.focus_list();
            }
        }
    }

    pub(super) fn on_side_event(&mut self, hwnd: HWND, event: SideEvent) {
        match event {
            SideEvent::Open(path) => self.navigate(hwnd, &path),
            // y-plore's tree shows no files.
            SideEvent::OpenFile(_) | SideEvent::PreviewFile(_) => {}
            SideEvent::OpenInTab(path) => self.open_in_tab(hwnd, &path, false),
            SideEvent::Menu(path, at) => self.sidebar_menu(hwnd, path, at),
            SideEvent::HeadingMenu(group, at) => self.heading_menu(hwnd, group, at),
            SideEvent::ToList => self.focus_list(),
            SideEvent::ViewChanged => self.session_changed(hwnd),
            SideEvent::Refresh => self.on_event(hwnd, Side::Main, ViewEvent::Refresh),
            SideEvent::ReorderShelf(from, to) => {
                if toplevel::reorder_shelf(from, to) {
                    sidebar::shelf_reordered();
                }
            }
            SideEvent::Resized => {
                self.layout(hwnd);
                self.session_changed(hwnd);
            }
        }
    }

    /// A place's menu (modal, so after this handler; the choice comes back
    /// with `WM_SIDEBAR_COMMAND`).
    fn sidebar_menu(&self, hwnd: HWND, path: String, at: POINT) {
        // What *This PC* can leave out, it offers to.
        let hide =
            sidebar::shown_entry(&path).map(|e| format!("Hide \"{}\" from This PC", e.title()));
        // Not a folder: only the ways to open it.
        if is_start(&path) {
            let mut items = vec![
                (3, "Open"),
                (1, "Open in new tab"),
                (2, "Open in new window"),
            ];
            if let Some(hide) = &hide {
                items.extend([(0, ""), (PLACES_HIDE_ENTRY, hide.as_str())]);
            }
            command_menu(hwnd, path, at, &items);
            return;
        }
        let favourite = self.is_favourite(&path);
        let shelved = toplevel::is_shelved(&path);
        let mut items = vec![
            (3, "Open"),
            (1, "Open in new tab"),
            (2, "Open in new window"),
            (0, ""),
            (
                5,
                if shelved {
                    "Take off shelf"
                } else {
                    "Put on shelf"
                },
            ),
            (
                4,
                if favourite {
                    "Remove from favourites"
                } else {
                    "Add to favourites"
                },
            ),
            (6, "Folder look…"),
            (0, ""),
            (9, "Manage favourites…"),
            (10, "Manage folder looks…"),
        ];
        if let Some(hide) = &hide {
            items.extend([(0, ""), (PLACES_HIDE_ENTRY, hide.as_str())]);
        }
        command_menu(hwnd, path, at, &items);
    }

    /// A heading's menu: its group moved or hidden. The choice comes back
    /// as the sidebar's does, with the group's name.
    fn heading_menu(&self, hwnd: HWND, group: Group, at: POINT) {
        let items = [
            (PLACES_UP, "Move up"),
            (PLACES_DOWN, "Move down"),
            (PLACES_HIDE_GROUP, "Hide this group"),
            (0, ""),
            (PLACES_SHOW_ALL, "Show everything"),
            (PLACES_SETTINGS, "Places settings…"),
        ];
        command_menu(hwnd, group.name().to_string(), at, &items);
    }

    /// The Places arranged as `change` leaves them: shown at once, and
    /// written in the folders file on a worker.
    fn arrange_places(&mut self, hwnd: HWND, change: impl FnOnce(&mut Arrangement)) {
        let mut arrangement = sidebar::arrangement();
        change(&mut arrangement);
        sidebar::set_arrangement(arrangement);
        let window = hwnd.0 as isize;
        std::thread::spawn(move || {
            let changed = folders::update(&folders::path(), |f| {
                f.places = arrangement;
                Ok(())
            });
            if let Err(error) = changed {
                let _ = post_box(HWND(window as _), WM_FAVOURITE_DONE, WPARAM(0), error);
            }
        });
    }

    /// The bar's *…* menu: what has no other place on screen. The choice
    /// comes back as the sidebar's does, about no folder.
    pub(super) fn more_menu(&self, hwnd: HWND, at: POINT) {
        let second = if self.paired() {
            with_key("Close second pane", Shortcut::CloseSecond)
        } else {
            with_key("Open second pane here", Shortcut::SecondPaneHere)
        };
        let panel = if self.git_panel_visible(hwnd) {
            "Hide git panel"
        } else {
            "Git panel"
        };
        let window = with_key("New window", Shortcut::NewWindow);
        let panel = with_key(panel, Shortcut::GitPanel);
        let exit = with_key("Exit Y-Plore", Shortcut::Exit);
        let items = [
            (MORE_NEW_WINDOW, window.as_str()),
            (MORE_SECOND_PANE, second.as_str()),
            (MORE_GIT_PANEL, panel.as_str()),
            (0, ""),
            (MORE_EXIT, exit.as_str()),
        ];
        command_menu(hwnd, String::new(), at, &items);
    }

    /// A breadcrumb segment's menu (slice 12): the folder it stands for, in
    /// a new tab or a new window, its path copied, on the shelf, a favourite,
    /// its properties. The choice comes back as the sidebar's does.
    pub(super) fn crumb_menu(&self, hwnd: HWND, path: String, at: POINT) {
        let favourite = self.is_favourite(&path);
        let shelved = toplevel::is_shelved(&path);
        let items = [
            (1, "Open in new tab"),
            (2, "Open in new window"),
            (0, ""),
            (7, "Copy path"),
            (
                5,
                if shelved {
                    "Take off shelf"
                } else {
                    "Put on shelf"
                },
            ),
            (
                4,
                if favourite {
                    "Remove from favourites"
                } else {
                    "Add to favourites"
                },
            ),
            (0, ""),
            (8, "Properties"),
        ];
        command_menu(hwnd, path, at, &items);
    }

    /// *Properties*: the shell's dialog for `folder` (or a file). It runs on a thread of
    /// the shell's own, and resolves the path there (a share that is away
    /// does not hold this window up).
    pub(super) fn show_properties(&self, hwnd: HWND, folder: &str) {
        let path = wide(folder);
        // SAFETY: a NUL-terminated path that outlives the call; the shell
        // copies it before returning.
        let _ = unsafe {
            SHObjectProperties(
                Some(hwnd),
                SHOP_FILEPATH,
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
            )
        };
    }

    pub(super) fn on_sidebar_command(&mut self, hwnd: HWND, command: usize, path: String) {
        // The menu's ids are small.
        match command as u32 {
            1 => self.open_in_tab(hwnd, &path, true),
            2 => {
                self.open_window(
                    hwnd,
                    TabSet::new(self.fresh_tab(&path)),
                    Some(toplevel::beside(hwnd)),
                );
            }
            4 => self.toggle_favourite(hwnd, &path),
            5 => self.toggle_shelf(hwnd, &path),
            7 => {
                self.notice = Some(if y_core::clipboard::set_text(hwnd, &path) {
                    format!("{path} copied")
                } else {
                    "Cannot copy the path".to_string()
                });
                self.update_status(hwnd);
            }
            8 => self.show_properties(hwnd, &path),
            9 => self.open_settings(hwnd, Screen::Favourites, ""),
            10 => self.open_settings(hwnd, Screen::Looks, ""),
            6 => {
                let anchor = self.sidebar.as_ref().and_then(|s| s.anchor_for(&path));
                self.open_look_picker(hwnd, &path, anchor);
            }
            MORE_NEW_WINDOW => self.new_window(hwnd),
            MORE_SECOND_PANE => {
                let command = if self.paired() {
                    TabCommand::CloseSecond
                } else {
                    TabCommand::OpenSecondHere
                };
                self.pair_shortcut(hwnd, command);
            }
            MORE_GIT_PANEL => self.git_panel_toggle(hwnd),
            MORE_EXIT => toplevel::exit(),
            PLACES_UP | PLACES_DOWN => {
                let shown = sidebar::shown_groups();
                if let Some(group) = Group::from_name(&path) {
                    self.arrange_places(hwnd, |a| {
                        a.move_group(group, command as u32 == PLACES_UP, |g| shown.contains(&g));
                    });
                }
            }
            PLACES_HIDE_GROUP => {
                if let Some(group) = Group::from_name(&path) {
                    self.arrange_places(hwnd, |a| a.show_group(group, false));
                }
            }
            PLACES_HIDE_ENTRY => {
                if let Some(entry) = sidebar::shown_entry(&path) {
                    self.arrange_places(hwnd, |a| a.show(entry, false));
                }
            }
            // What was moved stays where it is.
            PLACES_SHOW_ALL => self.arrange_places(hwnd, |a| {
                Group::ALL.into_iter().for_each(|g| a.show_group(g, true));
                Entry::ALL.into_iter().for_each(|e| a.show(e, true));
            }),
            PLACES_SETTINGS => self.open_settings(hwnd, Screen::Places, ""),
            _ => self.navigate(hwnd, &path),
        }
    }

    /// `Ctrl+Shift+E`: the sidebar's other view; a hidden sidebar comes back
    /// on the Folders.
    pub(super) fn toggle_sidebar_view(&mut self, hwnd: HWND) {
        let Some(sidebar) = &mut self.sidebar else {
            return;
        };
        if sidebar.is_shown() {
            if sidebar.toggle_view().is_some() {
                self.session_changed(hwnd);
            }
        } else {
            let _ = sidebar.set_view(true);
            self.toggle_sidebar(hwnd);
        }
    }

    /// The drive the pointer rests on (or the keyboard mark, in the sidebar)
    /// changed: the overlay of the old one goes, and the new one's comes after
    /// a moment.
    pub(super) fn update_drive_tip(&mut self, hwnd: HWND) {
        let want = self.sidebar.as_ref().and_then(Sidebar::drive_in_focus);
        if want == self.drive_tip {
            return;
        }
        self.hide_drive_tip(hwnd);
        if want.is_some() {
            window::set_timer(hwnd, DRIVE_TIP_TIMER, DRIVE_TIP_MS);
        }
        self.drive_tip = want;
    }

    /// The overlay goes, and no other is waited for.
    pub(super) fn hide_drive_tip(&mut self, hwnd: HWND) {
        drivetip::hide();
        if self.drive_tip.take().is_some() {
            window::kill_timer(hwnd, DRIVE_TIP_TIMER);
        }
    }

    /// The drive has been rested on long enough: its overlay opens beside its
    /// row, from what the places worker read.
    pub(super) fn show_drive_tip(&mut self, hwnd: HWND) {
        window::kill_timer(hwnd, DRIVE_TIP_TIMER);
        let Some(root) = self.drive_tip.clone() else {
            return;
        };
        let Some((name, drive)) = sidebar::drive_info(&root) else {
            return;
        };
        let Some(at) = self.sidebar.as_ref().and_then(|s| s.anchor_for(&root)) else {
            return;
        };
        let at = window::to_screen(hwnd, at);
        drivetip::show(hwnd, at, &name, &drive, self.frame.palette());
    }

    /// *Folder look…*: the picker opens next to the element it is about, at
    /// `anchor` (a client point: under the tab, beside the sidebar's row), or
    /// at the pointer if there is none.
    pub(super) fn open_look_picker(&self, hwnd: HWND, folder: &str, anchor: Option<POINT>) {
        let at = match anchor {
            Some(at) => window::to_screen(hwnd, at),
            None => cursor_position().unwrap_or_default(),
        };
        lookpicker::show(
            hwnd,
            at,
            folder,
            toplevel::look_for(folder),
            self.frame.palette(),
        );
    }

    /// A choice in the picker: the look goes in `y-plore-folders.xml`, on the
    /// favourite's line or in `<looks>` (a worker changes the file, the
    /// watcher brings it back; the windows show it at once meanwhile).
    pub(super) fn on_look_chosen(&mut self, hwnd: HWND, folder: &str, look: Look) {
        if self.is_favourite(folder) {
            toplevel::set_favourite_look(folder, look.clone());
        } else {
            toplevel::set_look(folder, look.clone());
        }
        let (folder, window) = (folder.to_string(), hwnd.0 as isize);
        std::thread::spawn(move || {
            let changed = folders::update(&folders::path(), |f| {
                f.set_look(&folder, look.clone());
                Ok(())
            });
            if let Err(error) = changed {
                let _ = post_box(HWND(window as _), WM_FAVOURITE_DONE, WPARAM(0), error);
            }
        });
    }

    /// Ctrl+S, the menus: `folder` put on the shelf (last), or taken off. The
    /// shelf is the process's, so every window's sidebar follows.
    pub(super) fn toggle_shelf(&mut self, hwnd: HWND, folder: &str) {
        let said = if toplevel::unshelve(folder) {
            format!("{folder} taken off the shelf")
        } else if toplevel::shelve(folder) {
            format!("{folder} put on the shelf")
        } else {
            return;
        };
        sidebar::shelf_changed(hwnd);
        self.notice = Some(said);
        self.update_status(hwnd);
    }

    pub(super) fn is_favourite(&self, folder: &str) -> bool {
        self.settings
            .favourites
            .iter()
            .any(|f| favourites::same_folder(&f.path, folder))
    }

    /// Ctrl+D, the menus: `folder` added to the favourites, or removed. The
    /// folders' file is changed on a worker (`WM_FAVOURITE_DONE` says how it went);
    /// the watcher then reads it again, for every window.
    pub(super) fn toggle_favourite(&mut self, hwnd: HWND, folder: &str) {
        let add = !self.is_favourite(folder);
        let folder = folder.to_string();
        let window = hwnd.0 as isize;
        std::thread::spawn(move || {
            let said = match folders::update(&folders::path(), |f| {
                if add {
                    f.add_favourite(&folder)
                } else {
                    f.remove_favourite(&folder)
                }
            }) {
                Ok(()) if add => format!("{folder} added to the favourites"),
                Ok(()) => format!("{folder} removed from the favourites"),
                Err(error) => error,
            };
            let _ = post_box(HWND(window as _), WM_FAVOURITE_DONE, WPARAM(0), said);
        });
    }

    /// Alt+1…9 (or a favourite's own key): it opens in the current tab.
    pub(super) fn open_favourite(&mut self, hwnd: HWND, index: usize) {
        if let Some(favourite) = self.settings.favourites.get(index) {
            let path = favourite.path.clone();
            self.navigate(hwnd, &path);
        }
    }

    /// `WM_KEYDOWN` while the sidebar has the keyboard.
    pub(super) fn on_side_key(&mut self, hwnd: HWND, wparam: WPARAM) {
        // SAFETY: a plain key state query.
        let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
        let event = self
            .sidebar
            .as_mut()
            .and_then(|s| s.key_down(wparam.0 as u16, shift));
        if let Some(event) = event {
            self.on_side_event(hwnd, event);
        }
        self.update_drive_tip(hwnd);
    }
}
