//! The list and its files: the list's events, file operations and their
//! outcome, the context menu, the watcher of the folder shown, type-to-filter.

use std::path::Path;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_ESCAPE, VK_SHIFT};
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer};
use y_core::monitor::cursor_position;
use y_core::window::{self, lparam_point, post_box};
use y_plore::fileops::{self, FileOps, Job};
use y_plore::menuhost::{self, MenuResult, SpawnArgs};
use y_plore::msgs::{WM_DRAGDONE, WM_FILEOP, WM_MENU_DONE};
use y_plore::popmenu::{self, Close, Controller, Outcome};
use y_plore::{clipfiles, dragdrop};

use crate::ui::clipmarks::{self, Refresh};
use crate::ui::contextmenu::{self as menu, items as menu_items};
use crate::ui::filecache;
use crate::ui::gitstyle;
use crate::ui::navbar::NavBar;
use crate::ui::sidebar;
use crate::ui::startpage::TileMenu;
use crate::ui::toplevel;
use crate::ui::view::control::Column;
use crate::ui::view::{Event, View};

use super::{App, CLIP_TIMER, STATUS_TIMER, WATCH_TIMER, count};

/// The header's menu needs nothing of the menu while it is open.
struct Plain;

impl Controller for Plain {}

impl App {
    /// Hands a job to the file-operations thread (started on first use).
    pub(super) fn submit(&mut self, hwnd: HWND, job: Job) {
        self.ops
            .get_or_insert_with(|| FileOps::new(hwnd, WM_FILEOP))
            .submit(job);
    }

    /// A job ended: say if it failed, read the folder again (the list shows
    /// what the shell did), and select what was created or renamed.
    pub(super) fn on_file_op(&mut self, hwnd: HWND, lparam: LPARAM) {
        // SAFETY: posted by `FileOps` for this message, taken once.
        let outcome = unsafe { fileops::take(lparam) };
        match &outcome.result {
            Ok(false) => {}
            Ok(true) => {
                if let Some(view) = &mut self.view {
                    view.forget_pending();
                }
            }
            Err(error) => {
                if let Some(view) = &mut self.view {
                    view.forget_pending();
                }
                self.notice = Some(format!("{} failed: {error}", outcome.label));
            }
        }
        self.settled = None;
        self.show(hwnd);
    }

    /// The changes stopped coming: read the folder again, keeping the
    /// selection and the place in the list, unless that would disturb the
    /// user (a name is being edited, a listing is under way): then later.
    pub(super) fn on_watch_timer(&mut self, hwnd: HWND) {
        let Some(view) = &mut self.view else { return };
        let Some(since) = self.dirty else {
            // SAFETY: our own window and timer.
            let _ = unsafe { KillTimer(Some(hwnd), WATCH_TIMER) };
            return;
        };
        if view.is_loading() || view.is_editing() {
            return; // the timer fires again
        }
        // SAFETY: our own window and timer.
        let _ = unsafe { KillTimer(Some(hwnd), WATCH_TIMER) };
        self.dirty = None;
        // A listing that began after the change already shows it.
        if view.requested() > since {
            return;
        }
        view.remember_selection();
        self.show_folder(hwnd, true);
    }

    /// Right-click, Shift+F10 or the menu key on the list: our own menu (the
    /// shell's behind "More options…"). It is a modal loop, so it starts once
    /// this handler has returned (`window::defer`) and tells us how it ended
    /// with `WM_MENU_DONE`.
    pub(super) fn on_context_menu(&mut self, hwnd: HWND, lparam: LPARAM) {
        let Some(view) = &mut self.view else { return };
        let keyboard = lparam.0 == -1;
        let at = if keyboard {
            view.focused_point()
                .unwrap_or_else(|| cursor_position().unwrap_or_default())
        } else {
            POINT {
                x: lparam_point(lparam).0,
                y: lparam_point(lparam).1,
            }
        };
        // A click on the empty part of the list is about the folder.
        if !keyboard && view.row_at(at).is_none() {
            view.clear_selection();
        }
        let Some(view) = &self.view else { return };
        let paths = view.selected_paths();
        let dir = view.dir().to_string();
        // The folder the menu is about: the one selected, or this one.
        let about = if paths.is_empty() {
            Some(dir.as_str())
        } else {
            paths.first().map(String::as_str)
        };
        let favourite = about.is_some_and(|folder| self.is_favourite(folder));
        // Deleted rows alone are not on disk: no folder's menu, no shell's.
        let deleted = view.only_deleted_selected();
        let items = if deleted {
            menu::deleted_items()
        } else {
            menu_items(
                paths.len(),
                paths.len() == 1 && view.first_selected_is_dir(),
                clipfiles::has_files(),
                favourite,
                about.is_some_and(toplevel::is_shelved),
                self.git_menu(),
            )
        };
        let dark = self.frame.is_dark();
        // Shift with a mouse click goes straight to the shell menu; Shift+F10
        // is only the keyboard way to the same menu as the menu key.
        // SAFETY: reads the keyboard state of this thread.
        let extended = !deleted && !keyboard && unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let result = menuhost::show_menu(
                hwnd,
                &items,
                dark,
                SpawnArgs {
                    parent: window,
                    at,
                    extended,
                    dir,
                    paths,
                },
            );
            let _ = post_box(hwnd, WM_MENU_DONE, WPARAM(0), result);
        });
    }

    /// A right click on the list's header: its own menu (own list plan, N2),
    /// about `column` if one was under the pointer. Not for today's list,
    /// which cannot hide a column. A modal loop: it starts once this handler
    /// has returned, and its choice comes back as `WM_MENU_DONE`.
    fn on_header_menu(&mut self, hwnd: HWND, column: Option<Column>, at: (i32, i32)) {
        let Some(columns) = self.view.as_ref().and_then(View::optional_columns) else {
            return;
        };
        self.header_column = column;
        let style = gitstyle::current();
        let has_git = columns.iter().any(|&(c, _)| c == Column::Git);
        let git = menu::HeaderGit {
            menu: self.git_menu(),
            off: !self.settings.git.enabled,
            words: has_git.then_some(style.words),
        };
        let items = menu::header_items(&columns, column, git);
        let dark = self.frame.is_dark();
        let window = hwnd.0 as isize;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let at = POINT { x: at.0, y: at.1 };
            let result = match popmenu::track(hwnd, &items, at, dark, &mut Plain) {
                Ok(Outcome {
                    close: Close::Chose(id),
                    ..
                }) => MenuResult::Chose(id),
                Ok(_) => MenuResult::Done,
                Err(error) => MenuResult::Failed(format!("The menu failed: {}", error.message())),
            };
            let _ = post_box(hwnd, WM_MENU_DONE, WPARAM(0), result);
        });
    }

    /// An entry of the header's menu; false if `id` is not one.
    fn on_header_choice(&mut self, id: u32) -> bool {
        if let Some(column) = menu::id_column(id) {
            // The choice is the process's (the state file's): every window
            // follows, here too, through `WM_LOOKS`.
            let word = column.key().to_string();
            let mut hidden = toplevel::hidden_columns();
            if hidden.contains(&word) {
                hidden.retain(|w| *w != word);
            } else if column != Column::Name {
                hidden.push(word);
            }
            toplevel::set_hidden_columns(hidden);
            return true;
        }
        let Some(view) = &mut self.view else {
            return false;
        };
        match id {
            menu::ID_GIT_WORDS => {
                // For this session: `y-plore.xml` read again gives its own.
                let mut style = (*gitstyle::current()).clone();
                style.words = !style.words;
                if gitstyle::set(&style) {
                    toplevel::looks_changed();
                }
            }
            menu::ID_FIT => {
                if let Some(column) = self.header_column {
                    view.fit_column(column);
                }
            }
            menu::ID_FIT_ALL => {
                let shown = view.optional_columns().unwrap_or_default();
                view.fit_column(Column::Name);
                for (column, _) in shown.into_iter().filter(|&(_, shown)| shown) {
                    view.fit_column(column);
                }
            }
            menu::ID_RESET_COLUMNS => {
                view.reset_columns();
                toplevel::set_hidden_columns(Vec::new());
            }
            _ => return false,
        }
        true
    }

    /// The columns hidden in the state file, on this window's list.
    pub(super) fn apply_hidden_columns(&mut self) {
        let hidden: Vec<Column> = toplevel::hidden_columns()
            .iter()
            .filter_map(|word| Column::of_word(word))
            .collect();
        if let Some(view) = &mut self.view {
            view.set_hidden_columns(&hidden);
        }
    }

    /// The menu of a start page's tile (`WM_START_MENU`): as the header's, a
    /// modal loop once this handler has returned.
    pub(super) fn on_start_menu(&mut self, hwnd: HWND, menu: TileMenu) {
        self.start_menu = Some(menu.path);
        let items = menu::start_items(menu.recent && toplevel::remembers_folders());
        let dark = self.frame.is_dark();
        let window = hwnd.0 as isize;
        let at = menu.at;
        window::defer(move || {
            let hwnd = HWND(window as _);
            let at = POINT { x: at.0, y: at.1 };
            let result = match popmenu::track(hwnd, &items, at, dark, &mut Plain) {
                Ok(Outcome {
                    close: Close::Chose(id),
                    ..
                }) => MenuResult::Chose(id),
                Ok(_) => MenuResult::Done,
                Err(error) => MenuResult::Failed(format!("The menu failed: {}", error.message())),
            };
            let _ = post_box(hwnd, WM_MENU_DONE, WPARAM(0), result);
        });
    }

    /// An entry of a start page tile's menu; false if `id` is not one.
    fn on_start_choice(&mut self, hwnd: HWND, id: u32) -> bool {
        let Some(path) = self.start_menu.clone() else {
            return false;
        };
        match id {
            menu::ID_START_OPEN => self.navigate(hwnd, &path),
            menu::ID_START_OPEN_TAB => self.open_in_tab(hwnd, &path, false),
            menu::ID_RECENT_REMOVE => {
                toplevel::forget_recent(&path);
                self.notice = Some(format!("{path} removed from the recent folders"));
                self.update_status(hwnd);
            }
            menu::ID_RECENT_CLEAR => {
                toplevel::clear_recent();
                self.notice = Some("The recent folders are cleared".to_string());
                self.update_status(hwnd);
            }
            menu::ID_RECENT_OFF => self.stop_remembering(hwnd),
            _ => return false,
        }
        true
    }

    /// "Stop remembering folders": forgotten at once, in every window, and
    /// `<recent keep="0">` written to `y-plore.xml` (on a worker; its watcher
    /// then reads it again), so it stays so. Turned back on in the file.
    fn stop_remembering(&mut self, hwnd: HWND) {
        toplevel::set_recent_keep(0);
        let window = hwnd.0 as isize;
        std::thread::spawn(move || {
            let file = y_plore::settings::path();
            let said = match y_plore::settings::favourites::edit_recent_keep(&file, 0) {
                Ok(()) => "Folders are no longer remembered (<recent keep=\"0\"> in y-plore.xml)"
                    .to_string(),
                Err(error) => format!("Forgotten until y-plore closes; {error}"),
            };
            let _ = post_box(
                HWND(window as _),
                y_plore::msgs::WM_FAVOURITE_DONE,
                WPARAM(0),
                said,
            );
        });
    }

    /// An entry of our menu was chosen: the same as the key that does it.
    pub(super) fn on_menu_choice(&mut self, hwnd: HWND, id: u32) {
        if self.on_header_choice(id) || self.on_start_choice(hwnd, id) {
            return;
        }
        let event = match id {
            menu::ID_CUT => Event::Copy { cut: true },
            menu::ID_COPY => Event::Copy { cut: false },
            menu::ID_PASTE => Event::Paste,
            menu::ID_RENAME => Event::Rename,
            menu::ID_DELETE => Event::Delete { permanent: false },
            menu::ID_DELETE_PERMANENT => Event::Delete { permanent: true },
            menu::ID_COPY_PATH => Event::CopyPath,
            menu::ID_NEW_FOLDER => Event::NewFolder,
            menu::ID_REFRESH => Event::Refresh,
            menu::ID_FAVOURITE => {
                let Some(view) = &self.view else { return };
                let folder = view
                    .selected_folders()
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| view.dir().to_string());
                self.toggle_favourite(hwnd, &folder);
                return;
            }
            menu::ID_SHELF => {
                let Some(view) = &self.view else { return };
                let folder = view
                    .selected_folders()
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| view.dir().to_string());
                self.toggle_shelf(hwnd, &folder);
                return;
            }
            menu::ID_GIT_TRUST | menu::ID_GIT_TOGGLE => {
                self.git_toggle(hwnd);
                return;
            }
            menu::ID_GIT_DEFAULT => {
                self.git_toggle_default(hwnd);
                return;
            }
            menu::ID_GIT_UNTRUST => {
                self.git_untrust(hwnd);
                return;
            }
            menu::ID_OPEN_TAB => {
                let Some(view) = &self.view else { return };
                let folders = view.selected_folders();
                self.open_folders_in_tabs(hwnd, &folders, false);
                return;
            }
            menu::ID_OPEN => {
                let Some(view) = &self.view else { return };
                let Some(path) = view.selected_paths().into_iter().next() else {
                    return;
                };
                if view.first_selected_is_dir() {
                    self.navigate(hwnd, &path);
                } else {
                    y_core::shell::open(Path::new(&path));
                }
                return;
            }
            _ => return,
        };
        self.on_event(hwnd, event);
    }

    /// Whether `event` is about what is selected (or the row it names) and
    /// that is deleted: there is nothing on disk to act on, which is said.
    fn refused_as_deleted(&mut self, hwnd: HWND, event: &Event) -> bool {
        let Some(view) = &self.view else { return false };
        let refused = match event {
            Event::Open(row) => view.is_deleted_row(*row),
            Event::Copy { .. }
            | Event::Delete { .. }
            | Event::Rename
            | Event::OpenInTabs { .. } => view.only_deleted_selected(),
            _ => false,
        };
        if refused {
            self.notice = Some("Deleted: it is not on disk".to_string());
            self.update_status(hwnd);
        }
        refused
    }

    pub(super) fn on_event(&mut self, hwnd: HWND, event: Event) {
        if self.refused_as_deleted(hwnd, &event) {
            return;
        }
        match event {
            Event::HeaderMenu { column, at } => self.on_header_menu(hwnd, column, at),
            Event::Open(row) => {
                let Some((path, is_dir)) = self.view.as_ref().and_then(|v| v.path_of_row(row))
                else {
                    return;
                };
                if is_dir {
                    self.navigate(hwnd, &path);
                } else {
                    y_core::shell::open(Path::new(&path));
                }
            }
            Event::Up => self.go_up(hwnd),
            Event::Refresh => {
                // Reading the same folder again: a failure stays here, with
                // its error in the list's place (nothing to go back to).
                self.settled = None;
                self.notice = None;
                // The tree is verified too, once the list has read.
                if let Some(sidebar) = &mut self.sidebar {
                    sidebar.start_verify();
                }
                if let Some(view) = &self.view {
                    view.reload_icons();
                }
                self.show(hwnd);
            }
            Event::ToggleHidden => {
                if let Some(view) = &mut self.view {
                    view.toggle_hidden();
                }
                self.update_status(hwnd);
            }
            Event::CancelCut => {
                if clipmarks::cancel_cut(hwnd) {
                    self.notice = Some("Cut cancelled: nothing will move".to_string());
                    self.update_status(hwnd);
                    // The other windows hear of the emptied clipboard.
                    if let Some(view) = &self.view {
                        view.repaint();
                    }
                }
            }
            Event::ClearFilter => {
                // The box is emptied; its change reaches the list as the
                // typed ones do.
                if let Some(navbar) = &mut self.navbar {
                    navbar.set_filter_text("");
                }
            }
            Event::Trim => {
                if let Some(stats) = &self.stats {
                    stats.log(sidebar::tree_cache_text());
                    sidebar::trim_tree_cache();
                    stats.log(sidebar::tree_cache_text());
                    stats.log(filecache::stats_text());
                    filecache::trim();
                    stats.log(filecache::stats_text());
                    stats.log(stats.trim_line());
                    self.update_status(hwnd);
                }
            }
            Event::Sort(key) => {
                self.tabs.active_mut().sort_by(key);
                if let Some(view) = &mut self.view {
                    view.set_sort(self.tabs.active().sort());
                }
            }
            Event::Zoom(up) => self.zoom(hwnd, up),
            Event::Selection => {
                // SAFETY: our own window and timer.
                let _ = unsafe { SetTimer(Some(hwnd), STATUS_TIMER, 60, None) };
            }
            Event::Rename => {
                if let Some(view) = &mut self.view {
                    view.begin_rename();
                }
            }
            Event::NewFolder => {
                let Some(view) = &mut self.view else { return };
                let name = view.unused_name("New folder");
                let dir = view.dir().to_string();
                view.select_when_listed(&name, true);
                self.notice = None;
                self.submit(hwnd, Job::NewFolder { dir, name });
            }
            Event::Copy { cut } => {
                let Some(view) = &self.view else { return };
                let items = view.selected_paths();
                if !items.is_empty() && clipfiles::put(hwnd, &items, cut) {
                    self.notice = Some(format!(
                        "{} on the clipboard to {}",
                        count(items.len()),
                        if cut { "move" } else { "copy" }
                    ));
                    self.update_status(hwnd);
                }
            }
            Event::CopyPath => {
                let Some(view) = &self.view else { return };
                // Text only, so a deleted row's path can be among them.
                let mut items = view.selected_path_texts();
                if items.is_empty() {
                    items.push(view.dir().to_string());
                }
                if y_core::clipboard::set_text(hwnd, &items.join("\r\n")) {
                    self.notice = Some(if items.len() == 1 {
                        "Path copied as text".to_string()
                    } else {
                        format!("{} paths copied as text", items.len())
                    });
                    self.update_status(hwnd);
                }
            }
            Event::Paste => {
                let Some(dest) = self.view.as_ref().map(|v| v.dir().to_string()) else {
                    return;
                };
                let Some((items, cut)) = clipfiles::get() else {
                    self.notice = Some("Nothing to paste".to_string());
                    self.update_status(hwnd);
                    return;
                };
                self.notice = None;
                if cut {
                    // What was cut moves once: a second paste has nothing.
                    clipfiles::clear(hwnd);
                    self.submit(hwnd, Job::Move { items, dest });
                } else {
                    self.submit(hwnd, Job::Copy { items, dest });
                }
            }
            Event::OpenInTabs { foreground } => {
                let Some(view) = &self.view else { return };
                let folders = view.selected_folders();
                self.open_folders_in_tabs(hwnd, &folders, foreground);
            }
            Event::Drag => {
                let Some(view) = &self.view else { return };
                let items = view.selected_paths();
                if items.is_empty() {
                    return;
                }
                let dir = view.dir().to_string();
                let window = hwnd.0 as isize;
                // The drag is a modal loop: it starts once this handler has
                // returned, never inside it (`window::defer`).
                window::defer(move || {
                    let hwnd = HWND(window as _);
                    let effect = match dragdrop::drag_out(hwnd, &dir, &items) {
                        Ok(effect) => effect as usize,
                        Err(_) => usize::MAX,
                    };
                    // SAFETY: posting to our own window.
                    let _ =
                        unsafe { PostMessageW(Some(hwnd), WM_DRAGDONE, WPARAM(effect), LPARAM(0)) };
                });
            }
            Event::Delete { permanent } => {
                let Some(view) = &self.view else { return };
                let items = view.selected_paths();
                if items.is_empty() {
                    return;
                }
                let (job, ask) = if permanent {
                    (Job::Delete(items), self.settings.confirm_permanent_delete)
                } else {
                    (Job::Recycle(items), self.settings.confirm_delete)
                };
                self.notice = None;
                self.submit(
                    hwnd,
                    Job::Prompt {
                        job: Box::new(job),
                        ask,
                    },
                );
            }
            Event::Renamed { row, name } => {
                let Some(view) = &mut self.view else { return };
                let Some((item, _)) = view.path_of_row(row) else {
                    return;
                };
                view.select_when_listed(&name, false);
                self.notice = None;
                self.submit(hwnd, Job::Rename { item, name });
            }
        }
    }

    /// The filter box's text changed: the list shows the names that contain it.
    pub(super) fn on_filter_changed(&mut self, hwnd: HWND) {
        let Some(text) = self.navbar.as_ref().map(NavBar::filter_text) else {
            return;
        };
        if self
            .view
            .as_mut()
            .is_some_and(|view| view.set_filter(&text))
        {
            self.update_status(hwnd);
        }
    }

    /// The clipboard changed (or is read at the start): the marks of the files
    /// cut or copied follow it. Busy (another program has it open): read again
    /// in a moment.
    pub(super) fn on_clipboard(&mut self, hwnd: HWND) {
        match clipmarks::refresh() {
            Refresh::Busy => {
                // SAFETY: our own window and timer.
                let _ = unsafe { SetTimer(Some(hwnd), CLIP_TIMER, 100, None) };
            }
            Refresh::Done => {
                if let Some(view) = &self.view {
                    view.repaint();
                }
            }
        }
    }

    /// A key of the filter box: Esc clears the text (and, when there is none,
    /// gives the focus back to the list); Enter, Down and Tab go to the list.
    pub(super) fn on_filter_key(&mut self, key: u16) {
        let Some(navbar) = &mut self.navbar else {
            return;
        };
        if key == VK_ESCAPE.0 && !navbar.filter_text().is_empty() {
            navbar.set_filter_text("");
        } else {
            self.focus_list();
        }
    }

    /// The box shows the filter the list has (a tab was shown, a folder was
    /// left).
    pub(super) fn sync_filter_box(&mut self) {
        if let (Some(navbar), Some(view)) = (&mut self.navbar, &self.view) {
            navbar.set_filter_text(view.filter());
        }
    }
}
